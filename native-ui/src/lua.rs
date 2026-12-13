//! One Lua state per active Reader, confined to its worker thread.
//! For trusted scripts only. Hooks cannot interrupt a running C function.
use super::{Block, DraftAction, MAX_ACTIONS, Reply, Request, Screen};
use gladterm_plugin::{Composer, Section, SectionKind};
use mlua::{Error, LuaSerdeExt, Result, Table, Value};
use std::sync::{Arc, atomic::AtomicBool};
#[path = "../../shared/lua_script.rs"]
mod script;

pub(super) struct Plugin(script::Script);

impl Plugin {
    pub fn load(path: &str, stopped: Arc<AtomicBool>) -> Result<Self> {
        script::Script::load(path, "handle", stopped).map(Self)
    }

    pub fn project(&self, request: Request) -> Result<Reply> {
        let event = self.0.lua.create_table_with_capacity(0, 2)?;
        match request {
            Request::Screen { lines } => {
                event.raw_set("kind", "screen")?;
                event.raw_set("lines", self.0.lua.create_sequence_from(lines)?)?;
                screen(self.0.call(event)?)
            }
            Request::Events { initial, records } => {
                event.raw_set("kind", "events")?;
                event.raw_set("initial", initial)?;
                event.raw_set("records", self.0.lua.to_value(&records)?)?;
                screen(self.0.call(event)?)
            }
            Request::Draft { text, action } => {
                event.raw_set("kind", "draft")?;
                event.raw_set("text", text)?;
                if let Some(action) = action {
                    event.raw_set("action", action)?;
                }
                let result = self.0.call(event)?;
                Ok(Reply::Draft {
                    text: result.raw_get("text")?,
                })
            }
        }
    }
}

// Read only fields of the host schema. Several table entries can alias one
// large Lua value. Bound the total *before* copying into Rust strings.
fn screen(reply: Table) -> Result<Reply> {
    let Value::Boolean(readonly) = reply.raw_get("readonly")? else {
        return Err(Error::runtime("Return readonly as a boolean"));
    };
    let rows = reply.raw_get::<Table>("blocks")?;
    if rows.raw_len() > super::MAX_BLOCKS {
        return Err(Error::runtime("Return at most 200 blocks"));
    }
    let mut blocks = Vec::with_capacity(rows.raw_len());
    let mut size = 0;
    let mut count = 0;
    for i in 1..=rows.raw_len() {
        let row: Table = rows.raw_get(i)?;
        let text: mlua::LuaString = row.raw_get("text")?;
        let style: mlua::LuaString = row.raw_get("style")?;
        size += text.as_bytes().len();
        if size > 4 * 65536 || style.as_bytes().len() > 16 {
            return Err(Error::runtime("Shorten the document or check the style"));
        }
        let mut links = vec![];
        if let Some(pairs) = row.raw_get::<Option<Table>>("links")? {
            count += pairs.raw_len();
            if count > 64 {
                return Err(Error::runtime("Return at most 64 links"));
            }
            for n in 1..=pairs.raw_len() {
                let pair = pairs.raw_get::<Table>(n)?;
                links.push((pair.raw_get(1)?, pair.raw_get(2)?));
            }
        }
        blocks.push(Block {
            text: text.to_str()?.to_owned(),
            style: style.to_str()?.to_owned(),
            links,
        });
    }
    let mut actions = vec![];
    if let Some(buttons) = reply.raw_get::<Option<Table>>("actions")? {
        if buttons.raw_len() > MAX_ACTIONS {
            return Err(Error::runtime("Return at most three local draft actions"));
        }
        for i in 1..=buttons.raw_len() {
            actions.push(action(buttons.raw_get(i)?)?);
        }
    }
    let mut sections = Vec::new();
    if let Some(groups) = reply.raw_get::<Option<Table>>("sections")? {
        if groups.raw_len() > blocks.len() {
            return Err(Error::runtime(
                "Each section must contain at least one block",
            ));
        }
        for i in 1..=groups.raw_len() {
            let group: Table = groups.raw_get(i)?;
            let kind = match group.raw_get::<mlua::LuaString>("kind")?.to_str()?.as_ref() {
                "card" => SectionKind::Card,
                "code" => SectionKind::Code,
                "diff" => SectionKind::Diff,
                _ => return Err(Error::runtime("Choose card, code or diff for section kind")),
            };
            sections.push(Section {
                id: field(&group, "id", 32)?,
                title: field(&group, "title", 480)?,
                kind,
                start: group.raw_get("start")?,
                count: group.raw_get("count")?,
                action: group
                    .raw_get::<Option<Table>>("action")?
                    .map(action)
                    .transpose()?,
            });
        }
    }
    let composer = if let Some(editor) = reply.raw_get::<Option<Table>>("composer")? {
        let flag = |key| match editor.raw_get::<Value>(key)? {
            Value::Nil => Ok(false),
            Value::Boolean(value) => Ok(value),
            _ => Err(Error::runtime(format!("Expected true or false for {key}"))),
        };
        Some(Composer {
            label: field(&editor, "label", 128)?,
            placeholder: field(&editor, "placeholder", 480)?,
            rows: editor.raw_get("rows")?,
            monospace: flag("monospace")?,
            side: flag("side")?,
        })
    } else {
        None
    };
    Ok(Reply::Screen(Screen {
        blocks,
        readonly,
        actions,
        sections,
        composer,
    }))
}

fn action(button: Table) -> Result<DraftAction> {
    Ok(DraftAction {
        id: field(&button, "id", 32)?,
        label: field(&button, "label", 72)?,
    })
}

fn field(table: &Table, key: &str, max_bytes: usize) -> Result<String> {
    let text: mlua::LuaString = table.raw_get(key)?;
    if text.as_bytes().len() > max_bytes {
        return Err(Error::runtime(format!("Shorten {key}")));
    }
    Ok(text.to_str()?.to_owned())
}
