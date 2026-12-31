//! Use the existing control channels for tabs and claim reviewed detached sessions separately.
use super::{HashSet, Panel, Tabs, background::Background, session_label, tr, wire};
use crate::{
    Mode,
    button::{first_stop, stop},
    tabs::unsaved::Going,
    theme::Theme,
};
use gladterm_control::commands::{Code, Failure};
use gpui::{Context, Div, FontWeight, Task, Window, div, prelude::*, rgb};

/// What the user or a rule decided to end. A question about it changes nothing.
#[derive(Clone)]
pub(in crate::tabs) struct Ending {
    /// The panes that close.
    keys: HashSet<u64>,
    /// Those whose sessions end. The others only leave the window.
    targets: HashSet<u64>,
    mode: wire::End,
}

impl Ending {
    pub(super) fn new(keys: HashSet<u64>, targets: HashSet<u64>, mode: wire::End) -> Self {
        Self {
            keys,
            targets,
            mode,
        }
    }

    /// The user chose to end everything in a tab, also what has finished.
    pub(super) fn tab(keys: HashSet<u64>) -> Self {
        Self::new(keys.clone(), keys, wire::End::Explicit)
    }
}

/// The panes whose session ended, and why the others did not.
type Ended = (HashSet<u64>, Vec<Failure>);

/// One error for a command. A single lost answer makes the result unknown.
pub(in crate::tabs) fn all_ended(failed: &[Failure]) -> Result<(), Failure> {
    if failed.is_empty() {
        return Ok(());
    }
    let reasons: Vec<_> = failed.iter().map(|f| f.message.as_str()).collect();
    let text = reasons.join("\n");
    Err(if failed.iter().any(|f| f.code == Code::Unknown) {
        Failure::lost(text)
    } else {
        Failure::new(Code::Failed, text)
    })
}

impl Tabs {
    /// Ask the sessions in these panes to end now, so that nothing comes between
    /// the last check of the caller and this. Await `read_closing_agents` before
    /// that check. The agents take what is known about them along.
    pub(in crate::tabs) fn end_panes(
        &self,
        keys: &HashSet<u64>,
        mode: wire::End,
        cx: &mut Context<Self>,
    ) -> Task<Ended> {
        // Keep the original channels. Never reacquire a session by its numeric ID.
        let requests: Vec<_> = self
            .closing_sessions(keys)
            .map(|(key, page)| {
                let page = page.read(cx);
                if self.on_this_computer(&page.route) {
                    page.view.note_folder();
                }
                (*key, session_label(page), page.view.end(mode))
            })
            .collect();
        cx.background_spawn(async move {
            let mut ended = HashSet::new();
            let mut failed = Vec::new();
            for (key, label, request) in requests {
                match request.await {
                    Ok(()) => {
                        ended.insert(key);
                    }
                    Err(e) => failed.push(Failure::new(
                        e.code,
                        format!("{label} · {}", tr(&e.message)),
                    )),
                }
            }
            (ended, failed)
        })
    }

    pub(in crate::tabs) fn forget_ended(&mut self, ended: &HashSet<u64>, cx: &mut Context<Self>) {
        let pages: Vec<_> = self.closing_sessions(ended).map(|p| p.1.clone()).collect();
        for client in pages {
            client.update(cx, |page, _| page.agent.forget());
            let page = client.read(cx);
            self.forget_draft(&page.view.instance, page.view.id);
        }
    }

    pub(in crate::tabs) fn end_tab_allowed(&self, keys: &HashSet<u64>, cx: &Context<Self>) -> bool {
        self.closing_sessions(keys).all(|(_, page)| {
            let page = page.read(cx);
            !page.view.watching() && !matches!(page.mode, Mode::Disconnected)
        })
    }

