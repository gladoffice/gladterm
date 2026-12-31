//! What `view(ctx)` returns, checked and copied out of Lua on the worker thread.
//! The window only ever sees this copy.
use crate::worker::{caption, valid_id};
use gladterm_control::{
    commands::{self, Call, Object, ServiceRequest, Spec, Target, WindowRequest},
    readable::readable,
};
use gpui::SharedString;
use mlua::{Error, FromLua, Lua, LuaSerdeExt, LuaString, Result, Table, Value};
use serde::Deserialize;
use serde_json::Value as Json;
use std::sync::Arc;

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
        press: Press,
        face: Face,
        label: SharedString,
    },
    Copy(SharedString),
    Progress(f32),
    /// What GladTerm would draw here, in a part that the plugin replaces.
    Original,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Press {
    /// Lua gets a click with this ID.
    Click(String),
    Run(Arc<Command>),
}

/// A command of the catalog with its target, checked before anyone sees it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Command {
    /// For the result.
    pub id: Option<String>,
    pub call: Call,
    /// All of it, as in a question about it.
    pub line: SharedString,
    /// Without the arguments, which the plugin chose.
    pub name: String,
}

/// The last part of `run`, as for `gladterm.command`.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Options {
    pane: Option<u64>,
    session: Option<u64>,
    tab: Option<usize>,
    focus: bool,
}

/// The launcher has no window, a stream never ends, and only the user touches
/// permissions.
fn can_run(spec: &Spec) -> bool {
    spec.place != commands::Place::Launcher && !matches!(spec.group, "events" | "permission")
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
            Self::Text { .. } | Self::Image { .. } | Self::Icon { .. } | Self::Original => true,
            _ => false,
        }
    }

    /// How often it uses what GladTerm would draw.
    pub(super) fn originals(&self) -> usize {
        let below = self.children().iter().map(Self::originals);
        usize::from(*self == Self::Original) + below.sum::<usize>()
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

    fn presses(&self) -> Vec<&Press> {
        let own = match self {
            Self::Button { press, .. } => Some(press),
            _ => None,
        };
        let below = self.children().iter().flat_map(Self::presses);
        own.into_iter().chain(below).collect()
    }

    /// The IDs of the buttons that call Lua.
    pub(super) fn buttons(&self) -> Vec<&str> {
        let ids = self.presses().into_iter().filter_map(|press| match press {
            Press::Click(id) => Some(id.as_str()),
            Press::Run(_) => None,
        });
        ids.collect()
    }

    pub(super) fn commands(&self) -> Vec<&Command> {
        let commands = self.presses().into_iter().filter_map(|press| match press {
            Press::Click(_) => None,
            Press::Run(command) => Some(&**command),
        });
        commands.collect()
    }
}

