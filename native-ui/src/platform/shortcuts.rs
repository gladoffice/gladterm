//! The keys of macOS. The code writes every shortcut the way Linux has it.
//! Command belongs to GladTerm there, Control to the program in the terminal,
//! and Option types characters.
use gladterm_control::{Action, Spec};
use gpui::{KeyDownEvent, Keystroke, Modifiers};
use std::borrow::Cow;

const MAC: bool = cfg!(target_os = "macos");

/// Shortcuts in the code that other macOS applications or the system use for
/// something else. The others only change their names.
const CHANGED: &[(&str, &str)] = &[
    ("Ctrl+H", "Cmd+Option+F"), // Replace. Cmd+H hides the application.
    ("Ctrl+G", "Ctrl+G"),       // Go to line. Cmd+G finds the next match.
    ("Ctrl+N", "Cmd+Option+N"), // New file. Cmd+N opens a window.
    ("Ctrl+M", ""),             // Move to… Cmd+M minimizes the window.
    ("Ctrl+Alt+C", "Cmd+Option+Shift+C"),
    ("Ctrl+Alt+1…9", "Cmd+1…9"),
    ("Alt+D", "Cmd+Option+Backspace"), // Cmd+Option+D hides the Dock.
    ("Alt+H", "Cmd+Option+Y"),         // Cmd+Option+H hides other applications.
    ("Alt+M", "Cmd+Option+O"),         // Cmd+Option+M minimizes all windows.
    ("Alt+Left", "Cmd+["),
    ("Alt+Right", "Cmd+]"),
    ("Alt+Up", "Cmd+Up"),
    ("Delete", "Cmd+Backspace"), // Notebooks have no Delete key.
    ("F6", "Cmd+L"),             // Notebooks need Fn for F6.
];

/// Show or hide names with a dot, as in Finder.
pub const HIDDEN: &str = if MAC { FINDER_HIDDEN } else { "Ctrl+H" };
const FINDER_HIDDEN: &str = "Cmd+Shift+.";

/// Keys that the system or every application uses.
pub const SYSTEM: &[&str] = &[
    "cmd-h",
    "cmd-alt-h",
    "cmd-alt-m",
    "cmd-alt-d",
    "cmd-q",
    "cmd-shift-q",
    "ctrl-cmd-q",
    "cmd-tab",
    "cmd-shift-tab",
    "cmd-space",
    "cmd-alt-space",
    "ctrl-space",
    "ctrl-alt-space",
    "ctrl-cmd-space",
    // Screenshots. Most layouts report the upper symbol of these keys.
    "cmd-shift-3",
    "cmd-shift-4",
    "cmd-shift-5",
    "cmd-#",
    "cmd-$",
    "cmd-%",
    "cmd-`",
    "cmd-~",
];

// Keys that a view handles itself, as the code writes them. It wins over the
// window where it has the focus.
pub const EDITOR: &str = "Ctrl+Z Ctrl+Shift+Z Ctrl+X Ctrl+C Ctrl+V Ctrl+A Ctrl+S Ctrl+F Ctrl+G \
     Ctrl+H Ctrl+D Ctrl+L Ctrl+Shift+L Ctrl+Shift+C Ctrl+Alt+Enter Alt+Enter Alt+C Alt+W Alt+R \
     Alt+L Alt+H Alt+M Alt+Z";
pub const FILES: &str = "Ctrl+Enter Ctrl+N Ctrl+Shift+N Ctrl+X Ctrl+C Ctrl+V Ctrl+A Ctrl+L Ctrl+M \
     Ctrl+D Ctrl+F Alt+Enter Ctrl+Shift+C Ctrl+Alt+C Alt+C Alt+R Alt+T Alt+H Alt+M Delete \
     Alt+Left Alt+Right Alt+Up";
pub const SESSIONS: &str = "Ctrl+F Ctrl+A Alt+A Alt+Delete";

/// Whether this key is one of a list such as `EDITOR`.
pub fn listed(k: &Keystroke, keys: &str) -> bool {
    keys.split_whitespace().any(|keys| matches(k, &label(keys)))
}

