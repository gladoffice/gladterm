//! Host the field menu above panels and popovers. Capture keys before Enter
//! can submit a form, open a path, or send a Chat draft.
use super::{Tabs, search_window::SearchWindow, settings_window::SettingsWindow};
use crate::{
    chat_view::{Draft, TextEdit},
    context_menu::Actions,
};
use gpui::{Context, Div, KeyDownEvent, WeakEntity, Window, prelude::*};

pub(super) struct InputMenu {
    field: WeakEntity<Draft>,
    actions: Actions<TextEdit>,
}

// A click on a deferred menu is outside the original field’s hitbox. Keep
// its form alive through mouse-down so the command can edit it on mouse-up.
pub(crate) fn active(w: &Window, cx: &gpui::App) -> bool {
    w.root::<Tabs>()
        .flatten()
        .is_some_and(|tabs| tabs.read(cx).input_menu.is_some())
}

pub(crate) fn open(code: bool, actions: Actions<TextEdit>, w: &Window, cx: &mut Context<Draft>) {
    let menu = Some(Box::new(InputMenu {
        field: cx.weak_entity(),
        actions,
    }));
    if let Some(root) = w.root::<Tabs>().flatten() {
        if code {
            return; // The file editor owns its richer menu.
        }
        root.update(cx, |tabs, cx| {
            tabs.input_menu = menu;
            cx.notify();
        });
    } else if let Some(root) = w.root::<SettingsWindow>().flatten() {
        root.update(cx, |settings, cx| {
            settings.input_menu = menu;
            cx.notify();
        });
    } else if let Some(root) = w.root::<SearchWindow>().flatten() {
        root.update(cx, |search, cx| {
            search.input_menu = menu;
            cx.notify();
        });
    }
    cx.stop_propagation();
}

pub(super) trait Host: Sized + 'static {
    fn input(&mut self) -> &mut Option<Box<InputMenu>>;

    fn apply(&mut self, command: Option<TextEdit>, w: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.input().take() else {
            return;
        };
        cx.notify();
        if let Some(command) = command {
            let _ = menu.field.update(cx, |draft, cx| {
                if draft.canceling_composition() {
                    return;
                }
                w.focus(&draft.focus, cx);
                draft.edit(command, w, cx);
                w.notify_text_input_changed(&draft.focus);
            });
        }
    }

    fn with_input_menu(&mut self, root: Div, cx: &Context<Self>) -> Div {
        let Some(menu) = self.input() else {
            return root;
        };
        root.capture_key_down(cx.listener(|host, e: &KeyDownEvent, w, cx| {
            w.prevent_default();
            cx.stop_propagation();
            if let Some(menu) = host.input() {
                if let Some(command) = menu.actions.key(e, cx) {
                    host.apply(command, w, cx);
                } else {
                    cx.notify();
                }
            }
        }))
        .child(menu.actions.render(cx, Self::apply))
    }
}

impl Host for Tabs {
    fn input(&mut self) -> &mut Option<Box<InputMenu>> {
        &mut self.input_menu
    }
}

impl Host for SettingsWindow {
    fn input(&mut self) -> &mut Option<Box<InputMenu>> {
        &mut self.input_menu
    }
}

impl Host for SearchWindow {
    fn input(&mut self) -> &mut Option<Box<InputMenu>> {
        &mut self.input_menu
    }
}
