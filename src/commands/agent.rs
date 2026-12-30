//! `gladterm agent`
use super::{Order, done, next_change, time_limit, within};
use crate::{Server, activity, overview::State};
use gladterm_control::commands::{
    Code, Failure,
    agent::{AgentState, InService, Until, certain},
};
use serde_json::Value;
use std::time::{Duration, Instant};
use tokio::time::{sleep, timeout};

/// A state can come from the event log, which wakes nobody, or from a screen
/// that keeps changing. Look again after the first time without output, and
/// never more often than after the second.
const LOOK: Duration = Duration::from_secs(1);
const PAUSE: Duration = Duration::from_millis(250);
/// A program can need this long to start or to draw something known.
const UNKNOWN: Duration = Duration::from_secs(5);

/// Whether the agent that was there first is gone. It can start later than the
/// wait, and an editor can cover it for a moment.
fn replaced(first: &mut Option<String>, now: Option<String>) -> bool {
    match first {
        Some(first) => now.as_ref() != Some(first),
        None => {
            *first = now;
            false
        }
    }
}

impl Server {
    pub(super) async fn agent(&self, request: InService, order: &Order) -> Result<Value, Failure> {
        let id = order.session()?;
        match request {
            InService::Wait { until, timeout } => {
                let until = if until.is_empty() {
                    vec![Until::Ready]
                } else {
                    until
                };
                let limit = time_limit(timeout)?;
                done(within(limit, self.wait_for_agent(id, &until)).await?)
            }
        }
    }

    async fn wait_for_agent(&self, id: u64, until: &[Until]) -> Result<AgentState, Failure> {
        let mut known = Instant::now();
        let mut agent = None;
        loop {
            self.recognize(Some(id)).await;
            let (revision, job) = {
                let session = self.find_session(id)?;
                (session.revision(), activity::job(id, &session, Some(false)))
            };
            let source = job.source();
            let now = tokio::task::spawn_blocking(move || job.finish())
                .await
                .map_err(|e| Failure::new(Code::Failed, e.to_string()))?;
            // The state of a shell or of another agent is not that of this one.
            let left = now.state != State::Exited && replaced(&mut agent, now.agent);
            let state = serde_json::to_value(now.state)
                .ok()
                .and_then(|state| state.as_str().map(str::to_owned))
                .unwrap_or_default();
            if !left && until.iter().any(|u| u.states().contains(&state.as_str())) {
                return Ok(AgentState {
                    session: id,
                    state,
                    source: source.into(),
                    certain: certain(source),
                });
            }
            if state == "exited" {
                return Err(Failure::missing(format!(
                    "The program in session {id} ended before it reached that state."
                )));
            }
            if !left && !matches!(state.as_str(), "unknown" | "unavailable" | "running") {
                known = Instant::now();
            } else if known.elapsed() >= UNKNOWN && !until.contains(&Until::Exited) {
                if left {
                    return Err(Failure::missing(format!(
                        "The agent in session {id} ended or left the foreground before it reached that state."
                    )));
                }
                return Err(Failure::new(
                    Code::Unknown,
                    format!(
                        "No status for session {id} ({state}). Check it with gladterm explain {id}."
                    ),
                ));
            }
            sleep(PAUSE).await;
            // Do not hold a closed terminal in memory for longer than a look.
            let session = self.find_session(id)?;
            if let Ok(Err(e)) = timeout(LOOK, next_change(&session, revision)).await {
                return Err(e);
            }
        }
    }
}

#[test]
fn a_shell_does_not_take_the_place_of_its_agent() {
    let mut first = None;
    let mut look = |now: Option<&str>| replaced(&mut first, now.map(str::to_owned));
    assert!(!look(None));
    assert!(!look(Some("claude")));
    assert!(look(None) && look(Some("codex")));
    assert!(!look(Some("claude")));
}
