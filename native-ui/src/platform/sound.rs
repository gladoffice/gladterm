//! Sounds of Linux desktops, played by a program of the sound system.
use super::process::{self, Pipe, pipe};
use crate::{
    i18n::tr,
    sound::{Source, player::failed},
};
use anyhow::{Context as _, Error, Result, anyhow};
use futures_lite::io::AsyncWriteExt as _;
use gpui::{App, AppContext as _, Task};
use std::{
    fs::File,
    io::{self, ErrorKind, Write},
    process::{Child, ChildStdin, Command, ExitStatus, Stdio},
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

impl Player {
    /// Nothing if this player is not installed.
    fn start(name: &str, args: &[String], input: impl Into<Stdio>) -> io::Result<Option<Self>> {
        let mut command = Command::new(name);
        command
            .args(args)
            .arg(process::STDIN)
            .stdin(input)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        process::kill_with_parent(&mut command);
        match command.spawn() {
            Ok(child) => Ok(Some(Self(child))),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    async fn end(&mut self) -> io::Result<ExitStatus> {
        loop {
            if let Some(status) = self.0.try_wait()? {
                return Ok(status);
            }
            async_io::Timer::after(Duration::from_millis(50)).await;
        }
    }
}

fn missing() -> Error {
    anyhow!(tr("Install pw-play, paplay or aplay to hear sounds."))
}

/// The player ends when the task is dropped.
pub fn play(source: Source, cx: &App) -> Task<Result<()>> {
    cx.background_spawn(async move {
        let mut found = false;
        for name in PLAYERS {
            // The child opens the file itself and starts at its beginning.
            let Some(mut player) = Player::start(name, &[], open(&source)?)? else {
                continue;
            };
            found = true;
            if player.end().await?.success() {
                return Ok(());
            }
        }
        Err(if found { source.broken() } else { missing() })
    })
}

/// What a player holds back before it is heard.
const LATENCY: u32 = 100;

/// Sends 16-bit sound to the first player that takes it. Dropping it ends the
/// sound at once.
pub struct Output {
    rate: u32,
    channels: u16,
    players: std::slice::Iter<'static, &'static str>,
    player: Player,
    /// Holds little, so the sound and the shown time stay close together.
    pipe: Option<Pipe<ChildStdin>>,
    /// The first second, for the next player if this one ends at once.
    first: Option<Vec<u8>>,
}

/// Each player calls raw sound something else.
fn raw(player: &str, rate: u32, channels: u16) -> Vec<String> {
    let options = match player {
        "aplay" => format!(
            "-q -t raw -f S16_LE -r {rate} -c {channels} --buffer-time={}",
            LATENCY * 1000
        ),
        "paplay" => format!(
            "--raw --format=s16le --rate={rate} --channels={channels} --latency-msec={LATENCY}"
        ),
        _ => format!("--raw --format=s16 --rate={rate} --channels={channels}"),
    };
    options.split(' ').map(str::to_owned).collect()
}

impl Output {
    pub fn open(rate: u32, channels: u16) -> Result<Self> {
        let mut players = PLAYERS.iter();
        let (player, pipe) = next(&mut players, rate, channels)?.ok_or_else(missing)?;
        Ok(Self {
            rate,
            channels,
            players,
            player,
            pipe: Some(pipe),
            first: Some(Vec::new()),
        })
    }

    /// Waits until most of the sound before was heard.
    pub async fn write(&mut self, sound: &[i16]) -> Result<()> {
        let bytes: Vec<u8> = sound.iter().flat_map(|s| s.to_le_bytes()).collect();
        let second = self.rate as usize * usize::from(self.channels) * 2;
        if self.first.as_ref().is_some_and(|sent| sent.len() > second) {
            self.first = None;
        }
        if let Some(first) = &mut self.first {
            first.extend(&bytes);
        }
        let pipe = self.pipe.as_mut().ok_or_else(failed)?;
        if pipe.write_all(&bytes).await.is_ok() {
            return Ok(());
        }
        self.again().await
    }

    /// Give everything so far to the next player.
    async fn again(&mut self) -> Result<()> {
        let first = self.first.as_ref().ok_or_else(failed)?;
        loop {
            let found = next(&mut self.players, self.rate, self.channels)?;
            let (player, mut pipe) = found.ok_or_else(failed)?;
            self.player = player;
            if pipe.write_all(first).await.is_ok() {
                self.pipe = Some(pipe);
                return Ok(());
            }
        }
    }

    /// Frames that were written but not heard yet.
    pub fn waiting(&self) -> u64 {
        let unread = self.pipe.as_ref().map(rustix::io::ioctl_fionread);
        let unread = unread.and_then(Result::ok).unwrap_or(0);
        unread / (2 * u64::from(self.channels)) + u64::from(self.rate * LATENCY / 1000)
    }

    /// Waits for the rest of the sound.
    pub async fn end(mut self) -> Result<()> {
        loop {
            self.pipe = None;
            if self.player.end().await?.success() {
                return Ok(());
            }
            // It could refuse a short sound only now.
            self.again().await?;
        }
    }
}

/// The next player that is installed.
fn next(
    players: &mut std::slice::Iter<'static, &'static str>,
    rate: u32,
    channels: u16,
) -> Result<Option<(Player, Pipe<ChildStdin>)>> {
    for name in players {
        let options = raw(name, rate, channels);
        let Some(mut player) = Player::start(name, &options, Stdio::piped())? else {
            continue;
        };
        let input = player.0.stdin.take().context("No pipe")?;
        let tenth = rate as usize * usize::from(channels) * 2 / 10;
        // A pipe of another size only makes the shown time less exact.
        let _ = rustix::pipe::fcntl_setpipe_size(&input, tenth);
        return Ok(Some((player, pipe(input)?)));
    }
    Ok(None)
}

fn open(source: &Source) -> Result<File> {
    match source {
        Source::Builtin(bytes) => {
            let mut file = tempfile::tempfile()?;
            file.write_all(bytes)?;
            Ok(file)
        }
        Source::File(path) => File::open(path).with_context(|| source.broken()),
    }
}