    pub(in crate::tabs) fn confirm_end_tab(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::EndTab(ending)) = &self.panel else {
            return;
        };
        if !self.end_tab_allowed(&ending.targets, cx) {
            return;
        }
        let ending = ending.clone();
        // The question names the drafts.
        self.agree_to_drafts(&ending.targets, cx);
        self.end_pages(ending, false, None, w, cx);
    }

    pub(super) fn end_pages(
        &mut self,
        ending: Ending,
        window: bool,
        background: Option<Background>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ending {
            keys,
            targets,
            mode,
        } = ending;
        let agents = self.read_closing_agents(&targets, cx);
        let going = Going::Panes(targets.clone());
        let agreed = self.unsaved(&going, cx);
        let path = self.primary.path().to_owned();
        self.present(Panel::Busy, w, cx);
        cx.spawn_in(w, async move |this, cx| {
            agents.await;
            let requests = this.update_in(cx, |tabs, w, cx| {
                // Text that came in the meantime is on screen again. Nothing ended.
                if tabs.unsaved_since(&agreed, &going, cx) {
                    tabs.finish_pending(None, w, cx);
                    return None;
                }
                Some(tabs.end_panes(&targets, mode, cx))
            });
            let Ok(Some(requests)) = requests else {
                return;
            };
            let detached = background.map(|group| {
                cx.background_spawn(async move {
                    let (instance, end) = (group.instance, wire::End::Running);
                    let mut results = Vec::new();
                    for id in group.ids {
                        let result = wire::Session::end_detached(&path, &instance, id, end).await;
                        results.push((id, result));
                    }
                    (instance, results)
                })
            });
            let (ended, failed) = requests.await;
            let mut failed: Vec<_> = failed.into_iter().map(|e| e.message).collect();
            let detached = match detached {
                Some(job) => Some(job.await),
                None => None,
            };
            let _ = this.update_in(cx, |tabs, w, cx| {
                if let Some((instance, results)) = detached {
                    for (id, result) in results {
                        match result {
                            Ok(()) => tabs.forget_draft(&instance, id),
                            Err(e) => failed.push(super::msg("Cannot change session {}. Refresh Sessions and check who has control. {}", &[&format_args!("(PTY) {id}"),&tr(&e.to_string())])),
                        }
                    }
                }
                tabs.forget_ended(&ended, cx);
                // The search window must finish its replacement and show the result.
                let blocked = window && tabs.search_saving(cx);
                if blocked || !failed.is_empty() {
                    let writing = tabs.panes_with_new_work(&ended, &tabs.agreed, cx);
                    let ended = &ended - &writing;
                    if !ended.is_empty() {
                        tabs.remember_closed(&ended, cx);
                        tabs.remove_pages(&ended, w, cx);
                    }
                    let error = (!failed.is_empty()).then(|| Panel::ViewError(failed.join("\n")));
                    tabs.finish_pending(error, w, cx);
                } else if window {
                    // Preserve the saved split tree until the normal restoration pass
                    // prunes sessions that were explicitly ended.
                    if tabs.save_before_close(w, cx) {
                        w.remove_window();
                    }
                } else {
                    tabs.detach_pages(&keys, w, cx);
                }
            });
        })
        .detach();
    }

    pub(in crate::tabs) fn render_end_tab(
        &self,
        ending: &Ending,
        card: Div,
        cx: &Context<Self>,
    ) -> Div {
        let ui = Theme::get(cx).ui();
        let allowed = self.end_tab_allowed(&ending.targets, cx);
        let mut drafts = 0;
        let mut labels = Vec::new();
        for (_, page) in self.closing_sessions(&ending.targets) {
            let page = page.read(cx);
            drafts += usize::from(
                page.conversation.has_draft(cx)
                    || self.kept_draft(&page.view.instance, page.view.id),
            );
            labels.push(session_label(page));
        }
        let single = labels.len() == 1;
        // Otherwise this can be about a pane or several tabs, and what has
        // finished keeps its history.
        let tab = matches!(ending.mode, wire::End::Explicit);
        let heading = match (tab, single) {
            (true, true) => "Close tab and end session?",
            (true, false) => "Close tab and end sessions?",
            (false, true) => "End session?",
            (false, false) => "End sessions?",
        };
        let warnings = if !allowed || drafts == 0 {
            vec![]
        } else if tab {
            vec![tr("Closing this tab will discard its local drafts.").to_owned()]
        } else {
            let count = if drafts == 1 {
                tr("One pane has a local draft.").to_owned()
            } else {
                super::msg("{} panes have local drafts.", &[&drafts])
            };
            let lost = tr("Changes you haven’t saved will be discarded.");
            vec![count, lost.to_owned()]
        };
        card.gap_3()
            .child(div().flex().items_center().gap_2().flex_none()
                .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).text_size(crate::theme::ui_text(cx)).child(crate::speech::text(tr(heading))))
                .child(stop(self.review_button(false, cx), cx).tab_index(1))
                .child(Self::panel_close(cx)))
            .child(div().id("ending-tab").min_h_0().overflow_y_scroll().flex().flex_col().gap_2()
                .child(div().flex_none().text_color(rgb(ui.link)).child(crate::speech::text(labels.join(", "))))
                .child(div().flex_none().child(crate::speech::text(tr(if !allowed {
                    "Take control of every pane before ending this tab. Reconnect any offline panes first."
                } else if !tab {
                    "Ending a session deletes its terminal history for everyone."
                } else if single {
                    "This stops the program and deletes its terminal history for everyone. Unsaved work may be lost."
                } else {
                    "This stops running programs and deletes all selected history, including finished sessions, for everyone. Unsaved work may be lost."
                }))))
                .children(warnings.into_iter().enumerate().map(|(i, text)| div().id(("draft-warning", i)).flex_none().text_color(rgb(ui.warning))
                    .child(crate::speech::text(text)))))
            .child(div().flex().items_center().justify_end().flex_none().gap_3()
                .when(allowed, |s| s.child(div().flex_1().min_w_0().truncate().text_size(crate::theme::ui_text(cx)).text_color(rgb(ui.muted)).child(crate::speech::text(tr("Y   Confirm     Esc   Cancel")))))
                .child(first_stop(div().id("cancel-end-tab").role(gpui::Role::Button).aria_label(tr("Cancel")).cursor_pointer().rounded_md().py_1().px_3()
                    .bg(rgb(ui.control)).hover(|s| s.bg(rgb(ui.hover))).child(tr("Cancel")), &self.panel_first, cx)
                    .on_click(cx.listener(|tabs,_,w,cx| tabs.dismiss_panel(w,cx))))
                .when(allowed, |s| s.child(stop(div().id("end-tab").role(gpui::Role::Button).aria_label(tr(if single {"End session"} else {"End sessions"})).cursor_pointer().rounded_md().py_1().px_3()
                    .bg(rgb(ui.danger)).text_color(rgb(ui.error)).hover(|s| s.bg(rgb(ui.danger_hover)))
                    .child(tr(if single {"End session"} else {"End sessions"})), cx)
                    .on_click(cx.listener(|tabs,_,w,cx| tabs.confirm_end_tab(w,cx))))))
    }
}

#[test]
fn one_lost_answer_makes_the_end_unknown() {
    let refused = Failure::new(Code::Failed, "a · Session closed");
    let lost = Failure::new(Code::Unknown, "b · Connection lost.");
    assert_eq!(all_ended(&[]), Ok(()));
    let code = |failed: &[Failure]| all_ended(failed).unwrap_err().code;
    assert_eq!(code(std::slice::from_ref(&refused)), Code::Failed);
    assert_eq!(code(&[refused, lost]), Code::Unknown);
}
