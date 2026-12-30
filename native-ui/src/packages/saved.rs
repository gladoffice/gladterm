//! The small state that a plugin keeps. It is a private file beside the other
//! state of GladTerm and not in the folder of the plugin, whose files are what
//! the user agreed to.
use super::json;
use crate::platform::files;
use mlua::{Error, Lua, LuaSerdeExt, Result, Table, Value};
use std::{
    cell::RefCell,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    rc::Rc,
};

pub(super) fn path(id: &str) -> io::Result<PathBuf> {
    Ok(files::state_dir()?
        .join("plugins")
        .join(format!("{id}.json")))
}

/// Nothing is left for another plugin with this name.
pub(super) fn forget(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// What `set` got since the last call of the plugin. Without a value the file goes.
type Change = Option<Option<String>>;

/// The file is read and written on the thread of the plugin, and only if the
/// plugin asks for that.
pub(super) struct Saved {
    path: PathBuf,
    change: Rc<RefCell<Change>>,
}

impl Saved {
    pub fn open(path: PathBuf) -> Self {
        Self {
            path,
            change: Rc::default(),
        }
    }

    pub fn table(&self, lua: &Lua) -> Result<Table> {
        let table = lua.create_table()?;
        let (path, change) = (self.path.clone(), self.change.clone());
        let get = move |lua: &Lua, ()| {
            let new = change.borrow();
            let text = new.clone().unwrap_or_else(|| read(&path));
            // A damaged file counts as none.
            let value = text.and_then(|text| serde_json::from_str(&text).ok());
            match value {
                None | Some(serde_json::Value::Null) => Ok(Value::Nil),
                Some(value) => lua.to_value(&value),
            }
        };
        table.raw_set("get", lua.create_function(get)?)?;
        let change = self.change.clone();
        let set = move |_: &Lua, value: Value| {
            let text = match value {
                Value::Nil => None,
                value => Some(json::text(&value)?),
            };
            change.replace(Some(text));
            Ok(())
        };
        table.raw_set("set", lua.create_function(set)?)?;
        Ok(table)
    }

    /// Write what the last call set, once for all of it.
    pub fn write(&self) -> Result<()> {
        let Some(change) = self.change.take() else {
            return Ok(());
        };
        let result = match change {
            None => forget(&self.path),
            text if read(&self.path) == text => Ok(()),
            Some(text) => serde_json::from_str::<serde_json::Value>(&text)
                .map_err(io::Error::from)
                .and_then(|value| files::write_state(&self.path, &value)),
        };
        result.map_err(|e| Error::runtime(format!("Cannot save the state of the plugin: {e}")))
    }
}

fn read(path: &Path) -> Option<String> {
    let mut text = String::new();
    let most = json::MOST as u64;
    let size = File::open(path).and_then(|file| file.take(most + 1).read_to_string(&mut text));
    size.ok().filter(|size| *size as u64 <= most).map(|_| text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_survives_and_stays_private_and_small() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plugins/cat.json");
        let lua = Lua::new();
        let open = || {
            let saved = Saved::open(path.clone());
            lua.globals()
                .set("saved", saved.table(&lua).unwrap())
                .unwrap();
            saved
        };
        let run = |source: &str| lua.load(source).eval::<Option<i64>>();
        let saved = open();
        assert_eq!(run("return saved.get()").unwrap(), None);
        // Asking creates nothing.
        saved.write().unwrap();
        assert!(!path.parent().unwrap().exists());
        assert_eq!(
            run("saved.set({n = 1}) saved.set({n = 2}) return saved.get().n").unwrap(),
            Some(2)
        );
        assert!(!path.exists());
        saved.write().unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o77, 0);
        }
        assert!(run("saved.set(string.rep('a', 70000))").is_err());
        let next = open();
        assert_eq!(run("return saved.get().n").unwrap(), Some(2));
        run("saved.set(nil)").unwrap();
        next.write().unwrap();
        assert!(!path.exists());
        for damaged in ["{", &"1".repeat(json::MOST + 1)] {
            fs::write(&path, damaged).unwrap();
            assert_eq!(run("return saved.get()").unwrap(), None);
        }
    }
}
