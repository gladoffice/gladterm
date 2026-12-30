//! Screenshots and colors from the desktop itself, through XDG desktop portals.
//! The desktop asks the user what to share. Call these only for a user action.
use super::files::{self, NewPicture, Place};
use anyhow::{Context as _, Result, bail, ensure};
use futures_lite::{StreamExt, future};
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, SystemTime},
};
use zbus::{
    Connection, fdo,
    names::ErrorName,
    proxy::{CacheProperties, Proxy},
    zvariant::{OwnedObjectPath, OwnedValue, Value},
};

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const SCREENSHOT: &str = "org.freedesktop.portal.Screenshot";
const MISSING: &str = "The desktop screenshot service is unavailable. Install and start xdg-desktop-portal and the backend for your desktop.";
const REFUSED: &str =
    "The desktop refused the request. Allow screenshots for GladTerm in the system settings.";
const LIMIT: u64 = 512 * 1024 * 1024;

pub(super) type Options<'a> = HashMap<&'a str, Value<'a>>;
pub(super) type Results = HashMap<String, OwnedValue>;

/// Let the user select part of any monitor, then move the picture to `place`.
/// None means that the user canceled.
pub async fn screenshot(place: &Place) -> Result<Option<PathBuf>> {
    // File times can lag slightly behind the clock.
    let asked = SystemTime::now() - Duration::from_secs(1);
    let options = Options::from([("interactive", true.into())]);
    let Some(mut results) = ask("Screenshot", options).await? else {
        return Ok(None);
    };
    let uri = results
        .remove("uri")
        .and_then(|uri| String::try_from(uri).ok())
        .context("The desktop returned no picture.")?;
    save(&uri, place, asked).map(Some)
}

/// Let the user pick one pixel. The result is 0xRRGGBB.
pub async fn pick_color() -> Result<Option<u32>> {
    let Some(mut results) = ask("PickColor", Options::new()).await? else {
        return Ok(None);
    };
    results
        .remove("color")
        .and_then(|color| <(f64, f64, f64)>::try_from(color).ok())
        .and_then(|(r, g, b)| rgb([r, g, b]))
        .context("The desktop returned no color.")
        .map(Some)
}

async fn ask(method: &'static str, options: Options<'_>) -> Result<Option<Results>> {
    let portal = connect(SCREENSHOT).await?;
    // GPUI offers no portable parent handle. An empty one is valid.
    request(&portal, method, options, |options| ("", options)).await
}

/// Connect to one portal interface and start the service if it is not running.
pub(super) async fn connect(interface: &'static str) -> Result<Proxy<'static>> {
    let bus = Connection::session().await.context(MISSING)?;
    let names = fdo::DBusProxy::new(&bus).await?;
    if !names.name_has_owner(SERVICE.try_into()?).await? {
        names
            .start_service_by_name(SERVICE.try_into()?, 0)
            .await
            .map_err(|e| explain(e.into()))?;
    }
    let desktop = OwnedObjectPath::try_from("/org/freedesktop/portal/desktop")?;
    Ok(proxy(&bus, desktop, interface).await?)
}

pub(super) async fn proxy(
    bus: &Connection,
    path: OwnedObjectPath,
    interface: &'static str,
) -> zbus::Result<Proxy<'static>> {
    zbus::proxy::Builder::new(bus)
        .destination(SERVICE)?
        .path(path)?
        .interface(interface)?
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

pub(super) fn token() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!("gladterm_{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Run one portal request until the user answers. None means that the user
/// canceled. The reply can arrive before the method returns, so subscribe to
/// the predictable handle first.
pub(super) async fn request<'a, B>(
    portal: &Proxy<'_>,
    method: &'static str,
    mut options: Options<'a>,
    body: impl FnOnce(Options<'a>) -> B,
) -> Result<Option<Results>>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let bus = portal.connection();
    let token = token();
    let sender = bus.unique_name().context(MISSING)?;
    let expected = handle_path(sender, &token);
    let mut responses = responses(bus, expected.clone()).await?;
    options.insert("handle_token", token.into());
    let mut owners = portal.receive_owner_changed().await?;
    let handle: OwnedObjectPath = portal.call(method, &body(options)).await.map_err(explain)?;
    // Services before version 0.9 choose the handle themselves.
    if handle.as_str() != expected {
        responses = self::responses(bus, handle.to_string()).await?;
    }
    let reply = async { responses.next().await };
    let stopped = async {
        while let Some(Some(_)) = owners.next().await {}
        None
    };
    let message = future::or(reply, stopped)
        .await
        .context("The desktop screenshot service stopped. Try again.")?;
    let (code, results) = message.body().deserialize()?;
    outcome(code, results)
}

async fn responses(bus: &Connection, path: String) -> Result<zbus::proxy::SignalStream<'static>> {
    let request = proxy(bus, path.try_into()?, "org.freedesktop.portal.Request").await?;
    Ok(request.receive_signal("Response").await?)
}

