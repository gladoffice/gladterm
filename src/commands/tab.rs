//! `gladterm tab`
use super::Order;
use crate::Server;
use gladterm_control::commands::{Failure, tab::InService};
use serde_json::Value;

impl Server {
    #[allow(unused_variables)]
    pub(super) async fn tab(&self, request: InService, order: &Order) -> Result<Value, Failure> {
        match request {}
    }
}
