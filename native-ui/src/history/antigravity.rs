//! Google Antigravity writes a transcript below `brain` for each conversation.
//! Its folder and title are only in a database, where other programs of
//! Antigravity find them.
use super::{database::Database, *};
use std::collections::HashMap;

const TRANSCRIPT: &str = ".system_generated/logs/transcript_full.jsonl";
/// Enough for the start of a conversation that the database does not list.
const HEAD: u64 = 64 * 1024;

pub(super) fn collect(
    home: &Path,
    cancelled: &AtomicBool,
    sources: &mut Vec<Source>,
    report: &mut Report,
) {
    let root = home.join("brain");
    if root.is_symlink() {
        return;
    }
    let entries = match fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(error) => {
            report.skipped += usize::from(error.kind() != io::ErrorKind::NotFound);
            return;
        }
    };
    let mut known = summaries(home).unwrap_or_else(|error| {
        report.failed(&error);
        HashMap::new()
    });
    for entry in entries {
        if cancelled.load(Ordering::Relaxed) {
            return;
        }
        let Ok(entry) = entry else {
            report.skipped += 1;
            continue;
        };
        let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        let Some(id) = entry
            .file_name()
            .to_str()
            .filter(|_| folder)
            .map(str::to_owned)
        else {
            continue;
        };
        let file = Path::new(&id).join(TRANSCRIPT);
        // A conversation without a message has none.
        let Ok(info) = fs::symlink_metadata(root.join(&file)) else {
            continue;
        };
        if !info.is_file() {
            continue;
        }
        let mut source = Source {
            agent: Agent::Antigravity,
            root: root.clone(),
            file,
            modified: info.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            known: None,
        };
        let known = known.remove(&id).unwrap_or_else(|| Known {
            subagent: starts_alone(&source),
            ..Known::default()
        });
        source.known = Some(Arc::new(known));
        sources.push(source);
    }
}

/// Another agent starts a subagent with a message that no user wrote.
fn starts_alone(source: &Source) -> bool {
    let mut line = vec![];
    source
        .file()
        .and_then(|file| BufReader::new(file.take(HEAD)).read_until(b'\n', &mut line))
        .ok()
        .and_then(|_| serde_json::from_slice::<Value>(&line).ok())
        .is_some_and(|row| row["type"] == "SYSTEM_MESSAGE")
}

fn summaries(home: &Path) -> io::Result<HashMap<String, Known>> {
    let path = match files::canonicalize(&home.join("conversation_summaries.db")) {
        Ok(path) => path,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(HashMap::new()),
        Err(error) => return Err(error),
    };
    Database::new(Agent::Antigravity, path).read(|connection| {
        let mut rows = connection.prepare(
            "SELECT conversation_id, title, workspace_uris,
                parent_conversation_id <> '' OR nesting_depth > 0
            FROM conversation_summaries WHERE conversation_id IS NOT NULL",
        )?;
        let rows = rows.query_map([], |row| {
            let known = Known {
                title: Some(row.get::<_, String>(1)?).filter(|title| !title.is_empty()),
                folders: folders(&row.get::<_, String>(2)?),
                subagent: row.get(3)?,
            };
            Ok((row.get(0)?, known))
        })?;
        rows.collect()
    })
}

/// A JSON list of `file://` addresses.
fn folders(uris: &str) -> Vec<PathBuf> {
    let uris = serde_json::from_str::<Vec<String>>(uris).unwrap_or_default();
    uris.iter()
        .filter_map(|uri| url::Url::parse(uri).ok()?.to_file_path().ok())
        .collect()
}

pub(super) fn message(row: &Value) -> Option<(&str, String)> {
    let text = row["content"].as_str()?;
    match row["type"].as_str()? {
        // The CLI adds the time, the settings and other data after the text.
        "USER_INPUT" if row["source"] == "USER_EXPLICIT" => {
            let request = text.trim_start().strip_prefix("<USER_REQUEST>");
            let request = request.and_then(|text| text.rsplit_once("</USER_REQUEST>"));
            Some(("user", request.map_or(text, |(text, _)| text).trim().into()))
        }
        "PLANNER_RESPONSE" => Some(("assistant", text.into())),
        _ => None,
    }
}

pub(super) fn calls(row: &Value) -> impl Iterator<Item = (&str, &Value)> {
    let calls = row["tool_calls"].as_array().into_iter().flatten();
    calls.filter_map(|call| Some((call["name"].as_str()?, &call["args"])))
}
