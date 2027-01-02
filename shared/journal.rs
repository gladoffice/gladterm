//! Built-in Chat producers share an inode with readers that may stay attached
//! through many turns. Rewrite only at a submission while holding its lock.
use gladterm_control::file::{lock, no_follow, read_exact_at, unlock, write_all_at};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::{self, Error},
    path::Path,
};

#[path = "approvals.rs"]
mod approvals;
#[path = "claude_session.rs"]
pub mod claude_session;
#[path = "codex_messages.rs"]
mod codex_messages;
#[path = "journal_format.rs"]
mod format;
use claude_session::Row;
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
        let file = no_follow(File::options().read(true).write(true)).open(path)?;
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
        lock(&self.0)?;
        let result = self.write_locked(&line, kind);
        result.and(unlock(&self.0))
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
            read_exact_at(file, &mut tail, offset)?;
            if tail == ERROR {
                return Ok(());
            }
        }
        if kind == Kind::Submit && len > ROLL as u64 {
            let mut old = vec![0; len as usize];
            read_exact_at(file, &mut old, 0)?;
            if let Some(next) = compact(&old, line)? {
                // A hook can be killed between overwriting the prefix and
                // truncating the old tail. Both readers and writers reject
                // this sparse length until the rewrite or rollback finishes.
                file.set_len(LIMIT as u64 + 1)?;
                let rewrite =
                    write_all_at(file, &next, 0).and_then(|_| file.set_len(next.len() as u64));
                if let Err(e) = rewrite {
                    write_all_at(file, &old, 0)?;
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
        if let Err(e) = write_all_at(file, line, len) {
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
    let mut steers = codex_messages::Messages::default();
    let mut pending = HashSet::new();
    let mut claude = approvals::Approvals::default();
    let mut sessions = claude_session::Sessions::default();
    let mut messages = BTreeMap::<String, (usize, BTreeMap<u64, bool>)>::new();
    let mut closed = Vec::<String>::new();
    let mut cut = None;
    let mut copy = None;
    let mut offset = 0;
    let mut thread: Option<String> = None;
    let changed = || Error::other("Conversation changed. Start a new Chat session.");
    for line in old.split_inclusive(|&byte| byte == b'\n') {
        if line.last() != Some(&b'\n') || line.len() > LINE {
            return Err(Error::other(
                "Incomplete or oversized chat record. Start a new session.",
            ));
        }
        let mut row: Value = serde_json::from_slice(line)?;
        let name = id(&row["event"])?;
        if let Some(value) = row.get("threadId") {
            let now = id(value)?;
            if name == "observer/changed" {
                // Like the Chat reader, begin again with the other conversation.
                turn = None;
                steers = Default::default();
                pending.clear();
            } else if thread.as_deref().is_some_and(|old| old != now) {
                return Err(changed());
            }
            thread = Some(now.to_owned());
        }
        if row.get("session_id").is_some() {
            match sessions.follow(&row).ok_or_else(changed)? {
                Row::Own => {}
                // Like the Chat reader, accept no more batches from before.
                Row::Switched => closed.extend(std::mem::take(&mut messages).into_keys()),
                Row::Late => {
                    if row["agent"].is_string() {
                        claude.apply(&row);
                    }
                    offset += line.len();
                    continue;
                }
                Row::Copy => {
                    copy.get_or_insert((offset, line));
                    offset += line.len();
                    continue;
                }
            }
        }

        // A prompt settles every Claude request, but a background task does not.
        claude.apply(&row);
        let prompt = starts_turn(name, &row, &mut turn)?;
        // Another view of OpenCode starts Chat afresh.
        if prompt || matches!(name, "submitted" | "view") {
            if cut.is_none()
                && offset >= old.len() - KEEP
                && pending.is_empty()
                && claude.is_empty()
                && messages.is_empty()
            {
                cut = Some((
                    offset,
                    prompts,
                    status.take(),
                    closed.clone(),
                    sessions.left.clone(),
                ));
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
        if prompt {
            steers.turn();
        }
        // More messages can follow in the same turn. No reader starts there.
        if steers.read(name, &row, prompt) == Some(true) {
            prompts += 1;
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
                let left = serde_json::from_value::<Option<_>>(row["left"].take())?;
                sessions = claude_session::Sessions::with_left(left.unwrap_or_default());
            }
            "observer/changed" if row["threadId"].is_string() => {}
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
            // No request outlives its turn, as in Chat and Sessions.
            "turn/completed" => pending.clear(),
            _ => permission(name, &row, &mut pending)?,
        }
        offset += line.len();
    }
    if let Some(old) = &thread
        && old != id(&next["threadId"])?
    {
        return Err(changed());
    }
    if next["event"] == "turn/started" && turn.as_deref() == Some(id(&next["turnId"])?) {
        return Ok(None);
    }
    if next.get("session_id").is_some() {
        match sessions.follow(&next) {
            Some(Row::Own) => {}
            // Readers skip this submission, so none of them can start with it.
            Some(_) => return Ok(None),
            None => return Err(changed()),
        }
    }
    claude.apply(&next);
    let Some((drop, prompts, status, closed, left)) = cut.or_else(|| {
        (pending.is_empty() && claude.is_empty() && messages.is_empty()).then_some((
            old.len(),
            prompts,
            status,
            closed,
            sessions.left,
        ))
    }) else {
        return Ok(None);
    };
    // A reader that starts here must still learn that there is a copy.
    let copy = copy.filter(|&(at, _)| at < drop);
    let copy = copy.map_or(&[][..], |(_, line)| line);
    let dropped = drop - copy.len();
    let mut bytes = checkpoint(previous_base, dropped, prompts, status, &closed, &left)?;
    bytes.extend_from_slice(copy);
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
    left: &[String],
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
    // It must also know the late hooks of earlier conversations.
    if !left.is_empty() {
        header["left"] = json!(left);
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
