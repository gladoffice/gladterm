//! Resolve the compositor and IME once when attaching a pane. A pending
//! candidate may be invisible to GPUI even when there is no marked text.
use gpui::{App, ClipboardItem, KeyDownEvent, Keystroke};
use std::{borrow::Cow, env};

#[derive(Clone, Copy)]
pub enum InputMethod {
    Direct,
    Fcitx,
    OtherXim,
    Wayland { session_bus: bool },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Switch {
    Immediate,
    Confirm,
    Check(Probe),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Probe {
    Xim { inline: bool },
    Wayland,
}

impl InputMethod {
    pub fn detect(cx: &App) -> Self {
        Self::from_session(
            cx.compositor_name(),
            env::var("XMODIFIERS").ok().as_deref(),
            env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some(),
        )
    }

    fn from_session(display: &str, modifiers: Option<&str>, session_bus: bool) -> Self {
        match display {
            "Wayland" => Self::Wayland { session_bus },
            "X11" => match modifiers.and_then(|m| m.strip_prefix("@im=")) {
                None | Some("" | "none") => Self::Direct,
                Some("fcitx") => Self::Fcitx,
                Some(_) => Self::OtherXim,
            },
            _ => Self::Direct,
        }
    }

    pub fn keyboard_switch(self, inline_seen: bool) -> Switch {
        match self {
            Self::OtherXim => Switch::Confirm,
            Self::Fcitx => Switch::Check(Probe::Xim {
                inline: inline_seen,
            }),
            _ => Switch::Immediate,
        }
    }

    pub fn pointer_switch(self) -> Switch {
        // A click can overtake input that is still in the IME's event queue.
        match self {
            Self::Wayland { session_bus: true } => Switch::Check(Probe::Wayland),
            _ => self.keyboard_switch(false),
        }
    }

    /// For a switch that something outside of the window asks for. `active` tells
    /// whether the window has the keyboard. Without it no key is on its way, and
    /// an answer could arrive before the desktop activates the window.
    pub fn outside_switch(self, active: bool) -> Switch {
        if active {
            self.pointer_switch()
        } else {
            Switch::Immediate
        }
    }

    pub fn update_caret(self) -> bool {
        matches!(self, Self::Fcitx | Self::OtherXim)
    }

    pub fn review_paste(self) -> bool {
        matches!(self, Self::Fcitx | Self::OtherXim)
    }

    pub fn needs_resume_key(self) -> bool {
        !matches!(self, Self::Direct)
    }
}

impl Probe {
    pub async fn ready(self) -> bool {
        matches!(input_ready(self).await, Ok(true))
    }
}

// GPUI sees every composition on macOS and Windows, so detect never asks for a
// probe.
#[cfg(not(target_os = "linux"))]
async fn input_ready(_: Probe) -> std::io::Result<bool> {
    Ok(true)
}

// Fcitx5's controller reports 1 for inactive, 2 for active, 0 when it
// cannot identify a focused context. Never start a service to ask.
#[cfg(target_os = "linux")]
async fn input_ready(probe: Probe) -> zbus::Result<bool> {
    use zbus::proxy::{Builder, CacheProperties, MethodFlags, Proxy};
    let bus = zbus::Connection::session().await?;
    // Wayland does not say whether Fcitx grabbed the keyboard. If present,
    // wait for its event loop even on the English layout. A hung input
    // method must not deliver an old Return to a newly selected PTY.
    if probe == Probe::Wayland
        && !zbus::fdo::DBusProxy::new(&bus)
            .await?
            .name_has_owner("org.fcitx.Fcitx5".try_into()?)
            .await?
    {
        return Ok(true);
    }
    let controller = Builder::<Proxy>::new(&bus)
        .destination("org.fcitx.Fcitx5")?
        .path("/controller")?
        .interface("org.fcitx.Fcitx.Controller1")?
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    let state: Option<i32> = controller
        .call_with_flags("State", MethodFlags::NoAutoStart.into(), &())
        .await?;
    if probe == Probe::Wayland {
        // GPUI receives Wayland preedit. composing() is checked again
        // before switching. This is a liveness check, not a key serial.
        return Ok(state.is_some());
    }
    if state != Some(2) || !matches!(probe, Probe::Xim { inline: true }) {
        return Ok(state == Some(1));
    }
    // Only the tested Rime inline path reports the candidate to our
    // composing() guard. Other engines may keep an invisible candidate.
    let flags = MethodFlags::NoAutoStart.into();
    let engine: Option<String> = controller
        .call_with_flags("CurrentInputMethod", flags, &())
        .await?;
    if engine.as_deref() != Some("rime") {
        return Ok(false);
    }
    use std::collections::HashMap;
    use zbus::zvariant::OwnedValue;
    type Options = HashMap<String, OwnedValue>;
    type Schema = Vec<(String, Vec<(String, String, String, OwnedValue, Options)>)>;
    let config: Option<(OwnedValue, Schema)> = controller
        .call_with_flags("GetConfig", flags, &("fcitx://config/addon/xim",))
        .await?;
    Ok(config
        .and_then(|(values, _)| Options::try_from(values).ok())
        .and_then(|mut values| values.remove("UseOnTheSpot"))
        .and_then(|value| String::try_from(value).ok())
        .as_deref()
        == Some("True"))
}

/// The first language in the system settings. Applications opened from the
/// Finder have no locale in their environment.
#[cfg(target_os = "macos")]
pub fn language() -> Option<String> {
    let languages = objc2_foundation::NSLocale::preferredLanguages();
    Some(languages.firstObject()?.to_string())
}

#[cfg(windows)]
pub fn language() -> Option<String> {
    use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let mut names = [0; 512];
    let (mut count, mut size) = (0, names.len() as u32);
    // SAFETY: the system writes at most the given size, a list of names that
    // each end with zero.
    unsafe {
        let buffer = windows::core::PWSTR(names.as_mut_ptr());
        GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, Some(buffer), &mut size)
    }
    .ok()?;
    let end = names.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&names[..end])).filter(|name| !name.is_empty())
}

