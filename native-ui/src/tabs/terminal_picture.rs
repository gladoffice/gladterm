//! What the menu of a picture in the terminal or in Chat does. Most of them have
//! no file, so another program gets one that GladTerm writes.
use super::{
    Tabs,
    notice::{Notice, png_item},
};
use crate::platform::{
    files::{self, NewPicture, Place},
    text::copied,
    transcript::picture::Picture,
};
use crate::views::{control::settle_within, player};
use anyhow::{Context as _, Result, bail};
use gpui::{ClipboardItem, Context, RenderImage, Window, prelude::*};
use image::{ImageFormat, RgbaImage};
use sha2::Digest as _;
use std::{
    fs,
    io::{self, Cursor, Read, Write as _},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PictureUse {
    Open,
    OpenDefault,
    CopyImage,
    CopyPath,
    Save,
}

impl PictureUse {
    pub const ALL: &[Self] = &[
        Self::Open,
        Self::OpenDefault,
        Self::CopyImage,
        Self::CopyPath,
        Self::Save,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "Open in Editor",
            Self::OpenDefault => "Open with default app",
            Self::CopyImage => "Copy image",
            Self::CopyPath => "Copy path",
            Self::Save => "Save image as…",
        }
    }
}

/// The picture of a menu.
#[derive(Clone)]
pub(crate) enum PictureSource {
    /// Of the terminal, as it was under the pointer.
    Shown(Arc<RenderImage>),
    /// Of a message in Chat.
    Chat(Picture),
}

impl PictureSource {
    fn png(&self) -> Result<Vec<u8>> {
        match self {
            Self::Shown(image) => png(image),
            Self::Chat(picture) => png(&*crate::views::whole_chat_picture(picture)?),
        }
    }

    /// The file that the agent named. Its name can lead to something else than a
    /// picture or a video now.
    fn file(&self) -> io::Result<Option<&Path>> {
        let Self::Chat(picture @ Picture::File { path, .. }) = self else {
            return Ok(None);
        };
        let real = path.canonicalize()?;
        let same = if picture.is_video() {
            crate::views::is_video(&real)
        } else {
            crate::views::is_picture(&real)
        };
        if !real.is_file() || !same {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Some(path))
    }

    /// The name that Save as offers.
    fn name(&self) -> String {
        match self {
            Self::Shown(_) => name() + ".png",
            Self::Chat(picture @ Picture::File { .. }) => picture.name(),
            Self::Chat(picture) => picture.stem() + ".png",
        }
    }
}

const PREFIX: &str = "terminal-picture-";
/// A file stays this long after its last use, unless newer ones need the room.
const AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// What was used in this time stays even without room, as it can be open.
const RECENT: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const ROOM: u64 = 256 << 20;

/// The whole picture in its own size. The graphics card has blue first.
fn png(image: &RenderImage) -> Result<Vec<u8>> {
    let size = image.size(0);
    let pixels = image.as_bytes(0).context("Invalid picture")?.to_vec();
    let mut picture = RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, pixels)
        .context("Invalid picture")?;
    for pixel in picture.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    let mut out = Cursor::new(Vec::new());
    picture.write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}

/// A saved picture as a PNG. Most are one already, and a tall screenshot can be
/// too large to decode.
pub(super) fn file_png(path: &Path) -> Result<Vec<u8>> {
    let bytes = fs::read(path)?;
    if matches!(image::guess_format(&bytes), Ok(ImageFormat::Png)) {
        return Ok(bytes);
    }
    png(&*crate::views::whole_picture(path)?)
}

/// Fail if another program has taken the name. `confirmed` is whether the user
/// agreed to replace a file that was there before.
fn check_free(path: &Path, confirmed: bool) -> Result<()> {
    if !confirmed && path.symlink_metadata().is_ok() {
        bail!(crate::i18n::tr(
            "That name is taken. Choose a different name."
        ));
    }
    Ok(())
}

fn name() -> String {
    let now = jiff::Timestamp::now().to_zoned(jiff::tz::TimeZone::system());
    format!("{PREFIX}{}", now.strftime("%Y-%m-%d-%H%M%S"))
}

