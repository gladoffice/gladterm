//! What each section showed last. One private file holds it for all windows, and
//! the last change wins. The search window reads it once, when it opens first.
use super::{Cmd, SearchWindow, Section};
use crate::{chat_view::Draft, platform::files, tabs::project};
use gpui::{App, AppContext as _, Entity, Global, Task};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    thread,
    time::Duration,
};

/// Longer texts are not remembered.
const TEXT: usize = 4096;
/// A larger file is not ours.
const FILE: u64 = 1024 * 1024;
const DELAY: Duration = Duration::from_secs(1);
/// The search window opens without its memory after this time.
const WAIT: Duration = Duration::from_millis(500);

/// Every section is an object, and `merge` compares the fields of these. Anything
/// that serializes can become another field.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::tabs) struct Memory {
    #[serde(deserialize_with = "lenient")]
    pub terminal: Terminal,
    #[serde(deserialize_with = "lenient")]
    pub files: project::Saved,
    #[serde(deserialize_with = "lenient")]
    pub conversations: project::Saved,
    #[serde(deserialize_with = "lenient")]
    pub help: Topic,
    #[serde(deserialize_with = "lenient")]
    pub sessions: Sessions,
}

/// The Sessions pane is not part of the search window, but its last grouping is
/// the same kind of memory.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::tabs) struct Sessions {
    pub group: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::tabs) struct Terminal {
    pub query: String,
    pub case: bool,
    pub regex: bool,
    /// Every session instead of the active one. Numbers of sessions do not last.
    pub all: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::tabs) struct Topic {
    pub query: String,
}

/// A value that this version does not know loses only its own field.
pub(in crate::tabs) fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(
    from: D,
) -> Result<T, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(from)?).unwrap_or_default())
}

/// The text of a field without what an input method is still composing.
pub(in crate::tabs) fn text(field: &Entity<Draft>, cx: &App) -> String {
    let text = field.read(cx).settled();
    if text.len() > TEXT {
        String::new()
    } else {
        text.into_owned()
    }
}

/// Take over the fields that differ between two states, and no others. What a
/// caller asked for or another window changed stays out of it.
fn merge(memory: &mut Memory, before: &Memory, after: &Memory) -> serde_json::Result<()> {
    let mut merged = serde_json::to_value(&*memory)?;
    let before = serde_json::to_value(before)?;
    let after = serde_json::to_value(after)?;
    for (section, fields) in after.as_object().into_iter().flatten() {
        // These three fields are one choice. A folder counts only if it is in use.
        let scope = |name: &str| match name {
            "all" | "current" => true,
            "place" => fields["all"] != true && fields["current"] != true,
            _ => false,
        };
        // The first place comes from Files, not from a choice.
        let moved = fields.get("place").is_some()
            && ["all", "current", "place"].iter().any(|name| {
                let was = &before[section][name];
                !was.is_null() && *was != fields[*name]
            });
        for (name, value) in fields.as_object().into_iter().flatten() {
            if before[section][name] != *value || (moved && scope(name)) {
                merged[section][name] = value.clone();
            }
        }
    }
    *memory = serde_json::from_value(merged)?;
    Ok(())
}

fn read(path: &Path) -> Memory {
    let mut bytes = Vec::new();
    let size = fs::File::open(path).and_then(|file| file.take(FILE + 1).read_to_end(&mut bytes));
    match size {
        Ok(size) if size as u64 <= FILE => serde_json::from_slice(&bytes).unwrap_or_default(),
        _ => Memory::default(),
    }
}

/// A folder that does not answer keeps only the thread. The empty state is safe,
/// because `update` writes nothing but changes.
async fn read_soon(path: impl FnOnce() -> io::Result<PathBuf> + Send + 'static) -> Memory {
    let (tx, rx) = async_channel::bounded(1);
    thread::spawn(move || {
        let memory = path().map_or_else(|_| Memory::default(), |path| read(&path));
        let _ = tx.send_blocking(memory);
    });
    let late = async {
        async_io::Timer::after(WAIT).await;
        Memory::default()
    };
    futures_lite::future::or(async { rx.recv().await.unwrap_or_default() }, late).await
}

fn write(path: &Path, memory: &Memory) -> io::Result<()> {
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    // Only the user can read a temporary file, and it keeps its permissions.
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(&serde_json::to_vec(memory)?)?;
    files::publish(file, path)
}

fn location() -> io::Result<PathBuf> {
    Ok(files::state_dir()?.join("search.json"))
}