#[cfg(target_os = "linux")]
pub fn language() -> Option<String> {
    None
}

/// Repeat a held letter, as terminals do, instead of offering its accents.
/// Someone who set this for GladTerm in the system defaults keeps that value.
#[cfg(target_os = "macos")]
pub fn repeat_held_keys() {
    use objc2_foundation::{NSDictionary, NSNumber, NSUserDefaults, ns_string};
    let defaults = NSDictionary::from_slices(
        &[ns_string!("ApplePressAndHoldEnabled")],
        &[NSNumber::new_bool(false).as_ref()],
    );
    // SAFETY: the dictionary maps a string to a number, both property lists.
    unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&defaults) };
}

/// Command belongs to the desktop and the system. No terminal of macOS sends it
/// to a program.
pub fn system_key(key: &Keystroke) -> bool {
    cfg!(target_os = "macos") && key.modifiers.platform
}

/// Whether this key types a character even though it has a modifier. Fields go
/// before shortcuts then.
pub fn types_character(e: &KeyDownEvent, cx: &App) -> bool {
    types(e, mac_layout(cx))
}

/// Whether Ctrl, or Command on macOS, makes this key a command. AltGr is Ctrl and
/// Alt on Windows, so Ctrl alone does not tell. The caller looks at Alt and Shift.
pub fn is_command(e: &KeyDownEvent, cx: &App) -> bool {
    commands(e, mac_layout(cx))
}

/// The keyboard layout on macOS, where Option types characters.
fn mac_layout(cx: &App) -> Option<&str> {
    cfg!(target_os = "macos").then(|| cx.keyboard_layout().id())
}

fn types(e: &KeyDownEvent, mac: Option<&str>) -> bool {
    let option = |layout| e.keystroke.modifiers.alt && option_types(&e.keystroke, layout);
    e.prefer_character_input || mac.is_some_and(option)
}

