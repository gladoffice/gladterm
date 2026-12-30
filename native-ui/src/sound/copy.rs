//! Turns a sound file of the user into a short WAV file. The players of the
//! systems differ in what they read, and some take any file for raw sound.
use super::decode::Decoder;
use anyhow::{Context as _, Result, ensure};
use std::{
    fs::{self, File},
    hash::{DefaultHasher, Hash as _, Hasher as _},
    io::{self, Write as _},
    panic::catch_unwind,
    path::{Path, PathBuf},
    sync::Mutex,
};

const LARGEST: u64 = 20 << 20;
const SECONDS: usize = 10;

/// A short name for a path.
pub fn number(path: &Path) -> String {
    let mut name = DefaultHasher::new();
    path.hash(&mut name);
    format!("{:016x}", name.finish())
}

fn place(sound: &Path, folder: &Path) -> PathBuf {
    folder.join(number(sound) + ".wav")
}

/// One process at a time adds or removes copies.
fn lock(folder: &Path) -> io::Result<File> {
    fs::create_dir_all(folder)?;
    let mut options = File::options();
    let file = options.create(true).truncate(false).write(true);
    let file = file.open(folder.join("lock"))?;
    file.lock()?;
    Ok(file)
}

/// The copy of a sound in this folder, made again after a change. It also serves
/// when the original is gone.
pub fn of(sound: &Path, folder: &Path) -> Result<PathBuf> {
    // Without locks, as on some network drives, nothing removes copies either.
    let _turn = lock(folder);
    make(sound, folder)
}

/// The copy that an older version of GladTerm made. Its folder can hold files
/// of the user too, so nothing there is changed or removed.
pub fn old(sound: &Path, folder: &Path) -> Option<PathBuf> {
    Some(place(sound, folder)).filter(|copy| !sound.exists() && copy.is_file())
}

fn make(sound: &Path, folder: &Path) -> Result<PathBuf> {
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
    let mut new = tempfile::NamedTempFile::new_in(folder)?;
    new.write_all(&wav)?;
    new.as_file().set_modified(changed)?;
    new.persist(&copy)?;
    Ok(copy)
}

/// The sounds to keep, of which the first `saved` need a copy even if nobody
/// plays them.
pub struct Kept {
    pub sounds: Vec<PathBuf>,
    pub saved: usize,
}

/// Copy and clean up for the latest choice, however long an older one took. The
/// folder belongs to GladTerm. `settings` reads the choice that all processes share.
/// Unless that and the lock work, nothing is removed.
pub fn tidy(
    latest: &Mutex<Kept>,
    folder: &Path,
    settings: impl FnOnce() -> Result<Option<PathBuf>>,
) {
    let turn = lock(folder);
    let saved = {
        let kept = latest.lock().unwrap();
        kept.sounds[..kept.saved].to_vec()
    };
    for sound in saved {
        // Settings and the player report a broken file.
        let _ = make(&sound, folder);
    }
    if turn.is_ok()
        && let Ok(shared) = settings()
    {
        let mut sounds = latest.lock().unwrap().sounds.clone();
        sounds.extend(shared);
        keep_only(&sounds, folder);
    }
}

/// Whether `place` gives such names.
fn is_copy(file: &Path) -> bool {
    let name = file.file_name().and_then(|name| name.to_str());
    name.and_then(|name| name.strip_suffix(".wav"))
        .is_some_and(|name| {
            name.len() == 16 && name.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
        })
}

/// Remove the copies of all other sounds. A link can lead to a folder of the user.
fn keep_only(sounds: &[PathBuf], folder: &Path) {
    if !folder.symlink_metadata().is_ok_and(|f| f.is_dir()) {
        return;
    }
    let kept: Vec<_> = sounds.iter().map(|sound| place(sound, folder)).collect();
    let copies = fs::read_dir(folder).into_iter().flatten().flatten();
    for old in copies.map(|entry| entry.path()) {
        if is_copy(&old) && !kept.contains(&old) && !sounds.contains(&old) {
            let _ = fs::remove_file(old);
        }
    }
}

