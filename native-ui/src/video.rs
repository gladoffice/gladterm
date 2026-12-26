//! Plays a video for the Editor. One FFmpeg decodes the pictures and another one
//! the sound, whose clock the pictures follow. Neither is ever far ahead.
use crate::{
    i18n::tr,
    platform::{
        sound::Output,
        video::{self, programs},
    },
    sound::{
        clock::Clock,
        player::{self, SETTLE},
    },
};
use anyhow::{Error, Result, anyhow};
use async_channel::Sender;
use async_io::Timer;
use futures_lite::future::try_zip;
use gpui::{App, AppContext as _, RenderImage, Task};
use image::{Frame, RgbaImage};
use std::{
    fs::File,
    io::ErrorKind,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// The most pictures in a second, and the longest and shortest side of each.
const RATE: f64 = 30.;
const MOST: (u32, u32) = (1920, 1080);
/// FFmpeg mixes every sound down to this.
const SOUND: (u32, u16) = (48_000, 2);
/// Even a computer that is too slow shows a new picture this often.
const SLOWEST: Duration = Duration::from_millis(250);
/// Decoding never catches up from here.
const BEHIND: Duration = Duration::from_secs(2);
/// Resizing a pane must not start a program at each step.
const RESIZE: Duration = Duration::from_millis(500);

/// A hidden video that is this close to its end has ended with its sound.
const LAST: Duration = Duration::from_secs(1);

type Pixels = (u32, u32);

#[derive(Debug)]
pub struct Video {
    pub file: File,
    /// The FFmpeg that can decode its pictures.
    pub program: PathBuf,
    pub demuxers: &'static str,
    pub format: &'static str,
    /// As people see it: turned, and with square pixels.
    pub size: Pixels,
    pub rate: Option<f64>,
    /// Unknown if the file does not say it.
    pub length: Option<Duration>,
    pub sound: bool,
}

/// What the pane tells the player.
#[derive(Debug, Default)]
pub struct Stage {
    /// The size on the screen.
    shown: Mutex<Pixels>,
    /// Nobody sees the pictures.
    hidden: AtomicBool,
}

impl Stage {
    pub fn show(&self, size: Pixels) {
        *self.shown.lock().unwrap() = size;
        self.hidden.store(false, Ordering::Relaxed);
    }

    pub fn hide(&self) {
        self.hidden.store(true, Ordering::Relaxed);
    }

    pub fn hidden(&self) -> bool {
        self.hidden.load(Ordering::Relaxed)
    }
}

/// Restrict both the container and the input protocol. A playlist must never
/// open another file or a network URL.
pub fn input(demuxers: &str) -> [&str; 6] {
    [
        "-protocol_whitelist",
        "fd",
        "-format_whitelist",
        demuxers,
        "-i",
        "fd:",
    ]
}

/// The options before the input to start at this time.
fn seek(to: Duration) -> Vec<String> {
    if to.is_zero() {
        return Vec::new();
    }
    vec!["-ss".into(), format!("{:.3}", to.as_secs_f64())]
}

/// What the view hears from a video that plays.
#[derive(Debug)]
pub enum Event {
    Picture(Arc<RenderImage>),
    /// It goes on without its sound, because of this.
    Silent(String),
    /// It stops where it is, because nobody sees or hears it.
    Hidden,
}

/// What to do with a picture.
#[derive(Debug, PartialEq, Eq)]
enum Pace {
    Show,
    Skip,
    /// Decode again from where the sound is now.
    Restart,
}

/// `late` is how much too late it is, and `rest` the time since the last one.
/// `played` tells how long this program has run in the video.
fn pace(late: Duration, period: Duration, rest: Option<Duration>, played: Duration) -> Pace {
    match rest {
        // The first one shows where the video is.
        None => Pace::Show,
        Some(_) if late > BEHIND && played > BEHIND => Pace::Restart,
        Some(rest) if late > period && rest < SLOWEST => Pace::Skip,
        _ => Pace::Show,
    }
}

fn failed() -> Error {
    anyhow!(tr("Cannot play this video."))
}

impl Video {
    pub fn shown(&self) -> gpui::Size<f32> {
        gpui::size(self.size.0 as f32, self.size.1 as f32)
    }

    /// Pictures in a second. A faster video loses every second one, or more.
    fn rate(&self) -> f64 {
        let rate = self.rate.filter(|rate| (1. ..=1000.).contains(rate));
        let rate = rate.map_or(RATE, |rate| rate / (rate / RATE).ceil());
        // FFmpeg gets the same number.
        (rate * 1000.).round() / 1000.
    }

    /// The size to decode for what the pane shows, never more than the file has.
    fn fitted(&self, shown: Pixels) -> Pixels {
        let (width, height) = (f64::from(self.size.0), f64::from(self.size.1));
        let shown = (f64::from(shown.0) / width).max(f64::from(shown.1) / height);
        let (long, short) = (f64::from(MOST.0), f64::from(MOST.1));
        let most = (long / width.max(height)).min(short / width.min(height));
        // A pane that was not drawn yet has no size.
        let scale = if shown > 0. { shown.min(most) } else { most }.min(1.);
        let side = |side: f64| (side * scale).round().max(1.) as u32;
        (side(width), side(height))
    }

    fn start(&self, at: Duration, size: Pixels, only_one: bool) -> std::io::Result<video::Output> {
        let filters = format!(
            "fps={:.3}:start_time=0,scale={}:{}:flags=bilinear,format=bgra",
            self.rate(),
            size.0,
            size.1
        );
        // Two threads are hardly fast enough for 4K.
        let mut args = vec!["-nostdin", "-loglevel", "quiet", "-threads", "4"];
        args.extend(["-filter_threads", "1"]);
        let from = seek(at);
        args.extend(from.iter().map(String::as_str));
        args.extend(input(self.demuxers));
        args.extend(["-map", "0:V:0", "-vf", &filters]);
        if only_one {
            args.extend(["-frames:v", "1"]);
        }
        args.extend(["-f", "rawvideo", "pipe:1"]);
        video::Output::start(&self.program, &self.file, &args)
    }

    /// Play from this time to the end, or until nobody sees or hears it, and send
    /// each picture when it is due. All of it stops when the task is dropped.
    pub fn play(
        &self,
        from: Duration,
        settle: bool,
        clock: Arc<Clock>,
        stage: Arc<Stage>,
        events: Sender<Event>,
        cx: &App,
    ) -> Task<Result<()>> {
        let video = self.copy();
        cx.background_spawn(async move {
            if settle {
                Timer::after(SETTLE).await;
            }
            video?.run(from, &clock, &stage, &events).await
        })
    }

    async fn run(
        &self,
        from: Duration,
        clock: &Clock,
        stage: &Stage,
        events: &Sender<Event>,
    ) -> Result<()> {
        // It could be hidden since the last time. The start needs a picture.
        stage.hidden.store(false, Ordering::Relaxed);
        // The sound waits for the first picture, which can take a while.
        let (ready, first) = async_channel::bounded::<()>(1);
        let silent = AtomicBool::new(false);
        let sound = async {
            let _ = first.recv().await;
            if self.sound
                && let Err(error) = play_sound(&self.file, self.demuxers, SOUND, from, clock).await
            {
                let _ = events.send(Event::Silent(error.to_string())).await;
            }
            clock.run();
            silent.store(true, Ordering::Relaxed);
            Ok(())
        };
        let shown = self.play_pictures(clock, stage, &silent, events, ready);
        try_zip(sound, shown).await.map(|_| ())
    }

    /// The picture at this time, or nothing at the end.
    pub fn picture(
        &self,
        at: Duration,
        stage: &Stage,
        cx: &App,
    ) -> Task<Result<Option<Arc<RenderImage>>>> {
        let video = self.copy();
        let size = self.fitted(*stage.shown.lock().unwrap());
        cx.background_spawn(async move {
            Timer::after(SETTLE).await;
            video?.look(at, size).await
        })
    }

    async fn look(&self, at: Duration, size: Pixels) -> Result<Option<Arc<RenderImage>>> {
        // Nothing is left at the very end.
        let last = Duration::from_secs_f64(2. / self.rate());
        let end = self.length.map(|length| length.saturating_sub(last));
        let at = at.min(end.unwrap_or(at));
        next(&mut self.start(at, size, true)?, size).await
    }

    fn copy(&self) -> std::io::Result<Self> {
        Ok(Self {
            file: self.file.try_clone()?,
            program: self.program.clone(),
            ..*self
        })
    }

    /// The last picture stays while the sound goes on.
    async fn play_pictures(
        &self,
        clock: &Clock,
        stage: &Stage,
        silent: &AtomicBool,
        events: &Sender<Event>,
        ready: Sender<()>,
    ) -> Result<()> {
        let period = Duration::from_secs_f64(1. / self.rate());
        loop {
            while stage.hidden() {
                if silent.load(Ordering::Relaxed) {
                    // The sound is often a little shorter than the pictures.
                    let rest = |length: Duration| length.saturating_sub(clock.now());
                    if self.length.map(rest).is_none_or(|rest| rest > LAST) {
                        let _ = events.send(Event::Hidden).await;
                    }
                    return Ok(());
                }
                Timer::after(Duration::from_millis(100)).await;
            }
            let from = clock.now();
            let size = self.fitted(*stage.shown.lock().unwrap());
            let mut decoder = self.start(from, size, false)?;
            let started = Instant::now();
            let mut last = None;
            for number in 0_u32.. {
                let picture = next(&mut decoder, size).await?;
                let played = Duration::from_secs_f64(f64::from(number) / self.rate());
                let due = from + played;
                // The sound can still be on its way.
                loop {
                    let wait = due.saturating_sub(clock.now());
                    if wait.is_zero() {
                        break;
                    }
                    Timer::after(wait.min(Duration::from_millis(50))).await;
                }
                let Some(picture) = picture else {
                    // Something else than a video.
                    return if number == 0 && from.is_zero() {
                        Err(failed())
                    } else {
                        Ok(())
                    };
                };
                let late = clock.now().saturating_sub(due);
                let rest = last.map(|last: Instant| last.elapsed());
                match pace(late, period, rest, played) {
                    Pace::Show => {
                        if events.send(Event::Picture(picture)).await.is_err() {
                            return Ok(());
                        }
                        ready.close();
                        last = Some(Instant::now());
                    }
                    Pace::Skip => {}
                    Pace::Restart => break,
                }
                let resized = self.fitted(*stage.shown.lock().unwrap()) != size;
                if stage.hidden() || resized && started.elapsed() > RESIZE {
                    break;
                }
            }
        }
    }
}

/// Play the first sound of a file with this rate and one or two channels. Returns
/// false if no program could decode anything.
pub async fn play_sound(
    file: &File,
    demuxers: &str,
    (rate, channels): (u32, u16),
    from: Duration,
    clock: &Clock,
) -> Result<bool> {
    let at = seek(from);
    let (to_rate, to_channels) = (rate.to_string(), channels.to_string());
    let mut args = vec!["-nostdin", "-loglevel", "quiet", "-threads", "1"];
    args.extend(at.iter().map(String::as_str));
    args.extend(input(demuxers));
    // Silence fills what is missing at the start and in between.
    args.extend(["-map", "0:a:0", "-af", "aresample=async=1:first_pts=0"]);
    args.extend(["-ar", &to_rate, "-ac", &to_channels, "-f", "s16le"]);
    args.push("pipe:1");
    // The outputs take pieces of 50 ms.
    let mut part = vec![0; rate as usize / 20 * usize::from(channels) * 2];
    let time = |frames: u64| from + Duration::from_secs_f64(frames as f64 / f64::from(rate));
    for program in programs() {
        let mut decoder = match video::Output::start(&program, file, &args) {
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            decoder => decoder.map_err(|_| player::failed())?,
        };
        let mut output = None;
        let mut written = 0_u64;
        loop {
            let count = decoder.read(&mut part).await;
            let count = count.map_err(|_| player::failed())?;
            let sound: Vec<i16> = part[..count]
                .as_chunks()
                .0
                .iter()
                .map(|sample| i16::from_le_bytes(*sample))
                .collect();
            if sound.is_empty() {
                break;
            }
            let output = match &mut output {
                Some(output) => output,
                None => output.insert(Output::open(rate, channels)?),
            };
            output.write(&sound).await?;
            written += sound.len() as u64 / u64::from(channels);
            clock.hear(time(written.saturating_sub(output.waiting())));
        }
        if let Some(output) = output {
            output.end().await?;
            clock.hear(time(written));
            return Ok(true);
        }
    }
    Ok(false)
}

/// A whole picture, unless this is the end.
async fn next(decoder: &mut video::Output, size: Pixels) -> Result<Option<Arc<RenderImage>>> {
    let mut picture = RgbaImage::new(size.0, size.1);
    if decoder.read(&mut picture).await? < picture.len() {
        return Ok(None);
    }
    Ok(Some(Arc::new(RenderImage::new(vec![Frame::new(picture)]))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_io::block_on;
    use futures_lite::future::zip;
    use std::process::Command;

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    fn video(size: Pixels, rate: Option<f64>) -> Video {
        Video {
            file: tempfile::tempfile().unwrap(),
            program: "ffmpeg".into(),
            demuxers: "mov",
            format: "MP4",
            size,
            rate,
            length: Some(ms(3_000)),
            sound: false,
        }
    }

    #[test]
    fn pictures_are_as_large_as_shown_but_never_too_large_or_too_many() {
        let hd = video((1920, 1080), None);
        assert_eq!(hd.fitted((960, 540)), (960, 540));
        assert_eq!(hd.fitted((9000, 5000)), (1920, 1080));
        assert_eq!(hd.fitted((0, 0)), (1920, 1080));
        assert_eq!(video((320, 240), None).fitted((640, 480)), (320, 240));
        assert_eq!(video((2160, 3840), None).fitted((0, 0)), (1080, 1920));
        assert_eq!(video((32_768, 1), None).fitted((0, 0)), (1920, 1));
        let square = video((u32::MAX, u32::MAX), None).fitted((9000, 9000));
        assert_eq!(square, (1080, 1080));

        for (stated, used) in [
            (Some(25.), 25.),
            (Some(29.97), 29.97),
            (Some(50.), 25.),
            (Some(59.94), 29.97),
            (Some(1.), 1.),
            (Some(0.01), 30.),
            (Some(90_000.), 30.),
            (Some(f64::NAN), 30.),
            (None, 30.),
        ] {
            assert_eq!(video((1, 1), stated).rate(), used, "{stated:?}");
        }
        assert!(seek(Duration::ZERO).is_empty());
        assert_eq!(seek(ms(61_234)), ["-ss", "61.234"]);
    }

    #[test]
    fn late_pictures_are_skipped_but_some_are_always_shown() {
        let pace =
            |late, rest: Option<u64>, played| pace(ms(late), ms(40), rest.map(ms), ms(played));
        assert_eq!(pace(0, Some(40), 40), Pace::Show);
        assert_eq!(pace(30, Some(70), 40), Pace::Show);
        assert_eq!(pace(50, Some(90), 40), Pace::Skip);
        assert_eq!(pace(50, Some(260), 40), Pace::Show);
        // The first one after a slow search.
        assert_eq!(pace(5_000, None, 0), Pace::Show);
        assert_eq!(pace(5_000, Some(10), 40), Pace::Skip);
        assert_eq!(pace(2_100, Some(10), 2_100), Pace::Restart);
    }

    /// Another color for each of 12 seconds. None without any FFmpeg.
    fn colors() -> Option<Video> {
        let program = programs().find(|program| {
            let run = Command::new(program).arg("-version").output();
            run.is_ok_and(|run| run.status.success())
        })?;
        Some(Video {
            file: File::open("tests/data/colors.mkv").unwrap(),
            program,
            demuxers: "matroska",
            length: Some(ms(12_000)),
            ..video((640, 360), Some(25.))
        })
    }

    /// The second of that video whose color this is.
    fn second(picture: &RenderImage) -> usize {
        const COLORS: [[u8; 3]; 12] = [
            [255, 0, 0],
            [0, 255, 0],
            [0, 0, 255],
            [255, 255, 0],
            [255, 0, 255],
            [0, 255, 255],
            [255, 255, 255],
            [0, 0, 0],
            [128, 128, 128],
            [255, 165, 0],
            [128, 0, 128],
            [0, 128, 0],
        ];
        // The window wants blue first.
        let pixel = &picture.as_bytes(0).unwrap()[..3];
        let is = |color: &[u8; 3]| {
            color
                .iter()
                .rev()
                .zip(pixel)
                .all(|(a, b)| a.abs_diff(*b) < 12)
        };
        COLORS.iter().position(is).unwrap()
    }

    async fn next_second(events: &async_channel::Receiver<Event>) -> usize {
        match events.recv().await {
            Ok(Event::Picture(picture)) => second(&picture),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_video_shows_the_right_picture_at_each_time() {
        let Some(video) = colors() else { return };
        for (at, expected) in [(0, 0), (500, 0), (1_500, 1), (9_500, 9), (12_000, 11)] {
            let picture = block_on(video.look(ms(at), (32, 16))).unwrap().unwrap();
            assert_eq!(picture.size(0).width.0, 32);
            assert_eq!(second(&picture), expected, "{at}");
        }

        let clock = Clock::new(ms(9_500));
        let stage = Stage::default();
        let (send, pictures) = async_channel::bounded(1);
        let mut seen = Vec::new();
        let playing = async {
            let played = video.run(ms(9_500), &clock, &stage, &send).await;
            send.close();
            played.unwrap();
        };
        let watching = async {
            while let Ok(Event::Picture(picture)) = pictures.recv().await {
                seen.push((clock.now(), second(&picture)));
            }
        };
        block_on(zip(playing, watching));
        assert!(clock.now() >= ms(12_000));
        assert!(seen.len() > 5 && seen[0] == (ms(9_500), 9), "{seen:?}");
        for (at, second) in seen {
            // A busy computer shows a picture late, but never too early.
            let latest = at.as_millis() as usize / 1000;
            assert!(second <= latest.min(11), "{second} at {at:?}");
            assert!(at < ms(1_000 * second as u64 + 1_900), "{second} at {at:?}");
        }
    }

    #[test]
    fn hidden_pictures_rest_until_somebody_looks() {
        let Some(video) = colors() else { return };
        let clock = Clock::new(ms(8_000));
        let stage = Stage::default();
        let (send, pictures) = async_channel::bounded(1);
        let playing = async {
            // A sound that goes on, so that nothing ends early.
            let silent = AtomicBool::new(false);
            let (ready, _first) = async_channel::bounded(1);
            let played = video.play_pictures(&clock, &stage, &silent, &send, ready);
            played.await.unwrap();
            send.close();
        };
        let watching = async {
            assert_eq!(next_second(&pictures).await, 8);
            stage.hide();
            clock.run();
            while clock.now() < ms(10_200) {
                // One can be on its way.
                while pictures.try_recv().is_ok() {}
                Timer::after(ms(50)).await;
            }
            assert!(pictures.is_empty());
            stage.show((64, 32));
            assert_eq!(next_second(&pictures).await, 10);
            while pictures.recv().await.is_ok() {}
        };
        block_on(zip(playing, watching));
    }

    #[test]
    fn a_silent_video_starts_while_hidden_and_then_stops_where_it_is() {
        let Some(video) = colors() else { return };
        let clock = Clock::new(ms(3_000));
        let stage = Stage::default();
        stage.hide();
        let (send, events) = async_channel::bounded(1);
        let playing = async {
            video.run(ms(3_000), &clock, &stage, &send).await.unwrap();
            send.close();
        };
        let watching = async {
            assert_eq!(next_second(&events).await, 3);
            while clock.now() < ms(3_500) {
                let _ = events.recv().await;
            }
            stage.hide();
            let mut last = None;
            while let Ok(event) = events.recv().await {
                last = Some(event);
            }
            assert!(matches!(last, Some(Event::Hidden)), "{last:?}");
        };
        block_on(zip(playing, watching));
        assert!(clock.now() < ms(11_000));
    }

    #[test]
    fn a_hidden_video_ends_with_its_sound() {
        let mut video = video((640, 360), Some(25.));
        let clock = Clock::new(ms(2_500));
        let stage = Stage::default();
        stage.hide();
        // The program never starts, because nobody sees anything.
        for (length, ends) in [(Some(3_000), true), (Some(9_000), false), (None, false)] {
            video.length = length.map(ms);
            let (send, events) = async_channel::bounded(1);
            let (ready, _first) = async_channel::bounded(1);
            let silent = AtomicBool::new(true);
            block_on(video.play_pictures(&clock, &stage, &silent, &send, ready)).unwrap();
            assert_eq!(events.try_recv().is_err(), ends, "{length:?}");
        }
    }

    #[test]
    fn a_file_without_pictures_says_so() {
        let mut video = video((64, 32), None);
        video.file = File::open("Cargo.toml").unwrap();
        let (send, _pictures) = async_channel::bounded(1);
        let clock = Clock::default();
        let played = block_on(video.run(Duration::ZERO, &clock, &Stage::default(), &send));
        assert!(played.is_err());
    }
}
