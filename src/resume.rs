//! Programs tell their terminal how to resume them with OSC 7577.
//! Specification: https://www.superlogical.com/rex/docs/build/program-resume
//! The unit tests use its published examples. A report never runs anything here.
//! The rules for records and some test cases are adapted from herdr-core at
//! b7a5ad18 (https://github.com/herdrdev/herdr-core, Apache 2.0).
use crate::process::{self, Identity};
use base64::prelude::*;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

pub const TOKEN: &str = "OSC7577_TOKEN";
/// The whole sequence with its introducer and terminator.
const BYTES: usize = 8192;
const ARGUMENTS: usize = 256;
/// Seconds by which a report can differ from this computer's clock.
const WINDOW: u64 = 60;
const OWNERS: usize = 64;

/// How to start a program again. Every argument reaches it unchanged.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Program {
    /// The process that reported it, once it is chosen.
    pub pid: Option<u32>,
    pub argv: Vec<String>,
    pub directory: Option<PathBuf>,
    /// How this service started the terminal. No report changes it.
    pub started: Vec<String>,
}

struct Record {
    owner: Identity,
    ancestors: Vec<Identity>,
    program: Program,
}

/// The last word of one process. It outlives a cleared record, so an older
/// report that is printed again cannot bring the record back.
struct Word {
    time: u64,
    serial: u64,
    record: Option<Record>,
}

/// The reports of one terminal. It has no Debug, so the token stays out of logs.
#[derive(Default)]
pub struct Programs {
    token: String,
    root: u32,
    started: Vec<String>,
    serial: u64,
    words: BTreeMap<u32, Word>,
}

struct Report {
    pid: u32,
    time: u64,
    /// None if the report is authentic but breaks the rules.
    action: Option<Action>,
}

#[derive(Debug, PartialEq)]
enum Action {
    Clear,
    Set(Program),
}

/// A fresh secret for one terminal. A service of the administrator has none.
pub fn token() -> io::Result<Option<String>> {
    if gladterm_control::privileged() {
        return Ok(None);
    }
    let secret: [u8; 24] = gladterm_control::random()?;
    Ok(Some(BASE64_URL_SAFE_NO_PAD.encode(secret)))
}

fn authenticate(body: &str, token: &str, now: u64) -> Option<Report> {
    let (signed, mac) = body.rsplit_once(":mac=")?;
    let hash = Sha256::new()
        .chain_update(signed)
        .chain_update(":")
        .chain_update(token)
        .finalize();
    let expected: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    if token.is_empty() || mac != expected {
        return None;
    }
    let fields: Vec<_> = signed
        .split(':')
        .map(|pair| pair.split_once('=').unwrap_or((pair, "")))
        .collect();
    let number = |name| {
        let mut values = fields.iter().filter(|(key, _)| *key == name);
        let (_, value) = values.next()?;
        let plain = value.bytes().all(|b| b.is_ascii_digit()) && values.next().is_none();
        plain.then(|| value.parse::<u64>().ok()).flatten()
    };
    let pid = number("pid")?.try_into().ok().filter(|&pid| pid > 0)?;
    let time = number("time").filter(|time| time.abs_diff(now) <= WINDOW)?;
    let action = action(signed, &fields);
    Some(Report { pid, time, action })
}

fn action(signed: &str, fields: &[(&str, &str)]) -> Option<Action> {
    let mut seen = BTreeSet::new();
    let word = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    };
    let value = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+/=,._-".contains(&b))
    };
    if signed.split(':').any(|pair| !pair.contains('='))
        || fields
            .iter()
            .any(|&(key, text)| !word(key) || !value(text) || !seen.insert(key))
    {
        return None;
    }
    let get = |name| fields.iter().find(|(key, _)| *key == name).map(|f| f.1);
    let known = ["pid", "time", "argv", "cwd", "clear", "need"];
    if get("need").is_some_and(|need| need.split(',').any(|key| !known.contains(&key))) {
        return None;
    }
    let directory = match get("cwd") {
        Some(path) => Some(PathBuf::from(decode(path)?)).filter(|path| path.is_absolute()),
        None => None,
    };
    if get("cwd").is_some() && directory.is_none() {
        return None;
    }
    match (get("argv"), get("clear")) {
        (None, Some("1")) => Some(Action::Clear),
        (Some(argv), None) => {
            if argv.split(',').count() > ARGUMENTS {
                return None;
            }
            let argv = argv.split(',').map(decode).collect::<Option<Vec<_>>>()?;
            gladterm_control::plain_program(&argv).then_some(Action::Set(Program {
                pid: None,
                argv,
                directory,
                started: Vec::new(),
            }))
        }
        _ => None,
    }
}

