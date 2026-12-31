//! Window close and tab close share the prompt but remember separate choices.
use super::{
    HashSet, Mode, Panel, Tabs, background::Background, end::Ending, session_label, session_title,
    tr,
};
use crate::{
    i18n::msg,
    tabs::picker,
    theme::{ClosePolicy, Preferences, Theme},
    wire::End,
};
use futures_lite::future;
use gpui::{Context, Div, FontWeight, KeyDownEvent, Role, Window, div, prelude::*, rgb};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq)]
pub(in crate::tabs) enum Scope {
    Pane,
    Tab,
    Tabs,
    Window,
}

impl Scope {
    fn policy(self, prefs: &Preferences) -> ClosePolicy {
        if self == Self::Window {
            prefs.close_window
        } else {
            prefs.close_tab
        }
    }

    fn set(self, prefs: &mut Preferences, policy: ClosePolicy) {
        if self == Self::Window {
            prefs.close_window = policy
        } else {
            prefs.close_tab = policy
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Sessions,
    Background,
    Remember,
    Cancel,
    End,
    Keep,
}

pub(in crate::tabs) struct Choice {
    scope: Scope,
    keys: HashSet<u64>,
    live: HashSet<u64>,
    background: Option<Background>,
    include_background: bool,
    remember: bool,
    automatic: bool,
    quitting: bool,
    risks: Vec<String>,
    focus: Action,
}

#[test]
fn stale_prompt_closes_only_when_a_live_target_disappears() {
    let choice = Choice::new(
        Scope::Tab,
        HashSet::from([1, 2]),
        HashSet::from([2]),
        false,
        false,
    );
    let panel = Panel::ChooseClose(choice);
    assert!(!panel.lost_view(false, [2]));
    assert!(panel.lost_view(true, [1, 3]));
}

impl Choice {
    fn new(
        scope: Scope,
        keys: HashSet<u64>,
        live: HashSet<u64>,
        automatic: bool,
        quitting: bool,
    ) -> Self {
        Self {
            scope,
            keys,
            live,
            background: None,
            include_background: true,
            remember: false,
            automatic,
            quitting,
            risks: Vec::new(),
            focus: if automatic {
                Action::Cancel
            } else {
                Action::Keep
            },
        }
    }

    pub(super) fn has_background(&self) -> bool {
        self.background.is_some()
    }

    pub(in crate::tabs) fn missing_terminal(
        &self,
        terminals: impl IntoIterator<Item = u64>,
    ) -> bool {
        terminals
            .into_iter()
            .filter(|key| self.live.contains(key))
            .count()
            != self.live.len()
    }

    fn mixed(&self) -> bool {
        self.has_background() && !self.live.is_empty()
    }

    pub(in crate::tabs) fn title(&self) -> &'static str {
        if self.automatic {
            return "GladTerm · End session";
        }
        match self.scope {
            Scope::Window if self.quitting => "Quit GladTerm",
            Scope::Window => "GladTerm · Close window",
            Scope::Tab => "GladTerm · Close tab",
            Scope::Tabs => "GladTerm · Close tabs",
            Scope::Pane => "GladTerm · Close pane",
        }
    }

    fn remember(&self, policy: ClosePolicy, cx: &mut Context<Tabs>) -> anyhow::Result<()> {
        if self.remember {
            let in_use = cx.global::<Preferences>().clone();
            Preferences::change(&Preferences::path()?, in_use, |disk| {
                self.scope.set(disk, policy);
            })?;
            self.scope.set(cx.global_mut::<Preferences>(), policy);
        }
        Ok(())
    }
}

impl Tabs {
    // Return true only if the caller can close the window synchronously.
    pub(in crate::tabs) fn close_with_policy(
        &mut self,
        scope: Scope,
        keys: HashSet<u64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let live: HashSet<_> = self
            .closing_sessions(&keys)
            .filter_map(|(key, page)| {
                let page = page.read(cx);
                (!page.view.watching()
                    && page.frame.exit.is_none()
                    && !matches!(page.mode, Mode::Disconnected))
                .then_some(*key)
            })
            .collect();
        let policy = scope.policy(cx.global::<Preferences>());
        let scan = if scope == Scope::Window && policy != ClosePolicy::Keep {
            self.check_background(cx)
        } else {
            None
        };
        if (live.is_empty() && scan.is_none()) || policy == ClosePolicy::Keep {
            if scope == Scope::Window {
                return self.save_before_close(w, cx);
            }
            self.detach_pages(&keys, w, cx);
            return false;
        }
        let automatic = policy == ClosePolicy::End;
        let choice = Choice::new(scope, keys, live, automatic, self.quitting);
        if automatic && !cx.global::<Preferences>().confirm_running && scan.is_none() {
            self.commit_close(choice, ClosePolicy::End, End::Running, w, cx);
        } else {
            self.check_running(choice, scan, w, cx);
        }
        false
    }

