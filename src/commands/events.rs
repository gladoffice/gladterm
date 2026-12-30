//! `gladterm events`: the window sends the command line its own changes and the
//! ones from here. Nothing is built or checked while nobody listens.
use super::Order;
use crate::{
    Server, activity,
    overview::{State, Summary},
    screen::Change,
    send,
};
use gladterm_control::commands::{
    Failure,
    events::{InService, event},
};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::BTreeMap, io, rc::Rc, time::Duration};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite},
    sync::broadcast::{self, error::RecvError},
    time::{MissedTickBehavior, interval},
};

/// A listener this far behind misses events and gets their number.
const BACKLOG: usize = 1024;
/// A program that reports commands without end must not keep the window busy.
const PER_SECOND: u64 = 1000;

#[derive(Default)]
pub struct Changes(RefCell<Option<broadcast::Sender<Rc<str>>>>);

impl Changes {
    /// Returns whether somebody listens.
    pub fn report(&self, name: &str, session: u64, data: impl FnOnce() -> Value) -> bool {
        let mut sender = self.0.borrow_mut();
        let Some(listeners) = &*sender else {
            return false;
        };
        if listeners.receiver_count() == 0 {
            // Release the buffer after the last listener.
            sender.take();
            return false;
        }
        listeners.send(line(name, session, data()).into()).is_ok()
    }

    fn listen(&self) -> broadcast::Receiver<Rc<str>> {
        let mut sender = self.0.borrow_mut();
        sender
            .get_or_insert_with(|| broadcast::channel(BACKLOG).0)
            .subscribe()
    }
}

/// The windows that show notifications of programs.
#[derive(Default)]
pub struct Windows {
    lines: Changes,
    processes: RefCell<Vec<u32>>,
}

impl Windows {
    /// Whether this process shows them. An old desktop or a phone does not.
    pub fn include(&self, process: Option<u32>) -> bool {
        process.is_some_and(|pid| self.processes.borrow().contains(&pid))
    }

    pub fn tell(&self, name: &str, session: u64, data: impl FnOnce() -> Value) -> bool {
        self.lines.report(name, session, data)
    }
}

fn line(name: &str, session: u64, mut data: Value) -> String {
    data["session"] = session.into();
    format!("{}\n", event(name, data))
}

impl Change {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Started => "command.started",
            Self::Finished(_) => "command.finished",
            Self::Directory(_) => "session.directory",
            Self::Notification(_) | Self::Notice(_) => "session.notification",
            Self::Withdrawn(_) => "session.withdrawn",
            Self::Dropped(_) => "events.dropped",
        }
    }

    pub fn data(self) -> Value {
        match self {
            Self::Started => json!({}),
            Self::Finished(code) => json!({"exit_code":code}),
            Self::Directory(path) => json!({"directory":path}),
            Self::Notification(text) => json!({"text":text}),
            Self::Notice(notice) => json!({"text":notice.line()}),
            Self::Withdrawn(number) => json!({"number":number}),
            Self::Dropped(count) => json!({"count":count}),
        }
    }
}

type Statuses = BTreeMap<u64, Summary>;

/// An event for every agent with a new status. A turn can end and another one
/// begin between two checks. Then only `notice` shows the end.
fn status_changes(old: &Statuses, new: &Statuses) -> Vec<String> {
    let mut lines = Vec::new();
    for (id, now) in new {
        let before = old.get(id);
        let agent = before.and_then(|s| s.agent.as_ref());
        let state = before.map(|s| s.state);
        let notice = now
            .notice
            .filter(|_| before.and_then(|s| s.notice) != now.notice)
            .map(|(_, state)| state);
        if (now.agent.is_none() && agent.is_none())
            || (now.agent.as_ref() == agent && state == Some(now.state) && notice.is_none())
        {
            continue;
        }
        let data = json!({
            "agent":now.agent, "status":now.state,
            "previous":state.unwrap_or(State::Unknown), "notice":notice,
        });
        lines.push(line("agent.status", *id, data));
    }
    lines
}

impl Server {
    #[allow(unused_variables)]
    pub(super) async fn events(&self, request: InService, order: &Order) -> Result<Value, Failure> {
        match request {}
    }

    async fn statuses(&self) -> io::Result<Statuses> {
        self.recognize(None).await;
        let jobs: Vec<_> = self
            .sessions
            .borrow()
            .iter()
            .map(|(&id, session)| activity::job(id, session, Some(false)))
            .collect();
        let sessions = tokio::task::spawn_blocking(move || activity::collect(jobs)).await?;
        Ok(sessions.into_iter().map(|s| (s.id, s)).collect())
    }

    /// Send OSC 99 notifications to a window until it leaves. Nothing else runs
    /// here, so an idle window costs nothing.
    pub async fn follow_notices(
        &self,
        client: impl AsyncBufRead + Unpin,
        w: impl AsyncWrite + Unpin,
        process: Option<u32>,
    ) -> io::Result<()> {
        let notices = self.notices.lines.listen();
        self.notices.processes.borrow_mut().extend(process);
        let result = self.send_notices(client, w, notices).await;
        let mut processes = self.notices.processes.borrow_mut();
        if let Some(i) = processes.iter().position(|pid| Some(*pid) == process) {
            processes.swap_remove(i);
        }
        result
    }

