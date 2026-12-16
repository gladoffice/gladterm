//! Only the controllers attached to these window keys may end the sessions.
use super::{HashSet, Panel, Tabs, msg, tr};
use crate::{Mode, theme::Theme};
use gpui::{Context, Div, FontWeight, Window, div, prelude::*, px, rgb};

impl Tabs {
    fn end_tab_allowed(&self, keys: &HashSet<u64>, cx: &Context<Self>) -> bool {
        keys.iter().all(|&key| {
            let page = self.pages[self.index(key)].1.read(cx);
            !page.view.watching() && !matches!(page.mode, Mode::Disconnected)
        })
    }

    fn session_label(&self, key: u64, cx: &Context<Self>) -> String {
        let page = self.pages[self.index(key)].1.read(cx);
        let mut label = msg("Session {}", &[&page.view.id]);
        if let Some(host) = page.route.host() {
            label.push_str(" · ");
            label.push_str(&host.target);
        }
        label
    }

    pub(in crate::tabs) fn confirm_end_tab(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::EndTab(keys)) = &self.panel else {
            return;
        };
        if !self.end_tab_allowed(keys, cx) {
            return;
        }
        // Keep the original channels. Never reacquire a session by its numeric ID.
        let requests: Vec<_> = keys
            .iter()
            .map(|&key| {
                let page = self.pages[self.index(key)].1.read(cx);
                (key, self.session_label(key, cx), page.view.end())
            })
            .collect();
        self.present(Panel::Busy, w, cx);
        cx.spawn_in(w, async move |this, cx| {
            let mut ended = HashSet::new();
            let mut failed = Vec::new();
            for (key, label, request) in requests {
                let result = match request {
                    Ok(rx) => rx
                        .recv()
                        .await
                        .unwrap_or_else(|_| Err("Connection lost. Check the session list.".into())),
                    Err(reason) => Err(reason),
                };
                match result {
                    Ok(_) => {
                        ended.insert(key);
                    }
                    Err(reason) => failed.push(format!("{label} · {}", tr(&reason))),
                }
            }
            let _ = this.update_in(cx, |tabs, w, cx| {
                if !ended.is_empty() {
                    for &key in &ended {
                        let page = tabs.pages[tabs.index(key)].1.read(cx);
                        tabs.forget_draft(&page.view.instance, page.view.id);
                    }
                    tabs.remove_pages(&ended, w, cx);
                }
                if !failed.is_empty() {
                    tabs.present(Panel::ViewError(failed.join("\n")), w, cx);
                } else if matches!(tabs.panel, Some(Panel::Closing)) {
                    tabs.finish_pending(None, w, cx);
                } else if tabs.pages.is_empty() {
                    tabs.browse(w, cx);
                } else {
                    tabs.show(w, cx);
                }
            });
        })
        .detach();
    }

    pub(in crate::tabs) fn render_end_tab(
        &self,
        keys: &HashSet<u64>,
        card: Div,
        cx: &Context<Self>,
    ) -> Div {
        let ui = Theme::get(cx).ui();
        let single = keys.len() == 1;
        let allowed = self.end_tab_allowed(keys, cx);
        let mut drafts = false;
        let mut labels = Vec::new();
        for (key, page) in &self.pages {
            if keys.contains(key) {
                let page = page.read(cx);
                drafts |=
                    page.reader.has_draft(cx) || self.kept_draft(&page.view.instance, page.view.id);
                labels.push(self.session_label(*key, cx));
            }
        }
        let heading = if single {
            "Close tab and end session?"
        } else {
            "Close tab and end sessions?"
        };
        card.gap_3()
            .child(div().flex().items_center().gap_2().flex_none()
                .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).text_size(px(20.)).child(tr(heading)))
                .child(Self::panel_close(cx)))
            .child(div().id("ending-tab").min_h_0().overflow_y_scroll().flex().flex_col().gap_2()
                .child(div().flex_none().text_color(rgb(ui.link)).child(labels.join(", ")))
                .child(div().flex_none().child(tr(if !allowed {
                    "Take control of every pane before ending this tab. Reconnect any offline panes first."
                } else if single {
                    "This stops the program and deletes its terminal history for everyone. Unsaved work may be lost."
                } else {
                    "This stops running programs and deletes all selected history, including finished sessions, for everyone. Unsaved work may be lost."
                })))
                .when(allowed && drafts, |s| s.child(div().flex_none().text_color(rgb(ui.warning))
                    .child(tr("Closing this tab will discard its local drafts.")))))
            .child(div().flex().items_center().justify_end().flex_none().gap_3()
                .when(allowed, |s| s.child(div().flex_1().min_w_0().truncate().text_size(px(13.)).text_color(rgb(ui.muted)).child(tr("Y   Confirm     Esc   Cancel"))))
                .child(div().id("cancel-end-tab").cursor_pointer().rounded_md().py_1().px_3()
                    .bg(rgb(ui.control)).hover(|s| s.bg(rgb(ui.hover))).child(tr("Cancel"))
                    .on_click(cx.listener(|tabs,_,w,cx| tabs.show(w,cx))))
                .when(allowed, |s| s.child(div().id("end-tab").cursor_pointer().rounded_md().py_1().px_3()
                    .bg(rgb(0x432733)).text_color(rgb(0xffb2b5)).hover(|s| s.bg(rgb(0x61313a)))
                    .child(tr(if single {"End session"} else {"End sessions"}))
                    .on_click(cx.listener(|tabs,_,w,cx| tabs.confirm_end_tab(w,cx))))))
    }
}
