//! The small value that a plugin keeps. It is a private file beside the other
//! state of GladTerm. Only the thread of the plugin touches it, and only if the
//! plugin asks for that.
use super::events::to_lua;
use crate::platform::files;
use mlua::{Error, Lua, Result, Table};
use serde_json::{Map, Number, Value};
use std::{
    cell::RefCell,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

/// Bytes of the file.
const MOST: usize = 64 * 1024;
/// Tables within tables.
const LEVELS: usize = 16;

pub(super) fn path(id: &str) -> io::Result<PathBuf> {
    Ok(files::state_dir()?.join("plugins").join(file_name(id)))
}

/// `Cat` is another plugin than `cat`, also on a disk that ignores case. No ID
/// has a plus.
fn file_name(id: &str) -> String {
    let mut name = String::new();
    for c in id.chars() {
        if c.is_ascii_uppercase() {
            name.push('+');
        }
        name.push(c.to_ascii_lowercase());
    }
    name + ".json"
}

/// Nothing is left for another plugin with this name.
pub(super) fn forget(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// One worker at a time reads or writes. A plugin that starts again waits here
/// until the last worker has written.
fn turn() -> MutexGuard<'static, ()> {
    static USED: Mutex<()> = Mutex::new(());
    USED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What one call of the plugin read or set. `null` is the same as no file.
#[derive(Default)]
struct Call {
    value: Option<Value>,
    changed: bool,
}

pub(super) struct Saved {
    path: PathBuf,
    /// The worker has to end, and another one can have its place.
    stopped: Arc<AtomicBool>,
    call: Rc<RefCell<Call>>,
}

impl Saved {
    pub fn new(path: PathBuf, stopped: Arc<AtomicBool>) -> Self {
        Self {
            path,
            stopped,
            call: Rc::default(),
        }
    }

    pub fn table(&self, lua: &Lua) -> Result<Table> {
        let table = lua.create_table()?;
        let (path, call) = (self.path.clone(), self.call.clone());
        let get = lua.create_function(move |lua, ()| {
            let mut call = call.borrow_mut();
            if call.value.is_none() {
                let _turn = turn();
                call.value = Some(read(&path)?);
            }
            to_lua(lua, call.value.as_ref().unwrap())
        })?;
        table.raw_set("get", get)?;
        let call = self.call.clone();
        let set = lua.create_function(move |_, value: mlua::Value| {
            let value = json(&value)?;
            call.replace(Call {
                value: Some(value),
                changed: true,
            });
            Ok(())
        })?;
        table.raw_set("set", set)?;
        Ok(table)
    }

    /// Write what the call that ended has set. A file that cannot be read stays
    /// as it is.
    pub fn write(&self) -> Result<()> {
        let call = self.call.take();
        let Some(value) = call.value.filter(|_| call.changed) else {
            return Ok(());
        };
        let _turn = turn();
        if self.stopped.load(Ordering::Relaxed) || read(&self.path)? == value {
            return Ok(());
        }
        let result = if value.is_null() {
            forget(&self.path)
        } else {
            files::write_state(&self.path, &value)
        };
        result.map_err(|e| Error::runtime(format!("Cannot write the saved state: {e}")))
    }
}

/// Only a missing file is an empty state. Anything else could be worth keeping.
fn read(path: &Path) -> Result<Value> {
    let mut bytes = Vec::new();
    let most = MOST as u64;
    let result = File::open(path).and_then(|file| file.take(most + 1).read_to_end(&mut bytes));
    let error = match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Value::Null),
        Err(e) => e.to_string(),
        Ok(size) if size > MOST => "It has more than 64 KiB".into(),
        Ok(_) => match serde_json::from_slice(&bytes) {
            Ok(value) => return Ok(value),
            Err(e) => e.to_string(),
        },
    };
    Err(Error::runtime(format!(
        "Cannot read the saved state: {error} ({})",
        path.display()
    )))
}

