//! Reads the sound formats that GladTerm knows, one packet at a time.
use anyhow::{Context as _, Result, ensure};
use std::{io::ErrorKind, time::Duration};
use symphonia::core::{
    codecs::audio::{
        AudioDecoder, AudioDecoderOptions,
        well_known::{CODEC_ID_PCM_F32LE, CODEC_ID_PCM_F64LE},
    },
    errors::{Error, SeekErrorKind},
    formats::{
        FormatOptions, FormatReader, SeekMode, SeekTo, Track, TrackType, probe::Hint,
        well_known::FORMAT_ID_WAVE,
    },
    io::{MediaSource, MediaSourceStream},
    meta::{MetadataOptions, StandardTag},
    units::{Time, TimeBase, Timestamp},
};

pub struct Decoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    base: Option<TimeBase>,
    /// The rate and channels of the file, once some sound was read.
    spec: Option<(usize, usize)>,
    /// Where the last packet begins.
    at: Option<Duration>,
    part: Vec<i16>,
}

/// What a file says about itself.
#[derive(Debug, PartialEq, Eq)]
pub struct Facts {
    pub rate: u32,
    pub channels: usize,
    /// Unknown if the file does not say it.
    pub length: Option<Duration>,
    pub title: Option<String>,
    pub artist: Option<String>,
}

fn time(base: Option<TimeBase>, at: Timestamp) -> Option<Duration> {
    let nanos = base?.calc_time(at)?.as_nanos().max(0);
    Some(Duration::from_nanos(nanos.try_into().ok()?))
}

/// Decoders reserve room for each channel that a file claims to have.
pub(super) fn possible(rate: usize, channels: usize) -> bool {
    (4_000..=384_000).contains(&rate) && (1..=32).contains(&channels)
}

impl Decoder {
    pub fn open(source: impl MediaSource + 'static) -> Result<Self> {
        let stream = MediaSourceStream::new(Box::new(source), Default::default());
        let format = symphonia::default::get_probe().probe(
            &Hint::new(),
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )?;
        let track = format.default_track(TrackType::Audio).context("No sound")?;
        let codec = track.codec_params.as_ref().and_then(|codec| codec.audio());
        let codec = codec.context("No codec")?;
        let rate = codec.sample_rate.context("No rate")? as usize;
        let channels = codec.channels.as_ref().context("No channels")?.count();
        ensure!(possible(rate, channels));
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(codec, &AudioDecoderOptions::default())?;
        Ok(Self {
            track: track.id,
            base: track.time_base,
            format,
            decoder,
            spec: None,
            at: None,
            part: Vec::new(),
        })
    }

    /// Known without decoding, for a file of this many bytes.
    pub fn facts(&mut self, bytes: u64) -> Result<Facts> {
        let mut tracks = self.format.tracks().iter();
        let track: &Track = tracks.find(|t| t.id == self.track).context("No track")?;
        let codec = track.codec_params.as_ref().and_then(|codec| codec.audio());
        let codec = codec.context("No codec")?;
        let rate = codec.sample_rate.context("No rate")?;
        let channels = codec.channels.as_ref().context("No channels")?.count();
        let mut frames = track.num_frames;
        if self.format.format_info().format == FORMAT_ID_WAVE {
            // A program that writes into a pipe cannot know the length. The
            // smallest header has 44 bytes. Other formats without bits have 8.
            let bits = codec.bits_per_sample.unwrap_or(match codec.codec {
                CODEC_ID_PCM_F32LE => 32,
                CODEC_ID_PCM_F64LE => 64,
                _ => 8,
            });
            let frame = u64::from(bits.div_ceil(8).max(1)) * channels as u64;
            let most = bytes.saturating_sub(44) / frame;
            let stated = frames.filter(|frames| *frames > 0);
            frames = Some(stated.map_or(most, |frames| frames.min(most)));
        }
        let length = frames.and_then(|frames| {
            let nanos = u128::from(frames) * 1_000_000_000 / u128::from(rate);
            Some(Duration::from_nanos(nanos.try_into().ok()?))
        });
        let mut facts = Facts {
            rate,
            channels,
            length,
            title: None,
            artist: None,
        };
        let mut metadata = self.format.metadata();
        // The newest tags come last. Those before fill the gaps.
        loop {
            let tags = metadata.current().into_iter().flat_map(|revision| {
                let tracks = revision.per_track.iter().map(|track| &track.metadata);
                std::iter::once(&revision.media).chain(tracks)
            });
            for tag in tags.flat_map(|part| &part.tags) {
                match &tag.std {
                    Some(StandardTag::TrackTitle(title)) => facts.title = short(title),
                    Some(StandardTag::Artist(artist)) => facts.artist = short(artist),
                    _ => {}
                }
            }
            if metadata.pop().is_none() {
                return Ok(facts);
            }
        }
    }

    /// One channel, or two for a stereo sound.
    pub fn channels(&self) -> usize {
        self.spec.map_or(1, |(_, channels)| mixed(channels))
    }

    pub fn rate(&self) -> usize {
        self.spec.map_or(0, |(rate, _)| rate)
    }

    /// Where the last packet begins.
    pub fn at(&self) -> Option<Duration> {
        self.at
    }

    /// The sound of the next packet, which can be empty, or None at the end.
    pub fn read(&mut self) -> Result<Option<&[i16]>> {
        self.part.clear();
        let packet = match self.format.next_packet() {
            Ok(Some(packet)) => packet,
            // Only the end of the file is missing.
            Err(_) if self.spec.is_some() => return Ok(None),
            Ok(None) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        if packet.track_id != self.track {
            return Ok(Some(&[]));
        }
        let decoded = match self.decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(Error::DecodeError(_)) => return Ok(Some(&[])),
            Err(e) => return Err(e.into()),
        };
        if decoded.frames() == 0 {
            return Ok(Some(&[]));
        }
        let now = (decoded.spec().rate() as usize, decoded.num_planes());
        ensure!(possible(now.0, now.1) && self.spec.is_none_or(|spec| spec == now));
        self.spec = Some(now);
        self.at = time(self.base, packet.pts);
        decoded.copy_to_vec_interleaved(&mut self.part);
        let channels = now.1;
        if channels > 2 {
            // Surround sound becomes one channel.
            let frames = self.part.len() / channels;
            for i in 0..frames {
                let frame = &self.part[i * channels..][..channels];
                let sum: i32 = frame.iter().map(|s| i32::from(*s)).sum();
                self.part[i] = (sum / channels as i32) as i16;
            }
            self.part.truncate(frames);
        }
        Ok(Some(&self.part))
    }

    /// Go to about this time, or return false if the sound ends before. Long
    /// files answer quickly.
    pub fn seek(&mut self, to: Duration) -> Result<bool> {
        let time = Time::try_from_nanos_u128(to.as_nanos()).context("Too far")?;
        let track_id = Some(self.track);
        match self
            .format
            .seek(SeekMode::Coarse, SeekTo::Time { time, track_id })
        {
            Ok(_) => {}
            Err(Error::SeekError(SeekErrorKind::OutOfRange)) => return Ok(false),
            // The MP3 and FLAC readers say this in the last or a missing part.
            Err(Error::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => return Ok(false),
            Err(e) => return Err(e.into()),
        }
        self.decoder.reset();
        Ok(true)
    }
}

fn mixed(channels: usize) -> usize {
    if channels == 2 { 2 } else { 1 }
}

/// A tag can hold anything, a whole book too.
fn short(tag: &str) -> Option<String> {
    let text: String = tag.trim().chars().take(200).collect();
    (!text.is_empty()).then_some(text)
}