fn hash(png: &[u8]) -> String {
    let hash = sha2::Sha256::digest(png);
    hash[..8].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The hash in a name that `store` gave. A copy by the user has another name.
fn stored(name: &str) -> Option<&str> {
    let (time, hash) = name
        .strip_prefix(PREFIX)?
        .strip_suffix(".png")?
        .rsplit_once('-')?;
    let digits = |c: u8| if c.is_ascii_digit() { b'0' } else { c };
    let time: Vec<_> = time.bytes().map(digits).collect();
    let hex = |c: u8| matches!(c, b'0'..=b'9' | b'a'..=b'f');
    (time == b"0000-00-00-000000" && hash.len() == 16 && hash.bytes().all(hex)).then_some(hash)
}

/// The file with this picture, which can be there from an earlier use. Files
/// that somebody changed or named are never used or removed.
fn store(png: &[u8], dir: &Path, room: u64) -> io::Result<PathBuf> {
    files::create_private_dir(dir)?;
    if !files::private_dir(dir) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let now = SystemTime::now();
    let wanted = hash(png);
    let (mut same, mut old) = (None, Vec::new());
    for entry in fs::read_dir(dir)?.flatten() {
        if let Some(hash) = entry.file_name().to_str().and_then(stored)
            && let Ok(info) = entry.metadata()
            && info.is_file()
        {
            let path = entry.path();
            if hash == wanted && fs::read(&path).is_ok_and(|bytes| bytes == png) {
                same = Some(path);
            } else {
                old.push((info.modified()?, info.len(), hash.to_owned(), path));
            }
        }
    }
    let path = if let Some(path) = same {
        fs::File::options()
            .write(true)
            .open(&path)?
            .set_modified(now)?;
        path
    } else {
        // Only the user can read a temporary file, and it keeps its permissions.
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(png)?;
        let path = dir.join(format!("{}-{wanted}.png", name()));
        if let Err(e) = file.persist_noclobber(&path)
            // Another click in the same second can have written it.
            && !fs::read(&path).is_ok_and(|bytes| bytes == png)
        {
            return Err(e.error);
        }
        path
    };
    old.sort_by_key(|(time, ..)| std::cmp::Reverse(*time));
    let mut sum = png.len() as u64;
    for (time, size, name, path) in old {
        sum += size;
        let age = now.duration_since(time).unwrap_or_default();
        if age > AGE || sum > room && age > RECENT {
            sum -= size;
            if fs::read(&path).is_ok_and(|bytes| hash(&bytes) == name) {
                let _ = fs::remove_file(path);
            }
        }
    }
    Ok(path)
}

impl Tabs {
    pub(super) fn use_picture(
        &mut self,
        picture: PictureSource,
        how: PictureUse,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match how {
            PictureUse::CopyImage => {
                let item = cx.background_spawn(async move { Ok(png_item(picture.png()?)) });
                return self.copy_item(item, cx);
            }
            PictureUse::Save => return self.save_picture_as(picture, cx),
            _ => {}
        }
        let file = cx.background_spawn(async move {
            if let Some(path) = picture.file()? {
                return Ok(path.to_owned());
            }
            let dir = files::cache_dir()?.join("terminal-pictures");
            Ok::<_, anyhow::Error>(store(&picture.png()?, &dir, ROOM)?)
        });
        let number = matches!(how, PictureUse::CopyPath).then(crate::grid::begin_copy);
        cx.spawn_in(w, async move |tabs, cx| {
            let file = file.await;
            let _ = tabs.update_in(cx, |tabs, w, cx| match (file, how) {
                (Err(e), _) => tabs.show_message(e.to_string(), cx),
                (Ok(path), PictureUse::Open) => {
                    tabs.perform_action(super::Action::OpenPicture(path), w, cx);
                }
                (Ok(path), PictureUse::OpenDefault) => tabs.open_tall_picture(path, cx),
                // The user copied something else in the meantime.
                _ if !number.is_some_and(crate::grid::is_last_copy) => {}
                (Ok(path), _) => {
                    let path = path.display().to_string();
                    if copied(ClipboardItem::new_string(path.clone()), cx) {
                        tabs.show_result(crate::i18n::msg("Copied {}", &[&path]), cx);
                    } else {
                        let busy = crate::i18n::tr("The clipboard is busy. Copy again.");
                        tabs.show_message(busy.into(), cx);
                    }
                }
            });
        })
        .detach();
    }

    /// Open a video that was pressed in Chat. It plays if it is ready soon and the
    /// user did nothing else since. Otherwise it waits for its play button.
    pub(super) fn play_video(
        &mut self,
        path: PathBuf,
        click: Instant,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let wanted = player::wished(cx) == Some(click);
        let view = self.ensure_views(crate::views::Kind::Editor, w, cx);
        view.update(cx, |views, cx| views.open_picture(path, cx));
        if !wanted {
            return;
        }
        // The Editor comes to the front first, which can hide another one.
        cx.defer_in(w, move |_, w, cx| {
            player::wish(Some(click), cx);
            let document = view.read(cx).current_document();
            cx.spawn_in(w, async move |tabs, cx| {
                // What loaded can be the version before a change.
                for check in [true, false] {
                    let left = player::SOON.saturating_sub(click.elapsed());
                    if !settle_within(left, &view, |views, _| views.settled(), cx).await? {
                        return Ok(());
                    }
                    if check {
                        view.update(cx, |views, cx| views.check_document_change(cx));
                    }
                }
                tabs.update_in(cx, |tabs, w, cx| {
                    let there = w.is_window_active()
                        && tabs.focused_views(w, cx).as_ref() == Some(&view)
                        && view.read(cx).check_shown(&document).is_ok();
                    if player::plays(player::wished(cx), click, Instant::now(), there) {
                        view.update(cx, |views, cx| views.play_opened(cx));
                    }
                })
            })
            .detach();
        });
    }

    fn save_picture_as(&mut self, picture: PictureSource, cx: &mut Context<Self>) {
        let folder = cx.background_spawn(async {
            files::pictures()
                .or_else(std::env::home_dir)
                .unwrap_or_default()
        });
        cx.spawn(async move |tabs, cx| {
            let folder = folder.await;
            let name = picture.name();
            let Ok(picker) = tabs.update(cx, |_, cx| cx.prompt_for_new_path(&folder, Some(&name)))
            else {
                return;
            };
            let saved = cx.background_spawn(async move {
                let Some(path) = picker.await.ok().transpose()?.flatten() else {
                    return Ok(None);
                };
                let confirmed = path.symlink_metadata().is_ok() && files::dialog_confirmed(&path);
                check_free(&path, confirmed)?;
                let mut from: Box<dyn Read> = match picture.file()? {
                    Some(file) => Box::new(fs::File::open(file)?),
                    None => Box::new(Cursor::new(picture.png()?)),
                };
                // Many external drives cannot rename without replacing.
                let place = Place::File {
                    path: path.clone(),
                    replace: true,
                };
                let mut new = NewPicture::create(&place)?;
                io::copy(&mut from, &mut new.file)?;
                // Right before the save, as another program can take the name.
                check_free(&path, confirmed)?;
                new.save().map(Some)
            });
            let saved = saved.await;
            let _ = tabs.update(cx, |tabs, cx| {
                let notice = match saved {
                    Ok(None) => return,
                    Ok(Some(path)) => Notice::created(path, cx),
                    Err(e) => Notice::message(e.to_string()),
                };
                tabs.set_notice(Some(notice), cx);
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(pixels: &[[u8; 4]]) -> RenderImage {
        let image = RgbaImage::from_raw(pixels.len() as u32, 1, pixels.concat()).unwrap();
        RenderImage::new(vec![image::Frame::new(image)])
    }

    #[test]
    fn a_file_has_all_pixels_with_their_transparency() {
        let bytes = png(&picture(&[[1, 2, 3, 4], [0, 0, 255, 255], [9, 8, 7, 0]])).unwrap();
        let image = image::load_from_memory(&bytes).unwrap();
        assert_eq!((image.width(), image.height()), (3, 1));
        let expected = [3, 2, 1, 4, 255, 0, 0, 255, 7, 8, 9, 0];
        assert_eq!(image.as_rgba8().unwrap().as_raw(), &expected);
    }

    #[test]
    fn a_picture_keeps_its_private_file_until_it_is_old_or_room_is_needed() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("new/pictures");
        let first = store(b"first", &dir, 100).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
            assert_eq!((mode(&dir), mode(&first)), (0o700, 0o600));
        }
        let second = store(b"other", &dir, 100).unwrap();
        assert_ne!(first, second);
        let age = |path: &Path, days: u64| {
            let time = SystemTime::now() - Duration::from_secs(days * 24 * 60 * 60);
            let file = fs::File::options().write(true).open(path).unwrap();
            file.set_modified(time).unwrap();
        };
        // Another use makes a file new again.
        age(&first, 40);
        assert_eq!(store(b"first", &dir, 100).unwrap(), first);
        age(&second, 29);
        assert_eq!(store(b"first", &dir, 100).unwrap(), first);
        assert!(second.exists());
        // Changed files and those with another name belong to the user.
        let edited = store(b"before", &dir, 100).unwrap();
        fs::write(&edited, "after").unwrap();
        let copy = second.with_file_name(format!(
            "{}-edited.png",
            second.file_stem().unwrap().display()
        ));
        fs::copy(&second, &copy).unwrap();
        for path in [&edited, &copy, &second] {
            age(path, 99);
        }
        store(b"first", &dir, 1).unwrap();
        assert!(!second.exists() && edited.exists() && copy.exists());
        assert!(fs::read(&edited).unwrap() == b"after");

        // The oldest go first, but none of the last week.
        let second = store(b"other", &dir, 100).unwrap();
        age(&first, 9);
        age(&second, 8);
        let third = store(b"third", &dir, 10).unwrap();
        assert!(!first.exists() && second.exists());
        let fourth = store(b"larger than the room", &dir, 10).unwrap();
        assert!(!second.exists() && third.exists() && fourth.exists());
    }

    #[test]
    fn only_the_exact_names_of_stored_files_are_known() {
        let good = "terminal-picture-2027-01-01-124705-0123456789abcdef.png";
        assert_eq!(stored(good), Some("0123456789abcdef"));
        for other in [
            "terminal-picture-2027-01-01-124705.png",
            "terminal-picture-2027-01-01-124705-0123456789abcdef-edited.png",
            "terminal-picture-2027-01-01-124705-0123456789abcdef.jpg",
            "terminal-picture-2027-01-01-124705-0123456789abcdeF.png",
            "terminal-picture-2027-01-01-12470-0123456789abcdef.png",
            "terminal-picture-holiday-0123456789abcdef.png",
        ] {
            assert_eq!(stored(other), None, "{other}");
        }
    }

    #[test]
    fn a_name_taken_during_the_save_is_not_replaced() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("a.png");
        assert!(check_free(&path, false).is_ok());
        fs::write(&path, "another program").unwrap();
        assert!(check_free(&path, false).is_err());
        assert!(check_free(&path, true).is_ok());
    }

    #[test]
    fn a_saved_picture_is_copied_as_png() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("photo.jpg");
        let photo = image::RgbImage::from_pixel(3, 2, image::Rgb([255; 3]));
        photo.save(&path).unwrap();
        let copy = file_png(&path).unwrap();
        assert_eq!(image::guess_format(&copy).unwrap(), ImageFormat::Png);
        let copy = image::load_from_memory(&copy).unwrap();
        assert_eq!((copy.width(), copy.height()), (3, 2));
        // The bytes of a PNG stay, even if they could not be decoded.
        let bytes = b"\x89PNG\r\n\x1a\nlarge";
        fs::write(&path, bytes).unwrap();
        assert_eq!(file_png(&path).unwrap(), bytes);
    }

    #[test]
    fn a_picture_of_chat_uses_its_own_file_only_while_that_is_a_picture() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("list.png");
        let source = PictureSource::Chat(Picture::File {
            path: path.clone(),
            modified: SystemTime::now(),
        });
        assert!(source.file().is_err());
        fs::write(&path, png(&picture(&[[1, 2, 3, 255]])).unwrap()).unwrap();
        assert_eq!(source.file().unwrap(), Some(&*path));
        assert_eq!(source.name(), "list.png");
        let image = image::load_from_memory(&source.png().unwrap()).unwrap();
        assert_eq!(image.into_rgba8().as_raw(), &[3, 2, 1, 255]);
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(source.file().is_err());
        #[cfg(unix)]
        {
            fs::remove_dir(&path).unwrap();
            let program = root.path().join("program.sh");
            fs::write(&program, "").unwrap();
            std::os::unix::fs::symlink(&program, &path).unwrap();
            assert!(source.file().is_err());
            // A video is one only while its name leads to a video.
            let [video, other] = ["a.mp4", "b.mkv"].map(|name| root.path().join(name));
            let source = PictureSource::Chat(Picture::File {
                path: video.clone(),
                modified: SystemTime::now(),
            });
            fs::write(&other, "").unwrap();
            std::os::unix::fs::symlink(&other, &video).unwrap();
            assert_eq!(source.file().unwrap(), Some(&*video));
            fs::remove_file(&video).unwrap();
            std::os::unix::fs::symlink(&program, &video).unwrap();
            assert!(source.file().is_err());
        }
    }
}
