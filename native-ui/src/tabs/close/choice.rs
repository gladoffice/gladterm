//! Window close and tab close share the prompt but remember separate choices.
use super::{HashSet, Mode, Panel, Tabs, session_label, tr};
use crate::{
    i18n::msg,
    tabs::picker::button,
    theme::{ClosePolicy, Preferences, Theme},
};
use gpui::{Context, Div, FontWeight, KeyDownEvent, Role, Window, div, prelude::*, rgb};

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
    Remember,
    Cancel,
    End,
    Keep,
}

pub(in crate::tabs) struct Choice {
    scope: Scope,
    keys: HashSet<u64>,
    live: HashSet<u64>,
    remember: bool,
    warning: bool,
    focus: Action,
}

impl Choice {
    pub(in crate::tabs) fn title(&self) -> &'static str {
        if self.warning {
            return "GladTerm · End session";
        }
        match self.scope {
            Scope::Window => "GladTerm · Close window",
            Scope::Tab => "GladTerm · Close tab",
            Scope::Tabs => "GladTerm · Close tabs",
            Scope::Pane => "GladTerm · Close pane",
        }
    }

    fn remember(&self, policy: ClosePolicy, cx: &mut Context<Tabs>) -> anyhow::Result<()> {
        if self.remember {
            let mut disk = Preferences::load()?;
            self.scope.set(&mut disk, policy);
            disk.save()?;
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
        if live.is_empty() || policy == ClosePolicy::Keep {
            if scope == Scope::Window {
                return self.save_before_close(w, cx);
            }
            self.detach_pages(&keys, w, cx);
            return false;
        }
        let choice = Choice {
            scope,
            keys,
            live,
            remember: false,
            warning: false,
            focus: Action::Keep,
        };
        if policy == ClosePolicy::End {
            self.check_running(choice, w, cx);
        } else {
            self.present(Panel::ChooseClose(choice), w, cx);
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

    fn check_running(&mut self, mut choice: Choice, w: &mut Window, cx: &mut Context<Self>) {
        if !cx.global::<Preferences>().confirm_running {
            return self.commit_close(choice, ClosePolicy::End, w, cx);
        }
        // Queue checks together, only when ending sessions. An unavailable status
        // (including a disconnected service) never counts as an idle shell.
        let checks: Vec<_> = self
            .closing_sessions(&choice.live)
            .map(|(_, page)| page.read(cx).view.check_idle())
            .collect();
        self.present(Panel::Busy, w, cx);
        cx.spawn_in(w, async move |this, cx| {
            for check in checks {
                if let Ok(rx) = check
                    && let Ok(Ok(reply)) = rx.recv().await
                    && reply.idle_shell
                {
                    continue;
                }
                choice.warning = true;
                choice.focus = Action::Cancel;
                break;
            }
            let _ = this.update_in(cx, |tabs, w, cx| {
                if choice.warning {
                    tabs.present(Panel::ChooseClose(choice), w, cx);
                } else {
                    tabs.commit_close(choice, ClosePolicy::End, w, cx);
                }
            });
        })
        .detach();
    }

    fn commit_close(
        &mut self,
        choice: Choice,
        policy: ClosePolicy,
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
            self.end_pages(
                choice.keys,
                Some(&choice.live),
                choice.scope == Scope::Window,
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
        let Some(Panel::ChooseClose(mut choice)) = self.panel.take() else {
            return;
        };
        match action {
            Action::Remember => {
                choice.remember = !choice.remember;
                self.panel = Some(Panel::ChooseClose(choice));
                cx.notify();
            }
            Action::Cancel => self.show(w, cx),
            Action::Keep => self.commit_close(choice, ClosePolicy::Keep, w, cx),
            Action::End if choice.warning => self.commit_close(choice, ClosePolicy::End, w, cx),
            Action::End => self.check_running(choice, w, cx),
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
                let items: &[Action] = if choice.warning {
                    &[Action::Cancel, Action::End]
                } else {
                    &[Action::Remember, Action::Cancel, Action::End, Action::Keep]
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
        let single = choice.live.len() == 1;
        let heading = if choice.warning {
            if single {
                "End session?"
            } else {
                "End sessions?"
            }
        } else {
            match choice.scope {
                Scope::Window => "Close window?",
                Scope::Tab => "Close tab?",
                Scope::Pane => "Close pane?",
                Scope::Tabs => "Close tabs",
            }
        };
        let pages = || self.closing_sessions(&choice.live).map(|(_, p)| p.read(cx));
        let content = div().id("close-details").min_h_0().overflow_y_scroll();
        let content = if choice.warning {
            let labels = pages().map(session_label).collect::<Vec<_>>().join(", ");
            content.child(div().text_color(rgb(ui.warning)).child(labels))
                .child(tr(if single {
                    "This stops the program and deletes its terminal history for everyone. Unsaved work may be lost."
                } else {
                    "This stops running programs and deletes the terminal history of these sessions for everyone. Unsaved work may be lost."
                }))
        } else {
            let text = if single {
                let page = pages().next().unwrap();
                msg(
                    "Session {} will continue running in the background. You can reconnect to it from the Sessions pane.",
                    &[&page.view.id],
                )
            } else {
                msg(
                    "{} terminal sessions will continue running in the background. You can reconnect to them from the Sessions pane.",
                    &[&choice.live.len()],
                )
            };
            let shortcut = self.keys.label(gladterm_control::Action::Sessions);
            content.child(if shortcut.is_empty() {
                text
            } else {
                format!("{text} ({shortcut})")
            })
        };
        let control = |action, label| {
            button(ui, label)
                .border_2()
                .border_color(if choice.focus == action {
                    rgb(ui.accent)
                } else {
                    gpui::rgba(0)
                })
                .on_click(
                    cx.listener(move |tabs, _, w, cx| tabs.choose_close_action(action, w, cx)),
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
                        .child(tr(heading)),
                )
                .child(Self::panel_close(cx)),
        )
        .child(content)
        .when(!choice.warning, |card| {
            card.child(
                div().flex().child(
                    div()
                        .id("remember-close")
                        .role(Role::CheckBox)
                        .aria_label(tr("Remember my choice"))
                        .aria_toggled(choice.remember.into())
                        .flex()
                        .items_center()
                        .gap_2()
                        .rounded_md()
                        .border_2()
                        .px_1()
                        .py_1()
                        .border_color(if choice.focus == Action::Remember {
                            rgb(ui.accent)
                        } else {
                            gpui::rgba(0)
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(ui.hover)))
                        .child(crate::icons::checkbox(choice.remember, ui))
                        .child(tr("Remember my choice"))
                        .on_click(cx.listener(|tabs, _, w, cx| {
                            tabs.choose_close_action(Action::Remember, w, cx)
                        })),
                ),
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
                .child(
                    control(
                        Action::End,
                        if single {
                            "End session"
                        } else {
                            "End sessions"
                        },
                    )
                    .bg(rgb(0x432733))
                    .text_color(rgb(0xffb2b5))
                    .hover(|s| s.bg(rgb(0x61313a))),
                )
                .when(!choice.warning, |row| {
                    row.child(
                        control(Action::Keep, "Keep running")
                            .bg(rgb(ui.accent))
                            .text_color(rgb(ui.on_accent))
                            .hover(|s| s.bg(rgb(ui.accent_hover))),
                    )
                }),
        )
    }
}
