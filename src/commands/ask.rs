//! Questions to the user. The service writes them down and keeps the answers.
//! Only a window can show one.
use crate::{
    local_socket::{UnixStream, peer_pid},
    session::Receiver,
};
use gladterm_control::{
    commands::{Call, permission::SessionPermission},
    permission::{ANSWER_LIMIT, Caller, Level, Question, Reply, WAITING},
};
use serde::Deserialize;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    hash::{BuildHasher, Hasher, RandomState},
    io,
    time::{Duration, Instant},
};

/// An answer for once that no command used ends after this time.
const KEEP: Duration = Duration::from_secs(300);

/// Nobody answers this many. The oldest expire first.
const MOST: usize = 256;

/// A permitted program starts at once.
const START: Duration = Duration::from_secs(20);

/// A question and what the user saw when it came.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub question: Question,
    /// What ran in the terminal of the question.
    pub receiver: Option<Receiver>,
}

impl Asked {
    /// Whether an answer still counts for what runs now. Reading changes nothing.
    pub fn fits(&self, now: &Receiver) -> bool {
        let asked = self.receiver.as_ref();
        self.question.level < Level::Input || asked.is_none_or(|asked| asked.is(now))
    }
}

#[derive(Default)]
pub struct Questions {
    /// The first number is random, so that the window of another service cannot
    /// take a question for one of its own.
    last: Cell<Option<u64>>,
    open: RefCell<Vec<(u64, Instant, Asked)>>,
    /// Allowed once, for the command that comes again.
    once: RefCell<Vec<(Instant, Asked)>>,
    /// Allowed for an agent in a session. A session number is never used again.
    lasting: RefCell<Vec<(Caller, Level)>>,
    /// Terminals that run or received what an agent chose. Commands in them
    /// count as commands of the agent, so that typing `gladterm settings set`
    /// into a shell is no way around a question.
    driven: RefCell<BTreeMap<u64, String>>,
    /// Programs that an agent may start now, before their session exists.
    starting: RefCell<Vec<(Instant, String, Vec<String>)>>,
}

impl Questions {
    pub fn open(&self, asked: Asked) -> u64 {
        self.open_at(asked, Instant::now())
    }

    fn open_at(&self, asked: Asked, now: Instant) -> u64 {
        let number = self.last.get().map_or_else(
            || RandomState::new().build_hasher().finish() >> 12,
            |last| last + 1,
        );
        self.last.set(Some(number));
        let mut open = self.open.borrow_mut();
        // The last question in a full window waits for all the others first.
        open.retain(|(_, since, _)| now.duration_since(*since) < ANSWER_LIMIT * (WAITING + 1));
        if open.len() >= MOST {
            open.remove(0);
        }
        open.push((number, now, asked));
        number
    }

    pub fn get(&self, number: u64) -> io::Result<Asked> {
        self.open
            .borrow()
            .iter()
            .find(|(id, ..)| *id == number)
            .map(|(.., asked)| asked.clone())
            .ok_or_else(|| {
                io::Error::other(
                    "This question has expired or belongs to another GladTerm service.",
                )
            })
    }

    /// Take an open question like this one, for a window of an earlier version.
    /// It says that the user has agreed, but not to which question. So the answer
    /// counts only if all of them fit what runs now. Otherwise none stays open.
    pub fn agreed(&self, question: &Question, now: Option<&Receiver>) -> Option<bool> {
        let mut open = self.open.borrow_mut();
        let first = open.iter().position(|(.., a)| a.question == *question)?;
        let mut alike = open.iter().filter(|(.., a)| a.question == *question);
        let fit = alike.all(|(.., asked)| now.is_none_or(|now| asked.fits(now)));
        if fit {
            open.remove(first);
        } else {
            open.retain(|(.., asked)| asked.question != *question);
        }
        Some(fit)
    }

    pub fn answer(&self, number: u64, reply: Reply) -> io::Result<()> {
        let asked = self.get(number)?;
        let question = &asked.question;
        self.open.borrow_mut().retain(|(id, ..)| *id != number);
        // A plugin has no session, so its lasting answers are only in the settings.
        if reply == Reply::Session && question.can_last() && question.caller.session.is_some() {
            let grant = (question.caller.clone(), question.level);
            let mut lasting = self.lasting.borrow_mut();
            if !lasting.contains(&grant) {
                lasting.push(grant);
            }
        } else {
            self.keep(vec![asked]);
        }
        Ok(())
    }

    pub fn granted(&self, caller: &Caller) -> Vec<Level> {
        self.lasting
            .borrow()
            .iter()
            .filter(|(allowed, _)| allowed == caller)
            .map(|(_, level)| *level)
            .collect()
    }

