//! Enhanced reporting is negotiated by the foreground program. Plain text
//! still goes through the input method unless all keys were requested.
use super::{Client, Frame, Grid, Preferences};
use crate::input::{Event, Key, Modes};
use gladterm_control::Action;
use gpui::{Context, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, Window};

pub(super) fn key(k: &Keystroke) -> Key<'_> {
    let m = k.modifiers;
    Key {
        name: &k.key,
        text: k.key_char.as_deref(),
        shift: m.shift,
        alt: m.alt,
        control: m.control,
        platform: m.platform,
    }
}

impl Frame {
    /// The Escape key in the encoding that the program asked for.
    pub(crate) fn escape(&self) -> Vec<u8> {
        let key = Keystroke {
            key: "escape".into(),
            ..Default::default()
        };
        self.enhanced(&key, Event::Press)
            .unwrap_or_else(|| vec![0x1b])
    }

    /// The same for Shift+Tab.
    pub(crate) fn back_tab(&self) -> Vec<u8> {
        let key = Keystroke {
            key: "tab".into(),
            modifiers: Modifiers::shift(),
            ..Default::default()
        };
        self.enhanced(&key, Event::Press)
            .unwrap_or_else(|| b"\x1b[Z".to_vec())
    }

    pub(super) fn input_modes(&self) -> Modes {
        Modes {
            app_cursor: self.mode("app_cursor"),
            keyboard: self.terminal.keyboard,
            modify_keys: self.terminal.modify_keys,
        }
    }

    pub(super) fn enhanced(&self, k: &Keystroke, event: Event) -> Option<Vec<u8>> {
        key(k).enhanced(self.input_modes(), event)
    }

    /// GPUI leaves out Shift for a symbol such as `>`, but modifyOtherKeys
    /// reports it. Only the window knows whether it is held: some keyboards have
    /// a key for `>` or `!` alone.
    pub(super) fn with_shift(&self, k: &Keystroke, held: Modifiers) -> Keystroke {
        let mut k = k.clone();
        let modes = self.input_modes();
        k.modifiers.shift |= held.shift && modes.keyboard == 0 && modes.modify_keys != 0;
        k
    }
}

#[cfg(test)]
pub(crate) fn all_keys(k: &Keystroke) -> Vec<u8> {
    let modes = Modes {
        app_cursor: false,
        keyboard: 8,
        modify_keys: 0,
    };
    key(k).enhanced(modes, Event::Press).unwrap()
}

impl Grid {
    /// Whether to ignore this key as a Return right after an error, in whatever
    /// encoding. Its repeats follow it, even when the error is old by then. Its
    /// release is never sent, because no press is noted for it.
    fn ignores_return(&mut self, k: &Keystroke, held: bool, just_warned: bool) -> bool {
        let control = k.modifiers.control && matches!(k.key.as_str(), "j" | "m");
        if k.key != "enter" && !control {
            return false;
        }
        self.return_ignored = just_warned || held && self.return_ignored;
        self.return_ignored
    }
}

