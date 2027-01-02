//! The conversation in a terminal of Antigravity. The program locks
//! `presence/ID.lock` in its data folder as long as it shows a conversation.
//! The lock names the folder too, wherever the user keeps it.
use super::*;
use crate::platform::process;
use serde_json::Value;
use std::collections::VecDeque;

/// What the program reports about itself with OSC 7501. Its screen decides
/// whether a request is a dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Unknown,
    /// Only the welcome stands above the prompt, which takes a message.
    New,
    /// The prompt takes a message.
    Free,
    Working,
    /// The turn failed. The prompt takes a message.
    Failed,
    Asks(Dialog),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agy {
    /// None before the first message of a program that just started.
    lock: Option<PathBuf>,
    log: PathBuf,
    /// Where the program runs.
    folder: String,
    /// None before the first message.
    revision: Option<Revision>,
    phase: Phase,
}

/// `DATA/presence/ID.lock` leads to the transcript of the conversation.
fn transcript(lock: &Path) -> Option<PathBuf> {
    let id = lock.file_name()?.to_str()?.strip_suffix(".lock")?;
    let folder = lock.parent()?;
    let known = folder.file_name()? == "presence"
        && id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        });
    known.then(|| {
        folder
            .with_file_name("brain")
            .join(id)
            .join(".system_generated")
            .join("logs")
            .join("transcript_full.jsonl")
    })
}

/// The conversation whose lock this is.
pub(crate) fn locked_id(lock: &Path) -> Option<&str> {
    transcript(lock).and(lock.file_stem()?.to_str())
}

/// `DATA/conversations/ID.db` belongs to `DATA/presence/ID.lock`.
fn database_lock(path: &Path) -> Option<PathBuf> {
    let folder = path.parent()?;
    let known = folder.file_name()? == "conversations" && path.extension()? == "db";
    let lock = folder.with_file_name("presence").join(path.file_stem()?);
    let lock = lock.with_extension("lock");
    (known && locked_id(&lock).is_some()).then_some(lock)
}

/// The only lock of a conversation that this process holds.
fn lock(group: u32) -> Option<PathBuf> {
    let locks = process::locked_files(group, |path| transcript(path).is_some()).ok()?;
    <[_; 1]>::try_from(locks).ok().map(|[lock]| lock)
}

/// Whether the process has opened no conversation at all. It keeps the database
/// of an earlier one open, and shows one that another terminal has locked.
fn unused(group: u32) -> bool {
    let used = |path: &Path| {
        let folder = path.parent().and_then(Path::file_name);
        folder.is_some_and(|name| name == "conversations" || name == "presence")
    };
    process::open_files(group, used).is_ok_and(|files| files.is_empty())
}

impl Agy {
    pub fn locate(group: u32, phase: Phase) -> Option<Self> {
        let folder = process::working_directory(group).unwrap_or_default();
        let folder = folder.to_string_lossy().into_owned();
        match lock(group) {
            Some(lock) => Self::open(lock, folder, phase),
            None => (phase == Phase::New && unused(group)).then(|| Self {
                lock: None,
                log: PathBuf::new(),
                folder,
                revision: None,
                phase,
            }),
        }
    }

    fn open(lock: PathBuf, folder: String, phase: Phase) -> Option<Self> {
        let log = transcript(&lock)?;
        let revision = files::link_info(&log).ok().map(|m| Revision::new(&m));
        // A link could lead to another conversation.
        if revision.is_some() && std::fs::canonicalize(&log).ok()? != log {
            return None;
        }
        Some(Self {
            lock: Some(lock),
            log,
            folder,
            revision,
            phase,
        })
    }

    /// The conversation that the process shows and where it runs. There is
    /// nothing to continue before its first message. An error means that nobody
    /// can tell.
    pub fn conversation(pid: u32) -> std::io::Result<Option<(String, PathBuf)>> {
        let usual = std::env::home_dir().map(|home| home.join(".gemini/antigravity-cli"));
        Self::conversation_in(pid, &usual.and_then(|dir| dir.canonicalize().ok()))
    }

