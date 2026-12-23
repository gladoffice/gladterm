//! `gladterm host`
use super::Order;
use crate::Server;
use gladterm_control::commands::{Failure, host::InService};
use serde_json::Value;

impl Server {
    #[allow(unused_variables)]
    pub(super) async fn host(&self, request: InService, order: &Order) -> Result<Value, Failure> {
        match request {}
    }
}