impl Client {
    pub(crate) fn terminal_key(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let k = &*crate::platform::input::terminal_key(&e.keystroke, cx);
        // Keep explicit shortcuts ahead of these aliases and let the PTY
        // negotiate Ctrl+C normally when there is no selection.
        if k.modifiers == Modifiers::control() {
            let prefs = cx.global::<Preferences>();
            let command = match k.key.as_str() {
                "c" if prefs.ctrl_c_copy && self.grid.selection.is_some() => Some(Action::Copy),
                // Reading the clipboard can take long, so a held key never does.
                "v" if prefs.ctrl_v_paste && (e.is_held || self.view.watching()) => {
                    Some(Action::Paste)
                }
                "v" if prefs.ctrl_v_paste => {
                    let item = cx.read_from_clipboard();
                    // A program can read a copied picture itself after Ctrl+V.
                    let picture = item.as_ref().is_some_and(|item| {
                        let is_image = |e: &_| matches!(e, gpui::ClipboardEntry::Image(_));
                        item.text().is_none() && item.entries().iter().any(is_image)
                    });
                    if !picture {
                        if let Some(item) = item {
                            gpui::EntityInputHandler::paste(self, item, window, cx);
                        }
                        return cx.stop_propagation();
                    }
                    None
                }
                _ => None,
            };
            if let Some(command) = command {
                if !e.is_held {
                    self.terminal_command(command, window, cx);
                }
                cx.stop_propagation();
                return;
            }
        }
        if k.modifiers.secondary(cx)
            && k.modifiers.shift
            && !k.modifiers.alt
            && !self.frame.mode("alt")
            && !self.frame.terminal.prompts.is_empty()
            && matches!(k.key.as_str(), "up" | "down")
        {
            let prompts = &self.frame.terminal.prompts;
            let delta = if k.key == "up" {
                prompts
                    .iter()
                    .rev()
                    .find(|&&y| y < 0)
                    .map(|y| y.saturating_neg())
                    .unwrap_or_default()
            } else {
                prompts
                    .iter()
                    .find(|&&y| y > 0)
                    .map(|y| -*y)
                    .unwrap_or(i32::MIN)
            };
            if !self.view.watching()
                && delta != 0
                && let Err(err) = self.view.scroll(delta)
            {
                self.status(err, cx)
            }
            cx.stop_propagation();
            return;
        }
        if self.frame.terminal.keyboard == 0
            && let Some(data) = crate::platform::shortcuts::line_editing(k)
        {
            self.raw(data.to_vec(), window, cx);
            return cx.stop_propagation();
        }
        if crate::platform::input::system_key(k) {
            return;
        }
        let just_warned = self.view.just_warned();
        if self.grid.ignores_return(k, e.is_held, just_warned) {
            return cx.stop_propagation();
        }
        let k = &self.frame.with_shift(k, window.modifiers());
        if let Some(data) = self
            .frame
            .enhanced(
                k,
                if e.is_held {
                    Event::Repeat
                } else {
                    Event::Press
                },
            )
            .or_else(|| self.frame.key(k))
        {
            // Fcitx5 repeats a held key as a release and a press, so a repeat
            // needs a release, too.
            if self.accepts_grid_input()
                && self.frame.terminal.keyboard & 2 != 0
                && let Some(up) = self.frame.enhanced(k, Event::Release)
            {
                // The event of the release has the name on the key.
                self.grid.releases.insert(e.keystroke.key.clone(), up);
            }
            self.raw(data, window, cx);
            cx.stop_propagation();
        }
    }

    pub(crate) fn release(&mut self, e: &KeyUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(data) = self.grid.releases.remove(&e.keystroke.key)
            && self.frame.terminal.keyboard & 2 != 0
            && self.grid.mark.is_empty()
            && w.is_window_active()
        {
            self.raw(data, w, cx)
        }
    }
}

#[test]
fn a_return_right_after_an_error_is_ignored_with_its_repeats() {
    let mut grid = Grid::default();
    let mut ignored = |key: &'static str, held, just_warned| {
        let key = Keystroke::parse(key).unwrap();
        grid.ignores_return(&key, held, just_warned)
    };
    for key in ["enter", "shift-enter", "ctrl-m", "ctrl-j"] {
        assert!(ignored(key, false, true), "{key}");
        // Held until the error is old, also while another key is pressed.
        assert!(ignored(key, true, false), "{key}");
        assert!(!ignored("a", false, true));
        assert!(ignored(key, true, false), "{key}");
        // A new press counts again, and so do its repeats.
        assert!(!ignored(key, false, false), "{key}");
        assert!(!ignored(key, true, false), "{key}");
        // One that was held before the error stops, too.
        assert!(ignored(key, true, true), "{key}");
    }
}
