//! Claude Code advertises one interactive session per process. Never choose a
//! transcript by recency or directory alone, even if only one file is present.
use super::{files::open_no_follow, log::Revision};
use anyhow::{Result, ensure};
use gladterm_plugin::harness::Event;
use serde::Deserialize;
use std::{
    env, fs,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::PathBuf,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Session {
    pid: u32,
    proc_start: String,
    session_id: String,
    cwd: String,
    status: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claude {
    session: PathBuf,
    stamp: Revision,
    log: PathBuf,
    revision: Option<Revision>,
    status: String,
}

impl Claude {
    pub fn locate(group: u32) -> Option<Self> {
        let home = env::var_os("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::home_dir().map(|h| h.join(".claude")))?;
        let session = home.join("sessions").join(format!("{group}.json"));
        let file = open_no_follow(&session).ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() {
            return None;
        }
        let info: Session = serde_json::from_reader(file.take(65536)).ok()?;
        let stat = fs::read_to_string(format!("/proc/{group}/stat")).ok()?;
        let start = stat.rsplit_once(')')?.1.split_whitespace().nth(19)?;
        if info.pid != group
            || start != info.proc_start
            || info.session_id.is_empty()
            || !info
                .session_id
                .bytes()
                .all(|c| c.is_ascii_hexdigit() || c == b'-')
            || !info.cwd.starts_with('/')
        {
            return None;
        }
        let project = info.cwd.replace(|c: char| !c.is_ascii_alphanumeric(), "-");
        let log = home
            .join("projects")
            .join(project)
            .join(format!("{}.jsonl", info.session_id));
        let revision = log.symlink_metadata().ok().map(|m| Revision::new(&m));
        Some(Self {
            session,
            stamp: Revision::new(&meta),
            log,
            revision,
            status: info.status,
        })
    }

    pub fn current(&self) -> bool {
        self.stamp.matches(&self.session)
            && match self.revision {
                Some(r) => r.matches(&self.log),
                None => self
                    .log
                    .symlink_metadata()
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
            }
    }

    pub fn same_session(&self, other: &Self) -> bool {
        self.log == other.log
    }

    pub fn can_queue(&self, offset: u64) -> bool {
        self.status == "busy" && self.revision.is_none_or(|r| r.bytes == offset)
    }

    pub fn events(&self, offset: &mut u64) -> Result<(Vec<Event>, Option<String>)> {
        let mut events = Vec::new();
        let mut queued = None;
        if let Some(revision) = self.revision {
            let mut file = open_no_follow(&self.log)?;
            let info = file.metadata()?;
            ensure!(
                info.is_file() && revision.bytes >= *offset,
                "Conversation changed. Check the latest message before sending."
            );
            // Keep only recent history on first attachment. Older transcript
            // data, tool arguments and model context never enter the UI.
            let start = (*offset).max(revision.bytes.saturating_sub(4 * 1024 * 1024));
            file.seek(SeekFrom::Start(start))?;
            let mut reader = BufReader::new(file.take(revision.bytes - start));
            if start > *offset {
                *offset = start + reader.skip_until(b'\n')? as u64;
            }
            let mut buf = Vec::new();
            while reader.read_until(b'\n', &mut buf)? != 0 {
                if !buf.ends_with(b"\n") {
                    break;
                }
                *offset += buf.len() as u64;
                let row: serde_json::Value = serde_json::from_slice(&buf)?;
                if row["type"] == "queue-operation" && row["operation"] == "enqueue" {
                    queued = row["content"].as_str().map(str::to_owned);
                } else if let Some(event) = message(&row, *offset) {
                    events.push(event);
                }
                buf.clear();
            }
        }
        events.push(
            if self.status == "idle" && self.revision.is_none_or(|r| r.bytes == *offset) {
                Event::Idle
            } else {
                Event::Busy
            },
        );
        Ok((events, queued))
    }
}

fn message(row: &serde_json::Value, offset: u64) -> Option<Event> {
    let (role, text) = claude_message(row)?;
    Some(if role == "user" {
        Event::Submitted { text: Some(text) }
    } else {
        Event::Message {
            id: offset.to_string(),
            text,
        }
    })
}

pub(crate) fn claude_message(row: &serde_json::Value) -> Option<(&str, String)> {
    if row["isMeta"] == true || row["isSidechain"] == true {
        return None;
    }
    let (role, content) = match row["type"].as_str()? {
        role @ ("user" | "assistant") => (role, &row["message"]["content"]),
        // A follow-up consumed between tool calls is recorded here instead
        // of a user row. Queue operations alone can be edited or canceled.
        "attachment" => {
            let a = &row["attachment"];
            if a["type"] != "queued_command"
                || a["commandMode"] != "prompt"
                || a["humanTurn"] != true
                || a["origin"]["kind"] != "human"
            {
                return None;
            }
            ("user", &a["prompt"])
        }
        _ => return None,
    };
    let text = match content.as_str() {
        Some(s) => s.to_owned(),
        None => content
            .as_array()?
            .iter()
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    };
    (!text.is_empty()).then_some((role, text))
}
