//! `gladterm pane`
use super::{Answer, Order};
use crate::tabs::Tabs;
use anyhow::Result;
use gladterm_control::commands::pane::{InWindow, PaneList};
use gpui::{Context, Window};

impl Tabs {
    pub(super) fn pane_command(
        &mut self,
        request: InWindow,
        order: &Order,
        _w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::List {} => Answer::now(PaneList {
                window: order.window,
                panes: self.local_panes(cx),
            }),
        }
    }
}