/// One process at a time reads and replaces the file. A folder without locks, as
/// on some network drives, still remembers searches.
fn lock(path: &Path) -> io::Result<fs::File> {
    fs::create_dir_all(path.parent().unwrap())?;
    let mut options = fs::File::options();
    let file = options.create(true).truncate(false).write(true);
    let file = file.open(path.with_extension("lock"))?;
    if let Err(e) = file.lock() {
        eprintln!("Cannot lock the last searches. {e}");
    }
    Ok(file)
}

/// Another GladTerm process can have written the same file, so this puts only
/// the changes since `before` into it.
fn update(path: &Path, before: &Memory, after: &Memory) -> io::Result<()> {
    let _turn = lock(path)?;
    let mut memory = read(path);
    merge(&mut memory, before, after)?;
    write(path, &memory)
}

/// The number of the state that this process saved last, and the state.
type Saved = Option<(u64, Memory)>;
static SAVED: Mutex<Saved> = Mutex::new(None);

/// Whichever thread gets here first, an older state never replaces a newer one.
/// A reset replaces everything but the grouping of Sessions.
fn store(
    saved: &mut Saved,
    path: &Path,
    number: u64,
    memory: &Memory,
    reset: bool,
) -> io::Result<()> {
    let (last, before) = saved.get_or_insert_default();
    if *last >= number {
        return Ok(());
    }
    if reset {
        let _turn = lock(path)?;
        let mut kept = read(path);
        merge(&mut kept, before, memory)?;
        let sessions = kept.sessions;
        write(
            path,
            &Memory {
                sessions,
                ..Memory::default()
            },
        )?;
    } else {
        update(path, before, memory)?;
    }
    (*last, *before) = (number, memory.clone());
    Ok(())
}

fn save(number: u64, memory: &Memory, reset: bool) {
    let mut saved = SAVED.lock().unwrap();
    if let Err(e) = location().and_then(|path| store(&mut saved, &path, number, memory, reset)) {
        eprintln!("Cannot save the last searches. {e}");
    }
}

struct Store {
    memory: Memory,
    /// Counts the changes of this process.
    number: u64,
    /// Runs while a change waits to be written.
    waiting: Option<Task<()>>,
}

impl Global for Store {}

impl Store {
    fn get(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            let memory = location().map_or_else(|_| Memory::default(), |path| read(&path));
            Self::start(memory, cx);
        }
        cx.global_mut()
    }

    fn start(memory: Memory, cx: &mut App) {
        *SAVED.lock().unwrap() = Some((0, memory.clone()));
        cx.set_global(Self {
            memory,
            number: 0,
            waiting: None,
        });
        // The write of a window that just closed can still be on its way.
        cx.on_app_quit(|cx| {
            let write = Self::get(cx).write();
            cx.background_spawn(async move { write() })
        })
        .detach();
    }

    fn write(&mut self) -> impl FnOnce() + Send + use<> {
        self.waiting = None;
        let (number, memory) = (self.number, self.memory.clone());
        move || save(number, &memory, false)
    }
}

/// Read the file before the first window needs it.
pub(super) fn load(cx: &mut App) -> Task<()> {
    if cx.has_global::<Store>() {
        return Task::ready(());
    }
    cx.spawn(async move |cx| {
        let memory = read_soon(location).await;
        cx.update(|cx| {
            if !cx.has_global::<Store>() {
                Store::start(memory, cx);
            }
        });
    })
}

pub(super) fn get(cx: &mut App) -> Memory {
    Store::get(cx).memory.clone()
}

pub(in crate::tabs) fn grouping(cx: &mut App) -> String {
    Store::get(cx).memory.sessions.group.clone()
}

pub(in crate::tabs) fn remember_grouping(group: &str, cx: &mut App) {
    let before = get(cx);
    let mut after = before.clone();
    after.sessions.group = group.to_owned();
    change(&before, &after, cx);
}

/// Write a change that still waits.
pub(super) fn flush(cx: &mut App) {
    let store = Store::get(cx);
    if store.waiting.is_some() {
        let write = store.write();
        cx.background_spawn(async move { write() }).detach();
    }
}

fn change(before: &Memory, after: &Memory, cx: &mut App) {
    let store = Store::get(cx);
    if let Err(e) = merge(&mut store.memory, before, after) {
        eprintln!("Cannot remember this search. {e}");
        return;
    }
    store.number += 1;
    if store.waiting.is_none() {
        let wait = cx.spawn(async move |cx| {
            async_io::Timer::after(DELAY).await;
            cx.update(flush);
        });
        Store::get(cx).waiting = Some(wait);
    }
}

