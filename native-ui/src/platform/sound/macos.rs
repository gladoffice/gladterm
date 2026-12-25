//! Sounds of macOS. It reads all formats of the system.
use crate::sound::Source;
use anyhow::Result;
use gpui::{App, Task};
use objc2::{AnyThread, rc::Retained};
use objc2_app_kit::NSSound;
use objc2_foundation::{NSData, NSString};
use std::cell::RefCell;

thread_local! {
    /// The last sound, which must live while it plays.
    static PLAYING: RefCell<Option<Retained<NSSound>>> = const { RefCell::new(None) };
}

pub fn play(source: Source, _: &App) -> Task<Result<()>> {
    let sound = match &source {
        Source::Builtin(bytes) => {
            NSSound::initWithData(NSSound::alloc(), &NSData::with_bytes(bytes))
        }
        Source::File(path) => NSSound::initWithContentsOfFile_byReference(
            NSSound::alloc(),
            &NSString::from_str(&path.to_string_lossy()),
            true,
        ),
    };
    let started = sound.as_ref().is_some_and(|sound| sound.play());
    if let Some(old) = PLAYING.replace(sound) {
        old.stop();
    }
    Task::ready(started.then_some(()).ok_or_else(|| source.broken()))
}
