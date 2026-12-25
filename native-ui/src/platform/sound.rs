//! Sounds of Linux desktops, played by a program of the sound system.
use super::process;
use crate::{i18n::tr, sound::Source};
use anyhow::{Context as _, Result, anyhow, ensure};
use gpui::{App, AppContext as _, Task};
use std::{
    fs::File,
    io::{ErrorKind, Write},
    process::{Child, Command, Stdio},
    time::Duration,
};

/// The first one that plays the sound counts.
const PLAYERS: [&str; 3] = ["pw-play", "paplay", "aplay"];

/// Ends and reaps the player.
struct Player(Child);

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The sound stops when the task is dropped.
pub fn play(source: Source, cx: &App) -> Task<Result<()>> {
    cx.background_spawn(async move {
        let mut found = false;
        for player in PLAYERS {
            let mut command = Command::new(player);
            // The child opens the file itself and starts at its beginning.
            command
                .arg(process::STDIN)
                .stdin(open(&source)?)
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            process::kill_with_parent(&mut command);
            let mut player = match command.spawn() {
                Ok(child) => Player(child),
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            found = true;
            let status = loop {
                if let Some(status) = player.0.try_wait()? {
                    break status;
                }
                async_io::Timer::after(Duration::from_millis(50)).await;
            };
            if status.success() {
                return Ok(());
            }
        }
        Err(if found {
            source.broken()
        } else {
            anyhow!(tr("Install pw-play, paplay or aplay to hear sounds."))
        })
    })
}

fn open(source: &Source) -> Result<File> {
    match source {
        Source::Builtin(bytes) => {
            let mut file = tempfile::tempfile()?;
            file.write_all(bytes)?;
            Ok(file)
        }
        Source::File(path) => {
            // Opening a pipe would wait for its other end.
            ensure!(path.is_file(), source.broken());
            File::open(path).with_context(|| source.broken())
        }
    }
}