/// Forget all searches, also in the windows that are open. The grouping of
/// Sessions stays.
pub(in crate::tabs) fn reset(cx: &mut App) {
    let store = Store::get(cx);
    store.memory = Memory {
        sessions: std::mem::take(&mut store.memory.sessions),
        ..Memory::default()
    };
    store.number += 1;
    store.waiting = None;
    let (number, memory) = (store.number, store.memory.clone());
    cx.background_spawn(async move { save(number, &memory, true) })
        .detach();
    for window in cx.windows() {
        if let Some(search) = window.downcast::<SearchWindow>() {
            let _ = search.update(cx, |search, w, cx| search.forget(w, cx));
        }
    }
}

impl Section {
    /// Put what this section shows in its place.
    fn keep(&self, memory: &mut Memory, cx: &App) {
        match self {
            Self::Find(f) => memory.terminal = f.saved(cx),
            // The conversations about one file have no inputs.
            Self::Project(p) if p.anchored() => {}
            Self::Project(p) if p.action() == Cmd::HistorySearch => {
                p.keep(&mut memory.conversations, cx);
            }
            Self::Project(p) => p.keep(&mut memory.files, cx),
            Self::Commands(p) if p.mode == Cmd::Help => memory.help.query = text(&p.input, cx),
            Self::Commands(_) => {}
        }
    }
}

impl SearchWindow {
    /// Remember what the user changed since the last call.
    pub(super) fn note(&mut self, cx: &mut App) {
        let mut now = self.shown.clone();
        self.section.keep(&mut now, cx);
        if now != self.shown {
            change(&self.shown, &now, cx);
            self.shown = now;
        }
    }

