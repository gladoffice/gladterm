//! `gladterm status`
use super::{Order, done};
use crate::{Server, overview::State};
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
        let sessions = self.summaries(None).await?;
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
