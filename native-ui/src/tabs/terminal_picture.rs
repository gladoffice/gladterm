//! What the menu of a picture in the terminal does. The program sent only the
//! pixels, so another program gets a file that GladTerm writes.
use super::{Tabs, notice::Notice};
use crate::platform::{
    files::{self, NewPicture, Place},
    text::copied,
};
use anyhow::{Context as _, Result};
use gpui::{ClipboardItem, Context, RenderImage, Window, prelude::*};
use image::{ImageFormat, RgbaImage};
use std::{
    fs,
    io::{self, Cursor, Write as _},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

#[derive(Clone, Copy)]
pub(crate) enum PictureUse {
    Open,
    OpenDefault,
    CopyImage,
    CopyPath,
    Save,
}

const PREFIX: &str = "terminal-picture-";
/// A file stays this long after its last use, unless newer ones need the room.
const AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);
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

fn name() -> String {
    let now = jiff::Timestamp::now().to_zoned(jiff::tz::TimeZone::system());
    format!("{PREFIX}{}", now.strftime("%Y-%m-%d-%H%M%S"))
}

/// The file with this picture, which can be there from an earlier use.
fn store(png: &[u8], dir: &Path, room: u64) -> io::Result<PathBuf> {
    files::create_private_dir(dir)?;
    if !files::private_dir(dir) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let now = SystemTime::now();
    let mut old = Vec::new();
    for entry in fs::read_dir(dir)?.flatten() {
        if entry.file_name().to_string_lossy().starts_with(PREFIX)
            && let Ok(info) = entry.metadata()
            && info.is_file()
        {
            old.push((info.modified()?, info.len(), entry.path()));
        }
    }
    let same = old.iter().position(|(_, size, path)| {
        *size == png.len() as u64 && fs::read(path).is_ok_and(|bytes| bytes == png)
    });
    let path = if let Some(i) = same {
        let path = old.swap_remove(i).2;
        fs::File::options()
            .write(true)
            .open(&path)?
            .set_modified(now)?;
        path
    } else {
        // Only the user can read a temporary file, and it keeps its permissions.
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(png)?;
        let name = name();
        let mut path = dir.join(format!("{name}.png"));
        let mut number = 1;
        while let Err(e) = file.persist_noclobber(&path) {
            if e.error.kind() != io::ErrorKind::AlreadyExists {
                return Err(e.error);
            }
            file = e.file;
            number += 1;
            path = dir.join(format!("{name}-{number}.png"));
        }
        path
    };
    old.sort_by_key(|(time, ..)| std::cmp::Reverse(*time));
    let mut sum = png.len() as u64;
    for (time, size, path) in old {
        sum += size;
        if sum > room || now.duration_since(time).is_ok_and(|age| age > AGE) {
            let _ = fs::remove_file(path);
        }
    }
    Ok(path)
}

impl Tabs {
    pub(super) fn use_picture(
        &mut self,
        image: Arc<RenderImage>,
        how: PictureUse,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match how {
            PictureUse::CopyImage => {
                let bytes = cx.background_spawn(async move { png(&image) });
                return self.copy_png(bytes, cx);
            }
            PictureUse::Save => return self.save_terminal_picture(image, cx),
            _ => {}
        }
        let file = cx.background_spawn(async move {
            let dir = files::cache_dir()?.join("terminal-pictures");
            Ok::<_, anyhow::Error>(store(&png(&image)?, &dir, ROOM)?)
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

    fn save_terminal_picture(&mut self, image: Arc<RenderImage>, cx: &mut Context<Self>) {
        let folder = cx.background_spawn(async {
            files::pictures()
                .or_else(std::env::home_dir)
                .unwrap_or_default()
        });
        cx.spawn(async move |tabs, cx| {
            let folder = folder.await;
            let name = name() + ".png";
            let Ok(picker) = tabs.update(cx, |_, cx| cx.prompt_for_new_path(&folder, Some(&name)))
            else {
                return;
            };
            let saved = cx.background_spawn(async move {
                let Some(path) = picker.await.ok().transpose()?.flatten() else {
                    return Ok(None);
                };
                // The dialog asks before it gives the name of an existing file.
                let replace = true;
                let mut new = NewPicture::create(&Place::File { path, replace })?;
                new.file.write_all(&png(&image)?)?;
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
        // The file of another program is never removed.
        let foreign = dir.join("mine.png");
        fs::write(&foreign, "mine").unwrap();
        age(&foreign, 99);
        age(&second, 31);
        store(b"first", &dir, 100).unwrap();
        assert!(!second.exists() && foreign.exists());

        // The oldest go first, and the picture in use always stays.
        let second = store(b"other", &dir, 100).unwrap();
        age(&first, 2);
        age(&second, 1);
        let third = store(b"third", &dir, 10).unwrap();
        assert!(!first.exists() && second.exists() && third.exists());
        store(b"larger than the room", &dir, 10).unwrap();
        assert!(!second.exists() && !third.exists());
    }
}
