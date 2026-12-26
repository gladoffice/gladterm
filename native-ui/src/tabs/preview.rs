//! The popups below the Tools and Notifications buttons. Hovering over a button
//! shows a preview that leaves focus alone. A click or shortcut opens the same
//! popup with the keyboard in it.
use super::{Action, Tabs, launcher::Launcher, notifications::List, toolbar::Content, tools::Menu};
use crate::{Handoff, platform::shortcuts::words, theme::Theme};
use gladterm_control::Action as Cmd;
use gpui::{
    App, Bounds, Context, Div, FocusHandle, Pixels, Stateful, Task, Window, canvas, prelude::*, rgb,
};
use std::{cell::Cell, rc::Rc, time::Duration};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Which {
    Tools,
    Notifications,
}

#[derive(Default)]
pub(super) struct Button {
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The popup closed under the pointer, which must not hover it open again.
    pub dismissed: bool,
}

impl Button {
    pub fn bounds(&self) -> Bounds<Pixels> {
        self.bounds.get()
    }

    /// Belongs into the button, which must be positioned.
    pub fn track(&self) -> impl IntoElement + use<> {
        let bounds = self.bounds.clone();
        canvas(move |area, _, _| bounds.set(area), |_, _, _, _| ())
            .absolute()
            .size_full()
    }
}

pub(super) enum Popup {
    Tools(Menu),
    Notifications(List),
}

impl Popup {
    pub fn which(&self) -> Which {
        match self {
            Self::Tools(_) => Which::Tools,
            Self::Notifications(_) => Which::Notifications,
        }
    }

    fn over(&self) -> bool {
        match self {
            Self::Tools(menu) => menu.over.is_some(),
            Self::Notifications(list) => list.over,
        }
    }
}

/// The popup while it is only a preview.
#[derive(Default)]
pub(super) struct Preview {
    pub popup: Option<Popup>,
    button: Option<Which>,
    transition: Option<Task<()>>,
}

impl Preview {
    pub fn of(popup: Popup) -> Self {
        Self {
            popup: Some(popup),
            ..Default::default()
        }
    }
}

impl Tabs {
    /// The open popup, with or without the keyboard in it.
    pub(super) fn popup(&self) -> Option<&Popup> {
        match self.view_menu.as_ref().map(|menu| &menu.content) {
            Some(Content::Popup(popup)) => Some(popup),
            Some(_) => None,
            None => self.launcher.preview.popup.as_ref(),
        }
    }

    pub(super) fn popup_mut(&mut self) -> Option<&mut Popup> {
        match self.view_menu.as_mut().map(|menu| &mut menu.content) {
            Some(Content::Popup(popup)) => Some(popup),
            Some(_) => None,
            None => self.launcher.preview.popup.as_mut(),
        }
    }

    pub(super) fn shows_popup(&self, which: Which) -> bool {
        self.popup().is_some_and(|popup| popup.which() == which)
    }

    fn popup_button_state(&mut self, which: Which) -> &mut Button {
        match which {
            Which::Tools => &mut self.tools_button,
            Which::Notifications => &mut self.bell,
        }
    }

    fn popup_content(&self, which: Which, keyboard: bool, w: &Window, cx: &App) -> Popup {
        match which {
            Which::Tools => Popup::Tools(self.tools_content(keyboard, w, cx)),
            Which::Notifications => Popup::Notifications(self.notifications_content(keyboard, cx)),
        }
    }

    /// Open a popup and keep it open. `keyboard` also selects its first row.
    pub(super) fn open_popup(
        &mut self,
        which: Which,
        keyboard: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let popup = self.popup_content(which, keyboard, w, cx);
        self.show_content(Content::Popup(popup), w, cx);
        self.show_board(cx);
    }

    /// Show a popup without the keyboard, until the next key or click.
    pub(super) fn show_preview(&mut self, which: Which, w: &mut Window, cx: &mut Context<Self>) {
        self.close_launcher(w, cx);
        self.launcher.preview = Preview::of(self.popup_content(which, false, w, cx));
        self.show_board(cx);
        cx.notify();
    }

