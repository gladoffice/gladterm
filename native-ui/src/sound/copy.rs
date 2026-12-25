//! Turns a sound file of the user into a short WAV file. The players of the
//! systems differ in what they read, and some take any file for raw sound.
use anyhow::{Context as _, Result, ensure};
use std::{
    fs::{self, File},
    hash::{DefaultHasher, Hash as _, Hasher as _},
    io::Write as _,
    panic::catch_unwind,
    path::{Path, PathBuf},
};
use symphonia::core::{
    codecs::audio::AudioDecoderOptions,
    errors::Error,
    formats::{FormatOptions, TrackType, probe::Hint},
    io::MediaSourceStream,
    meta::MetadataOptions,
};

const LARGEST: u64 = 20 << 20;
const SECONDS: usize = 10;

fn place(sound: &Path, folder: &Path) -> PathBuf {
    let mut name = DefaultHasher::new();
    sound.hash(&mut name);
    folder.join(format!("{:016x}.wav", name.finish()))
}

/// The copy of a sound in this folder, made again after a change. It also serves
/// when the original is gone.
pub fn of(sound: &Path, folder: &Path) -> Result<PathBuf> {
    let copy = place(sound, folder);
    let made = copy.metadata().and_then(|copy| copy.modified());
    let Ok(original) = sound.metadata() else {
        made.context("No such file")?;
        return Ok(copy);
    };
    let changed = original.modified()?;
    if made.is_ok_and(|made| made == changed) {
        return Ok(copy);
    }
    // Opening a pipe would wait for its other end.
    ensure!(original.is_file() && original.len() <= LARGEST);
    let file = File::open(sound)?;
    // A strange file must not end the program.
    let wav = catch_unwind(|| decode(file)).ok().context("Panic")??;
    fs::create_dir_all(folder)?;
    let mut new = tempfile::NamedTempFile::new_in(folder)?;
    new.write_all(&wav)?;
    new.as_file().set_modified(changed)?;
    new.persist(&copy)?;
    Ok(copy)
}

/// Remove the copies of all other sounds.
pub fn keep_only(sounds: &[PathBuf], folder: &Path) {
    let kept: Vec<_> = sounds.iter().map(|sound| place(sound, folder)).collect();
    let copies = fs::read_dir(folder).into_iter().flatten().flatten();
    for old in copies.map(|entry| entry.path()) {
        if !kept.contains(&old) && old.extension().is_some_and(|end| end == "wav") {
            let _ = fs::remove_file(old);
        }
    }
}

fn decode(file: File) -> Result<Vec<u8>> {
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut format = symphonia::default::get_probe().probe(
        &Hint::new(),
        stream,
        FormatOptions::default(),
        MetadataOptions::default(),
    )?;
    let track = format.default_track(TrackType::Audio).context("No sound")?;
    let id = track.id;
    let codec = track.codec_params.as_ref().and_then(|codec| codec.audio());
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(codec.context("No codec")?, &AudioDecoderOptions::default())?;

    let (mut rate, mut channels) = (0, 0);
    let mut sound: Vec<i16> = Vec::new();
    let mut part: Vec<i16> = Vec::new();
    let mut cut = false;
    while !cut {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            // Only the end of the file is missing.
            Err(_) if !sound.is_empty() => break,
            Ok(None) => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id != id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(e.into()),
        };
        if decoded.frames() == 0 {
            continue;
        }
        let now = (decoded.spec().rate() as usize, decoded.num_planes());
        if sound.is_empty() {
            (rate, channels) = now;
            ensure!((4_000..=384_000).contains(&rate) && channels > 0);
        }
        ensure!(now == (rate, channels));
        decoded.copy_to_vec_interleaved(&mut part);
        if channels <= 2 {
            sound.extend(&part);
        } else {
            // Surround sound becomes one channel.
            sound.extend(part.chunks_exact(channels).map(|frame| {
                let sum: i32 = frame.iter().map(|s| i32::from(*s)).sum();
                (sum / channels as i32) as i16
            }));
        }
        cut = sound.len() > SECONDS * rate * if channels == 2 { 2 } else { 1 };
    }
    ensure!(!sound.is_empty());
    let channels = if channels == 2 { 2 } else { 1 };
    if cut {
        sound.truncate(SECONDS * rate * channels);
        // A sudden end would click.
        let fade = rate / 5;
        let start = sound.len() - fade * channels;
        for (i, frame) in sound[start..].chunks_exact_mut(channels).enumerate() {
            for sample in frame {
                *sample = (f32::from(*sample) * (fade - i) as f32 / fade as f32) as i16;
            }
        }
    }
    Ok(wav(&sound, rate as u32, channels as u16))
}

/// 16-bit PCM.
fn wav(sound: &[i16], rate: u32, channels: u16) -> Vec<u8> {
    let size = size_of_val(sound) as u32;
    let frame = 2 * channels;
    let mut file = Vec::with_capacity(44 + size as usize);
    file.extend(b"RIFF");
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    file.extend(1_u16.to_le_bytes());
    file.extend(channels.to_le_bytes());
    file.extend(rate.to_le_bytes());
    file.extend((rate * u32::from(frame)).to_le_bytes());
    file.extend(frame.to_le_bytes());
    file.extend(16_u16.to_le_bytes());
    file.extend(b"data");
    file.extend(size.to_le_bytes());
    file.extend(sound.iter().flat_map(|sample| sample.to_le_bytes()));
    file
}

#[test]
fn sounds_become_short_wav_files() {
    let home = tempfile::tempdir().unwrap();
    let (sound, folder) = (home.path().join("sound"), home.path().join("sounds"));
    let copied = |bytes: &[u8]| {
        fs::write(&sound, bytes).unwrap();
        // The clock of the file system can be slower than this test.
        let time =
            std::time::SystemTime::now() + std::time::Duration::from_secs(bytes.len() as u64);
        let file = File::options().write(true).open(&sound).unwrap();
        file.set_modified(time).unwrap();
        of(&sound, &folder).map(|copy| fs::read(copy).unwrap())
    };
    let mp3 = include_bytes!("../../tests/sound.mp3");
    let short = copied(mp3).unwrap();
    // 0.4 seconds at 44.1 kHz.
    assert_eq!(short.len(), 44 + 2 * 17_640);
    assert!(short.starts_with(b"RIFF"));

    // Only the first ten seconds of a long sound stay, and they end quietly.
    let long = copied(&wav(&[9_000; 12 * 8_000], 8_000, 1)).unwrap();
    assert_eq!(long.len(), 44 + 2 * 10 * 8_000);
    assert_eq!(long[44..46], 9_000_i16.to_le_bytes());
    assert!(i16::from_le_bytes([long[long.len() - 2], long[long.len() - 1]]) < 100);

    // The copy serves without the original, and a broken file leaves it alone.
    assert!(copied(b"no sound at all").is_err());
    fs::remove_file(&sound).unwrap();
    assert_eq!(fs::read(of(&sound, &folder).unwrap()).unwrap(), long);

    // Trying another sound keeps this copy until that one is saved.
    let other = home.path().join("other");
    fs::write(&other, mp3).unwrap();
    let copy = of(&other, &folder).unwrap();
    keep_only(&[sound, other.clone()], &folder);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
    keep_only(&[other], &folder);
    let left = fs::read_dir(&folder).unwrap().map(|e| e.unwrap().path());
    assert_eq!(left.collect::<Vec<_>>(), [copy]);
    keep_only(&[], &folder);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
}