fn commands(e: &KeyDownEvent, mac: Option<&str>) -> bool {
    let m = e.keystroke.modifiers;
    (if mac.is_some() { m.platform } else { m.control }) && !types(e, mac)
}

/// The key that a terminal program should receive. On macOS the Option key types
/// more characters, such as brackets on a German keyboard. Only the plain US
/// layouts can do without them, so Option acts as Alt there.
pub fn terminal_key<'a>(key: &'a Keystroke, cx: &App) -> Cow<'a, Keystroke> {
    if cfg!(target_os = "macos") && key.modifiers.alt {
        option_key(key, cx.keyboard_layout().id())
    } else if cfg!(windows) {
        alt_gr_key(key, right_alt_down)
    } else {
        Cow::Borrowed(key)
    }
}

/// Whether AltGr types a character here, so that Ctrl+Alt is no shortcut. Only
/// Windows prefers the character of a key.
pub fn types_with_alt_gr(e: &KeyDownEvent) -> bool {
    alt_gr_types(e, right_alt_down)
}

fn alt_gr_types(e: &KeyDownEvent, right_alt: impl FnOnce() -> bool) -> bool {
    let m = e.keystroke.modifiers;
    e.prefer_character_input && m.control && m.alt && right_alt()
}

/// Windows reports AltGr as Ctrl and Alt. A program must get the character that
/// it types, such as a brace on a German keyboard, and not a control character.
fn alt_gr_key(key: &Keystroke, right_alt: impl FnOnce() -> bool) -> Cow<'_, Keystroke> {
    let m = key.modifiers;
    let typed = || {
        key.key_char.as_deref().is_some_and(|text| {
            text.chars().all(|c| !c.is_control()) && *text != *key.key && !text.is_empty()
        })
    };
    // Only a key that can matter asks the system.
    if !(m.control && m.alt && typed() && right_alt()) {
        return Cow::Borrowed(key);
    }
    let mut key = key.clone();
    key.modifiers.control = false;
    key.modifiers.alt = false;
    name_after_text(&mut key);
    Cow::Owned(key)
}

#[cfg(windows)]
fn right_alt_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_RMENU};
    // SAFETY: the call only takes the number of a key.
    unsafe { GetKeyState(VK_RMENU.0.into()) < 0 }
}

#[cfg(not(windows))]
fn right_alt_down() -> bool {
    false
}

/// The letter, digit or symbol on the key, if it has one.
fn printed(key: &Keystroke) -> Option<char> {
    let mut letters = key.key.chars();
    letters.next().filter(|_| letters.next().is_none())
}

fn option_types(key: &Keystroke, layout: &str) -> bool {
    printed(key).is_some()
        && !matches!(layout, "com.apple.keylayout.US" | "com.apple.keylayout.ABC")
        && !key.modifiers.control
        && !key.modifiers.platform
}

/// A program that asks for all keys gets the name of the key, so this must be the
/// character that it types. On Linux it already is.
fn name_after_text(key: &mut Keystroke) {
    if let Some(text) = &key.key_char
        && text.chars().count() == 1
        && !text.contains(char::is_control)
        && text != " "
    {
        key.key.clone_from(text);
    }
}

fn option_key<'a>(key: &'a Keystroke, layout: &str) -> Cow<'a, Keystroke> {
    let Some(letter) = printed(key) else {
        return Cow::Borrowed(key);
    };
    let mut key = key.clone();
    if option_types(&key, layout) {
        key.modifiers.alt = false;
        name_after_text(&mut key);
    } else if !key.modifiers.control && !key.modifiers.platform {
        key.key_char = Some(if key.modifiers.shift {
            letter.to_uppercase().collect()
        } else {
            letter.to_string()
        });
    }
    Cow::Owned(key)
}

/// The primary selection holds the last selected text. macOS and Windows have
/// none.
pub fn read_primary(cx: &App) -> Option<ClipboardItem> {
    #[cfg(not(target_os = "linux"))]
    {
        let _ = cx;
        None
    }
    #[cfg(target_os = "linux")]
    cx.read_from_primary()
}