fn handle_path(sender: &str, token: &str) -> String {
    let sender = sender.trim_start_matches(':').replace('.', "_");
    format!("/org/freedesktop/portal/desktop/request/{sender}/{token}")
}

fn outcome(code: u32, results: Results) -> Result<Option<Results>> {
    match code {
        0 => Ok(Some(results)),
        1 => Ok(None),
        _ => bail!(REFUSED),
    }
}

// A running portal without a matching backend lacks the whole interface.
fn explain(error: zbus::Error) -> anyhow::Error {
    let missing = |name: &ErrorName| {
        matches!(
            name.as_str().rsplit('.').next(),
            Some("ServiceUnknown" | "NameHasNoOwner" | "UnknownMethod" | "UnknownInterface")
        )
    };
    let missing = match &error {
        zbus::Error::MethodError(name, ..) => missing(name),
        zbus::Error::FDO(e) => missing(&zbus::DBusError::name(e.as_ref())),
        _ => false,
    };
    if missing {
        anyhow::Error::msg(MISSING)
    } else {
        error.into()
    }
}

// Desktops such as GNOME also save a file of their own. Remove that one after
// saving ours, but never a file that existed before the request.
fn save(uri: &str, place: &Place, asked: SystemTime) -> Result<PathBuf> {
    let original = url::Url::parse(uri)
        .ok()
        .filter(|uri| uri.scheme() == "file")
        .and_then(|uri| uri.to_file_path().ok())
        .context("The desktop returned no picture.")?;
    let source = files::open_source(original.to_str().context("Use a UTF-8 path.")?)?;
    let info = source.metadata()?;
    ensure!(
        info.is_file() && info.len() <= LIMIT,
        "The desktop returned no picture."
    );
    let mut data = Vec::new();
    (&source).take(LIMIT).read_to_end(&mut data)?;
    let mut picture = NewPicture::create(place)?;
    let file = &mut picture.file;
    if image::guess_format(&data)? == image::ImageFormat::Png {
        file.write_all(&data)?;
    } else {
        image::load_from_memory(&data)?.write_to(file.as_file_mut(), image::ImageFormat::Png)?;
    }
    let path = picture.save()?;
    // The picture can have taken the place of its source.
    if info.modified()? >= asked && is_version(&original, &info) {
        // Keeping both is harmless if the desktop protects its file.
        let _ = remove_exactly(&original, &info);
    }
    Ok(path)
}

/// Whether the file here is the one with this information, unchanged. Its
/// number is not used again while the caller has it open.
fn is_version(path: &Path, info: &fs::Metadata) -> bool {
    let version = |info: &fs::Metadata| {
        let changed = (info.mtime(), info.mtime_nsec());
        (info.dev(), info.ino(), info.len(), changed)
    };
    path.symlink_metadata()
        .is_ok_and(|found| version(&found) == version(info))
}

/// Another program can replace a file at any moment before its removal. Move it
/// away first and look at what was moved. Anything else goes back.
fn remove_exactly(path: &Path, info: &fs::Metadata) -> std::io::Result<()> {
    let folder = tempfile::Builder::new()
        .prefix(".GladTerm-")
        .tempdir_in(path.parent().unwrap_or(path))?
        .keep();
    let moved = folder.join("picture");
    let done = files::rename_new(path, &moved).and_then(|()| {
        if is_version(&moved, info) {
            fs::remove_file(&moved)
        } else {
            files::rename_new(&moved, path)
        }
    });
    // This fails if a file is still inside.
    let _ = fs::remove_dir(folder);
    done
}

