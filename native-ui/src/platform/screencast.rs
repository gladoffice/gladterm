//! Pictures of one window or monitor that the user picks in the system dialog.
//!
//! The ScreenCast portal asks for consent and hands out a PipeWire connection.
//! A GStreamer helper turns the stream into PNG frames on a pipe, so GladTerm
//! needs no PipeWire library of its own. Nothing is remembered: every capture
//! asks again, and dropping `Cast` ends the sharing.
use super::{
    portal::{self, Options, Results, request, token},
    process::kill_with_parent,
};
use crate::i18n::msg;
use anyhow::{Context as _, Result, anyhow, ensure};
use futures_lite::{StreamExt, future};
use image::RgbImage;
use std::{
    io::{BufReader, Read},
    os::fd::AsFd,
    process::{Child, ChildStdout, Command, Stdio},
    sync::Mutex,
};
use zbus::{
    proxy::Proxy,
    zvariant::{OwnedFd, OwnedObjectPath},
};

const SCREENCAST: &str = "org.freedesktop.portal.ScreenCast";
const SESSION: &str = "org.freedesktop.portal.Session";
// Values from the portal documentation.
const MONITOR: u32 = 1;
const WINDOW: u32 = 2;
const HIDDEN_CURSOR: u32 = 1;
/// Frames per second. The source repeats the last frame of a quiet window.
pub const RATE: u32 = 10;
const MAX_FRAME: usize = 1 << 30;

/// A shared window or monitor. The desktop shows its indicator until drop.
pub struct Cast {
    session: Proxy<'static>,
    remote: Option<OwnedFd>,
    node: u32,
    /// The user picked a window instead of a monitor.
    pub window: bool,
}

impl Drop for Cast {
    fn drop(&mut self) {
        self.close();
    }
}

impl Cast {
    /// End the sharing. Closing again has no effect.
    pub fn close(&self) {
        // Only writes one message. Nothing waits for the portal.
        let _ = future::block_on(self.session.call_noreply("Close", &()));
    }

    /// Ask the user for a window or monitor. None means that they canceled.
    pub async fn open() -> Result<Option<Self>> {
        let portal = portal::connect(SCREENCAST).await?;
        let sources = portal.get_property::<u32>("AvailableSourceTypes").await;
        let sources = sources.map_err(|_| {
            anyhow!("This desktop has no screen sharing portal. Install xdg-desktop-portal and the package for your desktop, such as xdg-desktop-portal-gnome.")
        })? & (MONITOR | WINDOW);
        ensure!(
            sources != 0,
            "This desktop cannot share a window or screen."
        );
        let cursors = portal.get_property("AvailableCursorModes").await;

        let options = Options::from([("session_handle_token", token().into())]);
        let Some(mut created) = request(&portal, "CreateSession", options, |o| (o,)).await? else {
            return Ok(None);
        };
        let handle = created.remove("session_handle");
        let handle = String::try_from(handle.context("The portal returned no session.")?)?;
        let handle = OwnedObjectPath::try_from(handle)?;
        // From here on every return closes the session.
        let mut cast = Self {
            session: portal::proxy(portal.connection(), handle.clone(), SESSION).await?,
            remote: None,
            node: 0,
            window: false,
        };

        let mut options = Options::from([("types", sources.into()), ("multiple", false.into())]);
        if cursors.unwrap_or(0) & HIDDEN_CURSOR != 0 {
            options.insert("cursor_mode", HIDDEN_CURSOR.into());
        }
        let selected = request(&portal, "SelectSources", options, |o| (&handle, o)).await?;
        if selected.is_none() {
            return Ok(None);
        }
        let started = request(&portal, "Start", Options::new(), |o| (&handle, "", o)).await?;
        let Some(mut started) = started else {
            return Ok(None);
        };
        let streams = started.remove("streams");
        let streams = Vec::<(u32, Results)>::try_from(
            streams.context("The portal returned no picture stream.")?,
        )?;
        let (node, about) =
            (streams.into_iter().next()).context("The portal returned no picture stream.")?;
        cast.node = node;
        cast.window = about
            .get("source_type")
            .is_some_and(|v| u32::try_from(v).is_ok_and(|kind| kind == WINDOW));
        cast.remote = Some(
            portal
                .call("OpenPipeWireRemote", &(&handle, Options::new()))
                .await?,
        );
        Ok(Some(cast))
    }

    /// Wait until the user ends the sharing from the desktop.
    pub async fn closed(&self) -> Result<()> {
        self.session.receive_signal("Closed").await?.next().await;
        Ok(())
    }

    /// Start the helper. `helper` can stop it from another thread. The calling
    /// thread must outlive the capture, because the helper ends with it.
    pub fn frames(&self, helper: &Helper) -> Result<Frames> {
        let remote = self.remote.as_ref().context("The capture has ended.")?;
        // The helper reads the PipeWire connection as its standard input.
        // Late frames are dropped before they are converted or encoded.
        let pipeline = format!(
            "pipewiresrc fd=0 path={} do-timestamp=true keepalive-time={} \
             ! videorate drop-only=true max-rate={RATE} \
             ! queue leaky=downstream max-size-buffers=1 max-size-bytes=0 max-size-time=0 \
             ! videoconvert ! video/x-raw,format=RGB \
             ! pngenc compression-level=0 ! fdsink sync=false",
            self.node,
            1000 / RATE
        );
        helper.start(&pipeline, remote.as_fd().try_clone_to_owned()?.into())
    }
}