pub fn write_primary(item: ClipboardItem, cx: &App) {
    #[cfg(not(target_os = "linux"))]
    let _ = (item, cx);
    #[cfg(target_os = "linux")]
    cx.write_to_primary(item);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_without_the_keyboard_does_not_wait_for_the_input_method() {
        let bus = InputMethod::Wayland { session_bus: true };
        for ime in [bus, InputMethod::Fcitx, InputMethod::OtherXim] {
            assert_eq!(ime.outside_switch(false), Switch::Immediate);
            assert_ne!(ime.outside_switch(true), Switch::Immediate);
        }
    }

    #[test]
    fn option_is_alt_only_where_it_types_nothing_needed() {
        let typed = |key: &'static str, text: &str| Keystroke {
            key_char: Some(text.into()),
            ..Keystroke::parse(key).unwrap()
        };
        let us = option_key(&typed("alt-shift-b", "ı"), "com.apple.keylayout.US").into_owned();
        assert!(us.modifiers.alt);
        assert_eq!(us.key_char.as_deref(), Some("B"));
        let bracket = typed("alt-5", "[");
        let german = option_key(&bracket, "com.apple.keylayout.German").into_owned();
        assert!(!german.modifiers.alt);
        assert_eq!(german.key_char.as_deref(), Some("["));
        assert_eq!(crate::grid::all_keys(&german), b"\x1b[91u");
        for (key, layout, types) in [
            ("alt-l", "com.apple.keylayout.German", true),
            ("alt-3", "com.apple.keylayout.British", true),
            ("alt-l", "com.apple.keylayout.US", false),
            ("alt-cmd-l", "com.apple.keylayout.German", false),
            ("alt-left", "com.apple.keylayout.German", false),
        ] {
            assert_eq!(option_types(&typed(key, "@"), layout), types, "{key}");
        }
        let enter = typed("alt-enter", "\n");
        assert_eq!(*option_key(&enter, "com.apple.keylayout.German"), enter);
    }

    #[test]
    fn alt_gr_types_and_ctrl_alt_is_a_shortcut() {
        let typed = |key: &'static str, text: &str| Keystroke {
            key_char: Some(text.into()),
            ..Keystroke::parse(key).unwrap()
        };
        let brace = typed("ctrl-alt-7", "{");
        let sent = alt_gr_key(&brace, || true).into_owned();
        assert_eq!(sent.modifiers, gpui::Modifiers::default());
        assert_eq!(sent.key_char.as_deref(), Some("{"));
        assert_eq!(crate::grid::all_keys(&sent), b"\x1b[123u");
        assert_eq!(*alt_gr_key(&brace, || false), brace);
        // Ordinary keys never ask the system about AltGr.
        let plain = Keystroke {
            modifiers: gpui::Modifiers::default(),
            ..brace.clone()
        };
        assert_eq!(*alt_gr_key(&plain, || unreachable!()), plain);
        for key in [
            typed("ctrl-alt-c", "\u{3}"),
            Keystroke::parse("ctrl-alt-c").unwrap(),
        ] {
            assert_eq!(*alt_gr_key(&key, || true), key);
        }
    }

    /// A key as a system reports it. `prefers` is what Windows adds if the
    /// modifiers change the character.
    fn press(key: &'static str, text: Option<&str>, prefers: bool) -> KeyDownEvent {
        KeyDownEvent {
            keystroke: Keystroke {
                key_char: text.map(Into::into),
                ..Keystroke::parse(key).unwrap()
            },
            is_held: false,
            prefer_character_input: prefers,
        }
    }

    #[test]
    fn alt_gr_letters_are_text_and_no_commands_on_windows() {
        let polish = [("a", "ą"), ("c", "ć"), ("x", "ź"), ("z", "ż"), ("s", "ś")];
        let czech = [("v", "@"), ("x", "#"), ("c", "&"), ("f", "[")];
        for (key, text) in polish.into_iter().chain(czech) {
            let mut e = press("ctrl-alt-a", Some(text), true);
            e.keystroke.key = key.into();
            assert!(types(&e, None) && !commands(&e, None), "{text}");
            assert!(alt_gr_types(&e, || true), "{text}");
            // The left keys can still be a shortcut of the window.
            assert!(!alt_gr_types(&e, || false), "{text}");
        }
        // Both keys type nothing here, on the US layout like on the others.
        for key in ["ctrl-alt-g", "ctrl-alt-p", "ctrl-alt-a", "ctrl-a", "ctrl-s"] {
            let e = press(key, None, false);
            assert!(!types(&e, None) && commands(&e, None), "{key}");
            assert!(!alt_gr_types(&e, || true), "{key}");
        }
        assert!(!commands(&press("a", Some("a"), false), None));
    }

    #[test]
    fn linux_reports_alt_gr_without_ctrl_or_alt() {
        for (key, text) in [("ą", "ą"), ("ś", "ś"), ("@", "@")] {
            let mut e = press("a", Some(text), false);
            e.keystroke.key = key.into();
            assert!(!commands(&e, None), "{text}");
        }
        for key in ["ctrl-alt-g", "ctrl-alt-p", "ctrl-c"] {
            assert!(commands(&press(key, None, false), None), "{key}");
        }
    }

    #[test]
    fn option_letters_are_text_and_command_keys_are_commands_on_macos() {
        let [polish, czech, us] =
            ["PolishPro", "Czech", "US"].map(|name| format!("com.apple.keylayout.{name}"));
        for (key, text, layout) in [("alt-a", "ą", &polish), ("alt-2", "@", &czech)] {
            let e = press(key, Some(text), false);
            assert!(
                types(&e, Some(layout)) && !commands(&e, Some(layout)),
                "{text}"
            );
        }
        let option = press("alt-a", Some("å"), false);
        assert!(!types(&option, Some(&us)) && !commands(&option, Some(&us)));
        for layout in [&polish, &czech, &us] {
            for key in ["cmd-a", "cmd-alt-g", "cmd-alt-p"] {
                let e = press(key, None, false);
                assert!(
                    !types(&e, Some(layout)) && commands(&e, Some(layout)),
                    "{key}"
                );
            }
            // Control belongs to the terminal.
            assert!(!commands(&press("ctrl-a", None, false), Some(layout)));
        }
    }

    #[test]
    fn only_a_shortcut_can_use_observed_inline_preedit() {
        let ime = InputMethod::from_session("X11", Some("@im=fcitx"), true);
        assert_eq!(
            ime.keyboard_switch(true),
            Switch::Check(Probe::Xim { inline: true })
        );
        let inactive_only = Switch::Check(Probe::Xim { inline: false });
        assert_eq!(ime.keyboard_switch(false), inactive_only);
        assert_eq!(ime.pointer_switch(), inactive_only);
        assert!(ime.review_paste() && ime.update_caret() && ime.needs_resume_key());
    }

    #[test]
    fn invisible_candidates_keep_manual_confirmation() {
        let ime = InputMethod::from_session("X11", Some("@im=ibus"), true);
        assert_eq!(ime.keyboard_switch(true), Switch::Confirm);
        assert_eq!(ime.pointer_switch(), Switch::Confirm);
        for modifier in [None, Some("@im="), Some("@im=none")] {
            let direct = InputMethod::from_session("X11", modifier, true);
            assert_eq!(direct.pointer_switch(), Switch::Immediate);
            assert!(!direct.needs_resume_key());
        }
    }

    #[test]
    fn wayland_checks_pointer_handoffs_only_with_a_session_bus() {
        for bus in [true, false] {
            let ime = InputMethod::from_session("Wayland", Some("@im=fcitx"), bus);
            assert_eq!(ime.keyboard_switch(false), Switch::Immediate);
            assert_eq!(
                ime.pointer_switch(),
                if bus {
                    Switch::Check(Probe::Wayland)
                } else {
                    Switch::Immediate
                }
            );
            assert!(ime.needs_resume_key());
            assert!(!ime.review_paste());
        }
    }
}
