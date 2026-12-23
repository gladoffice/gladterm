//! `gladterm events`
use super::{Answer, Order};
use crate::tabs::Tabs;
use anyhow::Result;
use gladterm_control::commands::events::InWindow;
use gpui::{Context, Window};

impl Tabs {
    #[allow(unused_variables)]
    pub(super) fn events_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {}
    }
}
