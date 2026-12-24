//! `gladterm restart`
use super::{Answer, Order};
use crate::tabs::Tabs;
use anyhow::Result;
use gladterm_control::commands::restart::{InWindow, Restart};
use gpui::{Context, Window};

impl Tabs {
    pub(super) fn restart_command(
        &mut self,
        request: InWindow,
        _order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let (work, reply) = match request {
            InWindow::Window {} => (self.restart_window(w, cx), Restart::restarted()),
            // The user answers in the window, whatever the permissions say.
            InWindow::Service { yes: _ } => {
                (self.ask_restart_service(false, w, cx), Restart::asked())
            }
        };
        let work = cx.spawn(async move |_, _| work.await.map(|()| reply));
        Answer::later(work, cx)
    }
}
