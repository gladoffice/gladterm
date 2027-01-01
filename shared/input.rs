//! Bytes that a terminal sends for keys and pasted text. The desktop and the
//! service use the same encoding.
use std::borrow::Cow;

/// One key. Names are lower case, such as `enter`, `pageup`, `f5` or `a`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Key<'a> {
    pub name: &'a str,
    /// The text the key would type.
    pub text: Option<&'a str>,
    pub shift: bool,
    pub alt: bool,
    pub control: bool,
    pub platform: bool,
}

/// What the program in the foreground asked for.
#[derive(Clone, Copy, Debug, Default)]
pub struct Modes {
    pub app_cursor: bool,
    /// Flags of the kitty keyboard protocol.
    pub keyboard: u8,
    /// Level of the xterm modifyOtherKeys protocol.
    pub modify_keys: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Press = 1,
    /// Only the desktop sees a held key.
    #[allow(dead_code)]
    Repeat = 2,
    Release = 3,
}

fn code(name: &str) -> Option<(u32, char)> {
    Some(match name {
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

impl Key<'_> {
    fn modifiers(&self) -> u8 {
        1 + self.shift as u8 + 2 * self.alt as u8 + 4 * self.control as u8
    }

    /// The enhanced report, if the program negotiated one for this key. Plain
    /// text still goes through the input method unless all keys were requested.
    pub fn enhanced(&self, modes: Modes, event: Event) -> Option<Vec<u8>> {
        let flags = modes.keyboard;
        let xterm = modes.modify_keys;
        if flags == 0 && xterm == 0 {
            return None;
        }
        let mods = self.modifiers() + 8 * self.platform as u8;
        let (key, end) = code(self.name)?;
        let special = matches!(self.name, "enter" | "tab" | "backspace" | "escape");
        let release = event == Event::Release;
        if flags == 0 {
            // Level 1 leaves alone what has a code already, such as Alt+Backspace.
            let reported = match self.name {
                _ if xterm == 2 => special || self.control || self.alt,
                "enter" => self.control || self.shift && !self.alt,
                "tab" => self.control,
                "backspace" | "escape" => false,
                _ => self.control && self.plain(modes).is_none(),
            };
            if !release && mods != 1 && end == 'u' && reported {
                return Some(format!("\x1b[27;{mods};{key}~").into_bytes());
            }
            return None;
        }
        let all = flags & 8 != 0;
        let events = flags & 2 != 0;
        if release && !events {
            return None;
        }
        if special && key != 27 && !all && (mods == 1 || release) {
            return None;
        }
        let command = self.control || self.alt || self.platform;
        if end == 'u' && key < 57344 && !all && !special && !command {
            return None;
        }
        if !all && flags & 1 == 0 && end == 'u' && !events {
            return None;
        }
        let mut seq = String::from("\x1b[");
        let text = self
            .text
            .filter(|s| !s.is_empty() && !s.chars().any(char::is_control));
        let associated = flags & 16 != 0 && !release && !command && text.is_some();
        let kind = events && event != Event::Press;
        if key != 1 || mods != 1 || kind || associated {
            seq.push_str(&key.to_string());
        }
        if flags & 4 != 0 && end == 'u' && self.shift && !special {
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
            seq.push_str(&format!(":{}", event as u8))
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

    /// What the desktop sends for a short press of this key. Only the desktop
    /// itself sees presses and releases apart.
    #[allow(dead_code)]
    pub fn pressed(&self, modes: Modes) -> Option<Vec<u8>> {
        let mut data = self
            .enhanced(modes, Event::Press)
            .or_else(|| self.plain(modes))
            .or_else(|| {
                let text = self.text.filter(|_| !self.control && !self.platform)?;
                Some(text.as_bytes().to_vec())
            })?;
        data.extend(self.enhanced(modes, Event::Release).unwrap_or_default());
        Some(data)
    }

    /// The bytes every terminal sends. `None` for a key that types plain text.
    pub fn plain(&self, modes: Modes) -> Option<Vec<u8>> {
        let modifier = self.modifiers();
        let suffix = match self.name {
            "up" => "A",
            "down" => "B",
            "right" => "C",
            "left" => "D",
            "home" => "H",
            "end" => "F",
            "f1" => "P",
            "f2" => "Q",
            "f3" => "R",
            "f4" => "S",
            _ => "",
        };
        if !suffix.is_empty() {
            let prefix = if modifier != 1 {
                format!("[1;{modifier}")
            } else if self.name.starts_with('f') || modes.app_cursor {
                "O".to_owned()
            } else {
                "[".to_owned()
            };
            return Some(format!("\x1b{prefix}{suffix}").into_bytes());
        }
        let number = match self.name {
            "insert" => 2,
            "delete" => 3,
            "pageup" => 5,
            "pagedown" => 6,
            "f5" => 15,
            "f6" => 17,
            "f7" => 18,
            "f8" => 19,
            "f9" => 20,
            "f10" => 21,
            "f11" => 23,
            "f12" => 24,
            _ => 0,
        };
        if number != 0 {
            let suffix = if modifier == 1 {
                String::new()
            } else {
                format!(";{modifier}")
            };
            return Some(format!("\x1b[{number}{suffix}~").into_bytes());
        }
        let mut bytes = match self.name {
            "enter" => vec![b'\r'],
            "backspace" => vec![if self.control { 8 } else { 127 }],
            "escape" => vec![27],
            "tab" if self.shift => b"\x1b[Z".to_vec(),
            "tab" => vec![b'\t'],
            _ if self.control => vec![match self.name {
                "space" | "2" => 0,
                "3" => 27,
                "4" => 28,
                "5" => 29,
                "6" => 30,
                "/" | "7" => 31,
                "8" => 127,
                k if matches!(k.as_bytes(), [b'@'..=b'~']) => k.as_bytes()[0] & 31,
                _ => return None,
            }],
            _ if self.alt => self.text?.as_bytes().to_vec(),
            // Normal printing keys and IME commits go through the text input, once.
            _ => return None,
        };
        if self.alt {
            bytes.insert(0, 27);
        }
        Some(bytes)
    }
}

pub const PASTE_BLOCKED: &str =
    "Paste blocked. Remove control characters or paste one line at a time.";

const PASTE: &[u8] = b"\x1b[200~";

/// Whether these bytes are a bracketed paste. Only the desktop asks.
#[allow(dead_code)]
pub fn is_paste(data: &[u8]) -> bool {
    data.starts_with(PASTE)
}

/// Whether there is a paste with line breaks or tabs. Without the brackets, a
/// shell would run its lines and complete names at its tabs. Older windows send
/// keys and a paste together.
pub fn needs_brackets(data: &[u8]) -> bool {
    let start = data.windows(PASTE.len()).position(|part| part == PASTE);
    start.is_some_and(|at| data[at..].iter().any(|b| matches!(b, b'\n' | b'\t')))
}

/// Text as a paste. Without bracketed paste a line break would run the line.
pub fn paste(text: &str, bracketed: bool) -> Result<Vec<u8>, &'static str> {
    let mut text = Cow::from(text);
    if text.contains('\r') {
        text = text.replace("\r\n", "\n").replace('\r', "\n").into();
    }
    if text
        .chars()
        .any(|c| c.is_control() && !(bracketed && matches!(c, '\n' | '\t')))
    {
        return Err(PASTE_BLOCKED);
    }
    Ok(if bracketed {
        format!("\x1b[200~{text}\x1b[201~").into_bytes()
    } else {
        text.into_owned().into_bytes()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modify_other_keys_reports_what_xterm_reports() {
        let sent = |level, keys: &str| {
            let (mods, name) = keys.rsplit_once('+').unwrap();
            let key = Key {
                name,
                text: None,
                shift: mods.contains("shift"),
                alt: mods.contains("alt"),
                control: mods.contains("ctrl"),
                platform: false,
            };
            let modes = Modes {
                modify_keys: level,
                ..Modes::default()
            };
            let bytes = key.enhanced(modes, Event::Press);
            bytes.map(|bytes| String::from_utf8(bytes).unwrap())
        };
        // Emacs asks for level 1 and knows no other codes for these.
        for keys in [
            "alt+backspace",
            "ctrl+shift+backspace",
            "alt+enter",
            "alt+escape",
            "shift+tab",
            "ctrl+c",
            "ctrl+shift+a",
            "ctrl+space",
            "ctrl+shift+space",
            "ctrl+/",
            "ctrl+shift+{",
            "ctrl+shift+~",
            "ctrl+alt+c",
            "alt+;",
        ] {
            assert_eq!(sent(1, keys), None, "{keys}");
        }
        for (keys, code) in [
            ("ctrl+;", "5;59"),
            ("ctrl+.", "5;46"),
            ("ctrl+alt+;", "7;59"),
            ("ctrl+shift+>", "6;62"),
            ("ctrl+alt+shift+%", "8;37"),
            ("ctrl+enter", "5;13"),
            ("shift+enter", "2;13"),
            ("ctrl+shift+tab", "6;9"),
        ] {
            let code = Some(format!("\x1b[27;{code}~"));
            assert_eq!(sent(1, keys), code, "{keys}");
            assert_eq!(sent(2, keys), code, "{keys}");
        }
        assert_eq!(sent(2, "alt+backspace").unwrap(), "\x1b[27;3;127~");
        assert_eq!(sent(2, "ctrl+c").unwrap(), "\x1b[27;5;99~");
        assert_eq!(sent(2, "ctrl+shift+a").unwrap(), "\x1b[27;6;97~");
    }
}
