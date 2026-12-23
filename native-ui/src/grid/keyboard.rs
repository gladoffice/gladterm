//! Enhanced reporting is negotiated by the foreground program. Plain text
//! still goes through the input method unless all keys were requested.
use super::{Client, Frame, Preferences};
use gladterm_control::Action;
use gpui::{Context, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, Window};

fn code(k: &Keystroke) -> Option<(u32, char)> {
    Some(match k.key.as_str() {
        "enter" => (13, 'u'),
        "tab" => (9, 'u'),
        "backspace" => (127, 'u'),
        "escape" => (27, 'u'),
        "space" => (32, 'u'),
        "up" => (1, 'A'),
        "down" => (1, 'B'),
        "right" => (1, 'C'),
        "left" => (1, 'D'),
        "home" => (1, 'H'),
        "end" => (1, 'F'),
        "insert" => (2, '~'),
        "delete" => (3, '~'),
        "pageup" => (5, '~'),
        "pagedown" => (6, '~'),
        "f1" => (1, 'P'),
        "f2" => (1, 'Q'),
        "f3" => (13, '~'),
        "f4" => (1, 'S'),
        "f5" => (15, '~'),
        "f6" => (17, '~'),
        "f7" => (18, '~'),
        "f8" => (19, '~'),
        "f9" => (20, '~'),
        "f10" => (21, '~'),
        "f11" => (23, '~'),
        "f12" => (24, '~'),
        s if s.len() > 1 && s.starts_with('f') => {
            let n = s[1..].parse::<u32>().ok()?;
            if !(13..=35).contains(&n) {
                return None;
            }
            (57363 + n, 'u')
        }
        s if s.chars().count() == 1 => (s.chars().next()?.to_ascii_lowercase() as u32, 'u'),
        _ => return None,
    })
}

impl Frame {
    pub(super) fn enhanced(&self, k: &Keystroke, event: u8) -> Option<Vec<u8>> {
        let flags = self.terminal.keyboard;
        let xterm = self.terminal.modify_keys;
        if flags == 0 && xterm == 0 {
            return None;
        }
        let m = k.modifiers;
        let mods = 1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.control as u8 + 8 * m.platform as u8;
        let (key, end) = code(k)?;
        let special = matches!(k.key.as_str(), "enter" | "tab" | "backspace" | "escape");
        if flags == 0 {
            if event != 3
                && mods != 1
                && end == 'u'
                && (special || m.control || m.alt)
                && (xterm == 2 || special || m.shift && m.control)
            {
                return Some(format!("\x1b[27;{mods};{key}~").into_bytes());
            }
            return None;
        }
        let all = flags & 8 != 0;
        let events = flags & 2 != 0;
        if event == 3 && !events {
            return None;
        }
        if special && key != 27 && !all && (mods == 1 || event == 3) {
            return None;
        }
        if end == 'u' && key < 57344 && !all && !special && !m.control && !m.alt && !m.platform {
            return None;
        }
        if !all && flags & 1 == 0 && end == 'u' && !events {
            return None;
        }
        let mut seq = String::from("\x1b[");
        let text = k
            .key_char
            .as_deref()
            .filter(|s| !s.is_empty() && !s.chars().any(char::is_control));
        let associated =
            flags & 16 != 0 && event != 3 && !m.control && !m.alt && !m.platform && text.is_some();
        let kind = events && event != 1;
        if key != 1 || mods != 1 || kind || associated {
            seq.push_str(&key.to_string());
        }
        if flags & 4 != 0 && end == 'u' && m.shift && !special {
            let shifted = text
                .and_then(|s| s.chars().next())
                .or_else(|| char::from_u32(key).map(|c| c.to_ascii_uppercase()));
            if let Some(ch) = shifted
                && ch as u32 != key
            {
                seq.push_str(&format!(":{}", ch as u32))
            }
        }
        if mods != 1 || kind || associated {
            seq.push_str(&format!(";{mods}"))
        }
        if kind {
            seq.push_str(&format!(":{event}"))
        }
        if associated && let Some(s) = text {
            seq.push(';');
            seq.push_str(
                &s.chars()
                    .map(|c| (c as u32).to_string())
                    .collect::<Vec<_>>()
                    .join(":"),
            )
        }
        seq.push(end);
        Some(seq.into_bytes())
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
                // A program can read a copied picture itself after Ctrl+V.
                "v" if prefs.ctrl_v_paste
                    && !cx.read_from_clipboard().is_some_and(|item| {
                        item.text().is_none()
                            && item
                                .entries()
                                .iter()
                                .any(|e| matches!(e, gpui::ClipboardEntry::Image(_)))
                    }) =>
                {
                    Some(Action::Paste)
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
        if let Some(data) = self
            .frame
            .enhanced(k, if e.is_held { 2 } else { 1 })
            .or_else(|| self.frame.key(k))
        {
            if self.accepts_grid_input()
                && self.frame.terminal.keyboard & 2 != 0
                && !e.is_held
                && let Some(up) = self.frame.enhanced(k, 3)
            {
                self.grid.releases.insert(k.key.clone(), up);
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
