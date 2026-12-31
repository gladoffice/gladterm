//! Find a message again by its conversation and position, for the command line.
use super::*;

impl Hit {
    /// The program that saved it, or None for the messages of a Chat.
    pub fn saved_by(&self) -> Option<Agent> {
        match &self.transcript {
            Transcript::Saved(source) => Some(source.agent),
            Transcript::Held(_) => None,
        }
    }

    /// Where the message is in its conversation, for `locate`.
    pub fn at(&self) -> u64 {
        self.at
    }
}

/// The message at a position, or the last one of the conversation.
pub fn locate(session: &str, at: Option<u64>) -> io::Result<Hit> {
    let source = Agent::ALL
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
        let row = gladterm_control::json::parse::<Value>(bytes).ok()?;
        let (role, text) = message(source.agent, &row)?;
        let timestamp = timestamp(source.agent, &row);
        let folder = source.folders().first();
        Some(Hit {
            agent: source.agent.title().into(),
            role,
            session: session.to_owned(),
            time: timestamp.parse().unwrap_or_else(|_| source.changed()),
            timestamp,
            cwd: folder
                .cloned()
                .or_else(|| row["cwd"].as_str().map(PathBuf::from)),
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
    let mut log = source.open()?;
    let mut found = None;
    if let Some(at) = at {
        found = hit(at, &log.record(at, None)?);
    } else {
        let all = 0..log.end()?;
        let running = AtomicBool::new(false);
        log.recent(all, &mut Scratch::default(), &running, |at, bytes| {
            found = bytes.and_then(|bytes| hit(at, bytes));
            found.is_none()
        })?;
    }
    found.ok_or_else(|| {
        let error = "No message is at this position. Search again.";
        io::Error::new(io::ErrorKind::NotFound, error)
    })
}