    pub(in crate::tabs) fn close_main_window(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let keys = self.pages.iter().map(|(key, _)| *key).collect();
        self.close_with_policy(Scope::Window, keys, w, cx)
    }

    fn check_running(
        &mut self,
        mut choice: Choice,
        scan: Option<gpui::Task<Option<Background>>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Start all checks together. Only a confirmed idle shell can be omitted.
        let checks: Vec<_> = self
            .closing_sessions(&choice.live)
            .map(|(key, page)| {
                let agent = page.read(cx).chat.as_ref();
                let agent = agent.map(|chat| chat.harness.title.clone());
                (*key, page.clone(), agent, page.read(cx).view.check_idle())
            })
            .collect();
        let lists = self.list_sessions(&choice.live, cx);
        let confirm = cx.global::<Preferences>().confirm_running;
        let task = cx.spawn_in(w, async move |this, cx| {
            // The question names what ends, but does not wait long for that.
            let late = cx.background_executor().timer(Duration::from_secs(1));
            let names = async {
                for job in lists {
                    if let (route, Ok(list)) = job.await {
                        let _ = this.update(cx, |tabs, cx| tabs.note_sessions(&route, &list, cx));
                    }
                }
            };
            future::or(names, late).await;
            for (key, page, agent, check) in checks {
                let reply = match check {
                    Ok(rx) => rx.recv().await.ok().and_then(Result::ok),
                    Err(_) => None,
                };
                // A hidden pane stops polling and may still have its last live frame.
                if reply.as_ref().is_some_and(|r| r.exit.is_some()) {
                    choice.live.remove(&key);
                    continue;
                }
                if reply.as_ref().is_some_and(|r| r.idle_shell) {
                    continue;
                }
                let target = reply.and_then(|r| r.target);
                let program = match target.as_ref() {
                    None => tr("Status unknown"),
                    Some(t) if t.acp_helper() => agent.as_deref().unwrap_or(&t.program),
                    Some(t) => crate::chat::Harness::lookup(&t.program)
                        .map_or(t.program.as_str(), |h| h.title()),
                };
                let label = page.read_with(cx, |page, _| session_label(page));
                choice.risks.push(format!("{label} · {program}"));
            }
            if let Some(scan) = scan
                && let Some(group) = scan.await
            {
                // A remembered End policy must never silently expand to detached PTYs.
                choice.automatic = false;
                choice.focus = Action::Keep;
                choice.background = Some(group);
            }
            let _ = this.update_in(cx, |tabs, w, cx| {
                if choice.missing_terminal(tabs.pages.iter().map(|p| p.0)) {
                    tabs.dismiss_panel(w, cx);
                } else if choice.live.is_empty() && !choice.has_background() {
                    tabs.commit_close(choice, ClosePolicy::Keep, End::Running, w, cx);
                } else if choice.automatic && (!confirm || choice.risks.is_empty()) {
                    // The slowest check decides when this runs, so a program can
                    // have started in a session that was idle.
                    let mode = match confirm {
                        true => End::Idle { caller: None },
                        false => End::Running,
                    };
                    tabs.commit_close(choice, ClosePolicy::End, mode, w, cx);
                } else {
                    tabs.present(Panel::ChooseClose(choice), w, cx);
                }
            });
        });
        // Dismissing a pending remote check must also cancel any automatic close.
        self.present(Panel::CheckingClose { _task: task }, w, cx);
    }

    fn commit_close(
        &mut self,
        choice: Choice,
        policy: ClosePolicy,
        mode: End,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Err(e) = choice.remember(policy, cx) {
            return self.present(
                Panel::ViewError(msg(
                    "Check write access to gladterm/settings.json. {}",
                    &[&e],
                )),
                w,
                cx,
            );
        }
        if policy == ClosePolicy::End {
            let window = choice.scope == Scope::Window;
            let kept = self.closing_sessions(&choice.live).any(|(_, page)| {
                let view = &page.read(cx).view;
                self.kept_draft(&view.instance, view.id)
            });
            if kept && !window {
                // The end of a session loses the draft that waits for its next agent.
                self.learn_sessions(&choice.live, cx);
                let ending = Ending::new(choice.keys, choice.live, mode);
                return self.present(Panel::EndTab(ending), w, cx);
            }
            self.end_pages(
                Ending::new(choice.keys, choice.live, mode),
                window,
                choice.background.filter(|_| choice.include_background),
                w,
                cx,
            );
        } else if choice.scope == Scope::Window {
            if self.save_before_close(w, cx) {
                w.remove_window();
            }
        } else {
            self.detach_pages(&choice.keys, w, cx);
        }
    }

