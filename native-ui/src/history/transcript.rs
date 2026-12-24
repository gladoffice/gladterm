//! The conversation of one Chat. A session saved on this computer is found by
//! its exact ID, never by its folder or age. Any other Chat, such as one over
//! ACP or SSH, offers the messages it holds.
use super::*;
use crate::chat::Harness;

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
    pub native: Option<Harness>,
    pub agent: String,
    pub session: String,
    pub messages: Vec<Message>,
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

impl Transcript {
    pub fn find(held: Held) -> Self {
        let (claude, codex) = homes();
        Self::find_in(held, claude.as_deref(), codex.as_deref())
    }

    pub(super) fn find_in(held: Held, claude: Option<&Path>, codex: Option<&Path>) -> Self {
        let id = &held.session;
        let saved = match held.native {
            _ if id.is_empty() => None,
            Some(Harness::Claude) => saved(claude, None, |source| {
                source.file.file_stem().is_some_and(|name| name == &**id)
            }),
            Some(Harness::Codex) => saved(None, codex, |source| {
                let name = source.file.file_stem().and_then(|name| name.to_str());
                name.is_some_and(|name| name.ends_with(id))
                    && source
                        .open()
                        .and_then(|mut file| codex_header(&mut file))
                        .is_ok_and(|header| header["id"] == **id)
            }),
            None => None,
        };
        saved.map_or_else(|| Self::Held(held.into()), Self::Saved)
    }

    /// List every matching line, newest first. An empty query lists them all.
    pub fn search(
        &self,
        query: &Query,
        cancelled: &AtomicBool,
        emit: impl FnMut(Hit) -> bool,
    ) -> Result<Report, regex::Error> {
        let folder = index_folder(query);
        let mut report = self.search_with(query, folder.clone(), cancelled, emit)?;
        if let Some(folder) = folder {
            index::build_later(folder, std::mem::take(&mut report.unindexed));
        }
        Ok(report)
    }

    pub(super) fn search_with(
        &self,
        query: &Query,
        index: Option<PathBuf>,
        cancelled: &AtomicBool,
        mut emit: impl FnMut(Hit) -> bool,
    ) -> Result<Report, regex::Error> {
        let target = Target::text(query, None, true)?;
        let mut report = Report::default();
        match self {
            Self::Saved(source) => {
                let index = index.and_then(Index::open);
                let mut buffer = vec![0; 64 * 1024];
                let found = scan(
                    source,
                    index.as_ref(),
                    &mut buffer,
                    &target,
                    cancelled,
                    &mut report,
                    &mut emit,
                );
                report.skipped += usize::from(found.is_err());
            }
            Self::Held(held) => {
                for (index, message) in held.messages.iter().enumerate().rev() {
                    let more = target.excerpts(&message.text).into_iter().all(|excerpt| {
                        emit(Hit {
                            agent: held.agent.clone().into(),
                            role: message.role(),
                            session: held.session.clone(),
                            timestamp: message.timestamp(),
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
        Ok(report)
    }
}

/// Opening the search with an empty query must not create an index.
pub(super) fn index_folder(query: &Query) -> Option<PathBuf> {
    (!query.text.is_empty()).then(index::folder).flatten()
}

fn saved(
    claude: Option<&Path>,
    codex: Option<&Path>,
    matches: impl FnMut(&Source) -> bool,
) -> Option<Source> {
    let cancelled = AtomicBool::new(false);
    sources(claude, codex, &cancelled, &mut Report::default())
        .into_iter()
        .find(matches)
}