    /// Start from what the window shows now. A caller chose it, not the user.
    pub(in crate::tabs) fn borrow(&mut self, cx: &App) {
        self.section.keep(&mut self.shown, cx);
        if let Some(input) = self.section.searched() {
            self.given = input.read(cx).text().to_owned();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Memory {
        serde_json::from_value(json!({
            "terminal": {"query": "失败", "case": true, "regex": true, "all": true},
            "files": {
                "query": "main", "glob": "*.rs", "replacement": "a\nb", "names": true,
                "hidden": true, "place": {"Folder": "/work/a b"},
            },
            "conversations": {
                "query": "cursor", "word": true, "all": true,
                "place": {"Session": {"instance": "i", "id": 7}},
            },
            "help": {"query": "chat"},
        }))
        .unwrap()
    }

    #[test]
    fn a_private_file_returns_every_input() {
        let dir = files::tempdir().unwrap();
        let path = dir.path().join("new/search.json");
        assert_eq!(read(&path), Memory::default());
        let memory = sample();
        assert_ne!(memory.files, project::Saved::default());
        assert_ne!(memory.conversations, project::Saved::default());
        write(&path, &memory).unwrap();
        assert_eq!(read(&path), memory);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    /// Nobody writes into the pipe, so opening it takes forever.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_folder_that_does_not_answer_gives_an_empty_state() {
        let dir = files::tempdir().unwrap();
        let path = dir.path().join("search.json");
        write(&path, &sample()).unwrap();
        let saved = path.clone();
        assert_eq!(async_io::block_on(read_soon(move || Ok(saved))), sample());
        let pipe = dir.path().join("pipe");
        let mode = rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR;
        rustix::fs::mknodat(rustix::fs::CWD, &pipe, rustix::fs::FileType::Fifo, mode, 0).unwrap();
        let slow = pipe.clone();
        let memory = async_io::block_on(read_soon(move || Ok(slow)));
        assert_eq!(memory, Memory::default());
        // Let the thread go.
        fs::OpenOptions::new().write(true).open(&pipe).unwrap();
    }

    #[test]
    fn a_broken_file_is_ignored_and_replaced() {
        let dir = files::tempdir().unwrap();
        let path = dir.path().join("search.json");
        for bytes in [&b""[..], b"{\"terminal\": {", b"\xff\0", b"[1]", b"null"] {
            fs::write(&path, bytes).unwrap();
            assert_eq!(read(&path), Memory::default());
        }
        let long = format!(
            "{{\"help\": {{\"query\": \"{}\"}}}}",
            "a".repeat(FILE as usize)
        );
        fs::write(&path, long).unwrap();
        assert_eq!(read(&path), Memory::default());
        write(&path, &sample()).unwrap();
        assert_eq!(read(&path), sample());
    }

    #[test]
    fn a_newer_file_keeps_what_this_version_knows() {
        let mut value = serde_json::to_value(sample()).unwrap();
        value["calendar"] = json!({"query": "today"});
        value["terminal"]["since"] = json!("yesterday");
        value["files"]["place"] = json!({"Repository": "/work"});
        value["help"] = json!("another form");
        let memory: Memory = serde_json::from_value(value).unwrap();
        let mut expected = sample();
        expected.files = serde_json::from_value(json!({
            "query": "main", "glob": "*.rs", "replacement": "a\nb", "names": true, "hidden": true,
        }))
        .unwrap();
        expected.help = Topic::default();
        assert_eq!(memory, expected);
    }

    #[test]
    fn two_processes_keep_the_changes_of_each_other() {
        let dir = files::tempdir().unwrap();
        let path = dir.path().join("search.json");
        // The other process has reset the file since this one read it.
        write(&path, &Memory::default()).unwrap();
        let mut after = sample();
        after.terminal.regex = false;
        after.files.query = "new".into();
        update(&path, &sample(), &after).unwrap();
        let mut expected = Memory::default();
        expected.files.query = "new".into();
        assert_eq!(read(&path), expected);
    }

    #[test]
    fn a_process_waits_for_the_change_of_another_one() {
        let dir = files::tempdir().unwrap();
        let path = dir.path().join("search.json");
        let other = lock(&path).unwrap();
        let mut after = Memory::default();
        after.files.query = "ours".into();
        std::thread::scope(|scope| {
            let ours = scope.spawn(|| update(&path, &Memory::default(), &after));
            // The other process has read the file and now replaces it.
            std::thread::sleep(Duration::from_millis(100));
            let mut memory = Memory::default();
            memory.terminal.query = "theirs".into();
            write(&path, &memory).unwrap();
            drop(other);
            ours.join().unwrap().unwrap();
        });
        after.terminal.query = "theirs".into();
        assert_eq!(read(&path), after);
    }

    #[test]
    fn a_late_reset_keeps_what_came_after_it() {
        let dir = files::tempdir().unwrap();
        let path = dir.path().join("search.json");
        write(&path, &sample()).unwrap();
        let mut saved = Some((3, sample()));
        let mut after = Memory::default();
        after.help.query = "keys".into();
        store(&mut saved, &path, 5, &after, false).unwrap();
        store(&mut saved, &path, 4, &Memory::default(), true).unwrap();
        assert_eq!(read(&path), after);
        store(&mut saved, &path, 6, &Memory::default(), true).unwrap();
        assert_eq!(read(&path), Memory::default());
    }

    #[test]
    fn a_reset_keeps_the_grouping_of_sessions() {
        let dir = files::tempdir().unwrap();
        let path = dir.path().join("search.json");
        let grouped = |group: &str| Memory {
            sessions: Sessions {
                group: group.into(),
            },
            ..Memory::default()
        };
        let mut file = sample();
        file.sessions.group = "project".into();
        // Another process grouped them after this one read the file.
        write(&path, &file).unwrap();
        let mut saved = Some((0, sample()));
        store(&mut saved, &path, 1, &Memory::default(), true).unwrap();
        assert_eq!(read(&path), grouped("project"));
        // This process grouped them, and the change was not written yet.
        write(&path, &file).unwrap();
        let mut saved = Some((0, file));
        store(&mut saved, &path, 1, &grouped("directory"), true).unwrap();
        assert_eq!(read(&path), grouped("directory"));
    }

    #[test]
    fn only_changes_reach_the_memory() {
        let mut memory = sample();
        // A caller opened its own search. The user then changed one option.
        let mut before = sample();
        before.terminal.query = "from the command line".into();
        before.terminal.all = false;
        let mut after = before.clone();
        after.terminal.regex = false;
        merge(&mut memory, &before, &after).unwrap();
        let mut expected = sample();
        expected.terminal.regex = false;
        assert_eq!(memory, expected);
        // The caller searched a folder, and the user then chose another one.
        let folder = |path: &str| {
            let mut memory = sample();
            memory.conversations =
                serde_json::from_value(json!({"place": {"Folder": path}})).unwrap();
            memory
        };
        let (from, to) = (folder("/caller"), folder("/user"));
        let mut chosen = sample();
        merge(&mut chosen, &from, &to).unwrap();
        let saved = serde_json::to_value(&chosen.conversations).unwrap();
        assert_eq!(saved["all"], false);
        assert_eq!(saved["place"], json!({"Folder": "/user"}));
        assert_eq!(saved["query"], "cursor");
        // Another window searched for something else in the meantime.
        after = before.clone();
        after.help.query = "keys".into();
        merge(&mut memory, &before, &after).unwrap();
        expected.help.query = "keys".into();
        assert_eq!(memory, expected);
    }
}
