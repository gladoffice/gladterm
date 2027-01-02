//! Small pictures of visible files. Other file managers use the same folder of
//! finished thumbnails, as described by the Thumbnail Managing Standard:
//! <https://specifications.freedesktop.org/thumbnail-spec/latest/>
use super::{
    image, inspection,
    loader::{self, Key, State},
    media::{self, Kind},
};
use crate::platform::{files, transcript::picture::Picture};
use ::image::{Frame, RgbaImage};
use anyhow::Context as _;
use gpui::{App, Context, RenderImage};
use md5::{Digest, Md5};
use std::{
    fmt::Write as _,
    fs::File,
    io::{self, BufWriter, Cursor, Read, Seek, Write as _},
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

pub(crate) type Thumb = State<RenderImage>;

pub(super) struct Thumbnails;

impl Thumbnails {
    /// A picture no larger than a square of `size_px` pixels on the screen. The
    /// view is drawn again when it is ready.
    pub(super) fn get<V: 'static>(
        path: &Path,
        modified: SystemTime,
        size_px: u32,
        cx: &mut Context<V>,
    ) -> Thumb {
        let request = Request {
            path: path.to_owned(),
            modified,
            side: size_px.clamp(16, 512),
        };
        loader::get(request, cx)
    }

    /// Call this when a view stops showing thumbnails but stays open.
    pub(super) fn close<V: 'static>(cx: &mut Context<V>) {
        loader::close::<Request>(cx.entity_id(), cx);
    }
}

pub(crate) fn is_picture(path: &Path) -> bool {
    matches!(media::kind(path), Some(Kind::Picture | Kind::Drawing))
}

pub(crate) fn is_video(path: &Path) -> bool {
    media::kind(path) == Some(Kind::Video)
}

/// Whether a file with this name that an agent sends has a small preview in Chat.
pub(crate) fn has_preview(path: &Path) -> bool {
    is_picture(path) || is_video(path)
}

/// A picture of a message that is on screen.
pub(crate) fn chat<V: 'static>(picture: &Picture, side: u32, cx: &mut Context<V>) -> Thumb {
    match picture {
        Picture::File { path, modified } => Thumbnails::get(path, *modified, side, cx),
        Picture::Kept { .. } => loader::get(Kept(picture.clone(), side.clamp(16, 512)), cx),
    }
}

/// Enough of a picture of a message to compare it with others. This reads files.
pub(crate) fn chat_sample(picture: &Picture, side: u32) -> Option<RenderImage> {
    match picture {
        Picture::File { path, modified } => Request {
            path: path.clone(),
            modified: *modified,
            side,
        }
        .load(),
        Picture::Kept { .. } => Kept(picture.clone(), side).load(),
    }
}

/// All pixels of a picture of a message, or of the first frame of an animation.
pub(crate) fn whole_chat(picture: &Picture) -> anyhow::Result<Arc<RenderImage>> {
    match picture {
        Picture::File { path, .. } => whole_file(path),
        Picture::Kept { .. } => whole(&picture.bytes().context("Invalid picture")?),
    }
}

/// The same for a file.
pub(crate) fn whole_file(path: &Path) -> anyhow::Result<Arc<RenderImage>> {
    let mut file = files::open_no_follow(&path.canonicalize()?)?;
    let bytes = image::read_small(&file)?;
    file.rewind()?;
    match inspection::mime(&bytes).and_then(|mime| media::still(&file, mime)) {
        Some(photo) => {
            let photo = photo.map_err(anyhow::Error::msg)?;
            photo.still().context("Invalid picture")
        }
        None => whole(&bytes),
    }
}

fn whole(bytes: &[u8]) -> anyhow::Result<Arc<RenderImage>> {
    // Only a drawing grows to this size.
    let side = if image::is_raster(bytes) {
        u32::MAX
    } else {
        1536
    };
    let image = image::small(bytes, side).map_err(|e| anyhow::anyhow!(e.message()))?;
    Ok(Arc::new(rendered(image)))
}

