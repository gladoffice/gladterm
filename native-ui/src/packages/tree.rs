//! What `view(ctx)` returns, checked and copied out of Lua on the worker thread.
//! The window only ever sees this copy.
use crate::worker::{caption, valid_id};
use gpui::SharedString;
use mlua::{Error, FromLua, Lua, LuaString, Result, Table, Value};

const NODES: usize = 200;
const LEVELS: usize = 8;
/// Bytes of all texts of one tree.
const TEXT: usize = 16 * 1024;
/// Characters of one text.
const LINE: usize = 1024;

#[derive(Debug, PartialEq)]
pub(super) enum Node {
    /// A row or a column.
    Group {
        column: bool,
        gap: f32,
        align: Option<Align>,
        children: Vec<Node>,
    },
    Text {
        text: SharedString,
        style: Style,
        color: Option<Tone>,
    },
    Image {
        file: SharedString,
        label: SharedString,
        width: Option<f32>,
        height: Option<f32>,
    },
    Icon {
        file: SharedString,
        label: Option<SharedString>,
        size: f32,
        color: Option<Tone>,
    },
    Button {
        id: String,
        face: Face,
        label: SharedString,
    },
    Copy(SharedString),
    Progress(f32),
}

#[derive(Debug, PartialEq)]
pub(super) enum Face {
    Text,
    /// An SVG file of the package.
    Icon(SharedString),
}