fn json(value: &mlua::Value) -> Result<Value> {
    let mut room = MOST;
    let value = convert(value, LEVELS, &mut room)?;
    if value.to_string().len() > MOST {
        return Err(too_long());
    }
    Ok(value)
}

fn too_long() -> Error {
    Error::runtime("Save at most 64 KiB as JSON")
}

fn mixed() -> Error {
    Error::runtime("Save a table either as a list without gaps or with text as keys")
}

/// Tables can contain each other, so this counts what it makes instead of what
/// is there.
fn convert(value: &mlua::Value, levels: usize, room: &mut usize) -> Result<Value> {
    let size = match value {
        mlua::Value::String(text) => text.as_bytes().len() + 1,
        _ => 1,
    };
    *room = room.checked_sub(size).ok_or_else(too_long)?;
    Ok(match value {
        mlua::Value::Nil => Value::Null,
        mlua::Value::Boolean(value) => (*value).into(),
        mlua::Value::Integer(value) => (*value).into(),
        mlua::Value::Number(value) => Number::from_f64(*value)
            .ok_or_else(|| Error::runtime("JSON has no such number"))?
            .into(),
        mlua::Value::String(text) => (*text.to_str()?).into(),
        mlua::Value::Table(table) => {
            let levels = levels
                .checked_sub(1)
                .ok_or_else(|| Error::runtime("Save at most 16 levels of tables"))?;
            if table.raw_len() > 0 {
                list(table, levels, room)?
            } else {
                fields(table, levels, room)?
            }
        }
        _ => return Err(Error::runtime("Save text, numbers, booleans and tables")),
    })
}

fn list(table: &Table, levels: usize, room: &mut usize) -> Result<Value> {
    let length = table.raw_len();
    if length > *room {
        return Err(too_long());
    }
    let values = table.sequence_values::<mlua::Value>();
    let values = values
        .map(|value| convert(&value?, levels, room))
        .collect::<Result<Vec<_>>>()?;
    // The values end at the first gap and leave out other keys.
    let keys = table.pairs::<mlua::Value, mlua::Value>();
    if (values.len(), keys.take(length + 1).count()) != (length, length) {
        return Err(mixed());
    }
    Ok(values.into())
}

