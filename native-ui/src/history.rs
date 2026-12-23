//! Read-only search of visible messages in local CLI histories. Called only
//! from the history scope on a worker. Results hold snippets and byte offsets.
use crate::platform::{files, transcript::claude_message};
use regex::{Regex, RegexBuilder};
use serde_json::Value;
use std::{
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::SystemTime,
};
mod edits;
mod session;
pub use session::{Entry, Info, Page, Reader, local_time};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub agent: &'static str,
    pub role: Role,
    pub session: String,
    pub timestamp: String,
    pub cwd: Option<PathBuf>,
    pub preview: String,
    pub matched: Option<Range<usize>>,
    source: Source,
    offset: u64,
    length: usize,
    fingerprint: u64,
}

#[derive(Default)]
pub struct Report {
    pub scanned: usize,
    pub skipped: usize,
}

#[derive(Clone, Copy, Debug)]
enum Agent {
    Claude,
    Codex,
}

#[derive(Clone, Debug)]
struct Source {
    agent: Agent,
    root: PathBuf,
    file: PathBuf,
}

impl Hit {
    /// Where the record starts in its file.
    pub fn offset(&self) -> u64 {
        self.offset
    }
}

impl Source {
    fn open(&self) -> io::Result<fs::File> {
        files::with_project_file(&self.root, &self.file, |path| {
            let file = files::open_no_follow(path)?;
            if !file.metadata()?.is_file() {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            Ok(file)
        })
    }
}

fn configured(name: &str, fallback: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|dir| dir.join(fallback)))
}

pub fn search(
    query: &str,
    root: Option<&Path>,
    cancelled: &AtomicBool,
    emit: impl FnMut(Hit) -> bool,
) -> Report {
    let Some(target) = Target::text(query, root) else {
        return Report::default();
    };
    target.search(cancelled, emit)
}

/// Find the user turns that requested an edit of this path. Tool requests
/// reveal intent, not whether the agent actually changed a file.
pub fn related_file(file: &Path, cancelled: &AtomicBool, emit: impl FnMut(Hit) -> bool) -> Report {
    Target::Related(file).search(cancelled, emit)
}

enum Target<'a> {
    Text {
        regex: Regex,
        // The query as JSON may write it. None parses every record.
        raw: Option<Regex>,
        root: Option<&'a Path>,
    },
    Related(&'a Path),
}

impl<'a> Target<'a> {
    fn text(query: &str, root: Option<&'a Path>) -> Option<Self> {
        if query.trim().is_empty() {
            return None;
        }
        let build = |pattern: &str| {
            RegexBuilder::new(pattern)
                .case_insensitive(true)
                .build()
                .ok()
        };
        // A line break in a message can also join two JSON strings.
        let raw = if query.contains(|c| c < ' ') {
            None
        } else {
            let json = query.replace('\\', r"\\").replace('"', r#"\""#);
            build(&regex::escape(&json).replace('/', r"\\?/"))
        };
        Some(Self::Text {
            regex: build(&regex::escape(query))?,
            raw,
            root,
        })
    }

    fn search(&self, cancelled: &AtomicBool, emit: impl FnMut(Hit) -> bool) -> Report {
        let claude = configured("CLAUDE_CONFIG_DIR", ".claude");
        let codex = configured("CODEX_HOME", ".codex");
        self.search_roots(cancelled, emit, claude.as_deref(), codex.as_deref())
    }

    fn search_roots(
        &self,
        cancelled: &AtomicBool,
        mut emit: impl FnMut(Hit) -> bool,
        claude: Option<&Path>,
        codex: Option<&Path>,
    ) -> Report {
        let mut report = Report::default();
        let mut sources = Vec::new();
        if let Some(dir) = claude {
            collect(
                Agent::Claude,
                &dir.join("projects"),
                cancelled,
                &mut sources,
                &mut report,
            );
        }
        if let Some(dir) = codex {
            for folder in ["sessions", "archived_sessions"] {
                collect(
                    Agent::Codex,
                    &dir.join(folder),
                    cancelled,
                    &mut sources,
                    &mut report,
                );
            }
        }
        if cancelled.load(Ordering::Relaxed) {
            return report;
        }
        sources.sort_unstable_by_key(|(modified, _)| std::cmp::Reverse(*modified));
        let mut buffer = vec![0; 64 * 1024];
        for (_, source) in sources {
            if cancelled.load(Ordering::Relaxed) {
                break;
            }
            let result = scan(
                &source,
                &mut buffer,
                self,
                cancelled,
                &mut report,
                &mut emit,
            );
            match result {
                Ok(more) => {
                    report.scanned += 1;
                    if !more {
                        break;
                    }
                }
                Err(_) => report.skipped += 1,
            }
        }
        report
    }

    // Character escapes can hide a literal in otherwise searchable JSON.
    fn candidate(&self, line: &str) -> bool {
        let found = match self {
            Self::Text { raw, .. } => raw.as_ref().is_none_or(|raw| raw.is_match(line)),
            Self::Related(path) => path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| {
                    name.chars().any(|c| c < ' ' || matches!(c, '"' | '\\')) || line.contains(name)
                }),
        };
        found || line.contains("\\u")
    }

