//! Resolve the compositor and IME once when attaching a pane. A pending
//! candidate may be invisible to GPUI even when there is no marked text.
use gpui::App;
use std::env;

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

// Fcitx5's controller reports 1 for inactive, 2 for active, 0 when it
// cannot identify a focused context. Never start a service to ask.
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

#[cfg(test)]
mod tests {
    use super::*;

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
