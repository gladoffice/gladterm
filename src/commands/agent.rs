//! `gladterm agent`
use super::{Order, done, next_change, within};
use crate::{Server, activity};
use gladterm_control::commands::{
    Code, Failure, Nothing,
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
                done(within(timeout, self.wait_for_agent(id, &until)).await?)
            }
            InService::Rename { name } => {
                if !name.is_empty() && !crate::valid_label(&name) {
                    return Err(Failure::usage(
                        "Use a name of 1–128 bytes without control characters, or \"\" to remove it.",
                    ));
                }
                self.find_session(id)?.set_name(name);
                done(Nothing)
            }
        }
    }

    async fn wait_for_agent(&self, id: u64, until: &[Until]) -> Result<AgentState, Failure> {
        let mut known = Instant::now();
        loop {
            let (revision, job) = {
                let session = self.find_session(id)?;
                (session.revision(), activity::job(id, &session, Some(false)))
            };
            let source = job.source();
            let state = tokio::task::spawn_blocking(move || job.finish().state)
                .await
                .map_err(|e| Failure::new(Code::Failed, e.to_string()))?;
            let state = serde_json::to_value(state)
                .ok()
                .and_then(|state| state.as_str().map(str::to_owned))
                .unwrap_or_default();
            if until.iter().any(|u| u.states().contains(&state.as_str())) {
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
            if !matches!(state.as_str(), "unknown" | "unavailable" | "running") {
                known = Instant::now();
            } else if known.elapsed() >= UNKNOWN && !until.contains(&Until::Exited) {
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