    fn conversation_in(
        pid: u32,
        usual: &Option<PathBuf>,
    ) -> std::io::Result<Option<(String, PathBuf)>> {
        let locks = process::locked_files(pid, |path| locked_id(path).is_some())?;
        let folder = process::working_directory(pid)?;
        // `agy --conversation` looks only in the usual folder.
        let found = <[_; 1]>::try_from(locks)
            .ok()
            .map(|[lock]| lock)
            .filter(|lock| lock.ancestors().nth(2) == usual.as_deref());
        let found = found.and_then(|lock| Self::open(lock, String::new(), Phase::Unknown));
        Ok(found
            .filter(|agy| agy.revision.is_some())
            .and_then(|agy| Some((agy.id()?.to_owned(), folder))))
    }

    /// Whether the program still has no conversation, whatever its screen shows.
    pub fn starts(group: u32) -> bool {
        lock(group).is_none() && unused(group)
    }

    /// Whether this process shows a conversation that another one has locked.
    /// A program that is starting has none open, and one between two of its
    /// own conversations has none that somebody else holds.
    pub fn elsewhere(group: u32) -> bool {
        let locked = process::locked_files(group, |path| locked_id(path).is_some());
        locked.is_ok_and(|locks| locks.is_empty())
            && process::open_files(group, |path| database_lock(path).is_some())
                .unwrap_or_default()
                .iter()
                .filter_map(|path| database_lock(path))
                .any(|lock| process::locked_by_another(&lock, group))
    }

    /// Whether the process shows this conversation right now.
    pub fn shown_by(&self, group: u32, phase: Phase) -> bool {
        match (&self.lock, lock(group)) {
            (None, None) => phase == Phase::New && unused(group),
            (mine, now) => *mine == now,
        }
    }

    pub fn id(&self) -> Option<&str> {
        self.lock.as_ref()?.file_stem()?.to_str()
    }

    pub fn log(&self) -> &Path {
        &self.log
    }

    pub fn folder(&self) -> &str {
        &self.folder
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Whether the later look shows more of the same conversation. `/rewind`
    /// writes the transcript again without the last messages.
    pub fn same_session(&self, now: &Self) -> bool {
        let goes_on = |old: Revision| now.revision.is_some_and(|now| old.continues(now));
        self.lock == now.lock && self.revision.is_none_or(goes_on)
    }

    pub fn current(&self) -> bool {
        self.revision == files::link_info(&self.log).ok().map(|m| Revision::new(&m))
    }

    pub fn dialog(&self) -> Option<Dialog> {
        match self.phase {
            Phase::Asks(dialog) => Some(dialog),
            _ => None,
        }
    }

    fn open_calls(&self) -> Option<Vec<Call>> {
        let mut reader = Reader::default();
        self.events(&mut reader).ok()?;
        let calls = reader.calls.0.into_iter().map(|mut call| {
            call.id = format!("{}/{}", self.id().unwrap_or_default(), call.id);
            call
        });
        Some(calls.collect())
    }

    pub fn events(&self, reader: &mut Reader) -> Result<Batch> {
        let mut batch = Batch::default();
        if let Some(revision) = self.revision {
            let Reader { offset, calls, .. } = reader;
            rows(&self.log, revision.bytes, offset, |row, offset| match row {
                Some(row) => calls.read(row, offset, &self.folder, &mut batch),
                // Their results may be among the rows that are left out.
                None => calls.settle(&mut batch),
            })?;
        } else {
            reader.offset.get_or_insert(0);
        }
        let free = matches!(self.phase, Phase::New | Phase::Free | Phase::Failed);
        batch.0.push(
            if free && self.revision.is_none_or(|r| Some(r.bytes) == reader.offset) {
                Event::Idle
            } else {
                Event::Busy
            },
        );
        Ok(batch)
    }
}

/// The calls of this process that have no result yet. A position in the file is
/// an ID only together with the conversation.
pub(crate) fn pending(group: u32) -> Vec<Call> {
    let read = || Agy::locate(group, Phase::Unknown)?.open_calls();
    read().unwrap_or_default()
}

/// The calls without a result. A result names no call and follows their order.
#[derive(Default)]
pub(super) struct Calls(VecDeque<Call>);

impl Calls {
    pub(super) fn read(&mut self, row: &Value, offset: u64, folder: &str, batch: &mut Batch) {
        let content = row["content"].as_str().unwrap_or_default();
        let failed = row["status"] == "ERROR";
        let mut say = |id: String, text: String| {
            if !text.trim().is_empty() {
                batch.0.push(Event::Message { id, text });
            }
        };
        let status = format!("{}{offset}", notice::STATUS);
        match row["type"].as_str().unwrap_or_default() {
            "USER_INPUT" if row["source"] == "USER_EXPLICIT" => {
                self.settle(batch);
                let text = typed(content).to_owned();
                if !text.is_empty() {
                    batch.0.push(Event::Submitted { text: Some(text) });
                }
            }
            "PLANNER_RESPONSE" => {
                say(offset.to_string(), content.to_owned());
                if row["status"] == "CANCELED" {
                    say(status, tr("Interrupted").into());
                } else if failed {
                    say(status, reason(row));
                }
                // The model goes on only after all results.
                self.settle(batch);
                let calls = row["tool_calls"].as_array().into_iter().flatten();
                for (i, call) in calls.enumerate() {
                    let Some(name) = call["name"].as_str().filter(|name| !name.is_empty()) else {
                        continue;
                    };
                    let call = Call {
                        id: format!("{offset}-{i}"),
                        name: name.into(),
                        input: call["args"].clone(),
                        folder: folder.into(),
                    };
                    let detail = calls::agy(name, &call.input, folder);
                    call.event("PreToolUse", detail, batch);
                    self.0.push_back(call);
                }
            }
            "GENERIC" => {
                if let Some(call) = self.0.pop_front() {
                    call.finish(row, batch);
                }
            }
            // Older rows stay in the file. The summary is for the model.
            "CHECKPOINT" => say(
                format!("{}{offset}", notice::EVENT),
                tr("Context compacted").into(),
            ),
            // Not from the user, such as a message of a subagent.
            "SYSTEM_MESSAGE" | "USER_INPUT" => {}
            _ if failed => say(status, reason(row)),
            _ => {}
        }
    }

