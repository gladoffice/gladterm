//! Same text-only Lua environment and budgets in the launcher and Reader.
//! Each invocation context owns its state. Hooks cannot interrupt C functions.
use mlua::{
    Error, Function, HookTriggers, Lua, Result, StdLib, Table, Value, VmState, chunk::ChunkMode,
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

pub struct Script {
    pub lua: Lua,
    pub(crate) entry: Function,
    budget: Rc<Cell<(u32, Instant)>>,
}

fn budget() -> (u32, Instant) {
    (2_000, Instant::now() + Duration::from_millis(100))
}

impl Script {
    pub fn load(path: &str, entry: &str, stopped: Arc<AtomicBool>) -> Result<(Self, Table)> {
        let mut flags = libc::O_NONBLOCK;
        if path.ends_with(".adapter.lua") || path.ends_with(".chat.lua") {
            flags |= libc::O_NOFOLLOW;
        }
        let file = File::options()
            .read(true)
            .custom_flags(flags)
            .open(path)
            .map_err(|e| {
                Error::runtime(format!("Check or reinstall the Lua plugin: {e} ({path})"))
            })?;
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
        let entry = env
            .raw_get::<Function>(entry)
            .map_err(|_| Error::runtime(format!("Define function {entry} in {path}")))?;
        Ok((
            Self {
                lua,
                entry,
                budget: remaining,
            },
            env,
        ))
    }

    pub fn call(&self, input: Table) -> Result<Table> {
        self.budget.set(budget());
        self.entry.call(input)
    }
}
