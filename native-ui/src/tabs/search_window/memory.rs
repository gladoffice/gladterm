//! What each section showed last. One private file holds it for all windows, and
//! the last change wins. It is read once, and nothing waits for that.
use super::{Cmd, SearchWindow, Section};
use crate::{
    chat_view::Draft,
    platform::files::{self, lock_state as lock, write_state as write},
    tabs::{Tabs, project},
};
use gpui::{App, Context, Entity, Global, Task, Window};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Read},
    path::Path,
    sync::Mutex,
    time::Duration,
};

const NAME: &str = "search.json";
/// Longer texts are not remembered.
const TEXT: usize = 4096;
/// A larger file is not ours.
const FILE: u64 = 1024 * 1024;
const DELAY: Duration = Duration::from_secs(1);

/// Every section is an object, and `Changes` has the fields of these. Anything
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

/// What the user changed since the last save, and nothing else. What a caller
/// asked for or another window changed stays out of it.
#[derive(Clone, Debug, PartialEq)]
struct Changes {
    /// Forget the older searches before the fields count.
    reset: bool,
    /// The new values by section and name.
    fields: Value,
}

static UNSAVED: Mutex<Changes> = Mutex::new(Changes::NONE);

impl Changes {
    const NONE: Self = Self {
        reset: false,
        fields: Value::Null,
    };

    fn between(before: &Memory, after: &Memory) -> serde_json::Result<Self> {
        let mut changes = Self::NONE;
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
                    changes.fields[section][name] = value.clone();
                }
            }
        }
        Ok(changes)
    }

    fn add(&mut self, later: &Self) {
        if later.reset {
            let sessions = self.fields.get("sessions").cloned();
            self.fields = sessions.map_or(Value::Null, |group| json!({"sessions": group}));
            self.reset = true;
        }
        later.put_into(&mut self.fields);
    }

    fn put_into(&self, all: &mut Value) {
        for (section, fields) in self.fields.as_object().into_iter().flatten() {
            for (name, value) in fields.as_object().into_iter().flatten() {
                all[section][name] = value.clone();
            }
        }
    }

    /// With a reset, only the grouping of Sessions stays of what was there.
    fn apply(&self, memory: &mut Memory) -> serde_json::Result<()> {
        if self.reset {
            *memory = Memory {
                sessions: std::mem::take(&mut memory.sessions),
                ..Memory::default()
            };
        }
        let mut all = serde_json::to_value(&*memory)?;
        self.put_into(&mut all);
        *memory = serde_json::from_value(all)?;
        Ok(())
    }
}

fn read(path: &Path) -> Memory {
    let mut bytes = Vec::new();
    let size = fs::File::open(path).and_then(|file| file.take(FILE + 1).read_to_end(&mut bytes));
    match size {
        Ok(size) if size as u64 <= FILE => serde_json::from_slice(&bytes).unwrap_or_default(),
        _ => Memory::default(),
    }
}

/// Another GladTerm process can have written the same file, so this puts only
/// the changes into it. After a failure they wait for the next save.
fn save(path: &Path, unsaved: &Mutex<Changes>) -> io::Result<()> {
    let _turn = lock(path)?;
    let mut changes = std::mem::replace(&mut *unsaved.lock().unwrap(), Changes::NONE);
    let mut memory = read(path);
    let result = changes.apply(&mut memory).map_err(io::Error::from);
    let result = result.and_then(|()| write(path, &memory));
    if result.is_err() {
        let mut later = unsaved.lock().unwrap();
        changes.add(&later);
        *later = changes;
    }
    result
}

struct Store {
    memory: Memory,
    /// The file has not been read yet. No change is written before that.
    reading: bool,
    /// Runs while a change waits to be written.
    waiting: Option<Task<()>>,
}

impl Global for Store {}

impl Store {
    fn get(cx: &mut App) -> &mut Self {
        if !cx.has_global::<Self>() {
            cx.set_global(Self {
                memory: Memory::default(),
                reading: true,
                waiting: None,
            });
            Self::read(cx);
            // The write of a window that just closed can still be on its way.
            cx.on_app_quit(|cx| {
                flush(cx);
                files::state_settled()
            })
            .detach();
        }
        cx.global_mut()
    }

    fn read(cx: &mut App) {
        let (tx, rx) = async_channel::bounded(1);
        files::with_state(NAME, move |path| {
            let _ = tx.try_send(read(path));
            Ok(())
        });
        cx.spawn(async move |cx| {
            let mut memory = rx.recv().await.unwrap_or_default();
            // What the user chose meanwhile goes over it. A cleared field counts
            // too, although it looks like one never touched.
            if let Err(e) = UNSAVED.lock().unwrap().apply(&mut memory) {
                eprintln!("Cannot remember this search. {e}");
            }
            cx.update(|cx| {
                let store = Self::get(cx);
                (store.memory, store.reading) = (memory, false);
                flush(cx);
                for window in cx.windows() {
                    if let Some(search) = window.downcast::<SearchWindow>() {
                        let _ = search.update(cx, |search, w, cx| search.recall(w, cx));
                    } else if let Some(tabs) = window.downcast::<Tabs>() {
                        let _ = tabs.update(cx, |tabs, _, cx| tabs.recall_grouping(cx));
                    }
                }
            });
        })
        .detach();
    }

    fn change(&mut self, changes: &Changes) -> serde_json::Result<()> {
        changes.apply(&mut self.memory)?;
        UNSAVED.lock().unwrap().add(changes);
        Ok(())
    }
}

/// Read the file now, because something will soon need it.
pub(in crate::tabs) fn prepare(cx: &mut App) {
    Store::get(cx);
}

