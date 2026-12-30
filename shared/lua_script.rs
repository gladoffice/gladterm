//! Same text-only Lua environment and budgets in the launcher and Chat.
//! Each invocation context owns its state. Hooks cannot interrupt C functions.
use gladterm_control::file;
#[cfg(windows)]
pub(crate) use gladterm_control::thread_time as busy;
use mlua::{
    Error, FromLuaMulti, Function, HookTriggers, Lua, Result, StdLib, Table, Value, VmState,
    chunk::ChunkMode,
};
use std::{
    cell::Cell,
    fs::File,
    io::Read,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

/// One short line about an error. A script can fail with a text of megabytes.
pub fn diagnostic(error: impl std::fmt::Display) -> String {
    let text = error.to_string();
    // Leave out where in the interpreter it happened.
    let text = text.split("\nstack traceback:").next().unwrap_or_default();
    text.strip_prefix("runtime error: ")
        .unwrap_or(text)
        .chars()
        .take(512)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

pub struct Script {
    pub lua: Lua,
    pub(crate) entry: Function,
    budget: Rc<Cell<(u32, Duration)>>,
}

fn budget() -> (u32, Duration) {
    (2_000, busy() + Duration::from_millis(100))
}

/// The time this thread worked. Waiting for a processor on a busy computer is
/// not the fault of the script.
#[cfg(unix)]
#[allow(unsafe_code)]
pub(crate) fn busy() -> Duration {
    // SAFETY: an all-zero timespec is valid, and the system only writes to it.
    let time = unsafe {
        let mut time = std::mem::zeroed();
        libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut time);
        time
    };
    Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
}

impl Script {
    pub fn load(path: &str, entry: &str, stopped: Arc<AtomicBool>) -> Result<(Self, Table)> {
        let mut options = File::options();
        options.read(true);
        if path.ends_with(".chat.lua") {
            file::no_follow(&mut options);
        } else {
            file::no_wait(&mut options);
        }
        let file = options.open(path).map_err(|e| {
            Error::runtime(format!("Check or reinstall the Lua plugin: {e} ({path})"))
        })?;
        if !file.metadata()?.is_file() {
            return Err(Error::runtime("Choose a regular Lua script"));
        }
        Self::read(file, path, entry, stopped)
    }

    /// Errors call the script by this name.
    pub(crate) fn read(
        file: File,
        name: &str,
        entry: &str,
        stopped: Arc<AtomicBool>,
    ) -> Result<(Self, Table)> {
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
                    return Err(Error::runtime("Chat closed"));
                }
                if n <= 1 || busy() >= deadline {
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
            .set_name(name)
            .set_environment(env.clone())
            .exec()?;
        let entry = env
            .raw_get::<Function>(entry)
            .map_err(|_| Error::runtime(format!("Define function {entry} in {name}")))?;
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
        self.run(&self.entry, input)
    }

    /// Every call has its own budget.
    pub(crate) fn run<T: FromLuaMulti>(&self, function: &Function, input: Table) -> Result<T> {
        self.budget.set(budget());
        function.call(input)
    }
}

#[cfg(test)]
#[test]
fn only_the_work_of_a_script_counts() {
    use std::io::Write;
    let mut file = tempfile::NamedTempFile::new().unwrap();
    writeln!(
        file,
        "function view(event) event.pause(); for i = 1, 5000 do end; return {{}} end"
    )
    .unwrap();
    let path = file.path().to_str().unwrap();
    let (script, _) = Script::load(path, "view", Default::default()).unwrap();
    let event = script.lua.create_table().unwrap();
    // A busy computer gives the thread no processor for a while.
    let pause = script.lua.create_function(|_, ()| {
        std::thread::sleep(Duration::from_millis(150));
        Ok(())
    });
    event.set("pause", pause.unwrap()).unwrap();
    script.call(event).unwrap();
}
