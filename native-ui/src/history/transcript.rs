//! The conversation of one Chat. A session saved on this computer is found by
//! its exact ID, never by its folder or age. Any other Chat, such as one over
//! ACP or SSH, offers the messages it holds.
use super::*;
use crate::worker::profile::Detector;

#[derive(Debug)]
pub struct Message {
    /// The number of a prompt in its session. Replies have none.
    pub prompt: Option<usize>,
    /// Empty for a prompt whose text Chat does not know.
    pub text: String,
    /// Known only for messages that arrived while Chat was open.
    pub time: Option<jiff::Timestamp>,
}

#[derive(Debug, Default)]
pub struct Held {
    /// The CLI that saves this session itself.
    pub native: Option<Agent>,
    pub agent: String,
    /// How Chat recognizes the agent. It also decides on the logo.
    pub detector: Option<Detector>,
    pub session: String,
    /// Where a plain program keeps it, if it names another folder than usual.
    pub home: Option<PathBuf>,
    /// The view of OpenCode that has these messages.
    pub view: usize,
    pub messages: Vec<Message>,
}

/// The saved conversation that a plain program shows.
#[derive(Clone, Debug)]
pub struct Shown {
    pub agent: Agent,
    pub id: String,
    pub home: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub enum Transcript {
    Saved(Source),
    Held(Arc<Held>),
}

impl Message {
    pub(super) fn role(&self) -> Role {
        if self.prompt.is_some() {
            Role::User
        } else {
            Role::Assistant
        }
    }

    pub(super) fn timestamp(&self) -> String {
        self.time.map_or_else(String::new, |time| time.to_string())
    }
}

impl Hit {
    pub fn detector(&self) -> Option<Detector> {
        match &self.transcript {
            Transcript::Saved(source) => Some(source.agent.detector()),
            Transcript::Held(held) => held.detector.clone(),
        }
    }
}

impl Held {
    /// Name the saved conversation that these messages belong to. A plain
    /// program tells it, and the helper of an ACP agent notes its only one.
    pub fn identify(&mut self, saved: Option<Shown>, events: Option<PathBuf>) {
        if let Some(shown) = saved {
            self.native = Some(shown.agent);
            self.session = shown.id;
            self.home = shown.home;
        } else if self.native.is_some()
            && self.session.is_empty()
            && let Some(id) = events
                .and_then(|events| gladterm_control::Note::read(&events))
                .and_then(|note| note.id)
        {
            self.session = id;
        }
    }
}

/// The file in which a running Codex saves this conversation. Its ID begins with
/// the time when it was made, and the file is in the folder of that day.
pub fn codex_log(id: &str) -> Option<PathBuf> {
    codex_log_in(&Homes::new().codex?.join("sessions"), id)
}

pub(super) fn codex_log_in(sessions: &Path, id: &str) -> Option<PathBuf> {
    let digits = id.replace('-', "");
    if digits.as_bytes().get(12) != Some(&b'7') {
        return None;
    }
    let millis = i64::from_str_radix(digits.get(..12)?, 16).ok()?;
    let made = Timestamp::from_millisecond(millis).ok()?;
    let name = format!("-{id}.jsonl");
    // Codex can use another time zone than this window.
    [0, -24, 24].into_iter().find_map(|hours| {
        let day = made
            .checked_add(jiff::SignedDuration::from_hours(hours))
            .ok()?;
        let entries = fs::read_dir(sessions.join(day.strftime("%Y/%m/%d").to_string())).ok()?;
        entries.flatten().map(|entry| entry.path()).find(|path| {
            let file = path.file_name().and_then(|file| file.to_str());
            file.is_some_and(|file| file.starts_with("rollout-") && file.ends_with(&name))
        })
    })
}

impl Transcript {
    pub fn find(held: Held) -> Self {
        Self::find_in(held, Homes::new())
    }

    pub(super) fn find_in(held: Held, mut homes: Homes) -> Self {
        if held.native == Some(Agent::Claude) && held.home.is_some() {
            homes.claude.clone_from(&held.home);
        }
        let id = held.session.as_str();
        let agent = held.native.filter(|_| !id.is_empty());
        let saved = agent.and_then(|agent| {
            let never = AtomicBool::new(false);
            sources(&homes.only(agent), &never, &mut Report::default())
                .into_iter()
                .find(|source| match agent {
                    Agent::Codex => {
                        source.name().ends_with(id)
                            && source
                                .open()
                                .and_then(|mut log| codex_header(&mut log))
                                .is_ok_and(|header| header["id"] == id)
                    }
                    _ => source.name() == id,
                })
        });
        saved.map_or_else(|| Self::Held(held.into()), Self::Saved)
    }

    /// List every matching line, newest first. An empty query lists them all.
    /// The filter only looks at the sender and the time.
    pub fn search(
        &self,
        query: &Query,
        limit: usize,
        cancelled: &AtomicBool,
        emit: impl FnMut(Hit) -> bool,
    ) -> Result<Report, regex::Error> {
        let folder = index_folder(query);
        let stops = index::stops();
        let mut report = self.search_with(query, limit, folder.clone(), cancelled, emit)?;
        if let Some(folder) = folder {
            index::build_later(folder, std::mem::take(&mut report.unindexed), stops);
        }
        Ok(report)
    }

    pub(super) fn search_with(
        &self,
        query: &Query,
        limit: usize,
        index: Option<PathBuf>,
        cancelled: &AtomicBool,
        mut emit: impl FnMut(Hit) -> bool,
    ) -> Result<Report, regex::Error> {
        let target = Target::text(query, None, true)?;
        let mut report = Report::default();
        let mut newest = Newest::new(limit);
        // One session is in order, so the first line too many ends the search.
        let mut emit = |hit: Hit| newest.admit(hit.time) && emit(hit);
        match self {
            Self::Saved(source) => {
                let index = index.and_then(Index::open);
                let found = scan(
                    source,
                    index.as_ref(),
                    &mut Scratch::default(),
                    &target,
                    cancelled,
                    &mut report,
                    &mut emit,
                );
                if let Err(error) = found {
                    report.failed(&error);
                }
            }
            Self::Held(held) => {
                let filter = &query.filter;
                // Chat does not know when the messages before it opened were
                // sent. Only a newer message can tell that they are older.
                let mut last = Timestamp::MAX;
                for (index, message) in held.messages.iter().enumerate().rev() {
                    last = message.time.unwrap_or(last);
                    if !filter.takes(message.role())
                        || filter.since.is_some_and(|since| last < since)
                    {
                        continue;
                    }
                    let more = target.excerpts(&message.text).into_iter().all(|excerpt| {
                        emit(Hit {
                            agent: held.agent.clone().into(),
                            role: message.role(),
                            session: held.session.clone(),
                            timestamp: message.timestamp(),
                            time: last,
                            cwd: None,
                            excerpt,
                            transcript: self.clone(),
                            at: index as u64,
                            length: 0,
                            fingerprint: 0,
                        })
                    });
                    if !more || cancelled.load(Ordering::Relaxed) {
                        break;
                    }
                }
            }
        }
        report.limited = newest.limited;
        Ok(report)
    }
}

/// Opening the search with an empty query must not create an index.
pub(super) fn index_folder(query: &Query) -> Option<PathBuf> {
    (!query.text.is_empty()).then(index::folder).flatten()
}
