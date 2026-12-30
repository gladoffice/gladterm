//! Which transcripts and messages a search leaves out, and which results it
//! keeps when there are too many.
use super::{Agent, Role, Source, codex_header};
use jiff::{Timestamp, ToSpan, Zoned};
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, cmp::Reverse, collections::BinaryHeap};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Period {
    #[default]
    Any,
    Today,
    Week,
    Month,
    Year,
}

impl Period {
    pub const ALL: [Self; 5] = [Self::Any, Self::Today, Self::Week, Self::Month, Self::Year];

    /// When it began in the user's time zone.
    pub fn start(self, now: &Zoned) -> Option<Timestamp> {
        let span = match self {
            Self::Any => return None,
            Self::Today => return now.start_of_day().ok().map(|day| day.timestamp()),
            Self::Week => 7.days(),
            Self::Month => 30.days(),
            Self::Year => 1.year(),
        };
        now.checked_sub(span).ok().map(|start| start.timestamp())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Filter {
    pub agent: Option<Agent>,
    pub role: Option<Role>,
    pub since: Option<Timestamp>,
    /// A session ID or its beginning. Empty for all sessions.
    pub session: String,
}

impl Filter {
    pub fn session(&self) -> Option<&str> {
        Some(self.session.trim()).filter(|id| !id.is_empty())
    }

    /// Whether this transcript can have a result. Only a Codex file with an
    /// unusual name is opened for it.
    pub(super) fn includes(&self, source: &Source) -> bool {
        self.agent.is_none_or(|agent| agent == source.agent)
            && self.since.is_none_or(|since| source.changed() >= since)
            && self.session().is_none_or(|start| {
                source.session().is_some_and(|id| {
                    let id = id.get(..start.len());
                    id.is_some_and(|id| id.eq_ignore_ascii_case(start))
                })
            })
    }

    pub(super) fn takes(&self, role: Role) -> bool {
        self.role.is_none_or(|wanted| wanted == role)
    }
}

impl Source {
    /// No message in the file is newer.
    pub(super) fn changed(&self) -> Timestamp {
        Timestamp::try_from(self.modified).unwrap_or_default()
    }

    /// The ID that resumes this session.
    pub(super) fn session(&self) -> Option<Cow<'_, str>> {
        let name = self.name();
        match self.agent {
            // Codex puts the date in front of the ID.
            Agent::Codex => match name.len().checked_sub(36).and_then(|at| name.get(at..)) {
                Some(id) if is_uuid(id) => Some(id.to_owned().into()),
                _ => {
                    let header = codex_header(&mut self.open().ok()?).ok()?;
                    Some(header["id"].as_str()?.to_owned().into())
                }
            },
            _ => Some(name),
        }
    }

    /// The part of its path that has the ID.
    pub(super) fn name(&self) -> Cow<'_, str> {
        let part = match self.agent {
            Agent::Claude | Agent::Codex => self.file.file_stem(),
            Agent::OpenCode => Some(self.file.as_os_str()),
            Agent::Antigravity => self.file.iter().next(),
        };
        let name = part.unwrap_or_default().to_string_lossy();
        match name.strip_suffix(".jsonl") {
            Some(name) if self.packed() => name.to_owned().into(),
            _ => name,
        }
    }
}

fn is_uuid(text: &str) -> bool {
    text.bytes().enumerate().all(|(i, b)| match i {
        8 | 13 | 18 | 23 => b == b'-',
        _ => b.is_ascii_hexdigit(),
    })
}

/// The newest results up to a limit. Sessions overlap in time, so a later
/// result can take the place of an earlier one.
pub(super) struct Newest {
    limit: usize,
    times: BinaryHeap<Reverse<Timestamp>>,
    /// Something was left out.
    pub limited: bool,
}

impl Newest {
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            times: BinaryHeap::new(),
            limited: false,
        }
    }

    pub fn admit(&mut self, time: Timestamp) -> bool {
        self.times.push(Reverse(time));
        if self.times.len() <= self.limit {
            return true;
        }
        self.limited = true;
        self.times
            .pop()
            .is_some_and(|Reverse(oldest)| oldest < time)
    }

    /// Whether nothing up to this time can be admitted anymore.
    pub fn closed(&self, time: Timestamp) -> bool {
        self.limited
            && self
                .times
                .peek()
                .is_none_or(|Reverse(oldest)| time <= *oldest)
    }
}

/// Sort results as they arrive and keep the newest ones. Those of the same
/// time stay in the order of the search.
pub fn newest_first<T, K: Ord>(rows: &mut Vec<T>, keep: usize, time: impl Fn(&T) -> K) {
    rows.sort_by_key(|row| Reverse(time(row)));
    rows.truncate(keep);
}