    /// All answers that last for a session, so that the user can find them.
    pub fn sessions(&self) -> Vec<SessionPermission> {
        self.lasting
            .borrow()
            .iter()
            .filter_map(|(caller, level)| {
                Some(SessionPermission {
                    session: caller.session?,
                    agent: caller.agent.clone()?,
                    level: *level,
                })
            })
            .collect()
    }

    /// Forget the answers for this calling session or for all of them.
    pub fn revoke(&self, session: Option<u64>) {
        self.lasting
            .borrow_mut()
            .retain(|(caller, _)| session.is_some() && caller.session != session);
    }

    /// A closed session never comes back.
    pub fn forget(&self, session: u64) {
        self.revoke(Some(session));
        self.driven.borrow_mut().remove(&session);
    }

    /// An agent writes to a terminal or may start a program.
    pub fn drives(&self, caller: &Caller, session: Option<u64>, call: &Call) {
        let Some(agent) = &caller.agent else {
            return;
        };
        if let Some(session) = session {
            // Copying the selection writes nothing to the terminal, and only
            // the user sends a draft.
            let writes = !matches!(&*call.command, "terminal copy" | "agent draft");
            if caller.session != Some(session) && writes {
                self.driven.borrow_mut().insert(session, agent.clone());
            }
            return;
        }
        let mut starting = self.starting.borrow_mut();
        starting.retain(|(since, ..)| since.elapsed() < START);
        for argument in call.args.values() {
            if let Ok(words) = Vec::<String>::deserialize(argument)
                && !words.is_empty()
            {
                starting.retain(|(_, _, known)| *known != words);
                starting.push((Instant::now(), agent.clone(), words));
            }
        }
    }

    /// The agent that starts this program.
    pub fn starter(&self, argv: &[String]) -> Option<String> {
        let mut starting = self.starting.borrow_mut();
        let at = starting.iter().position(|(since, _, words)| {
            // The launcher takes options before the program. A window puts
            // `env` and the variables of --env before it.
            let same = words.ends_with(argv)
                || argv.split_first().is_some_and(|(first, rest)| {
                    first == "/usr/bin/env" && (rest.starts_with(words) || rest.ends_with(words))
                });
            since.elapsed() < START && !argv.is_empty() && same
        })?;
        Some(starting.remove(at).1)
    }

    pub fn started(&self, session: u64, agent: Option<String>) {
        if let Some(agent) = agent {
            self.driven.borrow_mut().insert(session, agent);
        }
    }

    pub fn driver(&self, session: u64) -> Option<String> {
        self.driven.borrow().get(&session).cloned()
    }

    /// Take the single permissions for this command. Of several equal ones, take
    /// only one. The others are for the same command that runs once more.
    pub fn approved(&self, call: &Call) -> Vec<Asked> {
        let mut once = self.once.borrow_mut();
        once.retain(|(since, _)| since.elapsed() < KEEP);
        let mut taken = Vec::new();
        once.retain(|(_, asked)| {
            let take = asked.question.call == *call && !taken.contains(asked);
            if take {
                taken.push(asked.clone());
            }
            !take
        });
        taken
    }

    pub fn keep(&self, approved: Vec<Asked>) {
        let now = Instant::now();
        self.once
            .borrow_mut()
            .extend(approved.into_iter().map(|asked| (now, asked)));
    }
}