/// Values that a plugin chooses by name.
macro_rules! names {
    ($type:ident { $first:ident $word:literal $(, $variant:ident $name:literal)+ }) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub(super) enum $type {
            $first,
            $($variant,)+
        }

        impl $type {
            const NAMES: &str = concat!($word, $(", ", $name,)+);

            fn named(name: &str) -> Option<Self> {
                match name {
                    $word => Some(Self::$first),
                    $($name => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

names!(Style { Body "body", Heading "heading", Muted "muted", Code "code" });
names!(Align { Center "center", Start "start", End "end" });
names!(Tone { Text "text", Muted "muted", Accent "accent", Warning "warning", Error "error" });

impl Node {
    pub(super) fn passive(&self) -> bool {
        match self {
            Self::Group { children, .. } => children.iter().all(Self::passive),
            Self::Text { .. } | Self::Image { .. } => true,
            _ => false,
        }
    }

    fn children(&self) -> &[Self] {
        match self {
            Self::Group { children, .. } => children,
            _ => &[],
        }
    }

    /// The pictures of this tree, animated or not.
    pub(super) fn images(&self) -> Vec<&SharedString> {
        let own = match self {
            Self::Image { file, .. } => Some(file),
            _ => None,
        };
        let below = self.children().iter().flat_map(Self::images);
        own.into_iter().chain(below).collect()
    }

    /// The SVG files of this tree.
    pub(super) fn icons(&self) -> Vec<&SharedString> {
        let own = match self {
            Self::Icon { file, .. }
            | Self::Button {
                face: Face::Icon(file),
                ..
            } => Some(file),
            _ => None,
        };
        let below = self.children().iter().flat_map(Self::icons);
        own.into_iter().chain(below).collect()
    }

    /// The IDs of the buttons.
    pub(super) fn buttons(&self) -> Vec<&str> {
        let own = match self {
            Self::Button { id, .. } => Some(id.as_str()),
            _ => None,
        };
        let below = self.children().iter().flat_map(Self::buttons);
        own.into_iter().chain(below).collect()
    }
}

/// Read a tree. Lua tables can share and contain each other, so count before
/// copying anything.
pub(super) fn read(value: Value, lua: &Lua) -> Result<Option<Node>> {
    let Value::Table(root) = value else {
        return match value {
            Value::Nil => Ok(None),
            other => refuse(format!(
                "view returns a node or nil, not a {}",
                other.type_name()
            )),
        };
    };
    let mut reader = Reader {
        lua,
        nodes: 0,
        text: 0,
        buttons: Vec::new(),
    };
    reader.node(&root, 1).map(Some)
}

fn refuse<T>(message: impl std::fmt::Display) -> Result<T> {
    Err(Error::runtime(message))
}

struct Reader<'a> {
    lua: &'a Lua,
    nodes: usize,
    text: usize,
    buttons: Vec<String>,
}

impl Reader<'_> {
    fn node(&mut self, table: &Table, level: usize) -> Result<Node> {
        self.nodes += 1;
        if self.nodes > NODES {
            return refuse(format!("Use at most {NODES} nodes"));
        }
        if level > LEVELS {
            return refuse(format!("Use at most {LEVELS} levels of rows and columns"));
        }
        let kind: LuaString = field(self.lua, table, "kind")?;
        let kind = kind.to_str()?;
        let known: &[&str] = match &*kind {
            "row" | "column" => &["children", "gap", "align"],
            "text" => &["text", "style", "color"],
            "image" => &["file", "label", "width", "height"],
            "icon" => &["file", "label", "size", "color"],
            "button" => &["id", "text", "icon", "label"],
            "copy" => &["text"],
            "progress" => &["value"],
            _ => {
                return refuse(
                    "Use a node of kind row, column, text, image, icon, button, copy or progress",
                );
            }
        };
        for pair in table.pairs::<Value, Value>() {
            let (key, _) = pair?;
            let key = key.as_string().map(|key| key.as_bytes().to_vec());
            let fits = |name: &&str| Some(name.as_bytes()) == key.as_deref();
            if key.as_deref() != Some(b"kind") && !known.iter().any(fits) {
                return refuse(format!("A {} takes only {}", &*kind, known.join(", ")));
            }
        }
        Ok(match &*kind {
            "row" | "column" => {
                let list: Table = field(self.lua, table, "children")?;
                let count = list.raw_len();
                if count > NODES {
                    return refuse(format!("Use at most {NODES} nodes"));
                }
                let mut children = Vec::with_capacity(count);
                for i in 1..=count {
                    let child: Table = field(self.lua, &list, i)?;
                    children.push(self.node(&child, level + 1)?);
                }
                Node::Group {
                    column: &*kind == "column",
                    gap: self.number(table, "gap", 0., 64.)?.unwrap_or(0.),
                    align: self.name(table, "align", Align::NAMES, Align::named)?,
                    children,
                }
            }
            "text" => Node::Text {
                text: self.needed(table, "text")?,
                style: self
                    .name(table, "style", Style::NAMES, Style::named)?
                    .unwrap_or(Style::Body),
                color: self.name(table, "color", Tone::NAMES, Tone::named)?,
            },
            "image" => Node::Image {
                file: self.needed(table, "file")?,
                label: self.needed(table, "label")?,
                width: self.number(table, "width", 1., 2048.)?,
                height: self.number(table, "height", 1., 2048.)?,
            },
            "icon" => Node::Icon {
                file: self.needed(table, "file")?,
                label: self.text(table, "label")?,
                size: self.number(table, "size", 8., 96.)?.unwrap_or(16.),
                color: self.name(table, "color", Tone::NAMES, Tone::named)?,
            },
            "button" => self.button(table)?,
            "copy" => Node::Copy(self.needed(table, "text")?),
            _ => match self.number(table, "value", 0., 1.)? {
                Some(value) => Node::Progress(value),
                None => return refuse("Give progress a value from 0 to 1"),
            },
        })
    }

    fn button(&mut self, table: &Table) -> Result<Node> {
        let id: LuaString = field(self.lua, table, "id")?;
        let id = id.to_str()?;
        if !valid_id(&id) || self.buttons.iter().any(|other| **other == *id) {
            return refuse("Give buttons distinct IDs of 1-32 ASCII letters, digits, - or _");
        }
        let id = id.to_owned();
        self.buttons.push(id.clone());
        let label = self.text(table, "label")?;
        let (face, label) = match (self.text(table, "text")?, self.text(table, "icon")?, label) {
            (Some(text), None, None) => (Face::Text, text),
            (None, Some(file), Some(label)) => (Face::Icon(file), label),
            _ => return refuse("Give a button either text, or an icon and a label"),
        };
        Ok(Node::Button { id, face, label })
    }

    fn needed(&mut self, table: &Table, key: &str) -> Result<SharedString> {
        match self.text(table, key)? {
            Some(text) => Ok(text),
            None => refuse(format!("Set {key}")),
        }
    }

    fn text(&mut self, table: &Table, key: &str) -> Result<Option<SharedString>> {
        let Some(text) = field::<Option<LuaString>>(self.lua, table, key)? else {
            return Ok(None);
        };
        // A Lua table can repeat a large string.
        let bytes = text.as_bytes().len();
        self.text += bytes;
        if self.text > TEXT {
            return refuse(format!("Use at most {} KiB of text", TEXT / 1024));
        }
        let text = text.to_str()?;
        if !caption(&text, LINE) {
            return refuse(format!("Use 1-{LINE} printable characters in {key}"));
        }
        Ok(Some(SharedString::new(&*text)))
    }

    fn number(&self, table: &Table, key: &str, least: f32, most: f32) -> Result<Option<f32>> {
        let number: Option<f64> = field(self.lua, table, key)?;
        // This also refuses what is not a number.
        match number.map(|n| n as f32) {
            Some(n) if !(least..=most).contains(&n) => {
                refuse(format!("Set {key} from {least} to {most}"))
            }
            number => Ok(number),
        }
    }

    fn name<T>(
        &self,
        table: &Table,
        key: &str,
        names: &str,
        find: fn(&str) -> Option<T>,
    ) -> Result<Option<T>> {
        let Some(name) = field::<Option<LuaString>>(self.lua, table, key)? else {
            return Ok(None);
        };
        match find(&name.to_str()?) {
            Some(value) => Ok(Some(value)),
            None => refuse(format!("Set {key} to one of {names}")),
        }
    }
}

/// Say which field has the wrong type.
fn field<T: FromLua>(
    lua: &Lua,
    table: &Table,
    key: impl mlua::IntoLua + std::fmt::Display + Copy,
) -> Result<T> {
    let value: Value = table.raw_get(key)?;
    let found = value.type_name();
    T::from_lua(value, lua).map_err(|_| Error::runtime(format!("{key} cannot be a {found}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(source: &str) -> Result<Option<Node>> {
        let lua = Lua::new();
        let value = lua.load(source).eval()?;
        read(value, &lua)
    }

    #[test]
    fn nodes_keep_their_fields() {
        assert_eq!(tree("return nil").unwrap(), None);
        let node = tree(
            r#"return {kind = "column", gap = 4, children = {
                {kind = "text", text = "Hi", style = "heading", color = "accent"},
                {kind = "image", file = "a.gif", label = "A", height = 20},
                {kind = "button", id = "go", icon = "go.svg", label = "Go"},
                {kind = "progress", value = 0.5},
            }}"#,
        )
        .unwrap()
        .unwrap();
        assert_eq!(node.images(), ["a.gif"]);
        assert_eq!(node.icons(), ["go.svg"]);
        assert_eq!(node.buttons(), ["go"]);
        assert_eq!(node.children().len(), 4);
        let text = Node::Text {
            text: "Hi".into(),
            style: Style::Heading,
            color: Some(Tone::Accent),
        };
        assert_eq!(node.children()[0], text);
    }

    #[test]
    fn wrong_trees_name_the_problem() {
        for (source, expected) in [
            ("return 7", "node or nil"),
            ("return {}", "kind cannot be a nil"),
            ("return {kind = 'video'}", "kind row"),
            ("return {kind = 'text'}", "Set text"),
            (
                "return {kind = 'text', text = {}}",
                "text cannot be a table",
            ),
            ("return {kind = 'text', text = 'a\\nb'}", "printable"),
            (
                "return {kind = 'text', text = 'a', color = '#fff'}",
                "one of text, muted",
            ),
            ("return {kind = 'image', file = 'a.png'}", "Set label"),
            (
                "return {kind = 'image', file = 'a.png', label = 'A', width = 0/0}",
                "Set width",
            ),
            (
                "return {kind = 'icon', file = 'a.svg', size = 1e9}",
                "Set size",
            ),
            ("return {kind = 'progress', value = 2}", "Set value"),
            ("return {kind = 'progress'}", "0 to 1"),
            ("return {kind = 'button', id = 'a'}", "either text"),
            (
                "return {kind = 'button', id = 'a', icon = 'a.svg'}",
                "label",
            ),
            (
                "return {kind = 'button', id = 'a b', text = 'A'}",
                "distinct",
            ),
            (
                "return {kind = 'button', id = 'a', text = 'A', run = {'pane list'}}",
                "takes only",
            ),
            (
                "return {kind = 'row', children = {{kind = 'text', text = 'a'}, 7}}",
                "2 cannot be",
            ),
            (
                "local b = {kind = 'button', id = 'a', text = 'A'} return {kind = 'row', children = {b, b}}",
                "distinct",
            ),
        ] {
            let error = tree(source).unwrap_err().to_string();
            assert!(error.contains(expected), "{source}: {error}");
        }
    }

    #[test]
    fn a_huge_tree_is_refused() {
        for (source, expected) in [
            // It contains itself.
            (
                "local t = {kind = 'row'} t.children = {t} return t",
                "8 levels",
            ),
            (
                "local t = {kind = 'text', text = 'a'}
                for _ = 1, 7 do
                    local c = {} for i = 1, 100 do c[i] = t end
                    t = {kind = 'row', children = c}
                end return t",
                "200 nodes",
            ),
            (
                "local c = {} for i = 1, 201 do c[i] = {kind = 'progress', value = 0} end
                return {kind = 'row', children = c}",
                "200 nodes",
            ),
            (
                "local t, c = {kind = 'text', text = string.rep('x', 1000)}, {}
                for i = 1, 20 do c[i] = t end return {kind = 'row', children = c}",
                "16 KiB",
            ),
            (
                "return {kind = 'text', text = string.rep('x', 5000)}",
                "1-1024",
            ),
        ] {
            let error = tree(source).unwrap_err().to_string();
            assert!(error.contains(expected), "{error}");
        }
    }
}
