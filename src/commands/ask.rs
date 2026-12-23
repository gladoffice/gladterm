//! Questions to the user. The service writes them down and keeps the answers.
//! Only a window can show one.
use gladterm_control::{
    commands::Call,
    permission::{Caller, Level, Question, Reply},
};
use serde::Deserialize;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    io,
    time::{Duration, Instant},
};
use tokio::net::UnixStream;

/// Longer than a window waits for the user.
const KEEP: Duration = Duration::from_secs(300);

/// A permitted program starts at once.
const START: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct Questions {
    last: Cell<u64>,
    open: RefCell<Vec<(u64, Instant, Question)>>,
    /// Allowed once, for the command that comes again.
    once: RefCell<Vec<(Instant, Question)>>,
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
    pub fn open(&self, question: Question) -> u64 {
        let number = self.last.get() + 1;
        self.last.set(number);
        let mut open = self.open.borrow_mut();
        open.retain(|(_, since, _)| since.elapsed() < KEEP);
        open.push((number, Instant::now(), question));
        number
    }

    pub fn get(&self, number: u64) -> io::Result<Question> {
        self.open
            .borrow()
            .iter()
            .find(|(id, ..)| *id == number)
            .map(|(.., question)| question.clone())
            .ok_or_else(|| io::Error::other("This question has expired."))
    }

    pub fn answer(&self, number: u64, reply: Reply) -> io::Result<()> {
        let question = self.get(number)?;
        self.open.borrow_mut().retain(|(id, ..)| *id != number);
        if reply == Reply::Session && question.level.can_last() {
            let grant = (question.caller, question.level);
            let mut lasting = self.lasting.borrow_mut();
            if !lasting.contains(&grant) {
                lasting.push(grant);
            }
        } else {
            self.keep(vec![question]);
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

    /// Forget the answers for this calling session or for all of them.
    pub fn revoke(&self, session: Option<u64>) {
        self.lasting
            .borrow_mut()
            .retain(|(caller, _)| session.is_some() && caller.session != session);
    }

    /// An agent may write to a terminal or start a program.
    pub fn drives(&self, caller: &Caller, session: Option<u64>, call: &Call) {
        let Some(agent) = &caller.agent else {
            return;
        };
        if let Some(session) = session {
            if caller.session != Some(session) {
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
            since.elapsed() < START && !argv.is_empty() && words.ends_with(argv)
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

    /// Take the single permissions for this command.
    pub fn approved(&self, call: &Call) -> Vec<Question> {
        let mut once = self.once.borrow_mut();
        once.retain(|(since, _)| since.elapsed() < KEEP);
        once.extract_if(.., |(_, question)| question.call == *call)
            .map(|(_, question)| question)
            .collect()
    }

    pub fn keep(&self, approved: Vec<Question>) {
        let now = Instant::now();
        self.once
            .borrow_mut()
            .extend(approved.into_iter().map(|question| (now, question)));
    }
}

/// Whether a desktop window sent this request, not a script in a terminal.
/// Another program can still pretend, see `permission`.
pub fn from_window(peer: &UnixStream) -> bool {
    let program = peer
        .peer_cred()
        .ok()
        .and_then(|peer| peer.pid()?.try_into().ok())
        .and_then(crate::process::executable);
    // After an update the kernel appends " (deleted)".
    program
        .as_deref()
        .and_then(|path| path.file_name()?.to_str())
        .is_some_and(|name| name.starts_with("gladterm-ui"))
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

    #[test]
    fn an_answer_for_once_serves_one_command() {
        let questions = Questions::default();
        let asked = question(1, Level::Input);
        let number = questions.open(asked.clone());
        assert_eq!(questions.get(number).unwrap(), asked);
        questions.answer(number, Reply::Once).unwrap();
        assert!(questions.answer(number, Reply::Once).is_err());
        assert!(questions.granted(&asked.caller).is_empty());
        let mut other = asked.call.clone();
        other.focus = true;
        assert!(questions.approved(&other).is_empty());
        assert_eq!(
            questions.approved(&asked.call),
            std::slice::from_ref(&asked)
        );
        assert!(questions.approved(&asked.call).is_empty());
    }

    #[test]
    fn terminals_that_an_agent_uses_count_as_the_agent() {
        let questions = Questions::default();
        let mut asked = question(1, Level::Input);
        questions.drives(&asked.caller, Some(1), &asked.call);
        assert_eq!(questions.driver(1), None, "its own terminal");
        questions.drives(&asked.caller, Some(2), &asked.call);
        assert_eq!(questions.driver(2).as_deref(), Some("claude"));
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
    }

    #[test]
    fn an_answer_for_a_session_belongs_to_its_agent_and_level() {
        let questions = Questions::default();
        let asked = question(1, Level::Read);
        let number = questions.open(asked.clone());
        questions.answer(number, Reply::Session).unwrap();
        assert_eq!(questions.granted(&asked.caller), [Level::Read]);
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
        let number = questions.open(manage.clone());
        questions.answer(number, Reply::Session).unwrap();
        assert_eq!(questions.granted(&manage.caller), [Level::Read]);
        assert_eq!(questions.approved(&manage.call), [manage]);
        questions.revoke(Some(2));
        assert_eq!(questions.granted(&asked.caller), [Level::Read]);
        questions.revoke(None);
        assert!(questions.granted(&asked.caller).is_empty());
    }
}
