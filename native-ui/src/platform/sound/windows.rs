//! Sounds of Windows, which plays WAV files.
use crate::sound::Source;
use anyhow::Result;
use gpui::{App, AppContext as _, Task};
use std::{fs::File, io::Read, path::Path};
use windows::Win32::Media::Audio::{
    PlaySoundW, SND_ASYNC, SND_FILENAME, SND_MEMORY, SND_NODEFAULT,
};
use windows_core::{HSTRING, PCWSTR};

/// A sound that still plays gives way to the new one.
pub fn play(source: Source, cx: &App) -> Task<Result<()>> {
    cx.background_spawn(async move {
        let flags = SND_ASYNC | SND_NODEFAULT;
        let started = match &source {
            // SAFETY: the bytes are a whole WAV file and live as long as the program.
            Source::Builtin(bytes) => unsafe {
                PlaySoundW(PCWSTR(bytes.as_ptr().cast()), None, flags | SND_MEMORY)
            }
            .as_bool(),
            // Windows does not report another format once it plays by itself.
            Source::File(path) => {
                is_wav(path)
                    // SAFETY: the name ends with a zero and lives during the call.
                    && unsafe { PlaySoundW(&HSTRING::from(path.as_path()), None, flags | SND_FILENAME) }
                        .as_bool()
            }
        };
        started.then_some(()).ok_or_else(|| source.broken())
    })
}

fn is_wav(path: &Path) -> bool {
    let mut head = [0; 12];
    File::open(path).is_ok_and(|mut file| file.read_exact(&mut head).is_ok())
        && head.starts_with(b"RIFF")
        && head.ends_with(b"WAVE")
}