    /// The popup closes. Do not let its button open it again before the pointer
    /// has left.
    pub(super) fn popup_dismissed(&mut self, popup: &Popup, w: &Window) {
        let button = self.popup_button_state(popup.which());
        button.dismissed = button.bounds().contains(&w.mouse_position());
    }

    fn hover_button(&mut self, which: Which, over: bool, w: &mut Window, cx: &mut Context<Self>) {
        let keyboard = self.view_menu.is_some() || self.launcher_has_keyboard();
        let button = self.popup_button_state(which);
        if keyboard || button.dismissed {
            button.dismissed &= over;
            return;
        }
        let preview = &mut self.launcher.preview;
        if over {
            if preview.popup.as_ref().is_none_or(|p| p.which() != which) {
                // Take the place of the neighboring button's popup.
                self.launcher = Launcher::default();
                cx.notify();
            }
            self.launcher.preview.button = Some(which);
        } else if preview.button == Some(which) {
            preview.button = None;
        } else {
            // The pointer is on the other button by now.
            return;
        }
        self.update_hover(w, cx);
    }

    /// Open or close the preview once the pointer rests. A popup with the
    /// keyboard in it stays.
    pub(super) fn update_hover(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.view_menu.is_some() {
            return;
        }
        let preview = &mut self.launcher.preview;
        preview.transition = None;
        let button = preview.button;
        let over = button.is_some() || preview.popup.as_ref().is_some_and(Popup::over);
        if over == preview.popup.is_some() {
            return;
        }
        let mut last = w.mouse_position();
        preview.transition = Some(cx.spawn_in(w, async move |this, cx| {
            loop {
                async_io::Timer::after(Duration::from_millis(if over { 180 } else { 200 })).await;
                let wait = this.update_in(cx, |tabs, w, cx| {
                    let now = w.mouse_position();
                    if let Some(Popup::Tools(menu)) = &tabs.launcher.preview.popup
                        && menu.heading_in(last, now)
                    {
                        last = now;
                        return true;
                    }
                    let show = button.filter(|_| {
                        w.is_window_hovered()
                            && tabs.panel.is_none()
                            && tabs.view_menu.is_none()
                            && tabs.drag.is_none()
                            && !cx.has_active_drag()
                    });
                    tabs.launcher.preview.popup =
                        show.map(|which| tabs.popup_content(which, false, w, cx));
                    tabs.show_board(cx);
                    cx.notify();
                    false
                });
                if !matches!(wait, Ok(true)) {
                    break;
                }
            }
        }));
    }

    /// Close the popup and do what its row says.
    pub(super) fn run_popup(
        &mut self,
        action: Action,
        keyboard: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.view_menu.is_some() {
            self.menu_action(Handoff::Tab(action), keyboard, w, cx);
        } else {
            self.choose_action(action, w, cx);
        }
    }

    /// Give a button in the title bar its popup.
    pub(super) fn popup_button(
        &self,
        which: Which,
        button: Stateful<Div>,
        w: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let theme = Theme::get(cx);
        let open = self.shows_popup(which);
        let cmd = match which {
            Which::Tools => Cmd::Tools,
            Which::Notifications => Cmd::Notifications,
        };
        button
            .when(w.is_a11y_active(), |s| {
                let shortcut = self.keys.label(cmd);
                s.aria_expanded(open).when(!shortcut.is_empty(), |s| {
                    s.aria_keyshortcuts(words(shortcut))
                })
            })
            .when(open, |s| s.bg(rgb(theme.toolbar.mix(theme.accent, 17).0)))
            .on_hover(cx.listener(move |tabs, over, w, cx| tabs.hover_button(which, *over, w, cx)))
            .on_click(cx.listener(move |tabs, _, w, cx| tabs.open_popup(which, false, w, cx)))
    }

    pub(super) fn render_popup(
        &self,
        popup: &Popup,
        focus: Option<&FocusHandle>,
        w: &Window,
        cx: &Context<Self>,
    ) -> Div {
        match popup {
            Popup::Tools(menu) => self.render_tools(menu, cx),
            Popup::Notifications(list) => self.render_notifications(list, focus, w, cx),
        }
    }
}