    /// Calls whose result never came are over as well.
    fn settle(&mut self, batch: &mut Batch) {
        for mut call in self.0.drain(..) {
            call.name.clear();
            call.event("PostToolUse", calls::Detail::lost(), batch);
        }
    }
}

impl Call {
    fn event(&self, phase: &str, detail: calls::Detail, batch: &mut Batch) {
        batch.0.push(Event::Tool {
            id: self.id.clone(),
            name: self.name.clone(),
            phase: phase.into(),
        });
        batch.1.push((self.id.clone(), detail));
    }

    fn finish(&self, row: &Value, batch: &mut Batch) {
        let failed =
            row["status"] == "ERROR" || row["exit_code"].as_i64().is_some_and(|code| code != 0);
        if failed {
            // What follows a refusal tells the model what to do next.
            let reason = reason(row);
            let detail = if reason.contains("user denied permission") {
                calls::Detail::declined()
            } else {
                calls::Detail::failed(&reason)
            };
            self.event("PostToolUseFailure", detail, batch);
        } else if self.name == "ask_question" {
            let text = output(row["content"].as_str().unwrap_or_default());
            let detail = calls::agy_answers(&self.input, text);
            self.event("PostToolUse", detail, batch);
        } else {
            let detail = calls::agy_done(&self.name, &self.input);
            self.event("PostToolUse", detail, batch);
        }
    }
}

/// The text of the user, without what the program adds for the model.
fn typed(content: &str) -> &str {
    content
        .strip_prefix("<USER_REQUEST>")
        .and_then(|text| Some(text.rsplit_once("</USER_REQUEST>")?.0))
        .unwrap_or(content)
        .trim_matches('\n')
}

/// A result starts with the times of the call.
fn output(content: &str) -> &str {
    let mut text = content;
    while text.starts_with("Created At: ") || text.starts_with("Completed At: ") {
        text = text.split_once('\n').map_or("", |(_, rest)| rest);
    }
    text.trim()
}

/// The text of an error, or the first line of a command that failed. Its
/// output follows.
fn reason(row: &Value) -> String {
    let error = row["error"].as_str().filter(|text| !text.trim().is_empty());
    let text = output(error.or(row["content"].as_str()).unwrap_or_default());
    let text = text
        .strip_prefix("Encountered error in step execution: ")
        .unwrap_or(text);
    let text = if row["status"] == "ERROR" {
        text
    } else {
        text.lines().next().unwrap_or_default()
    };
    calls::clip(text, calls::LINE)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    const ID: &str = "0c1d2e3f-0000-4000-8000-000000000001";

    pub fn user(text: &str) -> Value {
        let content = format!(
            "<USER_REQUEST>\n{text}\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nTime\n</ADDITIONAL_METADATA>"
        );
        json!({"source":"USER_EXPLICIT", "type":"USER_INPUT", "status":"DONE", "content":content})
    }

    pub fn answer(text: &str, calls: Value) -> Value {
        json!({"source":"MODEL", "type":"PLANNER_RESPONSE", "status":"DONE", "content":text,
            "thinking":"SECRET", "tool_calls":calls})
    }

    pub fn result(text: &str) -> Value {
        let content = format!("Created At: 1\nCompleted At: 2\n{text}");
        json!({"source":"MODEL", "type":"GENERIC", "status":"DONE", "content":content, "exit_code":0})
    }

    /// A data folder with one conversation.
    struct Data(tempfile::TempDir);

    impl Data {
        fn new() -> Self {
            let home = tempfile::tempdir().unwrap();
            let root = home.path().canonicalize().unwrap();
            std::fs::create_dir(root.join("presence")).unwrap();
            let data = Self(home);
            let log = transcript(&data.lock()).unwrap();
            std::fs::create_dir_all(log.parent().unwrap()).unwrap();
            data
        }

        fn lock(&self) -> PathBuf {
            let root = self.0.path().canonicalize().unwrap();
            root.join("presence").join(format!("{ID}.lock"))
        }

        fn write(&self, text: &str) {
            std::fs::write(transcript(&self.lock()).unwrap(), text).unwrap();
        }

        fn open(&self, phase: Phase) -> Option<Agy> {
            Agy::open(self.lock(), "/work".into(), phase)
        }
    }

    /// Read a transcript that grows by some rows at a time, for tests of Chat.
    pub fn replay(rows: &[Value], step: usize) -> Vec<Batch> {
        let data = Data::new();
        let mut reader = Reader::default();
        let mut text = String::new();
        rows.chunks(step)
            .map(|rows| {
                text.extend(rows.iter().map(|row| format!("{row}\n")));
                data.write(&text);
                let agy = data.open(Phase::Free).unwrap();
                agy.events(&mut reader).unwrap()
            })
            .collect()
    }

    fn events(rows: &[Value]) -> Vec<Event> {
        replay(rows, rows.len()).remove(0).0
    }

    #[test]
    fn a_lock_leads_to_its_own_transcript_in_any_data_folder() {
        let path = format!("/x/data/presence/{ID}.lock");
        assert_eq!(
            transcript(Path::new(&path)).unwrap(),
            Path::new(&format!(
                "/x/data/brain/{ID}/.system_generated/logs/transcript_full.jsonl"
            ))
        );
        for other in [
            path.replace("presence", "other"),
            path.replace(".lock", ".lock (deleted)"),
            path.replace(".lock", ""),
            path.replace("0c1d", "../d"),
            path.replace("0c1d2e3f-", "0c1d2e3f0"),
        ] {
            assert_eq!(transcript(Path::new(&other)), None, "{other}");
        }
    }

    /// The locks of a process are counted, and all tests share one process.
    #[cfg(target_os = "linux")]
    fn alone() -> std::sync::MutexGuard<'static, ()> {
        static LOCKS: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCKS.lock().unwrap_or_else(|failed| failed.into_inner())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn exactly_one_held_lock_names_the_conversation() {
        let _alone = alone();
        let data = Data::new();
        let me = std::process::id();
        let other = data.lock().with_file_name(format!("{}2.lock", &ID[..35]));
        let first = std::fs::File::create(data.lock()).unwrap();
        // An open file proves nothing, but this program is not new either.
        for phase in [Phase::Free, Phase::New] {
            assert_eq!(Agy::locate(me, phase), None);
        }
        first.lock().unwrap();
        let agy = Agy::locate(me, Phase::Free).unwrap();
        assert!(agy.id() == Some(ID) && agy.revision.is_none());
        assert!(agy.shown_by(me, Phase::Free));
        let second = std::fs::File::create(&other).unwrap();
        second.lock().unwrap();
        assert_eq!(Agy::locate(me, Phase::Free), None);
        // /new moves on to another one.
        drop(first);
        let next = Agy::locate(me, Phase::Free).unwrap();
        assert!(!agy.shown_by(me, Phase::Free) && !next.same_session(&agy));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_a_conversation_with_messages_in_the_usual_folder_continues() {
        let _alone = alone();
        let (data, other) = (Data::new(), Data::new());
        let usual = |data: &Data| data.0.path().canonicalize().ok();
        let found = |data| Agy::conversation_in(std::process::id(), &usual(data)).unwrap();
        assert_eq!(found(&data), None);
        let lock = std::fs::File::create(data.lock()).unwrap();
        lock.lock().unwrap();
        assert_eq!(found(&data), None);
        data.write("{}\n");
        let here = std::env::current_dir().unwrap();
        assert_eq!(found(&data), Some((ID.to_owned(), here)));
        assert_eq!(found(&other), None);
        // The program of another conversation that is open elsewhere too.
        drop(lock);
        assert_eq!(found(&data), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_a_conversation_that_another_process_holds_is_elsewhere() {
        let _alone = alone();
        let data = Data::new();
        let root = data.0.path().canonicalize().unwrap();
        std::fs::create_dir(root.join("conversations")).unwrap();
        let database = std::fs::File::create(root.join(format!("conversations/{ID}.db")));
        let show = |file: std::process::Stdio| {
            let mut child = std::process::Command::new("sleep");
            child.arg("9").stdin(file).spawn().unwrap()
        };
        let mut starting = show(std::process::Stdio::null());
        let mut second = show(database.unwrap().into());
        let lock = std::fs::File::create(data.lock()).unwrap();
        // Between two of its own conversations nobody holds the old one.
        assert!(!Agy::elsewhere(second.id()));
        lock.lock().unwrap();
        assert!(Agy::elsewhere(second.id()));
        assert!(!Agy::elsewhere(starting.id()));
        assert!(!Agy::elsewhere(std::process::id()));
        for child in [&mut starting, &mut second] {
            child.kill().unwrap();
            child.wait().unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_another_conversation_is_never_read() {
        let data = Data::new();
        data.write("{}\n");
        assert!(data.open(Phase::Free).is_some());
        let logs = transcript(&data.lock()).unwrap();
        let logs = logs.parent().unwrap().to_owned();
        let moved = logs.with_file_name("moved");
        std::fs::rename(&logs, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &logs).unwrap();
        assert_eq!(data.open(Phase::Free), None);
    }

    #[test]
    fn messages_come_without_metadata_thoughts_and_notes_for_the_model() {
        let rows = [
            user("Two\nlines"),
            json!({"source":"SYSTEM", "type":"SYSTEM_MESSAGE", "content":"NOTE"}),
            json!({"source":"SYSTEM", "type":"USER_INPUT", "content":"NOTE"}),
            json!({"source":"MODEL", "type":"FUTURE", "content":"NOTE"}),
            answer("Done", json!(null)),
            json!({"type":"CHECKPOINT", "source":"SYSTEM", "content":"NOTE"}),
        ];
        let events = events(&rows);
        let text = format!("{events:?}");
        assert!(!text.contains("NOTE") && !text.contains("SECRET") && !text.contains("Time"));
        let [
            Event::Submitted { text: Some(sent) },
            Event::Message { text: reply, .. },
            Event::Message { id, .. },
            Event::Idle,
        ] = &events[..]
        else {
            panic!("{events:?}");
        };
        assert_eq!((sent.as_str(), reply.as_str()), ("Two\nlines", "Done"));
        assert!(id.starts_with(notice::EVENT));
    }

    #[test]
    fn a_result_belongs_to_the_oldest_open_call() {
        let command = |line: &str| json!({"name":"run_command", "args":{"CommandLine":line}});
        let mut second = result("Command exited with code 2.\n\nCommand output:\nno");
        second["exit_code"] = 2.into();
        let mut denied = result("");
        denied["status"] = "ERROR".into();
        denied["error"] = "user denied permission to run command:\nc".into();
        let rows = [
            answer("", json!([command("a"), command("b")])),
            result("Command exited with code 0."),
            second,
            answer("", json!([command("c")])),
            denied,
            answer("", json!([command("d")])),
            answer("End", json!(null)),
        ];
        for step in 1..=rows.len() {
            let mut last = std::collections::BTreeMap::new();
            for event in replay(&rows, step).into_iter().flat_map(|batch| batch.0) {
                if let Event::Tool { id, phase, .. } = event {
                    last.insert(id, phase);
                }
            }
            let mut phases: Vec<_> = last.into_values().collect();
            phases.sort();
            let failed = "PostToolUseFailure";
            assert_eq!(phases, ["PostToolUse", "PostToolUse", failed, failed]);
        }
    }

    #[test]
    fn open_calls_are_what_a_dialog_can_ask_about() {
        let data = Data::new();
        let ask = json!({"questions":[{"question":"Which?", "options":["A", "B"], "is_multi_select":true}]});
        let calls = json!([
            {"name":"write_file", "args":{"Path":"/work/a", "Content":"x\n"}},
            {"name":"ask_question", "args":ask},
            {"name":"other", "args":{}},
        ]);
        let mut text = format!("{}\n", answer("", calls));
        let mut reader = Reader::default();
        data.write(&text);
        let waiting = data.open(Phase::Asks(Dialog::Question)).unwrap();
        assert_eq!(waiting.dialog(), Some(Dialog::Question));
        waiting.events(&mut reader).unwrap();
        let names = |agy: &Agy| -> Vec<_> {
            let calls = agy.open_calls().unwrap();
            assert!(calls.iter().all(|call| call.id.starts_with(ID)));
            assert!(calls.iter().all(|call| call.folder == "/work"));
            calls.into_iter().map(|call| (call.id, call.name)).collect()
        };
        let all = names(&waiting);
        let shown: Vec<_> = all.iter().map(|(_, name)| name.as_str()).collect();
        assert_eq!(shown, ["write_file", "ask_question", "other"]);
        text += &format!("{}\n", result("Created file."));
        data.write(&text);
        assert!(!waiting.current());
        let next = data.open(Phase::Working).unwrap();
        next.events(&mut reader).unwrap();
        assert_eq!(reader.calls.0.len(), 2);
        // A call keeps its ID when the file is read again.
        assert_eq!(names(&next), all[1..]);
    }

    #[test]
    fn half_a_row_waits_and_keeps_the_prompt_closed() {
        let data = Data::new();
        let row = format!("{}\n", user("Hello"));
        let mut reader = Reader::default();
        data.write(&row[..20]);
        let half = data.open(Phase::Free).unwrap();
        let (events, ..) = half.events(&mut reader).unwrap();
        assert!(matches!(events[..], [Event::Busy]));
        data.write(&row);
        let whole = data.open(Phase::Free).unwrap();
        let (events, ..) = whole.events(&mut reader).unwrap();
        assert!(matches!(events[..], [Event::Submitted { .. }, Event::Idle]));
        // A shorter file is another one.
        data.write("");
        let cut = data.open(Phase::Free).unwrap();
        assert!(cut.events(&mut reader).is_err());
    }

    #[test]
    fn a_rewind_starts_the_conversation_again() {
        let data = Data::new();
        let look = || data.open(Phase::Free).unwrap();
        let unused = look();
        let first = format!("{}\n", user("First"));
        data.write(&first);
        let start = look();
        data.write(&format!("{first}{}\n", user("Second")));
        let more = look();
        assert!(unused.same_session(&start) && start.same_session(&more));
        data.write(&first);
        assert!(!more.same_session(&look()));
        // The program can also put a new file in place of the old one.
        let log = transcript(&data.lock()).unwrap();
        let new = log.with_extension("new");
        std::fs::write(&new, format!("{first}{}\n", user("Another one"))).unwrap();
        std::fs::rename(new, log).unwrap();
        assert!(!start.same_session(&look()));
    }

    #[test]
    fn a_huge_row_is_left_out_with_its_calls() {
        let data = Data::new();
        let call = json!([{"name":"run_command", "args":{"CommandLine":"a"}}]);
        let mut text = format!("{}\n", answer("", call));
        let mut reader = Reader::default();
        data.write(&text);
        let agy = data.open(Phase::Working).unwrap();
        agy.events(&mut reader).unwrap();
        assert_eq!(reader.calls.0.len(), 1);
        text += &format!("{}\n", result(&"x".repeat(5 * 1024 * 1024)));
        text += &format!("{}\n", answer("After", json!(null)));
        data.write(&text);
        let agy = data.open(Phase::Free).unwrap();
        let (events, ..) = agy.events(&mut reader).unwrap();
        assert!(reader.calls.0.is_empty());
        let texts = events.iter().filter_map(|event| match event {
            Event::Message { text, .. } => Some(text.as_str()),
            _ => None,
        });
        assert_eq!(texts.collect::<Vec<_>>(), ["After"]);
    }
}
