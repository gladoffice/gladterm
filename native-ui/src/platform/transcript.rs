//! Claude Code advertises one interactive session per process. Never choose a
//! transcript by recency or directory alone, even if only one file is present.
use super::{files::open_no_follow, log::Revision};
use anyhow::{Result, ensure};
use gladterm_plugin::harness::Event;
use serde::Deserialize;
use std::{
    env, fs,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    os::unix::fs::MetadataExt,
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

// A local Claude hook identifies a submission but has no corresponding
// withdrawal hook. Only inspect bytes appended after that particular write.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct QueueBookmark {
    group: u32,
    log: PathBuf,
    file: (u64, u64),
    offset: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum QueueResult {
    Waiting,
    Withdrawn,
    Finished,
}

impl QueueBookmark {
    pub fn capture(group: u32) -> Option<Self> {
        let log = Claude::locate(group)?.log;
        let meta = log.symlink_metadata().ok()?;
        meta.is_file().then_some(Self {
            group,
            log,
            file: (meta.dev(), meta.ino()),
            offset: meta.len(),
        })
    }

    pub fn check(&self, text: &str) -> QueueResult {
        if !Claude::locate(self.group).is_some_and(|session| session.log == self.log) {
            return QueueResult::Finished;
        }
        self.tail(text).unwrap_or(QueueResult::Finished)
    }

    fn tail(&self, text: &str) -> Option<QueueResult> {
        let mut file = open_no_follow(&self.log).ok()?;
        let meta = file.metadata().ok()?;
        let len = meta.len().checked_sub(self.offset)?;
        // A missing, replaced or long inactive transcript proves nothing.
        // Retire this bookmark instead of scanning unrelated history.
        if (meta.dev(), meta.ino()) != self.file || len > 256 * 1024 {
            return None;
        }
        file.seek(SeekFrom::Start(self.offset)).ok()?;
        let session = self.log.file_stem()?.to_str()?;
        let mut enqueued = false;
        let mut reader = BufReader::new(file.take(len));
        let mut buf = String::new();
        while reader.read_line(&mut buf).ok()? != 0 && buf.ends_with('\n') {
            let row: serde_json::Value = serde_json::from_str(&buf).ok()?;
            buf.clear();
            if row["type"] == "user" {
                return Some(QueueResult::Finished);
            }
            if row["type"] != "queue-operation" {
                continue;
            }
            if row["sessionId"] != session {
                return None;
            }
            match row["operation"].as_str()? {
                "enqueue" if !enqueued && row["content"] == text => enqueued = true,
                "enqueue" if enqueued => {}
                "popAll" if enqueued && row["content"] == text => {
                    return Some(QueueResult::Withdrawn);
                }
                "popAll" if enqueued => {}
                // Never match a later edit of a prompt already consumed.
                _ => return Some(QueueResult::Finished),
            }
        }
        Some(QueueResult::Waiting)
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, io::Write};

    #[test]
    fn only_a_matching_withdrawal_after_the_local_submission_counts() {
        let home = tempfile::tempdir().unwrap();
        let log = home.path().join("f00.jsonl");
        let mut file = File::create(&log).unwrap();
        let event = |op: &str, text: &str| {
            format!(
                "{}\n",
                serde_json::json!({"type":"queue-operation","operation":op,
                    "sessionId":"f00","content":text})
            )
        };
        let queue = event("enqueue", "Please explain");
        let edit = event("popAll", "Please explain");
        write!(file, "{queue}{edit}").unwrap();
        let info = file.metadata().unwrap();
        let mark = QueueBookmark {
            log,
            file: (info.dev(), info.ino()),
            group: 0,
            offset: info.len(),
        };
        let check = || mark.tail("Please explain").unwrap();
        assert_eq!(check(), QueueResult::Waiting);
        write!(file, "{queue}{}", event("enqueue", "second")).unwrap();
        write!(file, "{}{}", event("popAll", "second"), edit.trim_end()).unwrap();
        assert_eq!(check(), QueueResult::Waiting);
        writeln!(file).unwrap();
        assert_eq!(check(), QueueResult::Withdrawn);
        assert_eq!(mark.tail("second"), Some(QueueResult::Finished));

        for other in [
            format!("{queue}{}{queue}{edit}", event("dequeue", "")),
            format!("{queue}{}", edit.replace("f00", "f01")),
            format!("{queue}{}", event("popAll", "Please explain more")),
        ] {
            file.set_len(mark.offset).unwrap();
            file.seek(SeekFrom::Start(mark.offset)).unwrap();
            file.write_all(other.as_bytes()).unwrap();
            assert_ne!(mark.tail("Please explain"), Some(QueueResult::Withdrawn));
        }
    }
}
