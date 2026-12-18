//! Reset only the two preference files owned by this profile.
use super::{super::preferences::button, SettingsWindow};
use crate::{
    i18n::{msg, tr},
    theme::{Preferences, Theme},
};
use gpui::{
    Context, Div, FocusHandle, FontWeight, KeyDownEvent, Modifiers, MouseButton, Role, Window, div,
    prelude::*, px, rgb, rgba,
};

pub(super) struct Confirmation {
    previous: FocusHandle,
    confirm: bool,
    error: Option<String>,
}

impl SettingsWindow {
    pub(super) fn ask_reset(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.editor.composing(cx) || self.hosts.composing(cx) || !self.shortcuts.can_navigate(cx)
        {
            return;
        }
        self.reset = Some(Confirmation {
            previous: w.focused(cx).unwrap_or_else(|| self.focus.clone()),
            confirm: false,
            error: None,
        });
        w.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn reset_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        w.prevent_default();
        let k = &e.keystroke;
        if e.is_held
            || !(k.modifiers == Modifiers::default()
                || k.key == "tab" && k.modifiers == Modifiers::shift())
        {
            return;
        }
        let dialog = self.reset.as_mut().unwrap();
        match k.key.as_str() {
            "tab" | "left" | "right" => {
                dialog.confirm = !dialog.confirm;
                cx.notify();
            }
            "escape" => self.finish_reset(false, w, cx),
            "enter" | "space" => {
                let confirm = dialog.confirm;
                self.finish_reset(confirm, w, cx);
            }
            _ => {}
        }
    }

    fn finish_reset(&mut self, confirm: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(mut dialog) = self.reset.take() else {
            return;
        };
        if !confirm {
            w.focus(&dialog.previous, cx);
            cx.notify();
            return;
        }
        let result = self
            .main
            .update(cx, |tabs, w, cx| -> anyhow::Result<()> {
                let previous = Preferences::load()?;
                let defaults = Preferences::default();
                defaults.save().map_err(|e| {
                    anyhow::anyhow!(msg(
                        "Check write access to gladterm/settings.json. {}",
                        &[&e]
                    ))
                })?;
                if let Err(e) = tabs.keys.reset() {
                    previous.save()?;
                    return Err(e);
                }
                tabs.apply_preferences(defaults, w, cx);
                Ok(())
            })
            .and_then(|result| result);
        match result {
            Ok(()) => self.close(w, cx),
            Err(error) => {
                dialog.error = Some(format!("{error:#}"));
                dialog.confirm = false;
                self.reset = Some(dialog);
                cx.notify();
            }
        }
    }
}

impl Confirmation {
    pub(super) fn render(&self, cx: &Context<SettingsWindow>) -> gpui::Stateful<Div> {
        let ui = Theme::get(cx).ui();
        let title = tr("Reset all settings?");
        let action = |confirm| {
            let label = if confirm {
                tr("Reset all")
            } else {
                tr("Cancel")
            };
            button(cx, ui, label)
                .px_4()
                .py_2()
                .border_2()
                .border_color(if self.confirm == confirm {
                    rgb(ui.link)
                } else {
                    rgba(0)
                })
                .when(confirm, |s| {
                    s.bg(rgb(ui.accent))
                        .text_color(rgb(ui.on_accent))
                        .hover(|s| s.bg(rgb(ui.accent_hover)))
                })
                .on_click(cx.listener(move |s, _, w, cx| s.finish_reset(confirm, w, cx)))
        };
        let card = div()
            .id("reset-confirmation")
            .role(Role::Dialog)
            .aria_label(title)
            .w(px(500.))
            .flex()
            .flex_col()
            .gap_3()
            .p_6()
            .rounded_xl()
            .shadow_lg()
            .border_1()
            .border_color(rgb(ui.border))
            .bg(rgb(ui.panel))
            .text_color(rgb(ui.text))
            .text_size(crate::theme::ui_text(cx,15.))
            .line_height(crate::theme::ui_text(cx,22.))
            .child(div().text_size(crate::theme::ui_text(cx,19.)).font_weight(FontWeight::SEMIBOLD).child(title))
            .child(tr("This resets all preferences and keyboard shortcuts. Hosts, custom ACP agents, installed plugins and sessions will be kept."))
            .child(div().text_color(rgb(ui.warning)).child(tr("Changes you haven’t saved will be discarded.")))
            .when_some(self.error.clone(), |d, error| d.child(div().text_color(rgb(ui.error)).child(error)))
            .child(div().mt_2().flex().justify_end().gap_2().child(action(false)).child(action(true)));
        div()
            .id("reset-overlay")
            .occlude()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000077))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .child(card)
    }
}