/// The default keys of an action, the preferred one first.
pub fn defaults(row: &Spec, mac: bool) -> Vec<Cow<'static, str>> {
    use Action::*;
    if !mac {
        return row.keys.iter().map(|&key| key.into()).collect();
    }
    // A layout with other symbols on the bracket keys leaves those unused.
    let own: &[&str] = match row.action {
        NewTab => &["cmd-t", "cmd-shift-t"],
        ClosePane => &["cmd-w", "cmd-shift-w"],
        Next => &["ctrl-tab", "cmd-}", "cmd-pagedown"],
        Previous => &["ctrl-shift-tab", "cmd-{", "cmd-pageup"],
        SplitRight => &["cmd-d"],
        SplitDown => &["cmd-shift-d"],
        Cycle => &["cmd-shift-space", "cmd-]"],
        PreviousPane => &["cmd-["],
        Zoom => &["cmd-shift-enter"],
        Codex => &["cmd-shift-i"],
        FileSearch => &["cmd-shift-f"],
        HistorySearch => &["cmd-shift-y"],
        Find => &["cmd-f"],
        // Command and Shift with a bracket select a tab.
        Fold => &["cmd-alt-["],
        Unfold => &["cmd-alt-]"],
        ClearScrollback => &["cmd-k"],
        Copy => &["cmd-c", "cmd-shift-c", "cmd-insert"],
        Paste => &["cmd-v", "cmd-shift-v"],
        Start => &["cmd-home", "shift-home"],
        End => &["cmd-end", "shift-end"],
        FontUp => &["cmd-=", "cmd-+"],
        NewWindow => &["cmd-n"],
        Minimize => &["cmd-m"],
        Fullscreen => &["ctrl-cmd-f"],
        Help => &["cmd-?"],
        _ => {
            return row
                .keys
                .iter()
                .map(|key| key.replace("ctrl-", "cmd-").into())
                .collect();
        }
    };
    own.iter().map(|&key| key.into()).collect()
}

/// Name a shortcut from the code the way this system does.
pub fn label(keys: &str) -> Cow<'_, str> {
    if MAC { mac(keys).into() } else { keys.into() }
}

/// The order of the modifiers in every label, as `CHANGED` writes them.
const MODIFIERS: [&str; 6] = ["ctrl", "cmd", "alt", "super", "win", "shift"];

/// A key as GPUI and keys.json write it, with its modifiers in that order.
pub fn ordered(key: &str) -> String {
    let mut parts = Vec::new();
    let mut rest = key;
    while let Some((modifier, key)) = rest.split_once('-').filter(|(m, _)| !m.is_empty()) {
        parts.push(modifier);
        rest = key;
    }
    parts.sort_by_key(|part| MODIFIERS.iter().position(|modifier| modifier == part));
    parts.push(rest);
    parts.join("-")
}

/// The macOS form of a shortcut in the code.
pub fn mac(keys: &str) -> String {
    CHANGED
        .iter()
        .find(|(linux, _)| *linux == keys)
        .map_or_else(|| sentence(keys), |(_, mac)| (*mac).to_owned())
}

/// Rename the keys in a text. Ctrl+Tab stays. So do sentences about Ctrl+C and
/// Ctrl+V, which describe the terminal. Command joins Option where that key
/// alone would type a character.
pub fn sentence(text: &str) -> String {
    let mut parts = text.replace("Strg", "Ctrl");
    let mut from = 0;
    while let Some(at) = parts[from..].find("Ctrl").map(|at| from + at) {
        let after = &parts[at + 4..];
        // A text can end with these keys. Alone they are a shortcut.
        let program = ["+C", "+V"].iter().any(|key| {
            after
                .strip_prefix(key)
                .is_some_and(|rest| at > 0 || !rest.is_empty())
        });
        if !program && !after.starts_with("+Tab") {
            parts.replace_range(at..at + 4, "Cmd");
        }
        from = at + 3;
    }
    let mut from = 0;
    while let Some(at) = parts[from..].find("Alt").map(|at| from + at) {
        from = at + 3;
        let (before, after) = (&parts[..at], &parts[from..]);
        // Other words can contain these letters.
        if before.ends_with(|ch: char| ch.is_ascii_alphanumeric())
            || after.starts_with(char::is_lowercase)
        {
            continue;
        }
        let name = if types(after) && !before.ends_with("Cmd+") {
            "Cmd+Option"
        } else {
            "Option"
        };
        parts.replace_range(at..from, name);
        from = at + name.len();
    }
    parts
}