    async fn send_notices(
        &self,
        mut client: impl AsyncBufRead + Unpin,
        mut w: impl AsyncWrite + Unpin,
        mut notices: broadcast::Receiver<Rc<str>>,
    ) -> io::Result<()> {
        let hello = format!("{}\n", json!({"instance":self.instance}));
        send(&mut w, hello.as_bytes()).await?;
        loop {
            tokio::select! {
                _ = client.fill_buf() => return Ok(()),
                notice = notices.recv() => match notice {
                    Ok(line) => send(&mut w, line.as_bytes()).await?,
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => return Ok(()),
                },
            }
        }
    }

    /// Send every change until the client leaves. A client that does not read
    /// loses its connection after a few seconds, see `send`.
    pub async fn follow_changes(
        &self,
        mut client: impl AsyncBufRead + Unpin,
        mut w: impl AsyncWrite + Unpin,
        look: bool,
    ) -> io::Result<()> {
        let mut changes = self.changes.listen();
        let mut statuses = Statuses::new();
        if look {
            statuses = self.statuses().await?;
        }
        let hello = format!("{}\n", json!({"instance":self.instance}));
        send(&mut w, hello.as_bytes()).await?;
        // Logs and screen rules have no event for a new status.
        let mut second = interval(Duration::from_secs(1));
        second.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let (mut sent, mut dropped) = (0, 0);
        loop {
            tokio::select! {
                // The client has nothing more to say, so this is its end.
                _ = client.fill_buf() => return Ok(()),
                change = changes.recv() => match change {
                    Ok(_) if sent >= PER_SECOND => dropped += 1,
                    Ok(line) => {
                        sent += 1;
                        send(&mut w, line.as_bytes()).await?;
                    }
                    Err(RecvError::Lagged(count)) => dropped += count,
                    Err(RecvError::Closed) => return Ok(()),
                },
                _ = second.tick() => {
                    sent = 0;
                    if dropped > 0 {
                        let notice = event("events.dropped", json!({"count":dropped}));
                        send(&mut w, format!("{notice}\n").as_bytes()).await?;
                        dropped = 0;
                    }
                    if !look {
                        continue;
                    }
                    let new = self.statuses().await?;
                    for line in status_changes(&statuses, &new) {
                        send(&mut w, line.as_bytes()).await?;
                    }
                    statuses = new;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(agent: Option<&str>, state: State, notice: Option<(u64, State)>) -> Statuses {
        let summary = Summary {
            id: 4,
            pid: 1,
            controlled: false,
            directory: None,
            workspace: None,
            program: None,
            agent: agent.map(str::to_owned),
            state,
            notice,
            certain: false,
        };
        BTreeMap::from([(4, summary)])
    }

    #[test]
    fn only_agents_have_a_status_and_a_short_turn_is_not_lost() {
        let shell = summary(None, State::Ready, None);
        assert!(status_changes(&shell, &summary(None, State::Working, None)).is_empty());
        let ready = summary(Some("codex"), State::Ready, None);
        assert!(status_changes(&ready, &ready).is_empty());
        assert_eq!(status_changes(&shell, &ready).len(), 1);
        let done = summary(Some("codex"), State::Ready, Some((9, State::Completed)));
        let [line] = &status_changes(&ready, &done)[..] else {
            panic!("expected one event")
        };
        let line: Value = serde_json::from_str(line).unwrap();
        assert_eq!(line["session"], 4);
        assert_eq!(line["notice"], "completed");
        // Plugins read these fields, see native-ui/src/packages/events.rs.
        assert_eq!(
            (&line["agent"], &line["status"]),
            (&json!("codex"), &json!("ready"))
        );
        assert_eq!(
            (&line["name"], &line["previous"]),
            (&json!("agent.status"), &json!("ready"))
        );
        let ended = super::line("command.finished", 4, Change::Finished(Some(3)).data());
        let ended: Value = serde_json::from_str(&ended).unwrap();
        assert_eq!(
            (&ended["session"], &ended["exit_code"]),
            (&json!(4), &json!(3))
        );
        assert!(status_changes(&done, &done).is_empty());
    }

    #[tokio::test]
    async fn a_slow_listener_misses_a_known_number_of_events() {
        let changes = Changes::default();
        changes.report("session.closed", 1, || panic!("nobody listens"));
        let mut listener = changes.listen();
        for _ in 0..BACKLOG + 7 {
            changes.report("session.closed", 1, || json!({}));
        }
        assert!(matches!(listener.recv().await, Err(RecvError::Lagged(7))));
        assert!(listener.recv().await.unwrap().contains("session.closed"));
        drop(listener);
        changes.report("session.closed", 1, || panic!("nobody listens"));
    }
}
