//! One Lua state per active Reader, confined to its worker thread.
//! For trusted scripts only. Hooks cannot interrupt a running C function.
use super::{Block, DraftAction, MAX_ACTIONS, Reply, Request, Screen};
use gladterm_plugin::{Composer, Section, SectionKind};
use mlua::{
    Error, Function, HookTriggers, Lua, LuaSerdeExt, Result, StdLib, Table, Value, VmState,
    chunk::ChunkMode,
};
use std::{
    cell::Cell,
    fs::File,
    io::Read,
    os::unix::fs::OpenOptionsExt,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub(super) struct Plugin {
    lua: Lua,
    handle: Function,
    budget: Rc<Cell<(u32, Instant)>>,
}

fn budget() -> (u32, Instant) {
    (2_000, Instant::now() + Duration::from_millis(100))
}

impl Plugin {
    pub fn load(path: &str, stopped: Arc<AtomicBool>) -> Result<Self> {
        let file = File::options()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(path)?;
        if !file.metadata()?.is_file() {
            return Err(Error::runtime("Choose a regular Lua script"));
        }
        let mut source = String::new();
        file.take(262145).read_to_string(&mut source)?;
        if source.len() > 262144 {
            return Err(Error::runtime("Shorten this Lua script to 256 KiB"));
        }
        let lua = Lua::new_with(
            StdLib::STRING | StdLib::TABLE | StdLib::MATH | StdLib::UTF8,
            Default::default(),
        )?;
        lua.set_memory_limit(8 << 20)?;
        // No pcall/xpcall, coroutines or metatables that could swallow hook
        // errors or execute code during teardown. Avoid unmetered Lua patterns.
        lua.load(
            r#"
            local find = string.find
            string.find = function(s, sub, start) return find(s, sub, start, true) end
            string.match, string.gmatch, string.gsub, string.dump, table.move = nil
        "#,
        )
        .exec()?;
        let env = lua.create_table()?;
        let globals = lua.globals();
        for name in [
            "assert", "error", "ipairs", "next", "pairs", "select", "tonumber", "tostring", "type",
            "math", "string", "table", "utf8",
        ] {
            env.raw_set(name, globals.raw_get::<Value>(name)?)?;
        }
        let remaining = Rc::new(Cell::new(budget()));
        let checks = remaining.clone();
        lua.set_hook(
            HookTriggers::new().every_nth_instruction(1_000),
            move |_, _| {
                let (n, deadline) = checks.get();
                if stopped.load(Ordering::Relaxed) {
                    return Err(Error::runtime("Reader closed"));
                }
                if n <= 1 || Instant::now() >= deadline {
                    return Err(Error::runtime(
                        "Lua execution limit reached. Simplify the script.",
                    ));
                }
                checks.set((n - 1, deadline));
                Ok(VmState::Continue)
            },
        )?;
        lua.load(source)
            .set_mode(ChunkMode::Text)
            .set_name(path)
            .set_environment(env.clone())
            .exec()?;
        let handle = env.raw_get("handle")?;
        Ok(Self {
            lua,
            handle,
            budget: remaining,
        })
    }

    pub fn project(&self, request: Request) -> Result<Reply> {
        self.budget.set(budget());
        let event = self.lua.create_table_with_capacity(0, 2)?;
        match request {
            Request::Screen { lines } => {
                event.raw_set("kind", "screen")?;
                event.raw_set("lines", self.lua.create_sequence_from(lines)?)?;
                screen(self.handle.call(event)?)
            }
            Request::Events { initial, records } => {
                event.raw_set("kind", "events")?;
                event.raw_set("initial", initial)?;
                event.raw_set("records", self.lua.to_value(&records)?)?;
                screen(self.handle.call(event)?)
            }
            Request::Draft { text, action } => {
                event.raw_set("kind", "draft")?;
                event.raw_set("text", text)?;
                if let Some(action) = action {
                    event.raw_set("action", action)?;
                }
                let result = self.handle.call::<Table>(event)?;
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
