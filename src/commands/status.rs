//! `gladterm status`
use super::{Order, done};
use crate::{Server, activity, overview::State};
use gladterm_control::commands::{
    Failure,
    status::{AgentState, InService, Status},
    update::Build,
};
use serde_json::Value;
use std::io;

impl Server {
    pub(super) async fn status(
        &self,
        request: InService,
        _order: &Order,
    ) -> Result<Value, Failure> {
        match request {
            InService::Show {} => done(self.overview_status().await?),
        }
    }

    async fn overview_status(&self) -> io::Result<Status> {
        self.recognize(None).await;
        let jobs: Vec<_> = self
            .sessions
            .borrow()
            .iter()
            .map(|(&id, session)| activity::job(id, session, Some(false)))
            .collect();
        let sessions = tokio::task::spawn_blocking(move || activity::collect(jobs)).await?;
        let mut status = Status {
            service: Build::parse(env!("GLADTERM_VERSION")),
            sessions: sessions.len(),
            detached: sessions.iter().filter(|s| !s.controlled).count(),
            agents: vec![],
        };
        for summary in sessions {
            let Some(agent) = summary.agent else {
                continue;
            };
            status.agents.push(AgentState {
                session: summary.id,
                agent,
                waiting: matches!(summary.state, State::Approval | State::Blocked),
                state: serde_json::from_value(serde_json::to_value(summary.state)?)?,
                directory: summary.workspace.or(summary.directory),
            });
        }
        Ok(status)
    }
}
