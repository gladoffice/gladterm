//! `gladterm file`
use super::Order;
use crate::Server;
use gladterm_control::commands::{Failure, file::InService};
use serde_json::Value;

impl Server {
    #[allow(unused_variables)]
    pub(super) async fn file(&self, request: InService, order: &Order) -> Result<Value, Failure> {
        match request {}
    }
}