    fn includes(&self, cwd: Option<&Path>) -> bool {
        match self {
            Self::Text {
                root: Some(root), ..
            } => cwd.is_some_and(|cwd| cwd.starts_with(root)),
            _ => true,
        }
    }
}

// Claude keeps project transcripts directly under the project and unrelated
// subagent transcripts farther down. Codex groups rollouts by year/month/day.
fn collect(
    agent: Agent,
    root: &Path,
    cancelled: &AtomicBool,
    sources: &mut Vec<(SystemTime, Source)>,
    report: &mut Report,
) {
    let max_depth = match agent {
        Agent::Claude => 1,
        Agent::Codex => 3,
    };
    let mut dirs = vec![(PathBuf::new(), 0)];
    while let Some((relative, depth)) = dirs.pop() {
        if cancelled.load(Ordering::Relaxed) {
            return;
        }
        let dir = root.join(&relative);
        if dir.is_symlink() {
            continue;
        }
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    report.skipped += 1;
                }
                continue;
            }
        };
        for entry in entries {
            if cancelled.load(Ordering::Relaxed) {
                return;
            }
            let Ok((entry, kind)) =
                entry.and_then(|entry| entry.file_type().map(|kind| (entry, kind)))
            else {
                report.skipped += 1;
                continue;
            };
            let file = relative.join(entry.file_name());
            if kind.is_dir() && depth < max_depth {
                dirs.push((file, depth + 1));
            } else if kind.is_file() && file.extension().is_some_and(|ext| ext == "jsonl") {
                let modified = entry
                    .metadata()
                    .and_then(|meta| meta.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                sources.push((
                    modified,
                    Source {
                        agent,
                        root: root.into(),
                        file,
                    },
                ));
            }
        }
    }
}

fn scan(
    source: &Source,
    buffer: &mut [u8],
    target: &Target,
    cancelled: &AtomicBool,
    report: &mut Report,
    emit: &mut impl FnMut(Hit) -> bool,
) -> io::Result<bool> {
    let mut file = source.open()?;
    let mut session = source
        .file
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut cwd = None;
    if matches!(source.agent, Agent::Codex) {
        let mut line = Vec::new();
        BufReader::new((&mut file).take(RECORD_LIMIT as u64)).read_until(b'\n', &mut line)?;
        if let Ok(header) = serde_json::from_slice::<Value>(&line)
            && header["type"] == "session_meta"
        {
            if let Some(id) = header["payload"]["id"].as_str() {
                session = id.to_owned();
            }
            cwd = header["payload"]["cwd"].as_str().map(PathBuf::from);
            // Subagents are not conversations of the user and can start with a
            // copy of their parent's. Their edits still lead to a prompt.
            if matches!(target, Target::Text { .. })
                && header["payload"]["source"]["subagent"] != Value::Null
            {
                return Ok(true);
            }
        }
        if !target.includes(cwd.as_deref()) {
            return Ok(true);
        }
    }
    let mut pending = false;
    let end = file.metadata()?.len();
    visit_recent(&mut file, end, buffer, cancelled, |offset, bytes| {
        let Some(bytes) = bytes else {
            // An omitted row may have been the start of this turn.
            pending = false;
            report.skipped += 1;
            return true;
        };
        let Ok(line) = std::str::from_utf8(bytes) else {
            pending = false;
            return true;
        };
        // A hit in serialized data is only a candidate. Never return raw
        // JSON, hidden blocks, or tool output as a conversation.
        if !pending && !target.candidate(line) {
            return true;
        }
        let Ok(row) = serde_json::from_str::<Value>(line) else {
            pending = false;
            return true;
        };
        // Searching newest first lets several tool calls lead to one prompt.
        if let Target::Related(path) = target {
            pending |= edits::references(source.agent, &row, cwd.as_deref(), path);
            if !pending {
                return true;
            }
        }
        let Some((role, text)) = message(source.agent, &row) else {
            return true;
        };
        let at = match target {
            Target::Text { regex, .. } => match regex.find(&text) {
                Some(found) => found.start(),
                None => return true,
            },
            Target::Related(_) if role == Role::User => {
                pending = false;
                0
            }
            Target::Related(_) => return true,
        };
        let (agent, session, cwd) = match source.agent {
            Agent::Claude => (
                "Claude Code",
                row["sessionId"].as_str().unwrap_or(&session),
                row["cwd"].as_str().map(PathBuf::from),
            ),
            Agent::Codex => ("Codex", session.as_str(), cwd.clone()),
        };
        if !target.includes(cwd.as_deref()) {
            return true;
        }
        let preview = excerpt(&text, at);
        let matched = match target {
            Target::Text { regex, .. } => regex.find(&preview).map(|m| m.range()),
            Target::Related(_) => None,
        };
        emit(Hit {
            agent,
            role,
            session: session.to_owned(),
            cwd,
            timestamp: row["timestamp"].as_str().unwrap_or_default().to_owned(),
            preview,
            matched,
            source: source.clone(),
            offset,
            length: bytes.len(),
            fingerprint: fingerprint(bytes),
        })
    })
}

