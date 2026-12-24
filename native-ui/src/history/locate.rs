//! Find a message again by its conversation and position, for the command line.
use super::*;
use crate::chat::Harness;

impl Hit {
    /// Where the message is in its conversation, for `locate`.
    pub fn at(&self) -> u64 {
        self.at
    }
}

/// The message at a position, or the last one of the conversation.
pub fn locate(session: &str, at: Option<u64>) -> io::Result<Hit> {
    let source = [Harness::Claude, Harness::Codex]
        .into_iter()
        .find_map(|native| {
            let held = Held {
                native: Some(native),
                session: session.into(),
                ..Held::default()
            };
            match Transcript::find(held) {
                Transcript::Saved(source) => Some(source),
                Transcript::Held(_) => None,
            }
        })
        .ok_or_else(|| {
            let error = format!("No saved conversation has the ID {session}.");
            io::Error::new(io::ErrorKind::NotFound, error)
        })?;
    read(&source, session, at)
}

pub(super) fn read(source: &Source, session: &str, at: Option<u64>) -> io::Result<Hit> {
    let hit = |at, bytes: &[u8]| {
        let row = serde_json::from_slice::<Value>(bytes).ok()?;
        let (role, text) = message(source.agent, &row)?;
        Some(Hit {
            agent: match source.agent {
                Agent::Claude => "Claude Code".into(),
                Agent::Codex => "Codex".into(),
            },
            role,
            session: session.to_owned(),
            timestamp: row["timestamp"].as_str().unwrap_or_default().to_owned(),
            cwd: row["cwd"].as_str().map(PathBuf::from),
            excerpt: Excerpt {
                text: excerpt(&text, 0),
                matched: None,
                line: None,
            },
            transcript: Transcript::Saved(source.clone()),
            at,
            length: bytes.len(),
            fingerprint: fingerprint(bytes),
        })
    };
    let mut file = source.open()?;
    let mut found = None;
    if let Some(at) = at {
        let mut line = Vec::new();
        file.seek(SeekFrom::Start(at))?;
        BufReader::new(file.take(RECORD_LIMIT as u64)).read_until(b'\n', &mut line)?;
        found = hit(at, line.strip_suffix(b"\n").unwrap_or(&line));
    } else {
        let end = file.metadata()?.len();
        let mut buffer = vec![0; 64 * 1024];
        let running = AtomicBool::new(false);
        visit_recent(&mut file, 0..end, &mut buffer, &running, |at, bytes| {
            found = bytes.and_then(|bytes| hit(at, bytes));
            found.is_none()
        })?;
    }
    found.ok_or_else(|| {
        let error = "No message is at this position. Search again.";
        io::Error::new(io::ErrorKind::NotFound, error)
    })
}
