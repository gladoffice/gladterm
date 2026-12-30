//! The sound of notifications. Nothing is loaded or started while it is off.
use crate::{i18n::msg, platform, plugin_paths, theme::Preferences};
use anyhow::{Error, Result, anyhow};
use gpui::{App, AppContext as _, Global, Task};
use std::{
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

pub mod clock;
mod copy;
mod decode;
pub mod player;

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

    /// What the players of all systems can play. It reads and writes files.
    fn ready(self) -> Result<Self> {
        let Self::File(path) = &self else {
            return Ok(self);
        };
        let copy = copies().and_then(|folder| copy::of(path, &folder)).ok();
        let old = || copy::old(path, &plugin_paths::config_dir().ok()?.join("sounds"));
        copy.or_else(old)
            .map(Self::File)
            .ok_or_else(|| self.broken())
    }

    pub fn broken(&self) -> Error {
        let name = match self {
            Self::Builtin(_) => "WAV".into(),
            Self::File(path) => path.display().to_string(),
        };
        anyhow!(msg(
            "Cannot play {}. Choose a WAV, MP3, OGG, FLAC or AIFF file.",
            &[&name]
        ))
    }
}

/// Only GladTerm writes into this folder, so it can also remove files there.
/// Profiles that share the state folder must not remove each other's copies.
fn copies() -> Result<PathBuf> {
    let profile = copy::number(&plugin_paths::config_dir()?);
    Ok(platform::files::state_dir()?.join(format!("notification-sounds-{profile}")))
}

/// The user saved a sound, or tries one while another is saved. The saved one
/// gets its copy now, so it plays even if its file soon moves. Copies of sounds
/// from before go.
pub fn keep(saved: &str, tried: Option<&str>, cx: &App) {
    let file = |setting: &str| -> Option<PathBuf> {
        match Source::named(setting) {
            Some(Source::File(path)) => Some(path),
            _ => None,
        }
    };
    let mut sounds: Vec<_> = file(saved).into_iter().collect();
    let saved = sounds.len();
    sounds.extend(tried.and_then(file));
    static LATEST: Mutex<copy::Kept> = Mutex::new(copy::Kept {
        sounds: Vec::new(),
        saved: 0,
    });
    *LATEST.lock().unwrap() = copy::Kept { sounds, saved };
    cx.background_spawn(async move {
        if let Ok(folder) = copies() {
            copy::tidy(&LATEST, &folder, || {
                let saved = Preferences::read()?.map(|(saved, ..)| saved.notification_sound);
                Ok(saved.as_deref().and_then(file))
            });
        }
    })
    .detach();
}

/// The names in settings.json that need no file.
pub fn names() -> impl Iterator<Item = &'static str> {
    [OFF]
        .into_iter()
        .chain(BUILTIN.iter().map(|(name, _)| *name))
}

/// The sound stops when the task is dropped.
pub fn play(source: Source, cx: &App) -> Task<Result<()>> {
    let ready = cx.background_spawn(async move { source.ready() });
    cx.spawn(async move |cx| {
        let source = ready.await?;
        cx.update(|cx| platform::sound::play(source, cx)).await
    })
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
    let sound = play(source, cx);
    let _playing = cx.background_spawn(async move {
        let _ = sound.await;
    });
    cx.set_global(Ring { at, _playing });
}

#[test]
fn copies_never_share_a_folder_with_files_of_the_user() {
    let profile = plugin_paths::config_dir().unwrap();
    assert_ne!(copies().unwrap(), profile.join("sounds"));
}
