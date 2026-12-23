//! `gladterm screenshot`
use super::Order;
use crate::Server;
use gladterm_control::commands::{Failure, screenshot::InService};
use serde_json::Value;

impl Server {
    #[allow(unused_variables)]
    pub(super) async fn screenshot(
        &self,
        request: InService,
        order: &Order,
    ) -> Result<Value, Failure> {
        match request {}
    }
}