/// Call this before the rows of a redraw ask for their pictures.
pub(crate) fn redraw_chat<V: 'static>(cx: &mut Context<V>) {
    loader::redraw::<Request>(cx.entity_id(), cx);
    loader::redraw::<Kept>(cx.entity_id(), cx);
}

pub(crate) fn close_chat<V: 'static>(cx: &mut Context<V>) {
    Thumbnails::close(cx);
    loader::close::<Kept>(cx.entity_id(), cx);
}

/// A picture in a transcript and its longest side here.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Kept(Picture, u32);

impl Key for Kept {
    type Item = RenderImage;
    const LIMIT: usize = 16 * 1024 * 1024;

    fn possible(&self) -> bool {
        true
    }

    fn changed(&self) -> Option<SystemTime> {
        None
    }

    fn load(&self) -> Option<RenderImage> {
        let bytes = self.0.bytes().filter(|bytes| image::is_raster(bytes))?;
        Some(rendered(image::small(&bytes, self.1).ok()?))
    }

    fn bytes(item: &RenderImage) -> usize {
        Request::bytes(item)
    }

    fn release(item: Arc<RenderImage>, cx: &mut App) {
        Request::release(item, cx);
    }
}

fn rendered(image: RgbaImage) -> RenderImage {
    let mut frames = [Frame::new(image)];
    image::swap_channels(&mut frames);
    RenderImage::new(frames)
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Request {
    path: PathBuf,
    modified: SystemTime,
    side: u32,
}

impl Key for Request {
    type Item = RenderImage;
    /// Icons that fill a 4K window need 32 MiB.
    const LIMIT: usize = 48 * 1024 * 1024;

    fn possible(&self) -> bool {
        media::kind(&self.path).is_some_and(|kind| kind != Kind::Audio)
    }

    fn changed(&self) -> Option<SystemTime> {
        Some(self.modified)
    }

    fn load(&self) -> Option<RenderImage> {
        load(self, Cache::shared().as_ref()).map(rendered)
    }

    fn bytes(item: &RenderImage) -> usize {
        item.as_bytes(0).map_or(0, <[u8]>::len)
    }

    fn release(item: Arc<RenderImage>, cx: &mut App) {
        cx.drop_image(item, None);
    }
}

fn load(request: &Request, cache: Option<&Cache>) -> Option<RgbaImage> {
    let path = &request.path;
    let cache = cache.filter(|cache| !path.starts_with(&cache.root));
    let entry = cache.and_then(|cache| cache.entry(path));
    // A finished thumbnail needs no access to a slow folder.
    if let Some(entry) = &entry {
        if let Some(image) = entry.read(request.modified, request.side) {
            return Some(image);
        }
        if entry.failed(request.modified) {
            return None;
        }
    }
    if files::slow(path) {
        return None;
    }
    let file = files::open_no_follow(path).ok()?;
    let info = file.metadata().ok().filter(|info| info.is_file())?;
    let modified = info.modified().ok()?;
    let class = class(request.side);
    let result = draw(&file, media::kind(path), class);
    // Never keep the picture of a file that changed while it was read.
    let entry = entry.filter(|_| {
        file.metadata()
            .is_ok_and(|now| now.len() == info.len() && now.modified().ok() == Some(modified))
    });
    let drawing = match result {
        Ok(drawing) => drawing?,
        Err(Broken) => {
            if let Some(entry) = entry {
                let _ = entry.fail(modified);
            }
            return None;
        }
    };
    if let Some(entry) = entry.filter(|_| drawing.costly) {
        let _ = entry.write(modified, class, &drawing.image);
    }
    Some(fit(drawing.image, request.side))
}

fn fit(image: RgbaImage, side: u32) -> RgbaImage {
    let (width, height) = image.dimensions();
    let longest = width.max(height);
    if longest <= side {
        return image;
    }
    let scale = |length: u32| (length * side).div_ceil(longest);
    ::image::imageops::thumbnail(&image, scale(width), scale(height))
}

struct Drawing {
    image: RgbaImage,
    /// Whether reading a finished thumbnail is faster than drawing it again.
    costly: bool,
}

/// The file cannot be read as what it seems to be, so do not try it again.
struct Broken;

/// Nothing if the file has no preview or something else stood in the way.
fn draw(mut file: &File, kind: Option<Kind>, side: u32) -> Result<Option<Drawing>, Broken> {
    let mut start = Vec::new();
    if file.take(8192).read_to_end(&mut start).is_err() || file.rewind().is_err() {
        return Ok(None);
    }
    let raster = image::is_raster(&start);
    if !raster && let Some(mime) = inspection::mime(&start).filter(|mime| media::supports(mime)) {
        return match media::thumbnail(file, mime, side) {
            Ok(image) => Ok(Some(Drawing {
                image,
                costly: true,
            })),
            Err(media::Error::Failed) => Err(Broken),
            Err(_) => Ok(None),
        };
    }
    if !raster && kind != Some(Kind::Drawing) {
        // An empty file may be about to get its contents.
        let known = kind != Some(Kind::Unknown) && !start.is_empty();
        return if known { Err(Broken) } else { Ok(None) };
    }
    let Ok(bytes) = image::read_small(file) else {
        return Ok(None);
    };
    match image::small(&bytes, side) {
        // A picture that did not shrink is quick to open.
        Ok(image) => Ok(Some(Drawing {
            costly: image.width().max(image.height()) == side,
            image,
        })),
        // The header tells quickly that a picture is too large.
        Err(image::Failure::TooLarge) => Ok(None),
        Err(image::Failure::Invalid) => Err(Broken),
    }
}

const CLASSES: [(u32, &str); 3] = [(128, "normal"), (256, "large"), (512, "x-large")];

fn class(side: u32) -> u32 {
    let class = CLASSES.iter().find(|(size, _)| *size >= side);
    class.unwrap_or(&CLASSES[2]).0
}

struct Cache {
    root: PathBuf,
}

struct Finished<'a> {
    cache: &'a Cache,
    uri: String,
    name: String,
}

