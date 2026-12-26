//! Plays a sound file for the Editor. Only what is heard next is decoded.
pub use super::decode::Facts;
use super::{
    clock::Clock,
    decode::{Decoder, possible},
};
use crate::{
    i18n::tr,
    platform::{
        files,
        process::{cancelable, load_canceled},
        sound::Output,
    },
    video,
};
use anyhow::{Error, Result, anyhow, ensure};
use futures_lite::future::yield_now;
use gpui::{App, AppContext as _, Task};
use std::{
    fs::File,
    io::{BufReader, ErrorKind, Read, Result as IoResult, Seek, SeekFrom},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};
use symphonia::core::io::MediaSource;

/// The tags of a strange file must not take forever. They can hold pictures.
const TAGS: u64 = 64 << 20;
/// An arrow key that repeats must not start a player each time.
pub const SETTLE: Duration = Duration::from_millis(120);
/// The stated length of a sound can be a little too long.
const LAST: Duration = Duration::from_secs(1);

#[derive(Debug)]
pub struct Sound {
    file: File,
    pub format: &'static str,
    pub facts: Facts,
    /// FFmpeg's demuxers for a sound that Symphonia does not read.
    ffmpeg: Option<&'static str>,
}

/// A file that stops when nobody waits for it any more.
struct Source {
    file: File,
    length: u64,
    /// The bytes that may still be read.
    left: u64,
}

impl Read for Source {
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        if load_canceled() || self.left == 0 {
            // Readers would try again after an interruption.
            return Err(ErrorKind::TimedOut.into());
        }
        let count = self.file.read(buf)?;
        self.left = self.left.saturating_sub(count as u64);
        Ok(count)
    }
}

impl Seek for Source {
    fn seek(&mut self, to: SeekFrom) -> IoResult<u64> {
        self.file.seek(to)
    }
}

impl MediaSource for Source {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.length)
    }
}

/// A strange file must not end the program.
fn caught<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(anyhow!("Panic")))
}

fn open(file: &File, left: u64) -> Result<Decoder> {
    let file = files::reopen(file)?;
    let length = file.metadata()?.len();
    caught(|| Decoder::open(Source { file, length, left }))
}

impl Sound {
    /// Nothing for files that cannot be played. This only reads what comes
    /// before the sound and the tags at the end.
    pub fn read(file: &File, mime: &str) -> Option<Self> {
        let format = match mime {
            "audio/mpeg" => "MP3",
            "audio/ogg" => "Ogg",
            "audio/x-flac" => "FLAC",
            "audio/x-wav" => "WAV",
            "audio/x-aiff" => "AIFF",
            _ => return None,
        };
        let bytes = file.metadata().ok()?.len();
        let mut decoder = open(file, TAGS).ok()?;
        Some(Self {
            format,
            facts: caught(|| decoder.facts(bytes)).ok()?,
            file: file.try_clone().ok()?,
            ffmpeg: None,
        })
    }

    /// For a file that FFmpeg knows. Nothing if its facts make no sense.
    pub fn with_ffmpeg(
        file: &File,
        format: &'static str,
        demuxers: &'static str,
        facts: Facts,
    ) -> Option<Self> {
        possible(facts.rate as usize, facts.channels).then_some(())?;
        Some(Self {
            file: file.try_clone().ok()?,
            format,
            facts,
            ffmpeg: Some(demuxers),
        })
    }

    /// Play from this time to the end. The clock follows what is heard. The sound
    /// stops when the task is dropped. A search in a large file also needs the
    /// flag to stop.
    pub fn play(
        &self,
        from: Duration,
        settle: bool,
        clock: Arc<Clock>,
        canceled: Arc<AtomicBool>,
        cx: &App,
    ) -> Task<Result<()>> {
        let file = self.file.try_clone();
        let (ffmpeg, length) = (self.ffmpeg, self.facts.length);
        let output = (self.facts.rate, self.facts.channels.min(2) as u16);
        cx.background_spawn(async move {
            if settle {
                async_io::Timer::after(SETTLE).await;
            }
            let file = file?;
            let Some(demuxers) = ffmpeg else {
                return play(&file, from, &clock, &canceled).await;
            };
            let heard = video::play_sound(&file, demuxers, output, from, &clock).await?;
            // Nothing is left at the very end.
            let last = length.unwrap_or_default().saturating_sub(LAST);
            ensure!(heard || !from.is_zero() && from >= last, failed());
            Ok(())
        })
    }
}