/// Whether one letter or digit follows the modifier, with or without Shift.
fn types(after: &str) -> bool {
    let Some(key) = after.strip_prefix('+') else {
        return false;
    };
    let mut letters = key.strip_prefix("Shift+").unwrap_or(key).chars();
    letters.next().is_some_and(|ch| ch.is_ascii_alphanumeric())
        && !letters.next().is_some_and(|ch| ch.is_ascii_alphanumeric())
}

/// Translations write some keys in capitals, such as DELETE. Menus write Delete.
pub fn key_name(name: &str) -> String {
    let mut letters = name.chars();
    match letters.next() {
        Some(first) if !name.chars().any(char::is_lowercase) => {
            first.to_string() + &letters.as_str().to_lowercase()
        }
        _ => name.to_owned(),
    }
}

/// Compare a key with its label.
pub fn matches(k: &Keystroke, label: &str) -> bool {
    if label == FINDER_HIDDEN {
        // macOS reports the upper symbol, which depends on the layout.
        return k.modifiers == Modifiers::command() && matches!(k.key.as_str(), ">" | ":");
    }
    let mut modifiers = Modifiers::default();
    let mut key = label;
    while let Some((prefix, rest)) = key.split_once('+') {
        modifiers |= match prefix {
            "Ctrl" => Modifiers::control(),
            "Cmd" => Modifiers::command(),
            "Alt" | "Option" => Modifiers::alt(),
            "Shift" => Modifiers::shift(),
            _ => return false,
        };
        key = rest;
    }
    !key.is_empty() && k.modifiers == modifiers && k.key.eq_ignore_ascii_case(key)
}

/// The letter or digit of a shortcut that the code writes as Alt and this key.
pub fn alt_key(e: &KeyDownEvent) -> Option<&'static str> {
    alt_letter(&e.keystroke, MAC)
}

fn alt_letter(k: &Keystroke, on_mac: bool) -> Option<&'static str> {
    const KEYS: &str = "0123456789abcdefghijklmnopqrstuvwxyz";
    if !k.modifiers.alt {
        return None;
    }
    (0..KEYS.len()).map(|i| &KEYS[i..=i]).find(|key| {
        let keys = format!("Alt+{}", key.to_uppercase());
        matches(k, &if on_mac { mac(&keys) } else { keys })
    })
}

/// Whether this key steps to the next match, or back to the previous one.
pub fn match_step(k: &Keystroke) -> Option<bool> {
    let m = k.modifiers;
    match k.key.as_str() {
        "f3" if m.is_subset_of(&Modifiers::shift()) => Some(m.shift),
        "g" if MAC && m == Modifiers::command() => Some(false),
        _ => None,
    }
}

/// Whether this key switches between Chat and the terminal, with any Shift.
pub fn switches_chat(k: &Keystroke) -> bool {
    k.key == "f6" || MAC && k.key == "l" && k.modifiers == Modifiers::command()
}