fn message(agent: Agent, row: &Value) -> Option<(Role, String)> {
    let (role, text) = match agent {
        Agent::Claude => claude_message(row)?,
        Agent::Codex => {
            // event_msg mirrors response_item. Only the latter carries the
            // original text blocks, including the distinction from tool output.
            let payload = &row["payload"];
            if row["type"] != "response_item" || payload["type"] != "message" {
                return None;
            }
            let role = payload["role"].as_str()?;
            let text = payload["content"]
                .as_array()?
                .iter()
                .filter(|block| {
                    matches!(
                        block["type"].as_str(),
                        Some("input_text" | "output_text" | "text")
                    )
                })
                .filter_map(|block| block["text"].as_str())
                .filter(|text| {
                    role != "user"
                        || ![
                            "<environment_context>",
                            "<user_instructions>",
                            "# AGENTS.md",
                            "<permissions ",
                            "<turn_aborted>",
                            "<collaboration_mode>",
                        ]
                        .iter()
                        .any(|tag| text.trim_start().starts_with(*tag))
                })
                .collect::<Vec<_>>()
                .join("\n");
            (role, text)
        }
    };
    let role = match role {
        "user" => Role::User,
        "assistant" => Role::Assistant,
        _ => return None,
    };
    (!text.trim().is_empty()).then_some((role, text))
}

fn excerpt(text: &str, at: usize) -> String {
    let start = text[..at]
        .char_indices()
        .rev()
        .nth(47)
        .map_or(0, |(pos, _)| pos);
    let slice = &text[start..];
    let end = slice
        .char_indices()
        .nth(180)
        .map_or(slice.len(), |(pos, _)| pos);
    let mut snippet = slice[..end]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if start > 0 {
        snippet.insert(0, '…');
    }
    if end < slice.len() {
        snippet.push('…');
    }
    snippet
}

fn fingerprint(bytes: &[u8]) -> u64 {
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    hash.finish()
}

// A new turn may have been appended. Only require the selected record itself
// to still match, including its role and all text outside the preview.
fn read_message(hit: &Hit) -> io::Result<String> {
    let mut file = hit.source.open()?;
    file.seek(SeekFrom::Start(hit.offset))?;
    let mut bytes = vec![0; hit.length];
    file.read_exact(&mut bytes)?;
    if fingerprint(&bytes) == hit.fingerprint
        && let Ok(row) = serde_json::from_slice(&bytes)
        && let Some((_, text)) = message(hit.source.agent, &row)
    {
        return Ok(text);
    }
    Err(io::Error::other(
        "Conversation changed. Search again to read the latest message.",
    ))
}

const RECORD_LIMIT: usize = 8 * 1024 * 1024;

// Read backward for prompt access to recent turns in large, active sessions.
// Drop oversized rows (e.g. embedded screenshots) and resume at the next
// delimiter. No offsets for unrelated rows need to be retained.
fn visit_recent(
    file: &mut fs::File,
    mut offset: u64,
    buffer: &mut [u8],
    cancelled: &AtomicBool,
    mut visit: impl FnMut(u64, Option<&[u8]>) -> bool,
) -> io::Result<bool> {
    let mut tail = Vec::new();
    let mut oversized = false;
    while offset > 0 {
        if cancelled.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let n = offset.min(buffer.len() as u64) as usize;
        offset -= n as u64;
        file.seek(SeekFrom::Start(offset))?;
        file.read_exact(&mut buffer[..n])?;
        let mut end = n;
        loop {
            let start = buffer[..end]
                .iter()
                .rposition(|b| *b == b'\n')
                .map_or(0, |p| p + 1);
            let block = &buffer[start..end];
            oversized |= block.len() + tail.len() > RECORD_LIMIT;
            if start == 0 && offset > 0 {
                if !oversized {
                    tail.extend(block.iter().rev().copied());
                }
                break;
            }
            if oversized || !tail.is_empty() || !block.is_empty() {
                let row = if oversized {
                    None
                } else if tail.is_empty() {
                    Some(block)
                } else {
                    tail.extend(block.iter().rev().copied());
                    tail.reverse();
                    Some(tail.as_slice())
                };
                if cancelled.load(Ordering::Relaxed) || !visit(offset + start as u64, row) {
                    return Ok(false);
                }
            }
            oversized = false;
            tail.clear();
            if start == 0 {
                break;
            }
            end = start - 1;
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