/// The length of a raw AAC file, which only says how long each of its frames is.
/// FFmpeg guesses it from the first ones and can be wrong by hours.
pub fn aac_length(file: &File) -> Option<Duration> {
    const RATES: [u32; 13] = [
        96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025,
        8_000, 7_350,
    ];
    let file = files::reopen(file).ok()?;
    let length = file.metadata().ok()?.len();
    let left = (length <= TAGS).then_some(TAGS)?;
    let mut source = BufReader::with_capacity(1 << 16, Source { file, length, left });
    let (mut at, mut seconds, mut header) = (0, 0., [0; 7]);
    while source.read_exact(&mut header).is_ok() {
        let [0xff, second, third, a, b, c, d] = header else {
            break;
        };
        let size = i64::from(a & 3) << 11 | i64::from(b) << 3 | i64::from(c >> 5);
        if second & 0xf6 != 0xf0 || size < 7 {
            break;
        }
        let rate = *RATES.get(usize::from(third >> 2 & 15))?;
        seconds += f64::from(1024 * (u32::from(d & 3) + 1)) / f64::from(rate);
        at += size as u64;
        source.seek_relative(size - 7).ok()?;
    }
    // Only a small tag can follow the last frame.
    (at > 0 && length.saturating_sub(at) < 1024).then(|| Duration::from_secs_f64(seconds))
}

/// What the user reads when nothing better is known.
pub fn failed() -> Error {
    anyhow!(tr("Cannot play this sound."))
}

/// How many samples go out now. The outputs count on whole pieces, so a rest
/// waits for more sound or the end.
fn ready(samples: usize, piece: usize, ended: bool) -> usize {
    if ended {
        samples
    } else {
        samples - samples.checked_rem(piece).unwrap_or(samples)
    }
}

async fn play(
    file: &File,
    from: Duration,
    clock: &Clock,
    canceled: &Arc<AtomicBool>,
) -> Result<()> {
    let mut decoder =
        cancelable(canceled.clone(), || open(file, u64::MAX)).map_err(|_| failed())?;
    if !from.is_zero() {
        let found = cancelable(canceled.clone(), || caught(|| decoder.seek(from)));
        if !found.map_err(|_| failed())? {
            return Ok(());
        }
    }
    let mut output: Option<Output> = None;
    let (mut start, mut written, mut ended) = (None, 0_u64, false);
    let mut next: Vec<i16> = Vec::new();
    while !ended {
        let part = cancelable(canceled.clone(), || {
            caught(|| Ok(decoder.read()?.map(|part| next.extend(part))))
        });
        // The sound ends where the file is damaged.
        ended = !matches!(part, Ok(Some(())));
        if start.is_none() && !next.is_empty() {
            start = decoder.at();
        }
        let (rate, channels) = (decoder.rate(), decoder.channels());
        // This many samples last 50 ms.
        let piece = rate / 20 * channels;
        let ready = ready(next.len(), piece, ended);
        if ready == 0 {
            // A large file without any sound must not keep a thread busy.
            yield_now().await;
            continue;
        }
        let output = match &mut output {
            Some(output) => output,
            None => output.insert(Output::open(rate as u32, channels as u16)?),
        };
        for part in next[..ready].chunks(piece) {
            output.write(part).await?;
            written += (part.len() / channels) as u64;
            let heard = written.saturating_sub(output.waiting());
            let heard = Duration::from_secs_f64(heard as f64 / rate as f64);
            clock.hear(start.unwrap_or(from) + heard);
        }
        next.drain(..ready);
    }
    match output {
        Some(output) => output.end().await,
        None if from.is_zero() => Err(failed()),
        None => Ok(()),
    }
}

