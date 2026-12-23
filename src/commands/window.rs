//! `gladterm window`
use super::Order;
use crate::Server;
use gladterm_control::commands::{Failure, window::InService};
use serde_json::Value;

impl Server {
    #[allow(unused_variables)]
    pub(super) async fn window(&self, request: InService, order: &Order) -> Result<Value, Failure> {
        match request {}
    }
}
