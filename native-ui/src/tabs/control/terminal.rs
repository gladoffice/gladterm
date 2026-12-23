//! `gladterm terminal`
use super::{Answer, Order};
use crate::tabs::Tabs;
use anyhow::{Result, ensure};
use gladterm_control::{
    Action,
    commands::{
        Code, Failure, Nothing,
        terminal::{FontChange, FontSize, InWindow, Selected},
    },
};
use gpui::{Context, Window};

impl Tabs {
    pub(super) fn terminal_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let Some(client) = self.terminal_in(order.pane()?).cloned() else {
            return Err(Failure::missing("This pane has no terminal. See pane list.").into());
        };
        match request {
            InWindow::Selection {} => {
                let page = client.read(cx);
                Answer::now(Selected {
                    session: page.view.id,
                    text: page.selected_text()?,
                })
            }
            InWindow::Copy {} => {
                ensure!(
                    client.read(cx).selected_text()?.is_some(),
                    Failure::new(Code::Failed, "Nothing is selected in this terminal.")
                );
                client.update(cx, |page, cx| page.terminal_command(Action::Copy, w, cx));
                Answer::now(Nothing)
            }
            InWindow::Font { change } => {
                let action = match change {
                    FontChange::Increase => Action::FontUp,
                    FontChange::Decrease => Action::FontDown,
                    FontChange::Reset => Action::FontReset,
                };
                Answer::now(FontSize {
                    size: client.update(cx, |page, cx| {
                        page.terminal_command(action, w, cx);
                        page.font_size()
                    }),
                })
            }
        }
    }
}