fn rgb(channels: [f64; 3]) -> Option<u32> {
    channels.iter().all(|c| c.is_finite()).then(|| {
        channels.iter().fold(0, |color, c| {
            color << 8 | (c.clamp(0., 1.) * 255.).round() as u32
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reply_handle_follows_the_portal_naming_rule() {
        assert_eq!(
            handle_path(":1.42", "gladterm_0"),
            "/org/freedesktop/portal/desktop/request/1_42/gladterm_0"
        );
    }

    #[test]
    fn canceling_is_not_an_error_but_a_refusal_is() {
        assert!(outcome(0, Results::new()).unwrap().is_some());
        assert!(outcome(1, Results::new()).unwrap().is_none());
        assert!(outcome(2, Results::new()).is_err());
    }

    #[test]
    fn colors_are_clamped_and_rounded_to_eight_bits() {
        assert_eq!(rgb([1., 0.5, 0.]), Some(0xff8000));
        assert_eq!(rgb([-1., 2., 0.2]), Some(0x00ff33));
        assert_eq!(rgb([f64::NAN, 0., 0.]), None);
    }

    #[test]
    fn only_a_picture_made_for_the_request_is_moved() -> Result<()> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("Screen shot 中.png");
        image::RgbImage::from_pixel(2, 1, image::Rgb([1, 2, 3])).save(&source)?;
        let uri = url::Url::from_file_path(&source).unwrap();
        assert!(uri.as_str().contains("%20"));
        let folder = root.path().join("saved");
        let place = Place::Folder(folder.to_str().unwrap().into());
        let data = fs::read(&source)?;
        let later = SystemTime::now() + Duration::from_secs(60);
        let copy = save(uri.as_str(), &place, later)?;
        assert_eq!(copy.parent(), Some(folder.as_path()));
        assert_eq!(fs::read(&copy)?, data);
        assert!(source.exists(), "An older file stays");
        let earlier = SystemTime::UNIX_EPOCH;
        std::thread::sleep(Duration::from_millis(2));
        let moved = save(uri.as_str(), &place, earlier)?;
        assert_eq!(fs::read(&moved)?, data);
        assert!(!source.exists());
        // The picture replaces the file of the desktop.
        fs::write(&source, &data)?;
        let place_there = Place::File {
            path: source.clone(),
            replace: true,
        };
        assert_eq!(save(uri.as_str(), &place_there, earlier)?, source);
        assert_eq!(fs::read(&source)?, data);
        // Another format is converted, because the name promises a PNG.
        let jpeg = root.path().join("shot.jpg");
        image::RgbImage::new(2, 1).save(&jpeg)?;
        let uri = url::Url::from_file_path(&jpeg).unwrap();
        std::thread::sleep(Duration::from_millis(2));
        let copy = save(uri.as_str(), &place, earlier)?;
        assert_eq!(
            image::guess_format(&fs::read(copy)?)?,
            image::ImageFormat::Png
        );
        Ok(())
    }

    #[test]
    fn a_file_that_took_the_name_goes_back() -> Result<()> {
        let root = tempfile::tempdir()?;
        let (path, other) = (root.path().join("shot"), root.path().join("other"));
        fs::write(&path, "shot")?;
        fs::write(&other, "other")?;
        let info = path.metadata()?;
        fs::rename(&other, &path)?;
        remove_exactly(&path, &info)?;
        assert_eq!(fs::read(&path)?, b"other");
        remove_exactly(&path, &path.metadata()?)?;
        assert_eq!(fs::read_dir(root.path())?.count(), 0);
        Ok(())
    }

    #[test]
    fn only_a_local_picture_is_accepted() -> Result<()> {
        let root = tempfile::tempdir()?;
        let folder = root.path().join("saved");
        let place = Place::Folder(folder.to_str().unwrap().into());
        let text = root.path().join("notes.txt");
        fs::write(&text, "notes")?;
        let text = url::Url::from_file_path(&text).unwrap();
        for uri in [
            "https://example.com/a.png",
            "file://elsewhere/tmp/a.png",
            "not a uri",
            "file:///nonexistent.png",
            "file:///dev/zero",
            text.as_str(),
        ] {
            let saved = save(uri, &place, SystemTime::UNIX_EPOCH);
            assert!(saved.is_err(), "{uri}");
        }
        assert!(root.path().join("notes.txt").exists());
        assert!(fs::read_dir(folder).map_or(0, Iterator::count) == 0);
        Ok(())
    }
}