/// Whether a desktop window sent this request, not a script in a terminal.
/// Another program can still pretend, see `permission`.
pub fn from_window(peer: &UnixStream) -> bool {
    peer_pid(peer).is_ok_and(crate::process::is_window)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(session: u64, level: Level) -> Question {
        Question {
            caller: Caller {
                session: Some(session),
                agent: Some("claude".into()),
            },
            call: Call::new(gladterm_control::commands::find("terminal list").unwrap()),
            level,
            session: Some(9),
        }
    }

    fn asked(question: &Question) -> Asked {
        Asked {
            question: question.clone(),
            receiver: Some(Receiver::default()),
        }
    }

    #[test]
    fn an_answer_for_once_serves_one_command() {
        let questions = Questions::default();
        let asked = question(1, Level::Input);
        let number = questions.open(self::asked(&asked));
        assert_eq!(questions.get(number).unwrap(), self::asked(&asked));
        questions.answer(number, Reply::Once).unwrap();
        assert!(questions.answer(number, Reply::Once).is_err());
        assert!(questions.granted(&asked.caller).is_empty());
        let mut other = asked.call.clone();
        other.focus = true;
        assert!(questions.approved(&other).is_empty());
        assert_eq!(questions.approved(&asked.call), [self::asked(&asked)]);
        assert!(questions.approved(&asked.call).is_empty());
        // Two equal commands at the same time have an answer each.
        for _ in 0..2 {
            let number = questions.open(self::asked(&asked));
            questions.answer(number, Reply::Once).unwrap();
        }
        assert_eq!(questions.approved(&asked.call).len(), 1);
        assert_eq!(questions.approved(&asked.call).len(), 1);
        assert!(questions.approved(&asked.call).is_empty());
    }

    #[test]
    fn a_question_stays_open_until_its_turn_ends() {
        let questions = Questions::default();
        let asked = asked(&question(1, Level::Input));
        let start = Instant::now();
        let number = questions.open_at(asked.clone(), start);
        let open_after = |time| {
            questions.open_at(asked.clone(), start + time);
            questions.get(number).is_ok()
        };
        assert!(open_after(ANSWER_LIMIT * WAITING));
        assert!(!open_after(ANSWER_LIMIT * (WAITING + 1)));
    }

    #[test]
    fn terminals_that_an_agent_uses_count_as_the_agent() {
        let questions = Questions::default();
        let mut asked = question(1, Level::Input);
        questions.drives(&asked.caller, Some(1), &asked.call);
        assert_eq!(questions.driver(1), None, "its own terminal");
        questions.drives(&asked.caller, Some(2), &asked.call);
        assert_eq!(questions.driver(2).as_deref(), Some("claude"));
        let copy = Call::new(gladterm_control::commands::find("terminal copy").unwrap());
        questions.drives(&asked.caller, Some(5), &copy);
        assert_eq!(questions.driver(5), None, "only read");
        let draft = Call {
            command: "agent draft".into(),
            ..copy
        };
        questions.drives(&asked.caller, Some(5), &draft);
        assert_eq!(questions.driver(5), None, "only the user sends it");
        questions.drives(&Caller::default(), Some(3), &asked.call);
        assert_eq!(questions.driver(3), None, "a person");

        let words = |line: &str| line.split(' ').map(String::from).collect::<Vec<_>>();
        asked
            .call
            .args
            .insert("argv".into(), words("--cd / sh -c x").into());
        questions.drives(&asked.caller, None, &asked.call);
        assert_eq!(questions.starter(&[]), None);
        assert_eq!(questions.starter(&words("bash")), None);
        questions.started(4, questions.starter(&words("sh -c x")));
        assert_eq!(questions.driver(4).as_deref(), Some("claude"));
        assert_eq!(questions.starter(&words("sh -c x")), None, "only once");

        // Variables alone can make a shell run something.
        asked.call.args = [("env".to_owned(), words("A=1").into())]
            .into_iter()
            .collect();
        questions.drives(&asked.caller, None, &asked.call);
        let started = questions.starter(&words("/usr/bin/env A=1 bash"));
        assert_eq!(started.as_deref(), Some("claude"));
        asked.call.args = [("argv".to_owned(), words("make x").into())]
            .into_iter()
            .collect();
        questions.drives(&asked.caller, None, &asked.call);
        let started = questions.starter(&words("/usr/bin/env A=1 make x"));
        assert_eq!(started.as_deref(), Some("claude"));
    }

    #[test]
    fn an_answer_for_a_session_belongs_to_its_agent_and_level() {
        let questions = Questions::default();
        let asked = question(1, Level::Read);
        let number = questions.open(self::asked(&asked));
        questions.answer(number, Reply::Session).unwrap();
        assert_eq!(questions.granted(&asked.caller), [Level::Read]);
        let sessions = questions.sessions();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].session, 1);
        assert_eq!(sessions[0].agent, "claude");
        assert_eq!(sessions[0].level, Level::Read);
        assert!(
            questions
                .granted(&question(2, Level::Read).caller)
                .is_empty()
        );
        let codex = Caller {
            agent: Some("codex".into()),
            ..asked.caller.clone()
        };
        assert!(questions.granted(&codex).is_empty());
        // Managing never lasts.
        let manage = question(1, Level::Manage);
        let number = questions.open(self::asked(&manage));
        questions.answer(number, Reply::Session).unwrap();
        assert_eq!(questions.granted(&manage.caller), [Level::Read]);
        assert_eq!(questions.approved(&manage.call), [self::asked(&manage)]);
        questions.revoke(Some(2));
        assert_eq!(questions.granted(&asked.caller), [Level::Read]);
        questions.forget(2);
        assert_eq!(questions.granted(&asked.caller), [Level::Read]);
        questions.forget(1);
        assert!(questions.granted(&asked.caller).is_empty());
        questions
            .answer(questions.open(self::asked(&asked)), Reply::Session)
            .unwrap();
        questions.revoke(None);
        assert!(questions.granted(&asked.caller).is_empty());
        assert!(questions.sessions().is_empty());
    }
}