impl Cache {
    /// macOS and Windows have no shared folder, so thumbnails stay in memory there.
    fn shared() -> Option<Self> {
        if !cfg!(target_os = "linux") {
            return None;
        }
        Some(Self {
            root: files::cache_home()?.join("thumbnails"),
        })
    }

    fn entry(&self, path: &Path) -> Option<Finished<'_>> {
        let uri = uri(path)?;
        let mut name = String::new();
        for byte in Md5::digest(&uri) {
            let _ = write!(name, "{byte:02x}");
        }
        name.push_str(".png");
        Some(Finished {
            cache: self,
            uri,
            name,
        })
    }
}

/// The same bytes as GLib, or the names of the thumbnails would differ.
fn uri(path: &Path) -> Option<String> {
    if !path.is_absolute() {
        return None;
    }
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.!~*'()&=:@+$,".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    Some(uri)
}

fn nanos(time: SystemTime) -> String {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos())
        .to_string()
}

fn seconds(time: SystemTime) -> String {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
        .to_string()
}

impl Finished<'_> {
    /// The contents of a file that belongs to this version of the original.
    fn open(&self, folder: &str, modified: SystemTime) -> Option<Vec<u8>> {
        let path = self.cache.root.join(folder).join(&self.name);
        let file = files::open_no_follow(&path).ok()?;
        let bytes = image::read_small(&file).ok()?;
        let reader = png::Decoder::new(Cursor::new(&bytes)).read_info().ok()?;
        let has = |keyword: &str, value: &str| {
            let mut texts = reader.info().uncompressed_latin1_text.iter();
            texts.any(|text| text.keyword == keyword && text.text == value)
        };
        // Other programs store only seconds. A file can change twice in one.
        let current = has("Thumb::URI", &self.uri)
            && has("Thumb::MTime", &seconds(modified))
            && (!has("Software", "GladTerm") || has("GladTerm::MTime", &nanos(modified)));
        drop(reader);
        current.then_some(bytes)
    }

    /// A larger thumbnail is quicker to shrink than the original.
    fn read(&self, modified: SystemTime, side: u32) -> Option<RgbaImage> {
        CLASSES
            .iter()
            .filter(|(size, _)| *size >= side)
            .find_map(|(_, folder)| {
                let bytes = self.open(folder, modified)?;
                image::small(&bytes, side).ok()
            })
    }

    fn failed(&self, modified: SystemTime) -> bool {
        self.open("fail/gladterm", modified).is_some()
    }

    fn write(&self, modified: SystemTime, class: u32, image: &RgbaImage) -> io::Result<()> {
        let (_, folder) = CLASSES.iter().find(|(size, _)| *size == class).unwrap();
        self.store(folder, modified, image)
    }

    fn fail(&self, modified: SystemTime) -> io::Result<()> {
        self.store("fail/gladterm", modified, &RgbaImage::new(1, 1))
    }

    fn store(&self, folder: &str, modified: SystemTime, image: &RgbaImage) -> io::Result<()> {
        let folder = self.cache.root.join(folder);
        files::create_private_dir(&folder)?;
        // Only the user can read a temporary file. Renaming it is atomic.
        let mut file = tempfile::NamedTempFile::new_in(&folder)?;
        let mut encoder =
            png::Encoder::new(BufWriter::new(&mut file), image.width(), image.height());
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_compression(png::Compression::Fast);
        for (keyword, value) in [
            ("Thumb::URI", self.uri.clone()),
            ("Thumb::MTime", seconds(modified)),
            ("GladTerm::MTime", nanos(modified)),
            ("Software", "GladTerm".to_owned()),
        ] {
            encoder.add_text_chunk(keyword.to_owned(), value)?;
        }
        let mut writer = encoder.write_header()?;
        writer.write_image_data(image)?;
        writer.finish()?;
        file.flush()?;
        file.persist(folder.join(&self.name))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::files::symlink;
    #[cfg(unix)]
    use crate::platform::files::{Inspect, MetadataExt};
    use ::image::{ImageEncoder, Rgb, RgbImage, Rgba, codecs::jpeg::JpegEncoder};
    use std::{fs, process::Command, time::Duration};

    struct Folder {
        dir: tempfile::TempDir,
        cache: Cache,
    }

    impl Folder {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().join("cache/thumbnails");
            Self {
                dir,
                cache: Cache { root },
            }
        }

        fn path(&self, name: &str) -> PathBuf {
            self.dir.path().join(name)
        }

        fn write(&self, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
            let path = self.path(name);
            fs::write(&path, bytes).unwrap();
            path
        }

        fn load(&self, path: &Path, side: u32) -> Option<RgbaImage> {
            load(&request(path, side), Some(&self.cache))
        }

        fn stored(&self, folder: &str, path: &Path) -> PathBuf {
            let name = self.cache.entry(path).unwrap().name;
            self.cache.root.join(folder).join(name)
        }
    }

    fn request(path: &Path, side: u32) -> Request {
        Request {
            path: path.to_owned(),
            modified: path.metadata().unwrap().modified().unwrap(),
            side,
        }
    }

    fn color(image: &RgbaImage, x: u32, y: u32, expected: [u8; 3]) {
        let pixel = image.get_pixel(x, y);
        assert!(
            (0..3).all(|i| pixel[i].abs_diff(expected[i]) < 12),
            "{pixel:?} instead of {expected:?}"
        );
    }

    #[test]
    fn a_whole_picture_is_the_first_frame_even_of_a_long_animation() {
        let side = 4096_u16.to_le_bytes();
        let mut gif = b"GIF89a".to_vec();
        gif.extend([side, side].concat());
        gif.extend([0x80, 0, 0, 255, 0, 0, 0, 0, 0]);
        for _ in 0..3 {
            // One pixel on a canvas of 64 MiB.
            gif.extend([0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 1, 0]);
        }
        gif.push(0x3b);
        assert!(image::from_bytes(&gif).still().is_none());
        let whole = whole(&gif).unwrap();
        assert_eq!((whole.frame_count(), whole.size(0).width.0), (1, 4096));
        assert_eq!(whole.as_bytes(0).unwrap()[..4], [0, 0, 255, 255]);
    }

    #[test]
    fn a_photo_is_turned_shrunk_and_shared() {
        let folder = Folder::new();
        // Red on the left. The camera was held so that left is the top.
        let photo = RgbImage::from_fn(800, 400, |x, _| {
            Rgb(if x < 400 { [250, 0, 0] } else { [0, 0, 250] })
        });
        let mut bytes = Vec::new();
        let mut encoder = JpegEncoder::new(&mut bytes);
        encoder
            .set_exif_metadata(
                b"II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0".to_vec(),
            )
            .unwrap();
        encoder.encode_image(&photo).unwrap();
        let path = folder.write("a photo.jpg", bytes);
        let image = folder.load(&path, 200).unwrap();
        assert_eq!(image.dimensions(), (100, 200));
        color(&image, 50, 20, [250, 0, 0]);
        color(&image, 50, 180, [0, 0, 250]);

        let stored = folder.stored("large", &path);
        #[cfg(unix)]
        {
            assert_eq!(stored.info().unwrap().mode() & 0o777, 0o600);
            let parent = stored.parent().unwrap().info().unwrap();
            assert_eq!(parent.mode() & 0o777, 0o700);
        }
        let size = ::image::image_dimensions(&stored).unwrap();
        assert_eq!(size, (128, 256));
        assert_eq!(fs::read_dir(stored.parent().unwrap()).unwrap().count(), 1);

        // Thumbnails of files inside the folder are never stored.
        assert!(folder.load(&stored, 64).is_some());
        assert!(!folder.cache.root.join("normal").exists());
    }

    #[cfg(unix)]
    #[test]
    fn names_match_those_of_other_programs() {
        let path = Path::new("/a/ !\"#$%&'()*+,-.0:;<=>?@[\\]^_`{|}~é");
        assert_eq!(
            uri(path).unwrap(),
            "file:///a/%20!%22%23$%25&'()*+,-.0:%3B%3C=%3E%3F@%5B%5C%5D%5E_%60%7B%7C%7D~%C3%A9"
        );
        // The example of the specification.
        let cache = Cache { root: "/".into() };
        let entry = cache.entry(Path::new("/home/jens/photos/me.png")).unwrap();
        assert_eq!(entry.name, "c6ee772d9e49320e97ec29a7eb5b1697.png");
    }

    #[cfg(unix)]
    #[test]
    fn a_thumbnail_of_another_program_is_used_until_the_file_changes() {
        let folder = Folder::new();
        let picture = |color| {
            let mut bytes = Cursor::new(Vec::new());
            RgbaImage::from_pixel(600, 300, Rgba(color))
                .write_to(&mut bytes, ::image::ImageFormat::Png)
                .unwrap();
            bytes.into_inner()
        };
        let path = folder.write("picture.png", picture([0, 200, 0, 255]));
        // Written with only the required texts and another kind of pixels.
        let stored = folder.stored("large", &path);
        fs::create_dir_all(stored.parent().unwrap()).unwrap();
        let time = path.info().unwrap().mtime();
        let mut encoder = png::Encoder::new(File::create(&stored).unwrap(), 256, 128);
        encoder.set_color(png::ColorType::Rgb);
        for (keyword, text) in [
            ("Thumb::MTime", time.to_string()),
            ("Thumb::URI", format!("file://{}", path.display())),
        ] {
            encoder.add_text_chunk(keyword.into(), text).unwrap();
        }
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[90; 256 * 128 * 3]).unwrap();
        writer.finish().unwrap();
        // The smaller size takes it as well.
        for (side, height) in [(256, 128), (100, 50)] {
            let image = folder.load(&path, side).unwrap();
            assert_eq!(image.dimensions(), (side, height));
            color(&image, 20, 20, [90, 90, 90]);
        }

        folder.write("picture.png", picture([200, 0, 0, 255]));
        let file = File::options().write(true).open(&path).unwrap();
        file.set_modified(SystemTime::now() + Duration::from_secs(5))
            .unwrap();
        color(&folder.load(&path, 256).unwrap(), 20, 20, [200, 0, 0]);
        // The new one replaced it.
        let entry = folder.cache.entry(&path).unwrap();
        let modified = request(&path, 256).modified;
        color(&entry.read(modified, 256).unwrap(), 20, 20, [200, 0, 0]);
    }

    #[test]
    fn a_file_that_changes_twice_in_a_second_gets_a_new_thumbnail() {
        let folder = Folder::new();
        let path = folder.write("new.png", b"broken");
        let stamp = |millis: u64| {
            let file = File::options().write(true).open(&path).unwrap();
            let time = Duration::from_millis(1_700_000_000_000 + millis);
            file.set_modified(UNIX_EPOCH + time).unwrap();
        };
        stamp(100);
        assert!(folder.load(&path, 128).is_none());
        for (millis, rgb) in [(200, [200, 0, 0]), (300, [0, 200, 0])] {
            RgbImage::from_pixel(256, 256, Rgb(rgb))
                .save(&path)
                .unwrap();
            stamp(millis);
            color(&folder.load(&path, 128).unwrap(), 10, 10, rgb);
        }
    }

    #[test]
    fn a_broken_file_is_not_tried_again_until_it_changes() {
        let folder = Folder::new();
        let path = folder.write("broken.png", b"\x89PNG\r\n\x1a\nnothing");
        assert!(folder.load(&path, 128).is_none());
        let failed = folder.stored("fail/gladterm", &path);
        assert!(failed.exists());
        let entry = folder.cache.entry(&path).unwrap();
        let modified = request(&path, 128).modified;
        assert!(entry.failed(modified));
        assert!(!entry.failed(modified + Duration::from_secs(1)));

        // Neither an empty file nor one that is too large counts as broken.
        let empty = folder.write("empty.png", b"");
        assert!(folder.load(&empty, 128).is_none());
        let large = folder.path("large.png");
        RgbaImage::new(9000, 1).save(&large).unwrap();
        assert!(folder.load(&large, 128).is_none());
        for path in [empty, large] {
            assert!(!folder.stored("fail/gladterm", &path).exists());
        }
    }

    #[test]
    fn small_and_vector_pictures_keep_their_quality() {
        let folder = Folder::new();
        let path = folder.path("icon.png");
        RgbaImage::from_pixel(16, 8, Rgba([1, 2, 3, 128]))
            .save(&path)
            .unwrap();
        let image = folder.load(&path, 128).unwrap();
        assert_eq!(image.dimensions(), (16, 8));
        assert_eq!(image.get_pixel(3, 3).0, [1, 2, 3, 128]);
        assert!(!folder.cache.root.exists());

        let svg = r#"<svg width="4" height="2" xmlns="http://www.w3.org/2000/svg">
            <rect width="2" height="2" fill="red"/></svg>"#;
        let path = folder.write("drawing.svg", svg);
        let image = folder.load(&path, 128).unwrap();
        assert_eq!(image.dimensions(), (128, 64));
        color(&image, 60, 32, [255, 0, 0]);
        assert_eq!(image.get_pixel(68, 32)[3], 0);
    }

    #[test]
    fn only_regular_files_with_a_suitable_name_are_read() {
        let folder = Folder::new();
        let path = folder.path("picture");
        RgbaImage::new(8, 8)
            .save_with_format(&path, ::image::ImageFormat::Png)
            .unwrap();
        assert!(folder.load(&path, 128).is_some());
        let link = folder.path("link.png");
        symlink(&path, &link).unwrap();
        assert!(folder.load(&link, 128).is_none());
        let possible = |name: &str| {
            let request = Request {
                path: name.into(),
                modified: UNIX_EPOCH,
                side: 128,
            };
            request.possible()
        };
        assert!(possible("/a/PHOTO.JPG") && possible("/a/noname"));
        assert!(!possible("/a/notes.txt") && !possible("/a/song.mp3"));
    }

    #[test]
    fn a_playlist_with_the_name_of_a_video_opens_no_other_file() {
        let folder = Folder::new();
        let movie = folder.path("movie.mp4");
        let made = Command::new("ffmpeg")
            .args(["-loglevel", "error", "-f", "lavfi", "-i"])
            .args(["color=red:s=320x240:r=1:d=2", "-c:v", "mpeg4"])
            .arg(&movie)
            .status();
        if matches!(&made, Err(e) if e.kind() == io::ErrorKind::NotFound) {
            return;
        }
        assert!(made.unwrap().success());
        let image = folder.load(&movie, 128).unwrap();
        assert_eq!(image.dimensions(), (128, 96));
        color(&image, 60, 40, [254, 0, 0]);
        assert!(folder.stored("normal", &movie).exists());
        for (name, list) in [
            ("list.mp4", "ffconcat version 1.0\nfile movie.mp4\n"),
            ("list.webm", "#EXTM3U\n#EXTINF:1,\nmovie.mp4\n"),
        ] {
            let list = folder.write(name, list);
            assert!(folder.load(&list, 128).is_none());
        }
    }

    #[test]
    fn the_first_page_of_a_document_fits_the_square() {
        let folder = Folder::new();
        let path = folder.write("page.pdf", super::super::facts::tests::PDF);
        if Command::new("pdftoppm").arg("-v").output().is_err() {
            return;
        }
        let image = folder.load(&path, 128).unwrap();
        assert_eq!(image.dimensions(), (128, 64));
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "benchmark: run with --release -- --ignored --nocapture"]
    fn open_a_folder_of_two_hundred_photos() {
        let folder = Folder::new();
        // Smooth areas with some grain compress like a photo.
        let photo = RgbImage::from_fn(4000, 3000, |x, y| {
            let grain =
                (x.wrapping_mul(7919) ^ y.wrapping_mul(104_729)).wrapping_mul(2_654_435_761) >> 28;
            Rgb([(x / 20) as u8, (y / 15) as u8, ((x + y) / 40) as u8]
                .map(|c| c.saturating_add(grain as u8)))
        });
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, 88)
            .encode_image(&photo)
            .unwrap();
        drop(photo);
        let first = folder.write("photo.jpg", &bytes);
        println!("200 photos of {} bytes", bytes.len());
        let paths: Vec<_> = (0..200)
            .map(|i| {
                let path = folder.path(&format!("photo {i}.jpg"));
                fs::hard_link(&first, &path).unwrap();
                path
            })
            .collect();
        fs::write("/proc/self/clear_refs", "5").unwrap();
        for state in ["cold", "cached"] {
            let start = std::time::Instant::now();
            let next = std::sync::atomic::AtomicUsize::new(0);
            std::thread::scope(|scope| {
                for _ in 0..2 {
                    scope.spawn(|| {
                        while let Some(path) =
                            paths.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                        {
                            assert!(folder.load(path, 256).is_some());
                        }
                    });
                }
            });
            let status = fs::read_to_string("/proc/self/status").unwrap();
            let peak = status.lines().find(|line| line.starts_with("VmHWM"));
            println!("{state}: {:?}, {}", start.elapsed(), peak.unwrap());
        }
    }
}