/// What a terminal of macOS sends for the keys that move by word or line in
/// other applications.
pub fn line_editing(k: &Keystroke) -> Option<&'static [u8]> {
    if !MAC {
        return None;
    }
    let m = k.modifiers;
    Some(match k.key.as_str() {
        "left" if m == Modifiers::alt() => b"\x1bb",
        "right" if m == Modifiers::alt() => b"\x1bf",
        "left" if m == Modifiers::command() => b"\x01",
        "right" if m == Modifiers::command() => b"\x05",
        "backspace" if m == Modifiers::command() => b"\x15",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn capitals_become_ordinary_key_names() {
        let names = ["DELETE", "RÜCKTASTE", "Inicio", "Retour arrière", "回车"];
        let shown = ["Delete", "Rücktaste", "Inicio", "Retour arrière", "回车"];
        assert_eq!(names.map(key_name), shown);
    }

    #[test]
    fn every_label_has_the_same_order_of_modifiers() {
        for (from, to) in [
            // GPUI writes Alt before Command.
            ("alt-cmd-[", "cmd-alt-["),
            ("ctrl-alt-cmd-shift-x", "ctrl-cmd-alt-shift-x"),
            ("ctrl-alt-shift-x", "ctrl-alt-shift-x"),
            ("shift-ctrl--", "ctrl-shift--"),
            ("f5", "f5"),
        ] {
            assert_eq!(ordered(from), to);
        }
        for (_, mac) in CHANGED {
            let key = mac
                .to_lowercase()
                .replace("option", "alt")
                .replace('+', "-");
            assert_eq!(ordered(&key), key);
        }
    }

    /// Keys that one view handles itself, as the code writes them.
    const VIEWS: &[(&str, &str)] = &[
        ("Editor", EDITOR),
        ("Files", FILES),
        ("Sessions", SESSIONS),
        (
            "Search",
            "Ctrl+Z Ctrl+Enter Ctrl+Shift+Enter Ctrl+Shift+C Ctrl+L Alt+1 Alt+A Alt+B Alt+C \
             Alt+D Alt+E Alt+H Alt+I Alt+R Alt+W Alt+X",
        ),
        (
            "Settings",
            "Ctrl+1 Ctrl+2 Ctrl+3 Ctrl+4 Ctrl+5 Ctrl+6 Ctrl+7 Ctrl+8 Ctrl+9 Ctrl+0 Ctrl+F Ctrl+S \
             Ctrl+V Ctrl+Enter Alt+1 Alt+2 Alt+3 Alt+4 Alt+5 Alt+6 Alt+7 Alt+8 Alt+A Alt+B Alt+D \
             Alt+E Alt+O Alt+R Alt+V Alt+Shift+R",
        ),
    ];

    fn key(text: &str) -> Keystroke {
        Keystroke::parse_with_os(text, gpui::OperatingSystem::Mac).unwrap()
    }

    fn reserved(k: &Keystroke) -> bool {
        SYSTEM.iter().any(|text| key(text) == *k)
    }

    /// The key press that a label describes.
    fn press(label: &str) -> Keystroke {
        let text = label.to_lowercase().replace("option", "alt");
        key(&text.replace('+', "-"))
    }

    #[test]
    fn no_shortcut_takes_a_key_of_macos_or_of_its_own_view() {
        for row in Action::ALL {
            for text in defaults(row, true) {
                let k = key(&text);
                assert!(!reserved(&k), "{text}");
                let typed = k.key.chars().count() == 1;
                assert!(!typed || k.modifiers.platform, "{text} types a character");
            }
        }
        for (view, keys) in VIEWS {
            let mut used = HashSet::new();
            for keys in keys.split_whitespace() {
                let name = mac(keys);
                if name.is_empty() {
                    continue;
                }
                let k = press(&name);
                assert!(matches(&k, &name), "{name} does not match its key");
                assert!(!reserved(&k) && k != key("cmd-m"), "{view}: {name}");
                assert!(
                    used.insert(format!("{k:?}")),
                    "{view}: {name} is used twice"
                );
                let typed = k.key.chars().count() == 1;
                let shift = k.modifiers.is_subset_of(&Modifiers::shift());
                assert!(!typed || k.modifiers.platform || !k.modifiers.alt && !shift);
            }
        }
    }

    #[test]
    fn hidden_files_use_the_key_of_finder() {
        for text in ["cmd->", "cmd-:"] {
            assert!(matches(&key(text), FINDER_HIDDEN) && !reserved(&key(text)));
        }
        assert!(!matches(&key("cmd-."), FINDER_HIDDEN));
        assert_eq!(sentence(FINDER_HIDDEN), FINDER_HIDDEN);
    }

    /// A view wins over the window where it has the focus. Only these may meet.
    #[test]
    fn views_replace_few_shortcuts_of_the_window() {
        let window: Vec<_> = Action::ALL
            .iter()
            .flat_map(|row| {
                defaults(row, true)
                    .into_iter()
                    .map(|text| (row.action, key(&text)))
            })
            .collect();
        for (view, keys) in VIEWS {
            for keys in keys.split_whitespace() {
                let name = mac(keys);
                let taken = window.iter().find(|(_, k)| matches(k, &name));
                let expected = match name.as_str() {
                    "Cmd+C" | "Cmd+Shift+C" => Some(Action::Copy),
                    "Cmd+V" => Some(Action::Paste),
                    "Cmd+F" => Some(Action::Find),
                    "Cmd+D" => Some(Action::SplitRight),
                    "Cmd+Shift+Enter" => Some(Action::Zoom),
                    "Cmd+[" => Some(Action::PreviousPane),
                    "Cmd+]" => Some(Action::Cycle),
                    "Cmd+0" => Some(Action::FontReset),
                    _ => None,
                };
                assert_eq!(taken.map(|&(action, _)| action), expected, "{view}: {name}");
            }
        }
    }

    #[test]
    fn alt_and_a_letter_becomes_command_and_option() {
        for (linux, on_mac, letter) in [
            ("alt-c", "cmd-alt-c", "c"),
            ("alt-8", "cmd-alt-8", "8"),
            ("alt-d", "cmd-alt-backspace", "d"),
            ("alt-m", "cmd-alt-o", "m"),
        ] {
            assert_eq!(alt_letter(&key(linux), false), Some(letter));
            assert_eq!(alt_letter(&key(on_mac), true), Some(letter));
            assert_eq!(alt_letter(&key(linux), true), None);
        }
        assert_eq!(alt_letter(&key("cmd-alt-d"), true), None);
        assert_eq!(alt_letter(&key("alt-shift-r"), false), None);
    }

    #[test]
    fn texts_name_the_keys_of_macos_except_where_it_uses_control() {
        for (text, expected) in [
            ("Ctrl+C", "Cmd+C"),
            ("Ctrl+Shift+C", "Cmd+Shift+C"),
            (
                "Use Ctrl or Alt with a key.",
                "Use Cmd or Option with a key.",
            ),
            (
                "请按住Ctrl或Alt，再按其他键。",
                "请按住Cmd或Option，再按其他键。",
            ),
            ("Alt+A   Alternative", "Cmd+Option+A   Alternative"),
            ("Alt+A在新标签页中打开", "Cmd+Option+A在新标签页中打开"),
            ("Alt+Delete   Skip", "Option+Delete   Skip"),
            ("Alt+Enter", "Option+Enter"),
            ("Alt+Shift+R", "Cmd+Option+Shift+R"),
            ("Ctrl+Alt+Enter", "Cmd+Option+Enter"),
            ("Mit Strg+Klick", "Mit Cmd+Klick"),
            ("Ctrl+Tab   Switch", "Ctrl+Tab   Switch"),
            ("Ctrl+Shift+V, Ctrl+V pastes", "Cmd+Shift+V, Ctrl+V pastes"),
            ("Coller avec Ctrl+V", "Coller avec Ctrl+V"),
        ] {
            assert_eq!(sentence(text), expected);
        }
    }

    #[test]
    fn the_guide_lists_the_macos_keys() {
        let guide = include_str!("../../../docs/macos.md");
        let own = |row: &&Spec| {
            let shared = row.keys.iter().map(|key| key.replace("ctrl-", "cmd-"));
            !shared.eq(defaults(row, true))
        };
        for row in Action::ALL.iter().filter(own) {
            for text in defaults(row, true) {
                let name = match text.as_ref() {
                    "cmd-{" => "Cmd+Shift+[".into(),
                    "cmd-}" => "Cmd+Shift+]".into(),
                    // The size keys and keys that full keyboards add.
                    "cmd-=" | "cmd-+" | "cmd-insert" | "cmd-pageup" | "cmd-pagedown"
                    | "shift-home" | "shift-end" => continue,
                    text => text
                        .split('-')
                        .map(|part| match part {
                            "alt" => "Option".into(),
                            part => part[..1].to_uppercase() + &part[1..],
                        })
                        .collect::<Vec<_>>()
                        .join("+"),
                };
                assert!(guide.contains(&name), "docs/macos.md lacks {name}");
            }
        }
        for (_, name) in CHANGED {
            assert!(guide.contains(name), "docs/macos.md lacks {name}");
        }
    }
}