fn fields(table: &Table, levels: usize, room: &mut usize) -> Result<Value> {
    let mut fields = Map::new();
    for pair in table.pairs::<mlua::Value, mlua::Value>() {
        let (mlua::Value::String(key), value) = pair? else {
            return Err(mixed());
        };
        let left = room.checked_sub(key.as_bytes().len());
        *room = left.ok_or_else(too_long)?;
        fields.insert(key.to_str()?.to_owned(), convert(&value, levels, room)?);
    }
    Ok(fields.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        lua: Lua,
        dir: tempfile::TempDir,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                lua: Lua::new(),
                dir: tempfile::tempdir().unwrap(),
            }
        }

        fn path(&self) -> PathBuf {
            self.dir.path().join("plugins/cat.json")
        }

        /// A new worker, whose table Lua uses from now on.
        fn open(&self) -> (Saved, Arc<AtomicBool>) {
            let stopped = Arc::<AtomicBool>::default();
            let saved = Saved::new(self.path(), stopped.clone());
            let table = saved.table(&self.lua).unwrap();
            self.lua.globals().set("saved", table).unwrap();
            (saved, stopped)
        }

        fn run(&self, source: &str) -> Result<Option<i64>> {
            self.lua.load(source).eval()
        }
    }

    #[test]
    fn plugins_that_differ_in_case_have_files_of_their_own() {
        let names = ["cat", "Cat", "cAt", "my-Cat_2"].map(file_name);
        assert_eq!(
            names,
            ["cat", "+cat", "c+at", "my-+cat_2"].map(|n| format!("{n}.json"))
        );
    }

    #[test]
    fn a_state_survives_and_stays_private() {
        let test = Fixture::new();
        let (saved, _) = test.open();
        assert_eq!(test.run("return saved.get()").unwrap(), None);
        // Asking creates nothing.
        saved.write().unwrap();
        assert!(!test.path().parent().unwrap().exists());
        let twice = "saved.set({n = 1}) saved.set({n = 2}) return saved.get().n";
        assert_eq!(test.run(twice).unwrap(), Some(2));
        assert!(!test.path().exists());
        saved.write().unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = test.path().metadata().unwrap().permissions().mode();
            assert_eq!(mode & 0o77, 0);
        }
        let (next, _) = test.open();
        assert_eq!(test.run("return saved.get().n").unwrap(), Some(2));
        next.write().unwrap();
        // Every call sees what another desktop wrote meanwhile.
        fs::write(test.path(), r#"{"n":5,"none":null}"#).unwrap();
        let read = "local s = saved.get() assert(s.none == nil) return s.n";
        assert_eq!(test.run(read).unwrap(), Some(5));
        test.run("saved.set(nil)").unwrap();
        next.write().unwrap();
        assert!(!test.path().exists());
    }

    #[test]
    fn a_state_that_cannot_be_read_stays() {
        let test = Fixture::new();
        fs::create_dir_all(test.path().parent().unwrap()).unwrap();
        let long = "1".repeat(MOST + 1);
        for damaged in ["{", "", &long] {
            fs::write(test.path(), damaged).unwrap();
            let (saved, _) = test.open();
            assert!(test.run("return saved.get()").is_err());
            // Without looking first.
            test.run("saved.set({n = 0})").unwrap();
            assert!(saved.write().is_err());
            assert_eq!(fs::read_to_string(test.path()).unwrap(), damaged);
        }
        // Opening or reading fails here, and it is not missing.
        fs::remove_file(test.path()).unwrap();
        fs::create_dir(test.path()).unwrap();
        let (saved, _) = test.open();
        assert!(test.run("return saved.get()").is_err());
        test.run("saved.set({n = 0})").unwrap();
        assert!(saved.write().is_err() && test.path().is_dir());
    }

    #[test]
    fn a_stopped_worker_never_writes_over_the_next_one() {
        let test = Fixture::new();
        let (old, stopped) = test.open();
        test.run("saved.set({n = 1})").unwrap();
        // Its call ended, but it has not written yet.
        stopped.store(true, Ordering::Relaxed);
        let (new, _) = test.open();
        test.run("saved.set({n = 2})").unwrap();
        new.write().unwrap();
        old.write().unwrap();
        assert_eq!(read(&test.path()).unwrap()["n"], 2);
        // The next one waits for a write that has begun.
        let busy = turn();
        let path = test.path();
        let next = std::thread::spawn(move || {
            let lua = Lua::new();
            let table = Saved::new(path, Arc::default()).table(&lua).unwrap();
            lua.globals().set("saved", table).unwrap();
            lua.load("return saved.get().n").eval::<i64>().unwrap()
        });
        std::thread::sleep(std::time::Duration::from_millis(100));
        fs::write(test.path(), r#"{"n":3}"#).unwrap();
        drop(busy);
        assert_eq!(next.join().unwrap(), 3);
    }

    #[test]
    fn tables_become_json_within_limits() {
        let lua = Lua::new();
        let made = |source: &str| json(&lua.load(source).eval()?);
        assert_eq!(
            made("return {a = {1, 'two', false}, b = {}, c = 0.5}").unwrap(),
            serde_json::json!({"a":[1, "two", false], "b":{}, "c":0.5})
        );
        for bad in [
            "return print",
            "return 0/0",
            "return {[true] = 1}",
            "return {10, 20, selected = 2}",
            "return {1, nil, 3}",
            "return {[2] = 1}",
            "return '\\xff'",
            "return string.rep('a', 70000)",
            // Six bytes each as JSON.
            "return string.rep('\\1', 20000)",
            "local t = {} t.t = t return t",
            // Small in Lua and 2^15 times as large as JSON.
            "local t = {1} for i = 1, 15 do t = {t, t} end return t",
        ] {
            assert!(made(bad).is_err(), "{bad}");
        }
    }
}