    fn choose_close_action(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        if action == Action::Sessions {
            return self.review_sessions(w, cx);
        }
        let Some(Panel::ChooseClose(mut choice)) = self.panel.take() else {
            return;
        };
        match action {
            Action::Sessions => unreachable!(),
            Action::Remember | Action::Background => {
                if action == Action::Remember {
                    choice.remember = !choice.remember;
                } else {
                    choice.include_background = !choice.include_background;
                }
                self.panel = Some(Panel::ChooseClose(choice));
                cx.notify();
            }
            Action::Cancel => self.dismiss_panel(w, cx),
            Action::Keep => self.commit_close(choice, ClosePolicy::Keep, End::Running, w, cx),
            Action::End => self.commit_close(choice, ClosePolicy::End, End::Running, w, cx),
        }
    }

    pub(in crate::tabs) fn close_choice_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Panel::ChooseClose(choice)) = &mut self.panel else {
            return;
        };
        let k = &e.keystroke;
        if e.is_held
            || k.modifiers != gpui::Modifiers::default()
                && !(k.key == "tab" && k.modifiers == gpui::Modifiers::shift())
        {
            return;
        }
        let action = match k.key.as_str() {
            "escape" => Action::Cancel,
            "enter" | "space" => choice.focus,
            "tab" | "left" | "right" => {
                let items: &[Action] = if choice.automatic {
                    &[Action::Sessions, Action::Cancel, Action::End]
                } else if choice.mixed() {
                    &[
                        Action::Sessions,
                        Action::Background,
                        Action::Remember,
                        Action::Cancel,
                        Action::End,
                        Action::Keep,
                    ]
                } else {
                    &[
                        Action::Sessions,
                        Action::Remember,
                        Action::Cancel,
                        Action::End,
                        Action::Keep,
                    ]
                };
                let i = items.iter().position(|a| *a == choice.focus).unwrap();
                let step = if k.modifiers.shift || k.key == "left" {
                    items.len() - 1
                } else {
                    1
                };
                choice.focus = items[(i + step) % items.len()];
                cx.notify();
                return;
            }
            _ => return,
        };
        self.choose_close_action(action, w, cx);
    }

    pub(in crate::tabs) fn render_close_choice(
        &self,
        choice: &Choice,
        card: Div,
        cx: &Context<Self>,
    ) -> Div {
        let ui = Theme::get(cx).ui();
        let detached = choice.background.as_ref().map_or(0, |b| b.ids.len());
        let total = choice.live.len() + detached;
        let ending = if choice.include_background {
            total
        } else {
            choice.live.len()
        };
        let single = total == 1;
        let heading = if choice.automatic {
            if single {
                "End session?"
            } else {
                "End sessions?"
            }
        } else {
            match choice.scope {
                Scope::Window if choice.quitting => "Quit GladTerm",
                Scope::Window => "Close window?",
                Scope::Tab => "Close tab?",
                Scope::Pane => "Close pane?",
                Scope::Tabs => "Close tabs",
            }
        };
        let mut content = div()
            .id("close-details")
            .min_h_0()
            .overflow_y_scroll()
            .pr_3();
        if !choice.automatic {
            let mut name = None;
            let text = if single {
                let (id, label) = match &choice.background {
                    Some(group) => (group.ids[0], group.labels[0].clone()),
                    None => {
                        let mut pages = self.closing_sessions(&choice.live);
                        let page = pages.next().unwrap().1.read(cx);
                        (page.view.id, session_label(page))
                    }
                };
                name = (label != session_title(id)).then_some(label);
                msg(
                    "Session {} will continue running in the background. You can reconnect to it from the Sessions pane.",
                    &[&format_args!("(PTY) {id}")],
                )
            } else {
                msg(
                    "{} terminal sessions will continue running in the background. You can reconnect to them from the Sessions pane.",
                    &[&total],
                )
            };
            let shortcut = self.keys.label(gladterm_control::Action::Sessions);
            let name = name.map(|name| {
                div()
                    .text_color(rgb(ui.link))
                    .child(crate::speech::text(name))
            });
            content = content
                .children(name)
                .child(
                    div()
                        .mb_2()
                        .child(crate::speech::text(if shortcut.is_empty() {
                            text
                        } else {
                            format!("{text} ({shortcut})")
                        })),
                );
        }
        content = content.child(
            div()
                .text_color(rgb(ui.muted))
                .child(crate::speech::text(tr(
                    "Ending a session deletes its terminal history for everyone.",
                ))),
        );
        if let Some(group) = &choice.background {
            if !choice.live.is_empty() {
                let labels = self
                    .closing_sessions(&choice.live)
                    .map(|(_, p)| session_label(p.read(cx)))
                    .collect::<Vec<_>>()
                    .join(", ");
                content = content
                    .child(div().mt_2().font_weight(FontWeight::SEMIBOLD).child(
                        crate::speech::text(format!("{} ({})", tr("Tabs"), choice.live.len())),
                    ))
                    .child(div().child(crate::speech::text(labels)));
            }
            let labels = group.labels.join(", ");
            content =
                content
                    .child(div().mt_2().font_weight(FontWeight::SEMIBOLD).child(
                        crate::speech::text(format!(
                            "{} ({})",
                            tr("Sessions without tabs"),
                            detached
                        )),
                    ))
                    .child(div().child(crate::speech::text(labels)));
        }
        let busy = choice
            .background
            .as_ref()
            .filter(|_| choice.include_background)
            .map_or(&[][..], |g| g.busy.as_slice());
        let risk_count = choice.risks.len() + busy.len();
        if risk_count != 0 {
            let warning = if risk_count == 1 {
                tr("A program may still be running. Unsaved work may be lost.").to_owned()
            } else {
                msg(
                    "Programs may still be running in {} sessions. Unsaved work may be lost.",
                    &[&risk_count],
                )
            };
            content = content
                .child(
                    div()
                        .mt_3()
                        .mb_1()
                        .text_color(rgb(ui.warning))
                        .child(crate::speech::text(warning)),
                )
                .children(choice.risks.iter().enumerate().map(|(i, label)| {
                    div()
                        .id(("risk", i))
                        .child(crate::speech::text(label.clone()))
                }))
                .children(busy.iter().enumerate().map(|(i, (label, target))| {
                    let program = target
                        .as_ref()
                        .map_or(tr("Status unknown"), |t| t.program.as_str());
                    div()
                        .id(("busy", i))
                        .child(crate::speech::text(format!("{label} · {program}")))
                }));
        }
        let control = |action, label| {
            let text = if action == Action::End && ending != 1 {
                msg("End {} sessions", &[&ending])
            } else {
                tr(label).to_owned()
            };
            picker::frame(label, text.clone())
                .map(|s| {
                    if action == Action::End {
                        s.bg(rgb(ui.danger))
                            .text_color(rgb(ui.error))
                            .hover(|s| s.bg(rgb(ui.danger_hover)))
                    } else {
                        crate::button::colors(s, ui, action == Action::Keep)
                    }
                })
                .child(text)
                .border_2()
                .border_color(if choice.focus == action {
                    rgb(ui.accent)
                } else {
                    gpui::rgba(0)
                })
                // The panel keeps the keyboard, and readers follow its choice.
                .when(choice.focus == action, |s| s.aria_active_descendant())
                .on_click(
                    cx.listener(move |tabs, _, w, cx| tabs.choose_close_action(action, w, cx)),
                )
        };
        let checkbox = |action: Action, label: &'static str, checked: bool| {
            div().flex().child(
                div()
                    .id(label)
                    .role(Role::CheckBox)
                    .aria_label(tr(label))
                    .aria_toggled(checked.into())
                    .when(choice.focus == action, |s| s.aria_active_descendant())
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded_md()
                    .border_2()
                    .px_1()
                    .py_1()
                    .border_color(if choice.focus == action {
                        rgb(ui.accent)
                    } else {
                        gpui::rgba(0)
                    })
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .child(crate::icons::checkbox(checked, ui))
                    .child(tr(label))
                    .on_click(
                        cx.listener(move |tabs, _, w, cx| tabs.choose_close_action(action, w, cx)),
                    ),
            )
        };
        card.child(
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(crate::speech::text(tr(heading))),
                )
                .child(self.review_button(choice.focus == Action::Sessions, cx))
                .child(Self::panel_close(cx)),
        )
        .child(crate::scrollbar::Panel(content))
        .when(!choice.automatic, |card| {
            card.child(
                div()
                    .flex()
                    .flex_col()
                    .when(choice.mixed(), |rows| {
                        rows.child(checkbox(
                            Action::Background,
                            "Also end sessions without tabs",
                            choice.include_background,
                        ))
                    })
                    .child(checkbox(
                        Action::Remember,
                        "Remember my choice",
                        choice.remember,
                    )),
            )
        })
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_end()
                .gap_2()
                .child(control(Action::Cancel, "Cancel"))
                .child(control(Action::End, "End session"))
                .when(!choice.automatic, |row| {
                    row.child(control(Action::Keep, "Keep running"))
                }),
        )
    }
}