fn decode(file: File) -> Result<Vec<u8>> {
    let mut decoder = Decoder::open(file)?;
    let mut sound: Vec<i16> = Vec::new();
    let mut cut = false;
    while !cut && let Some(part) = decoder.read()? {
        sound.extend(part);
        cut = sound.len() > SECONDS * decoder.rate() * decoder.channels();
    }
    ensure!(!sound.is_empty());
    let (rate, channels) = (decoder.rate(), decoder.channels());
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
pub(super) fn wav(sound: &[i16], rate: u32, channels: u16) -> Vec<u8> {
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
    let left = || {
        let files = fs::read_dir(&folder).unwrap().map(|e| e.unwrap().path());
        files.filter(|file| is_copy(file)).collect::<Vec<_>>()
    };
    keep_only(&[sound, other.clone()], &folder);
    assert_eq!(left().len(), 2);
    keep_only(&[other], &folder);
    assert_eq!(left(), [copy]);
    keep_only(&[], &folder);
    assert!(left().is_empty());
}

#[test]
fn only_copies_that_nobody_chose_are_removed() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("sounds");
    fs::create_dir(&folder).unwrap();
    let bytes = wav(&[9_000; 800], 8_000, 1);
    let make = |name: &str| {
        let path = folder.join(name);
        fs::write(&path, &bytes).unwrap();
        path
    };
    // A recording of the user, and one that looks like a copy but is chosen.
    let own = make("recording.wav");
    let chosen = make("0123456789abcdef.wav");
    let old = make("fedcba9876543210.wav");
    keep_only(std::slice::from_ref(&chosen), &folder);
    assert!(own.exists() && chosen.exists() && !old.exists());
    // A link can lead to a folder of the user.
    #[cfg(unix)]
    {
        let link = home.path().join("link");
        std::os::unix::fs::symlink(&folder, &link).unwrap();
        keep_only(&[], &link);
        assert!(chosen.exists());
    }
}

#[test]
fn a_cleanup_keeps_what_others_chose_and_make_in_the_meantime() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("copies");
    let make = |name: &str| {
        let path = home.path().join(name);
        fs::write(&path, wav(&[9_000; 800], 8_000, 1)).unwrap();
        path
    };
    let [a, b, shared, tried] = ["a", "b", "shared", "tried"].map(make);
    let kept = |sound: &PathBuf| Kept {
        sounds: vec![sound.clone()],
        saved: 1,
    };
    let latest = Mutex::new(kept(&a));
    of(&a, &folder).unwrap();
    // The user saves B before the task for A runs, and moves its file. Another
    // process has saved a sound whose file is gone, too.
    *latest.lock().unwrap() = kept(&b);
    for sound in [&b, &shared] {
        of(sound, &folder).unwrap();
        fs::remove_file(sound).unwrap();
    }
    // Without the settings, any copy can be in use.
    tidy(&latest, &folder, || {
        Err(io::Error::from(io::ErrorKind::ResourceBusy).into())
    });
    assert!(place(&a, &folder).exists());

    std::thread::scope(|scope| {
        let mut trial = None;
        tidy(&latest, &folder, || {
            // The user tries a sound just before the copies are removed.
            trial = Some(scope.spawn(|| of(&tried, &folder)));
            std::thread::sleep(std::time::Duration::from_millis(100));
            assert!(!place(&tried, &folder).exists());
            Ok(Some(shared.clone()))
        });
        assert!(trial.unwrap().join().unwrap().unwrap().exists());
    });
    assert!(of(&b, &folder).is_ok() && of(&shared, &folder).is_ok());
    assert!(!place(&a, &folder).exists());
}

#[test]
fn copies_of_older_versions_serve_only_without_the_original() {
    let home = tempfile::tempdir().unwrap();
    let sound = home.path().join("sound");
    let copy = place(&sound, home.path());
    assert_eq!(old(&sound, home.path()), None);
    fs::write(&copy, "copy").unwrap();
    assert_eq!(old(&sound, home.path()), Some(copy));
    fs::write(&sound, "sound").unwrap();
    assert_eq!(old(&sound, home.path()), None);
}