/// Read a tree. Lua tables can share and contain each other, so count before
/// copying anything. Commands work on `pane` if they name nothing else.
pub(super) fn read(value: Value, lua: &Lua, pane: Option<u64>) -> Result<Option<Node>> {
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
        pane,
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
    pane: Option<u64>,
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
            "button" => &["id", "run", "text", "icon", "label"],
            "copy" => &["text"],
            "progress" => &["value"],
            "original" => &[],
            _ => {
                return refuse(
                    "Use a node of kind row, column, text, image, icon, button, copy, progress or original",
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
            "original" => Node::Original,
            _ => match self.number(table, "value", 0., 1.)? {
                Some(value) => Node::Progress(value),
                None => return refuse("Give progress a value from 0 to 1"),
            },
        })
    }

    fn button(&mut self, table: &Table) -> Result<Node> {
        let id: Option<LuaString> = field(self.lua, table, "id")?;
        let id = id.map(|id| Ok::<_, Error>(id.to_str()?.to_owned()));
        let id = id.transpose()?;
        if let Some(id) = &id {
            if !valid_id(id) || self.buttons.contains(id) {
                return refuse("Give buttons distinct IDs of 1-32 ASCII letters, digits, - or _");
            }
            self.buttons.push(id.clone());
        }
        let press = match (field::<Option<Table>>(self.lua, table, "run")?, id) {
            (Some(run), id) => Press::Run(self.command(&run, id)?.into()),
            (None, Some(id)) => Press::Click(id),
            (None, None) => return refuse("Give a button an id or run"),
        };
        let label = self.text(table, "label")?;
        let (face, label) = match (self.text(table, "text")?, self.text(table, "icon")?, label) {
            (Some(text), None, None) => (Face::Text, text),
            (None, Some(file), Some(label)) => (Face::Icon(file), label),
            _ => return refuse("Give a button either text, or an icon and a label"),
        };
        Ok(Node::Button { press, face, label })
    }

    /// `{"pane split", side = "right", {focus = true}}`
    fn command(&mut self, run: &Table, id: Option<String>) -> Result<Command> {
        let name: LuaString = field(self.lua, run, 1)?;
        let name = name.to_str()?;
        let Some(spec) = commands::find(&name).filter(|spec| can_run(spec)) else {
            return refuse(format!(
                "A button cannot run {:?}. See gladterm --help",
                &*name
            ));
        };
        let mut call = Call::new(spec);
        // The desktop can have this from the terminal that started it.
        call.caller = None;
        for pair in run.pairs::<Value, Value>() {
            match pair? {
                (Value::Integer(1), _) => {}
                (Value::Integer(2), options @ Value::Table(_)) => {
                    let options: Options = self.lua.from_value(options)?;
                    if options.focus && !spec.focus {
                        return refuse(format!("{} has no focus option", spec.name()));
                    }
                    call.focus = options.focus;
                    call.target = Target {
                        current: false,
                        pane: options.pane,
                        session: options.session,
                        tab: options.tab,
                    };
                }
                (Value::String(key), value) => {
                    let value = self.argument(value, true)?;
                    call.args.insert(key.to_str()?.to_owned(), value);
                }
                _ => return refuse("Write run as {\"pane split\", side = \"right\"}"),
            }
        }
        if call.target == Target::default()
            && matches!(spec.object, Object::Pane | Object::Tab | Object::Terminal)
        {
            call.target.pane = self.pane;
        }
        match spec.place {
            commands::Place::Service => ServiceRequest::new(&call).map(drop),
            _ => WindowRequest::new(&call).map(drop),
        }
        .map_err(|e| Error::runtime(format!("{}: {e}", spec.name())))?;
        // A question about it could not show them.
        if call.secrets().next().is_some() {
            return refuse("A button cannot hold a password");
        }
        // As in the question. The tooltip can be the only place with all of it.
        let line = readable(&format!("gladterm {}", call.line()));
        if line.chars().count() > LINE {
            return refuse(format!("Shorten the command to {LINE} characters"));
        }
        Ok(Command {
            id,
            call,
            line: line.into(),
            name: format!("gladterm {}", spec.name()),
        })
    }

    fn argument(&mut self, value: Value, lists: bool) -> Result<Json> {
        Ok(match value {
            Value::Boolean(value) => value.into(),
            Value::Integer(value) => value.into(),
            Value::Number(value) if value.is_finite() => value.into(),
            Value::String(text) => {
                self.count(&text)?;
                text.to_str()?.to_owned().into()
            }
            Value::Table(list) if lists => {
                let count = list.raw_len();
                if count > NODES || list.pairs::<Value, Value>().count() != count {
                    return refuse(format!("Use a list of at most {NODES} values in run"));
                }
                let values = (1..=count).map(|i| self.argument(list.raw_get(i)?, false));
                Json::Array(values.collect::<Result<_>>()?)
            }
            other => {
                return refuse(format!("run cannot hold a {}", other.type_name()));
            }
        })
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
        self.count(&text)?;
        let text = text.to_str()?;
        if !caption(&text, LINE) {
            return refuse(format!("Use 1-{LINE} printable characters in {key}"));
        }
        Ok(Some(SharedString::new(&*text)))
    }

    /// A Lua table can repeat a large string.
    fn count(&mut self, text: &LuaString) -> Result<()> {
        self.text += text.as_bytes().len();
        if self.text > TEXT {
            return refuse(format!("Use at most {} KiB of text", TEXT / 1024));
        }
        Ok(())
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
        read(value, &lua, Some(7))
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
            ("return {kind = 'button', text = 'A'}", "an id or run"),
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

    fn run(run: &str) -> Result<Command> {
        let node = tree(&format!("return {{kind='button', text='A', run={run}}}"))?;
        Ok(node.unwrap().commands()[0].clone())
    }

    #[test]
    fn a_button_shows_exactly_what_it_runs() {
        let command = run("{'pane split', side = 'right'}").unwrap();
        assert_eq!(command.line, "gladterm pane split --pane 7 right");
        assert_eq!((command.call.caller, command.call.plugin), (None, None));
        for (source, expected) in [
            ("{'tab close', {tab = 2}}", "gladterm tab close --tab 2"),
            (
                "{'terminal send', text = 'rm -r x\\nls \u{202e}', enter = true, {session = 3}}",
                "gladterm terminal send --session 3 \"rm -r x\\nls \\u{202e}\" --enter",
            ),
            (
                "{'pane split', side = 'down', argv = {'make', 'a b'}, {pane = 2, focus = true}}",
                "gladterm pane split --pane 2 --focus down -- make \"a b\"",
            ),
        ] {
            assert_eq!(run(source).unwrap().line, expected);
        }
        // Blanks hide nothing, as in a question.
        let blanks = run("{'agent draft', text = 'a' .. (' '):rep(34) .. 'b'}").unwrap();
        assert!(blanks.line.contains(r"\x20\x20b"), "{}", blanks.line);
        // Lua hears nothing of such a click.
        let node = tree("return {kind='button', id='a', text='A', run={'pane list'}}");
        let node = node.unwrap().unwrap();
        assert!(node.buttons().is_empty());
        assert_eq!(node.commands()[0].id.as_deref(), Some("a"));
    }

    #[test]
    fn a_button_runs_only_what_the_catalog_allows() {
        for (source, expected) in [
            ("{}", "1 cannot be a nil"),
            ("{'permission revoke'}", "cannot run"),
            ("{'permission list'}", "cannot run"),
            ("{'events'}", "cannot run"),
            // Requests from before the catalog and actions of the desktop.
            ("{'cli perform', action = 'permission.focus'}", "cannot run"),
            ("{'cli send-text', pane = 1, text = 'y'}", "cannot run"),
            ("{'permission.focus'}", "cannot run"),
            ("{'perform'}", "cannot run"),
            ("{'window list'}", "cannot run"),
            ("{'guide'}", "cannot run"),
            ("{'pane split', side = 'right', plugin = 'dog'}", "plugin"),
            ("{'pane split', side = 'right', {caller = 'a:1'}}", "caller"),
            ("{'pane split', side = 'right', {plugin = 'dog'}}", "plugin"),
            ("{'pane list', {pane = 1}}", "takes no pane"),
            ("{'pane list', {focus = true}}", "no focus"),
            ("{'terminal send', text = {{}}}", "cannot hold a table"),
            ("{'terminal send', text = {a = 1}}", "list"),
            ("{'terminal send', text = print}", "a function"),
            ("{'terminal send', text = string.rep('x', 2000)}", "Shorten"),
            ("{'terminal send', text = string.rep('x', 20000)}", "16 KiB"),
        ] {
            let error = run(source).unwrap_err().to_string();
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
