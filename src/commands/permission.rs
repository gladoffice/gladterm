//! `gladterm permission`
use super::{Order, done};
use crate::{Server, startup};
use gladterm_control::{
    commands::{
        Failure,
        permission::{InService, LevelInfo, PermissionList},
    },
    permission::{Level, Policy},
};
use serde_json::Value;

impl Server {
    pub(super) async fn permission(
        &self,
        request: InService,
        order: &Order,
    ) -> Result<Value, Failure> {
        match request {
            InService::List {} => {
                let origin = self.origin(order.pid, order.call.caller.clone()).await?;
                let caller = self.caller(origin)?;
                let policy = startup::config_dir()
                    .map(|dir| Policy::load(&dir))
                    .unwrap_or_default();
                let granted = self.questions.granted(&caller);
                done(PermissionList {
                    levels: Level::ALL
                        .into_iter()
                        .map(|level| LevelInfo {
                            level,
                            rule: policy.rule(level),
                            granted: granted.contains(&level),
                        })
                        .collect(),
                    caller,
                    saved: policy.saved,
                })
            }
            InService::Revoke { session } => {
                self.questions.revoke(session);
                Ok(Value::Null)
            }
        }
    }
}
