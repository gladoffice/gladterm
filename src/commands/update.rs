//! `gladterm update`
use super::Order;
use crate::Server;
use gladterm_control::commands::{Failure, update::InService};
use serde_json::Value;

impl Server {
    #[allow(unused_variables)]
    pub(super) async fn update(&self, request: InService, order: &Order) -> Result<Value, Failure> {
        match request {}
    }
}