#[test]
fn sounds_tell_their_facts_and_play_from_any_time() {
    use std::io::Write as _;
    let file = |bytes: &[u8]| {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(bytes).unwrap();
        file
    };
    let mp3 = file(include_bytes!("../../tests/sound.mp3"));
    let sound = Sound::read(mp3.as_file(), "audio/mpeg").unwrap();
    let facts = &sound.facts;
    assert_eq!((facts.rate, facts.channels), (44_100, 1));
    assert_eq!(facts.length, Some(Duration::from_millis(400)));

    // Each second has its own loudness.
    let seconds: Vec<i16> = (0..60 * 8_000 * 2).map(|i| (i / 16_000) as i16).collect();
    let mut wav = super::copy::wav(&seconds, 8_000, 2);
    // Written into a pipe, with an unknown length.
    for size in [4, 40] {
        wav[size..size + 4].fill(0xff);
    }
    let wav = file(&wav);
    let sound = Sound::read(wav.as_file(), "audio/x-wav").unwrap();
    assert_eq!(sound.facts.length, Some(Duration::from_mins(1)));
    let mut decoder = open(&sound.file, u64::MAX).unwrap();
    assert!(decoder.seek(Duration::from_millis(41_500)).unwrap());
    assert!(decoder.read().unwrap().unwrap().iter().all(|s| *s == 41));
    let at = decoder.at().unwrap().as_millis();
    assert!((41_000..=41_500).contains(&at), "{at}");

    // A cut file has no sound, and other files are no sounds at all.
    for (bytes, mime) in [
        (&b"ID3"[..], "audio/mpeg"),
        (b"RIFF\0\0\0\0WAVE", "audio/x-wav"),
        (b"OggS", "audio/ogg"),
        (b"ftypM4A ", "audio/m4a"),
    ] {
        assert!(Sound::read(file(bytes).as_file(), mime).is_none(), "{mime}");
    }

    // A quarter of a minute of raw AAC at 8 kHz, in frames of nine bytes.
    let mut aac = [0xff, 0xf1, 0x6c, 0x40, 0x01, 0x3f, 0xfc, 0, 0].repeat(120);
    let length = |aac: &[u8]| aac_length(file(aac).as_file());
    assert_eq!(length(&aac), Some(Duration::from_millis(15_360)));
    // An old tag at the end.
    aac.extend([b"TAG", &[0; 125][..]].concat());
    assert_eq!(length(&aac), Some(Duration::from_millis(15_360)));
    // Something else follows, or nothing is there.
    aac.extend([0; 1024]);
    assert_eq!(length(&aac), None);
    assert_eq!(length(b""), None);

    // A decoder would reserve hundreds of megabytes for so many channels.
    let aiff = |channels: u16| {
        let mut aiff = b"FORM\0\0\0\x2eAIFFCOMM\0\0\0\x12".to_vec();
        aiff.extend(channels.to_be_bytes());
        // No frames of 16 bits at 8 kHz, as a number of 80 bits.
        aiff.extend(b"\0\0\0\0\0\x10\x40\x0b\xfa\0\0\0\0\0\0\0");
        aiff.extend(b"SSND\0\0\0\x08\0\0\0\0\0\0\0\0");
        Sound::read(file(&aiff).as_file(), "audio/x-aiff")
    };
    assert_eq!(aiff(2).unwrap().facts.rate, 8_000);
    assert!(aiff(65_535).is_none());
}

#[test]
fn outputs_get_whole_pieces_before_the_end() {
    assert_eq!(ready(0, 0, false), 0);
    assert_eq!(ready(2_304, 2_205, false), 2_205);
    assert_eq!(ready(99, 2_205, false), 0);
    assert_eq!(ready(99, 2_205, true), 99);
}
