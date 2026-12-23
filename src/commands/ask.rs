//! Questions to the user. The service writes them down and keeps the answers.
//! Only a window can show one.
use gladterm_control::{
    commands::Call,
    permission::{Caller, Level, Question, Reply},
};
use std::{
    cell::{Cell, RefCell},
    io,
    time::{Duration, Instant},
};
use tokio::net::UnixStream;

/// Longer than a window waits for the user.
const KEEP: Duration = Duration::from_secs(300);

#[derive(Default)]
pub struct Questions {
    last: Cell<u64>,
    open: RefCell<Vec<(u64, Instant, Question)>>,
    /// Allowed once, for the command that comes again.
    once: RefCell<Vec<(Instant, Question)>>,
    /// Allowed for an agent in a session. A session number is never used again.
    lasting: RefCell<Vec<(Caller, Level)>>,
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
            ..asked.caller
        };
        assert!(questions.granted(&codex).is_empty());
        // Managing never lasts.
        let manage = question(1, Level::Manage);
        let number = questions.open(manage.clone());
        questions.answer(number, Reply::Session).unwrap();
        assert_eq!(questions.granted(&manage.caller), [Level::Read]);
        assert_eq!(questions.approved(&manage.call), [manage]);
    }
}
