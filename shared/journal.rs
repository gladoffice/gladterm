//! Built-in Chat producers share an inode with readers that may stay attached
//! through many turns. Rewrite only at a submission while holding its lock.
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::{self, Error},
    os::unix::fs::{FileExt, OpenOptionsExt},
    path::Path,
};

#[path = "approvals.rs"]
mod approvals;
#[path = "journal_format.rs"]
mod format;
pub use format::{LIMIT, LINE};
pub const RESERVE: usize = 4096; // Includes an escaped ACP failure diagnostic.
pub const ERROR: &[u8] = b"{\"event\":\"observer/error\"}\n";
const ROLL: usize = 2 * LINE;
const KEEP: usize = 768 * 1024;
const CLOSED: usize = 64;

#[derive(PartialEq)]
pub enum Kind {
    Record,
    Submit,
    Failure,
}

pub struct Journal(File);

impl Journal {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::options()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        Ok(Self(file))
    }

    pub fn append(&mut self, record: &impl Serialize, kind: Kind) -> io::Result<()> {
        let mut line = serde_json::to_vec(record)?;
        line.push(b'\n');
        if line.len() > LINE {
            return Err(Error::other(
                "Chat event exceeds 1 MiB. Start a new session.",
            ));
        }
        self.0.lock()?;
        let result = self.write_locked(&line, kind);
        result.and(self.0.unlock())
    }

    fn write_locked(&self, line: &[u8], kind: Kind) -> io::Result<()> {
        let file = &self.0;
        let len = file.metadata()?.len();
        if len > LIMIT as u64 {
            return Err(Error::other(
                "Chat journal exceeds 16 MiB. Start a new session.",
            ));
        }
        // Claude can invoke several hooks concurrently. Once a hook ends
        // the feed, no later hook may append or discard the error.
        if let Some(offset) = len.checked_sub(ERROR.len() as u64) {
            let mut tail = [0; ERROR.len()];
            file.read_exact_at(&mut tail, offset)?;
            if tail == ERROR {
                return Ok(());
            }
        }
        if kind == Kind::Submit && len > ROLL as u64 {
            let mut old = vec![0; len as usize];
            file.read_exact_at(&mut old, 0)?;
            if let Some(next) = compact(&old, line)? {
                // A hook can be killed between overwriting the prefix and
                // truncating the old tail. Both readers and writers reject
                // this sparse length until the rewrite or rollback finishes.
                file.set_len(LIMIT as u64 + 1)?;
                let rewrite = file
                    .write_all_at(&next, 0)
                    .and_then(|_| file.set_len(next.len() as u64));
                if let Err(e) = rewrite {
                    file.write_all_at(&old, 0)?;
                    file.set_len(len)?;
                    return Err(e);
                }
                return Ok(());
            }
        }
        let limit = if kind == Kind::Failure {
            LIMIT
        } else {
            LIMIT - RESERVE
        };
        if len as usize + line.len() > limit {
            return Err(Error::other("Chat journal is full. Start a new session."));
        }
        if let Err(e) = file.write_all_at(line, len) {
            // Keep the previous complete line readable after a short write.
            file.set_len(len)?;
            return Err(e);
        }
        Ok(())
    }
}

fn id(value: &Value) -> io::Result<&str> {
    value
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::other("Missing chat identity. Check the adapter."))
}

// Codex can attach mid-turn. Count its first item or completion once even
// when turn/started arrives later, just as the Chat reader does.
fn starts_turn(name: &str, row: &Value, last: &mut Option<String>) -> io::Result<bool> {
    if name.starts_with("turn/") || name.starts_with("item/") && !name.ends_with("/requestApproval")
    {
        let current = id(&row["turnId"])?;
        if last.as_deref() == Some(current) {
            return Ok(false);
        }
        // A command can end after its turn did, and a review reports its start
        // before its turn. Neither begins a turn.
        if last.is_some() && name.starts_with("item/") {
            return Ok(false);
        }
        if last.is_some() && name != "turn/started" {
            return Err(Error::other("Out-of-order Codex turn. Check Terminal."));
        }
        *last = Some(current.to_owned());
        return Ok(true);
    }
    // Claude also submits the results of its background tasks.
    Ok(name == "submitted" && row["notice"].is_null())
}

fn permission(name: &str, row: &Value, pending: &mut HashSet<String>) -> io::Result<()> {
    match name {
        "permission"
        | "resolved"
        | "serverRequest/resolved"
        | "item/permissions/requestApproval"
        | "item/fileChange/requestApproval"
        | "item/commandExecution/requestApproval" => {
            let key = if matches!(name, "permission" | "resolved") {
                &row["data"]
            } else {
                &row["requestId"]
            };
            if !key.is_string() && !key.is_number() {
                return Err(Error::other(
                    "Invalid permission request ID. Check Terminal.",
                ));
            }
            if matches!(name, "resolved" | "serverRequest/resolved") {
                pending.remove(&key.to_string());
            } else {
                pending.insert(key.to_string());
            }
        }
        _ => {}
    }
    Ok(())
}

