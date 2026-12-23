//! `gladterm theme`
use super::Order;
use crate::Server;
use gladterm_control::commands::{Failure, theme::InService};
use serde_json::Value;

impl Server {
    #[allow(unused_variables)]
    pub(super) async fn theme(&self, request: InService, order: &Order) -> Result<Value, Failure> {
        match request {}
    }
}
