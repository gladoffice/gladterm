//! `gladterm update`
use super::{Order, done};
use crate::Server;
use gladterm_control::commands::{
    Failure,
    update::{Build, InService},
};
use serde_json::Value;

impl Server {
    pub(super) async fn update(
        &self,
        request: InService,
        _order: &Order,
    ) -> Result<Value, Failure> {
        match request {
            InService::Service {} => done(Build::parse(env!("GLADTERM_VERSION"))),
        }
    }
}