fn compact(old: &[u8], submit: &[u8]) -> io::Result<Option<Vec<u8>>> {
    let next: Value = serde_json::from_slice(submit)?;
    let mut previous_base = 0u64;
    let mut prompts = 0usize;
    // Turns that background tasks start count here, but not as prompts.
    let mut turns = 0usize;
    let mut status = None;
    let mut turn: Option<String> = None;
    let mut pending = HashSet::new();
    let mut claude = approvals::Approvals::default();
    let mut messages = BTreeMap::<String, (usize, BTreeMap<u64, bool>)>::new();
    let mut closed = Vec::<String>::new();
    let mut cut = None;
    let mut offset = 0;
    for line in old.split_inclusive(|&byte| byte == b'\n') {
        if line.last() != Some(&b'\n') || line.len() > LINE {
            return Err(Error::other(
                "Incomplete or oversized chat record. Start a new session.",
            ));
        }
        let mut row: Value = serde_json::from_slice(line)?;
        let name = id(&row["event"])?;
        for field in ["session_id", "threadId"] {
            if let Some(value) = row.get(field)
                && id(value)? != id(&next[field])?
            {
                return Err(Error::other(
                    "Conversation changed. Start a new Chat session.",
                ));
            }
        }

        // A prompt settles every Claude request, but a background task does not.
        claude.apply(&row);
        let prompt = starts_turn(name, &row, &mut turn)?;
        if prompt || name == "submitted" {
            if cut.is_none()
                && offset >= old.len() - KEEP
                && pending.is_empty()
                && claude.is_empty()
                && messages.is_empty()
            {
                cut = Some((offset, prompts, status.take(), closed.clone()));
            }
            prompts = prompts
                .checked_add(prompt.into())
                .ok_or_else(|| Error::other("Too many Chat turns"))?;
            turns += 1;
            // A hook can be lost, and Esc ends a reply without its final batch.
            // Like the Chat reader, accept late batches for one more turn.
            messages.retain(|key, (opened, _)| {
                let open = turns < *opened + 2;
                if !open {
                    closed.push(key.clone());
                }
                open
            });
        }
        match name {
            "checkpoint" if offset == 0 => {
                previous_base = id(&row["base"])?.parse().map_err(Error::other)?;
                prompts = row["prompts"]
                    .as_u64()
                    .and_then(|v| usize::try_from(v).ok())
                    .ok_or_else(|| Error::other("Invalid Chat checkpoint"))?;
                status = row.get_mut("status").map(Value::take);
                closed =
                    serde_json::from_value::<Option<_>>(row["closed"].take())?.unwrap_or_default();
            }
            "checkpoint" | "observer/error" | "observer/changed" => {
                return Err(Error::other(
                    "Invalid or closed Chat journal. Start a new session.",
                ));
            }
            "status" => status = Some(row["data"].take()),
            "message"
                if row["message_id"]
                    .as_str()
                    .is_some_and(|key| closed.iter().any(|old| old == key)) => {}
            "message" => {
                // Claude hook processes can finish after Stop and out of order.
                // Keep every batch until indexes 0 through the final one exist.
                let key = id(&row["message_id"])?;
                let (Some(index), Some(done)) = (row["index"].as_u64(), row["final"].as_bool())
                else {
                    return Err(Error::other("Invalid Claude batch. Check Terminal."));
                };
                let (_, batches) = messages
                    .entry(key.to_owned())
                    .or_insert_with(|| (turns, BTreeMap::new()));
                if batches.insert(index, done).is_some() {
                    return Err(Error::other("Repeated Claude batch. Check Terminal."));
                }
                if let Some((&last, &true)) = batches.last_key_value()
                    && last == batches.len() as u64 - 1
                {
                    messages.remove(key);
                }
            }
            _ => permission(name, &row, &mut pending)?,
        }
        offset += line.len();
    }
    if next["event"] == "turn/started" && turn.as_deref() == Some(id(&next["turnId"])?) {
        return Ok(None);
    }
    claude.apply(&next);
    let Some((drop, prompts, status, closed)) = cut.or_else(|| {
        (pending.is_empty() && claude.is_empty() && messages.is_empty()).then_some((
            old.len(),
            prompts,
            status,
            closed,
        ))
    }) else {
        return Ok(None);
    };
    let mut bytes = checkpoint(previous_base, drop, prompts, status, &closed)?;
    bytes.extend_from_slice(&old[drop..]);
    bytes.extend_from_slice(submit);
    Ok(Some(bytes))
}

fn checkpoint(
    previous_base: u64,
    drop: usize,
    prompts: usize,
    status: Option<Value>,
    closed: &[String],
) -> io::Result<Vec<u8>> {
    let mut header =
        json!({"base":"0".repeat(format::DIGITS),"event":"checkpoint","prompts":prompts});
    if let Some(data) = status {
        header["status"] = data;
    }
    // A reader that starts here must still ignore late parts of these messages.
    if !closed.is_empty() {
        header["closed"] = json!(closed[closed.len().saturating_sub(CLOSED)..]);
    }
    let size = serde_json::to_vec(&header)?.len() + 1;
    if size > LINE {
        return Err(Error::other(
            "Chat checkpoint exceeds 1 MiB. Start a new session.",
        ));
    }
    // A reader at the previous end must see exactly the new submission.
    let base = previous_base
        .checked_add((drop - size) as u64)
        .ok_or_else(|| Error::other("Chat journal offset overflow"))?;
    header["base"] = format!("{base:0width$}", width = format::DIGITS).into();
    let mut bytes = serde_json::to_vec(&header)?;
    debug_assert!(bytes.starts_with(format::PREFIX));
    bytes.push(b'\n');
    Ok(bytes)
}