/// Name the package that is missing before the user picks a window.
pub fn check_tools() -> Result<()> {
    for (element, package) in [
        ("fdsink", "gstreamer1.0-tools"),
        ("videorate", "gstreamer1.0-plugins-base"),
        ("pngenc", "gstreamer1.0-plugins-good"),
        ("pipewiresrc", "gstreamer1.0-pipewire"),
    ] {
        let found = Command::new("gst-inspect-1.0")
            .args(["--exists", element])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        ensure!(
            found,
            msg(
                "Scroll select needs GStreamer. Install {} (the Debian and Ubuntu package name) and try again.",
                &[&package]
            )
        );
    }
    Ok(())
}

/// The running helper. Stopping it ends the frame stream.
#[derive(Default)]
pub struct Helper(Mutex<State>);

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Running(Child),
    Stopped,
}

impl Helper {
    fn start(&self, pipeline: &str, input: Stdio) -> Result<Frames> {
        let mut state = self.0.lock().unwrap();
        ensure!(!matches!(*state, State::Stopped), "The capture has ended.");
        let mut cmd = Command::new("gst-launch-1.0");
        cmd.arg("-q")
            .args(pipeline.split_whitespace())
            .stdin(input)
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        kill_with_parent(&mut cmd);
        let mut child = cmd.spawn()?;
        let pipe = child.stdout.take().context("The helper has no output.")?;
        *state = State::Running(child);
        Ok(Frames(BufReader::with_capacity(1 << 16, pipe)))
    }

    pub fn stop(&self) {
        let state = std::mem::replace(&mut *self.0.lock().unwrap(), State::Stopped);
        if let State::Running(mut child) = state {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn started(&self) -> bool {
        !matches!(*self.0.lock().unwrap(), State::Idle)
    }

    pub fn stopped(&self) -> bool {
        matches!(*self.0.lock().unwrap(), State::Stopped)
    }
}

/// PNG pictures, one after another. Each carries its own size, so a resized
/// source cannot shift the following frames.
pub struct Frames<R = ChildStdout>(BufReader<R>);

impl<R: Read> Frames<R> {
    /// The next frame, or None when the helper has ended.
    pub fn next(&mut self) -> Result<Option<RgbImage>> {
        let mut data = vec![0; 8];
        if self.0.read_exact(&mut data).is_err() {
            return Ok(None);
        }
        ensure!(data == *b"\x89PNG\r\n\x1a\n", "The capture helper failed.");
        loop {
            // Length, type, content and checksum.
            let start = data.len();
            data.resize(start + 8, 0);
            if self.0.read_exact(&mut data[start..]).is_err() {
                return Ok(None);
            }
            let (length, kind) = data[start..].split_at(4);
            let length = u32::from_be_bytes(length.try_into()?) as usize;
            let end = kind == b"IEND";
            let start = data.len();
            ensure!(
                length < MAX_FRAME - start,
                "The shared picture is too large."
            );
            data.resize(start + length + 4, 0);
            if self.0.read_exact(&mut data[start..]).is_err() {
                return Ok(None);
            }
            if end {
                break;
            }
        }
        let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
        // The bytes came through a local pipe.
        decoder.ignore_checksums(true);
        let mut reader = decoder.read_info()?;
        let size = reader.output_buffer_size().context("Invalid picture.")?;
        let mut rgb = vec![0; size];
        let info = reader.next_frame(&mut rgb)?;
        ensure!(info.color_type == png::ColorType::Rgb, "Invalid picture.");
        RgbImage::from_raw(info.width, info.height, rgb)
            .context("Invalid picture.")
            .map(Some)
    }
}

#[test]
fn frames_keep_their_own_size_and_stop_at_a_cut() {
    let png = |width, height, shade| {
        let mut out = std::io::Cursor::new(vec![]);
        let picture = RgbImage::from_pixel(width, height, image::Rgb([shade; 3]));
        (picture.write_to(&mut out, image::ImageFormat::Png)).unwrap();
        out.into_inner()
    };
    let mut stream = [png(70, 40, 9), png(30, 90, 200)].concat();
    stream.extend(&png(70, 40, 9)[..60]);
    let mut frames = Frames(BufReader::new(&stream[..]));
    for (size, shade) in [((70, 40), 9), ((30, 90), 200)] {
        let frame = frames.next().unwrap().unwrap();
        assert_eq!(frame.dimensions(), size);
        assert!(frame.pixels().all(|p| p.0 == [shade; 3]));
    }
    // Stopping the helper can cut the last picture.
    assert!(frames.next().unwrap().is_none());
    let mut broken = Frames(BufReader::new(&b"WARNING: no frames"[..]));
    assert!(broken.next().is_err());
}
