//! The sound of notifications. Nothing is loaded or started while it is off.
use crate::{i18n::msg, platform, theme::Preferences};
use gpui::{App, AppContext as _, Global, Task};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

pub const OFF: &str = "off";
pub const DEFAULT: &str = "marimba";

/// Made by `scripts/notification_sounds.py`, in the order of Settings.
const BUILTIN: [(&str, &[u8]); 5] = [
    ("marimba", include_bytes!("../../assets/sounds/marimba.wav")),
    ("chime", include_bytes!("../../assets/sounds/chime.wav")),
    ("drop", include_bytes!("../../assets/sounds/drop.wav")),
    ("glass", include_bytes!("../../assets/sounds/glass.wav")),
    ("pluck", include_bytes!("../../assets/sounds/pluck.wav")),
];

/// Notifications that arrive together have one sound.
const PAUSE: Duration = Duration::from_secs(1);

pub enum Source {
    Builtin(&'static [u8]),
    File(PathBuf),
}

impl Source {
    /// The sound of a setting, or nothing for `OFF` and for a wrong value.
    pub fn named(setting: &str) -> Option<Self> {
        if let Some((_, bytes)) = BUILTIN.iter().find(|(name, _)| *name == setting) {
            return Some(Self::Builtin(bytes));
        }
        let path = PathBuf::from(setting);
        path.is_absolute().then_some(Self::File(path))
    }

    pub fn broken(&self) -> anyhow::Error {
        let name = match self {
            Self::Builtin(_) => "WAV".into(),
            Self::File(path) => path.display().to_string(),
        };
        anyhow::anyhow!(msg("Cannot play {}. Choose another sound file.", &[&name]))
    }
}

/// The names in settings.json that need no file.
pub fn names() -> impl Iterator<Item = &'static str> {
    [OFF]
        .into_iter()
        .chain(BUILTIN.iter().map(|(name, _)| *name))
}

struct Ring {
    at: Instant,
    /// A new sound ends the one before.
    _playing: Task<()>,
}
impl Global for Ring {}

pub fn is_on(cx: &App) -> bool {
    cx.global::<Preferences>().notification_sound != OFF
}

/// Something arrived that the user does not look at. Settings reports what is
/// wrong with the sound, so this stays silent.
pub fn ring(cx: &mut App) {
    let Some(source) = Source::named(&cx.global::<Preferences>().notification_sound) else {
        return;
    };
    let at = Instant::now();
    if cx
        .try_global::<Ring>()
        .is_some_and(|last| at.duration_since(last.at) < PAUSE)
    {
        return;
    }
    let sound = platform::sound::play(source, cx);
    let _playing = cx.background_spawn(async move {
        let _ = sound.await;
    });
    cx.set_global(Ring { at, _playing });
}
