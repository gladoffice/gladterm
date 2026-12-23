//! `gladterm terminal`
use super::{Order, done};
use crate::{Server, activity};
use gladterm_control::commands::{
    Failure,
    terminal::{InService, TerminalInfo, TerminalList},
};
use serde_json::Value;

impl Server {
    pub(super) async fn terminal(
        &self,
        request: InService,
        _order: &Order,
    ) -> Result<Value, Failure> {
        match request {
            InService::List {} => done(self.terminals().await?),
        }
    }

    async fn terminals(&self) -> std::io::Result<TerminalList> {
        let jobs: Vec<_> = self
            .sessions
            .borrow()
            .iter()
            .map(|(&id, session)| activity::job(id, session, Some(false)))
            .collect();
        let sessions = tokio::task::spawn_blocking(move || activity::collect(jobs)).await?;
        let terminals = sessions
            .into_iter()
            .map(|summary| {
                Ok(TerminalInfo {
                    session: summary.id,
                    program: summary.program,
                    agent: summary.agent,
                    state: serde_json::from_value(serde_json::to_value(summary.state)?)?,
                    controlled: summary.controlled,
                    directory: summary.directory,
                })
            })
            .collect::<std::io::Result<_>>()?;
        Ok(TerminalList {
            instance: self.instance.clone(),
            terminals,
        })
    }
}