/// Whether the file has not been read yet.
pub(super) fn pending(cx: &mut App) -> bool {
    Store::get(cx).reading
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
    if store.reading {
        return;
    }
    store.waiting = None;
    if *UNSAVED.lock().unwrap() != Changes::NONE {
        files::with_state(NAME, |path| save(path, &UNSAVED));
    }
}

fn change(before: &Memory, after: &Memory, cx: &mut App) {
    let store = Store::get(cx);
    if let Err(e) = Changes::between(before, after).and_then(|changes| store.change(&changes)) {
        eprintln!("Cannot remember this search. {e}");
        return;
    }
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
    let forget = Changes {
        reset: true,
        ..Changes::NONE
    };
    if let Err(e) = Store::get(cx).change(&forget) {
        eprintln!("Cannot forget the last searches. {e}");
    }
    flush(cx);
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
            self.late = false;
        }
    }

    /// Start from what the window shows now. A caller chose it, not the user.
    pub(in crate::tabs) fn borrow(&mut self, cx: &App) {
        self.late = false;
        self.section.keep(&mut self.shown, cx);
        if let Some(input) = self.section.searched() {
            self.given = input.read(cx).text().to_owned();
        }
    }

    /// Without the memory, what a new section shows is no choice of the user.
    pub(super) fn expect(&mut self, cx: &mut App) {
        if pending(cx) {
            self.borrow(cx);
            self.late = true;
        }
    }

    /// The memory is here. Show it unless something was chosen meanwhile.
    fn recall(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.late) || self.section.busy(cx) || !self.section.searchable() {
            return;
        }
        // The memory takes no long text, but the user pasted it.
        let mut fields = self.section.fields().into_iter();
        if fields.any(|field| field.read(cx).text().len() > TEXT) {
            return;
        }
        let memory = get(cx);
        let mut now = memory.clone();
        self.section.keep(&mut now, cx);
        if now != memory
            && let Some(request) = self.request.clone()
        {
            self.show(request, w, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// The changes that lead from one state to the next.
    fn changes(states: &[Memory]) -> Mutex<Changes> {
        let mut all = Changes::NONE;
        for pair in states.windows(2) {
            all.add(&Changes::between(&pair[0], &pair[1]).unwrap());
        }
        Mutex::new(all)
    }

    const RESET: Changes = Changes {
        reset: true,
        ..Changes::NONE
    };

    #[test]
    fn choices_before_the_file_was_read_go_over_it() {
        let mut typed = Memory::default();
        typed.terminal.query = "typed".into();
        typed.files.query = "erased".into();
        let mut erased = typed.clone();
        erased.files.query.clear();
        let mut early = changes(&[Memory::default(), typed, erased])
            .into_inner()
            .unwrap();
        let mut saved = sample();
        saved.sessions.group = "project".into();
        let mut memory = saved.clone();
        early.apply(&mut memory).unwrap();
        let mut expected = saved.clone();
        expected.terminal.query = "typed".into();
        expected.files.query.clear();
        assert_eq!(memory, expected);
        // After a reset only the grouping of Sessions comes from the file.
        early.add(&RESET);
        early.apply(&mut memory).unwrap();
        expected = Memory::default();
        expected.sessions = saved.sessions;
        assert_eq!(memory, expected);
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
        save(&path, &changes(&[sample(), after])).unwrap();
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
        let unsaved = changes(&[Memory::default(), after.clone()]);
        std::thread::scope(|scope| {
            let ours = scope.spawn(|| save(&path, &unsaved));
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
    fn a_reset_keeps_the_grouping_of_sessions_and_what_came_after_it() {
        let dir = files::tempdir().unwrap();
        let path = dir.path().join("search.json");
        // Another process grouped them after this one read the file.
        let mut file = sample();
        file.sessions.group = "project".into();
        write(&path, &file).unwrap();
        let unsaved = Mutex::new(RESET);
        save(&path, &unsaved).unwrap();
        let mut expected = Memory::default();
        expected.sessions.group = "project".into();
        assert_eq!(read(&path), expected);
        assert_eq!(unsaved.into_inner().unwrap(), Changes::NONE);
        // This process grouped them, and the change was not written yet.
        write(&path, &file).unwrap();
        let mut grouped = file.clone();
        grouped.sessions.group = "directory".into();
        grouped.help.query = "typed before".into();
        let unsaved = changes(&[file, grouped]);
        unsaved.lock().unwrap().add(&RESET);
        let mut after = Memory::default();
        after.help.query = "typed after".into();
        let later = changes(&[Memory::default(), after]).into_inner().unwrap();
        unsaved.lock().unwrap().add(&later);
        save(&path, &unsaved).unwrap();
        expected.sessions.group = "directory".into();
        expected.help.query = "typed after".into();
        assert_eq!(read(&path), expected);
    }

    #[test]
    fn a_later_save_carries_a_reset_that_was_not_written() {
        let dir = files::tempdir().unwrap();
        let path = dir.path().join("search.json");
        // Nothing can replace a folder with content.
        fs::create_dir_all(path.join("content")).unwrap();
        let unsaved = Mutex::new(RESET);
        assert!(save(&path, &unsaved).is_err());
        fs::rename(&path, dir.path().join("moved")).unwrap();
        write(&path, &sample()).unwrap();
        let mut memory = Memory::default();
        memory.help.query = "typed after the reset".into();
        let later = changes(&[Memory::default(), memory.clone()]);
        unsaved.lock().unwrap().add(&later.lock().unwrap());
        save(&path, &unsaved).unwrap();
        assert_eq!(read(&path), memory);
    }

    #[test]
    fn only_changes_reach_the_memory() {
        let merge = |memory: &mut Memory, before: &Memory, after: &Memory| {
            Changes::between(before, after)?.apply(memory)
        };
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