fn decode(text: &str) -> Option<String> {
    let bytes = BASE64_STANDARD
        .decode(text)
        .or_else(|_| BASE64_STANDARD_NO_PAD.decode(text))
        .ok()?;
    String::from_utf8(bytes)
        .ok()
        .filter(|text| !text.contains(char::is_control))
}

/// The process and everything between it and the first process of its terminal.
fn lineage(pid: u32, root: u32) -> Option<(Identity, Vec<Identity>)> {
    let owner = process::identity(pid)?;
    let mut ancestors = Vec::new();
    let mut last = owner;
    while last.pid != root {
        if ancestors.len() == 64 {
            return None;
        }
        // A parent that is younger than its child has a reused number.
        last = process::identity(last.parent).filter(|parent| parent.start <= last.start)?;
        ancestors.push(last);
    }
    Some((owner, ancestors))
}

impl Programs {
    pub fn open(&mut self, token: String, root: u32, started: &[String]) {
        self.token = token;
        self.root = root;
        self.started = started.to_vec();
    }

    /// The text between `OSC 7577 ;` and its terminator.
    pub fn report(&mut self, body: &str) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let root = self.root;
        self.apply(body, now, |pid| lineage(pid, root));
    }

    fn apply(
        &mut self,
        body: &str,
        now: u64,
        lineage: impl FnOnce(u32) -> Option<(Identity, Vec<Identity>)>,
    ) {
        if body.len() + b"\x1b]7577;\x1b\\".len() > BYTES {
            return;
        }
        let Some(report) = authenticate(body, &self.token, now) else {
            return;
        };
        self.words
            .retain(|_, word| word.record.is_some() || now.saturating_sub(word.time) <= WINDOW);
        let previous = self.words.get(&report.pid).map(|word| word.time);
        if previous.map_or(self.words.len() >= OWNERS, |time| report.time < time) {
            return;
        }
        let clear = report.action == Some(Action::Clear);
        let record = match report.action {
            Some(Action::Set(program)) => lineage(report.pid).map(|(owner, ancestors)| Record {
                owner,
                ancestors,
                program,
            }),
            _ => None,
        };
        // A rejected report removes the record but does not count as the latest.
        let time = if clear || record.is_some() {
            report.time
        } else {
            previous.unwrap_or_default()
        };
        self.serial += 1;
        let serial = self.serial;
        self.words.insert(
            report.pid,
            Word {
                time,
                serial,
                record,
            },
        );
    }

    pub fn reported(&self) -> bool {
        self.words.values().any(|word| word.record.is_some())
    }

    /// The program to resume, if it still runs. One that started others stands
    /// for them.
    pub fn current(&self) -> Option<Program> {
        self.choose(process::identity).map(|record| {
            let mut program = record.program.clone();
            program.pid = Some(record.owner.pid);
            program.started.clone_from(&self.started);
            if program.directory.is_none() {
                program.directory = process::directory(record.owner.pid);
            }
            program
        })
    }

    fn choose(&self, identity: impl Fn(u32) -> Option<Identity>) -> Option<&Record> {
        let live: Vec<_> = self
            .words
            .values()
            .filter_map(|word| Some((word.serial, word.record.as_ref()?)))
            .filter(|(_, record)| identity(record.owner.pid) == Some(record.owner))
            .collect();
        live.iter()
            .filter(|(_, record)| {
                !live
                    .iter()
                    .any(|(_, other)| record.ancestors.contains(&other.owner))
            })
            .max_by_key(|(serial, _)| serial)
            .map(|(_, record)| *record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Published with the specification.
    const DEMO: &str = "dummy-token-replace-me";
    const TIME: u64 = 1795543200;
    const NVIM: &str = "pid=74877:time=1795543200:argv=bnZpbQ==,LVM=,L2hvbWUvdXNlci8ubG9jYWwvc3RhdGUvbnZpbS9zZXNzaW9ucy84ZjJjMWQudmlt:mac=9dbb99bfb856749a87563839d7ce9062818d78cf25909db93f309e0cd3b1909b";
    #[cfg(unix)]
    const LAZYGIT: &str = "pid=74877:time=1795543200:argv=bGF6eWdpdA==:cwd=L2hvbWUvdXNlci9zcmMvcHJvamVjdA==:mac=35cb909805c380336efd3689a125acc774a9dec8422a1d21492ebec06ca758e1";
    const CLEAR: &str = "pid=74877:time=1795543200:clear=1:mac=c30603369f98fef581a4098be889175b0c74f0641e49f8b25f4326cb38f97c93";

    fn signed(fields: &str) -> String {
        let hash = Sha256::digest(format!("{fields}:{DEMO}"));
        let mac: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
        format!("{fields}:mac={mac}")
    }

    fn process(pid: u32, parent: u32) -> Identity {
        let start = pid.into();
        Identity { pid, parent, start }
    }

    fn open() -> Programs {
        let mut programs = Programs::default();
        programs.open(DEMO.into(), 1, &[]);
        programs
    }

    #[test]
    fn published_reports_are_accepted_only_with_the_token_and_in_time() {
        let action = |body: &str, token, now| authenticate(body, token, now).map(|r| r.action);
        let Some(Some(Action::Set(nvim))) = action(NVIM, DEMO, TIME) else {
            panic!()
        };
        assert_eq!(nvim.argv[..2], ["nvim", "-S"]);
        assert_eq!(nvim.directory, None);
        // The report names a folder of Unix.
        #[cfg(unix)]
        {
            let Some(Some(Action::Set(lazygit))) = action(LAZYGIT, DEMO, TIME) else {
                panic!()
            };
            assert_eq!(lazygit.argv, ["lazygit"]);
            assert_eq!(lazygit.directory, Some("/home/user/src/project".into()));
        }
        assert_eq!(action(CLEAR, DEMO, TIME + 60), Some(Some(Action::Clear)));
        assert_eq!(action(CLEAR, DEMO, TIME - 60), Some(Some(Action::Clear)));
        assert_eq!(action(CLEAR, DEMO, TIME + 61), None);
        assert_eq!(action(CLEAR, DEMO, TIME - 61), None);
        assert_eq!(action(CLEAR, "another-token", TIME), None);
        assert_eq!(action(CLEAR, "", TIME), None);
        let changed = CLEAR.replace("74877", "74878");
        assert_eq!(action(&changed, DEMO, TIME), None);
        assert_eq!(action("?", DEMO, TIME), None);
    }

    #[test]
    fn a_signed_report_still_follows_every_rule() {
        let action = |fields: &str| {
            let body = signed(&format!("pid=5:time={TIME}:{fields}"));
            authenticate(&body, DEMO, TIME).unwrap().action
        };
        for bad in [
            "argv=Yg==:argv=Yg==",
            "argv=Yg==:clear=1",
            "argv=Yg==:need=later",
            "argv=Yg==:need=",
            "argv=Yg==:Tag=x",
            "argv=Yg==:other=!",
            "argv=Yg==:other",
            "argv=Yg=",
            "argv=Yg==,AA==",
            "argv=Yg==,/w==",
            "argv=",
            // ./a, -a and a relative folder.
            "argv=Li9h",
            "argv=LWE=",
            "argv=Yg==:cwd=cmVs",
            "clear=0",
        ] {
            assert_eq!(action(bad), None, "{bad}");
        }
        let program = Program {
            pid: None,
            argv: vec!["b".into(), ",".into(), String::new()],
            directory: None,
            started: vec![],
        };
        let expected = Some(Action::Set(program));
        assert_eq!(action("argv=Yg,LA==,:later=abc:need=argv"), expected);
        let most = format!("argv=Yg{}", ",YQ".repeat(ARGUMENTS - 1));
        assert!(action(&most).is_some());
        assert_eq!(action(&format!("{most},YQ")), None);
    }

    #[test]
    fn the_last_word_wins_and_printing_it_again_changes_nothing() {
        let mut programs = open();
        let own = |pid| Some((process(pid, 1), vec![process(1, 0)]));
        let alive = |pid| Some(process(pid, 1));
        let report = |seconds, fields: &str| signed(&format!("pid=9:time={seconds}:{fields}"));
        let argv = |programs: &Programs| Some(programs.choose(alive)?.program.argv.concat());
        let (first, second) = (report(TIME, "argv=Yg=="), report(TIME + 2, "argv=Yw=="));
        programs.apply(&first, TIME, own);
        programs.apply(&second, TIME + 2, own);
        programs.apply(&first, TIME + 3, own);
        assert_eq!(argv(&programs).as_deref(), Some("c"));
        // Too long: ignored. Signed but wrong: the record is gone.
        let long = report(TIME + 3, &format!("argv=Yg==,{}", "YWFh".repeat(2048)));
        programs.apply(&long, TIME + 3, own);
        assert_eq!(argv(&programs).as_deref(), Some("c"));
        programs.apply(&report(TIME + 3, "argv=Li9h"), TIME + 3, own);
        assert!(!programs.reported());
        programs.apply(&report(TIME + 4, "clear=1"), TIME + 4, own);
        programs.apply(&second, TIME + 5, own);
        assert!(!programs.reported());
        // A process outside this terminal has no say.
        programs.apply(&report(TIME + 6, "argv=Yg=="), TIME + 6, |_| None);
        assert!(!programs.reported());
    }

    #[test]
    fn a_live_ancestor_stands_for_the_programs_it_started() {
        let mut programs = open();
        let (parent, child, other) = (process(5, 1), process(6, 5), process(7, 1));
        for (owner, ancestors, name) in [
            (parent, vec![], "cGFyZW50"),
            (child, vec![parent], "Y2hpbGQ="),
        ] {
            let body = signed(&format!("pid={}:time={TIME}:argv={name}", owner.pid));
            programs.apply(&body, TIME, |_| Some((owner, ancestors)));
        }
        let alive = |pid| [parent, child, other].into_iter().find(|p| p.pid == pid);
        let name = |programs: &Programs, alive: &dyn Fn(u32) -> Option<Identity>| {
            Some(programs.choose(alive)?.program.argv.concat())
        };
        assert_eq!(name(&programs, &alive).as_deref(), Some("parent"));
        let orphan = |pid| alive(pid).filter(|p| p.pid != 5);
        assert_eq!(name(&programs, &orphan).as_deref(), Some("child"));
        assert_eq!(name(&programs, &|_| None), None);
        let body = signed(&format!("pid=7:time={TIME}:argv=b3RoZXI="));
        programs.apply(&body, TIME, |_| Some((other, vec![])));
        assert_eq!(name(&programs, &alive).as_deref(), Some("other"));
    }

    #[test]
    fn only_processes_of_this_terminal_count() {
        let own = std::process::id();
        let mut child = std::process::Command::new("sleep")
            .arg("9")
            .spawn()
            .unwrap();
        let (owner, ancestors) = lineage(child.id(), own).unwrap();
        assert_eq!((owner.pid, ancestors.len()), (child.id(), 1));
        assert!(lineage(own, child.id()).is_none());
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(process::identity(child.id()).is_none());
    }
}
