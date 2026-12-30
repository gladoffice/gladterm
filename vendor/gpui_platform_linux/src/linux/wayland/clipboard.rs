// Modified by GladTerm so that a slow receiver never blocks the window and that pictures
// reach other programs. See NOTICE.md.
use std::{
    fs::File,
    io::{ErrorKind, Write},
    os::fd::{AsRawFd, BorrowedFd, OwnedFd},
};

use calloop::{LoopHandle, PostAction};
use filedescriptor::Pipe;
use strum::IntoEnumIterator;
use wayland_client::{Connection, protocol::wl_data_offer::WlDataOffer};
use wayland_protocols::wp::primary_selection::zv1::client::zwp_primary_selection_offer_v1::ZwpPrimarySelectionOfferV1;

use crate::linux::platform::{PIPE_READ_TIMEOUT, read_fd_with_timeout};
use gpui::{ClipboardEntry, ClipboardItem, Image, ImageFormat, hash};

/// Text mime types that we'll offer to other programs.
pub(crate) const TEXT_MIME_TYPES: [&str; 3] =
    ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];
pub(crate) const FILE_LIST_MIME_TYPE: &str = "text/uri-list";

/// GladTerm: what other programs can get of an item.
pub(crate) fn mime_types(item: &ClipboardItem) -> Vec<&'static str> {
    let images = item.entries().iter().filter_map(|entry| match entry {
        ClipboardEntry::Image(image) => Some(image.format.mime_type()),
        _ => None,
    });
    let mut types: Vec<_> = images.collect();
    if types.is_empty() || item.text().is_some() {
        types.extend(TEXT_MIME_TYPES);
    }
    types
}

/// GladTerm: the bytes of an item for one of these types.
fn contents_as(item: &ClipboardItem, mime_type: &str) -> Option<Vec<u8>> {
    let image = item.entries().iter().find_map(|entry| match entry {
        ClipboardEntry::Image(image) if image.format.mime_type() == mime_type => {
            Some(image.bytes.clone())
        }
        _ => None,
    });
    image.or_else(|| item.text().map(String::into_bytes))
}

pub(crate) struct Clipboard {
    connection: Connection,
    loop_handle: LoopHandle<'static, ()>,
    self_mime: String,

    // Internal clipboard
    contents: Option<ClipboardItem>,
    primary_contents: Option<ClipboardItem>,

    // External clipboard
    cached_read: Option<ClipboardItem>,
    current_offer: Option<DataOffer<WlDataOffer>>,
    cached_primary_read: Option<ClipboardItem>,
    current_primary_offer: Option<DataOffer<ZwpPrimarySelectionOfferV1>>,
}

pub(crate) trait ReceiveData {
    fn receive_data(&self, mime_type: String, fd: BorrowedFd<'_>);
}

impl ReceiveData for WlDataOffer {
    fn receive_data(&self, mime_type: String, fd: BorrowedFd<'_>) {
        self.receive(mime_type, fd);
    }
}

impl ReceiveData for ZwpPrimarySelectionOfferV1 {
    fn receive_data(&self, mime_type: String, fd: BorrowedFd<'_>) {
        self.receive(mime_type, fd);
    }
}

#[derive(Clone, Debug)]
/// Wrapper for `WlDataOffer` and `ZwpPrimarySelectionOfferV1`, used to help track mime types.
pub(crate) struct DataOffer<T: ReceiveData> {
    pub inner: T,
    mime_types: Vec<String>,
}

impl<T: ReceiveData> DataOffer<T> {
    pub fn new(offer: T) -> Self {
        Self {
            inner: offer,
            mime_types: Vec::new(),
        }
    }

    pub fn add_mime_type(&mut self, mime_type: String) {
        self.mime_types.push(mime_type)
    }

    fn has_mime_type(&self, mime_type: &str) -> bool {
        self.mime_types.iter().any(|t| t == mime_type)
    }

    fn read_bytes(&self, connection: &Connection, mime_type: &str) -> Option<Vec<u8>> {
        let pipe = Pipe::new().unwrap();
        self.inner.receive_data(mime_type.to_string(), unsafe {
            BorrowedFd::borrow_raw(pipe.write.as_raw_fd())
        });
        let fd = pipe.read;
        drop(pipe.write);

        connection.flush().unwrap();

        match read_fd_with_timeout(fd, PIPE_READ_TIMEOUT) {
            Ok(bytes) => Some(bytes),
            Err(err) => {
                log::error!("error reading clipboard pipe: {err:?}");
                None
            }
        }
    }

    fn read_text(&self, connection: &Connection) -> Option<ClipboardItem> {
        let mime_type = text_mime_type(&self.mime_types)?;
        let bytes = self.read_bytes(connection, mime_type)?;
        let text_content = match String::from_utf8(bytes) {
            Ok(content) => content,
            Err(e) => {
                log::error!("Failed to convert clipboard content to UTF-8: {}", e);
                return None;
            }
        };

        // Normalize the text to unix line endings, otherwise
        // copying from eg: firefox inserts a lot of blank
        // lines, and that is super annoying.
        let result = text_content.replace("\r\n", "\n");
        Some(ClipboardItem::new_string(result))
    }

    fn read_image(&self, connection: &Connection) -> Option<ClipboardItem> {
        for format in ImageFormat::iter() {
            let mime_type = format.mime_type();
            if !self.has_mime_type(mime_type) {
                continue;
            }

            if let Some(bytes) = self.read_bytes(connection, mime_type) {
                let id = hash(&bytes);
                return Some(ClipboardItem {
                    entries: vec![ClipboardEntry::Image(Image { format, bytes, id })],
                });
            }
        }
        None
    }
}

/// GladTerm: programs write the charset in capitals, too, or leave it out. The best
/// name comes first in our list, and the text must be UTF-8 in any case.
fn text_mime_type(offered: &[String]) -> Option<&String> {
    TEXT_MIME_TYPES
        .iter()
        .find_map(|known| offered.iter().find(|t| t.eq_ignore_ascii_case(known)))
}

impl Clipboard {
    pub fn new(connection: Connection, loop_handle: LoopHandle<'static, ()>) -> Self {
        Self {
            connection,
            loop_handle,
            self_mime: format!("pid/{}", std::process::id()),

            contents: None,
            primary_contents: None,

            cached_read: None,
            current_offer: None,
            cached_primary_read: None,
            current_primary_offer: None,
        }
    }

    pub fn set(&mut self, item: ClipboardItem) {
        self.contents = Some(item);
    }

    pub fn set_primary(&mut self, item: ClipboardItem) {
        self.primary_contents = Some(item);
    }

    pub fn set_offer(&mut self, data_offer: Option<DataOffer<WlDataOffer>>) {
        self.cached_read = None;
        self.current_offer = data_offer;
    }

    pub fn set_primary_offer(&mut self, data_offer: Option<DataOffer<ZwpPrimarySelectionOfferV1>>) {
        self.cached_primary_read = None;
        self.current_primary_offer = data_offer;
    }

    pub fn self_mime(&self) -> String {
        self.self_mime.clone()
    }

    pub fn send(&self, mime_type: String, fd: OwnedFd) {
        let contents = self.contents.as_ref();
        if let Some(bytes) = contents.and_then(|contents| contents_as(contents, &mime_type)) {
            self.send_bytes(fd, bytes);
        }
    }

    pub fn send_primary(&self, _mime_type: String, fd: OwnedFd) {
        if let Some(text) = self
            .primary_contents
            .as_ref()
            .and_then(|contents| contents.text())
        {
            self.send_bytes(fd, text.as_bytes().to_owned());
        }
    }

    pub fn read(&mut self) -> Option<ClipboardItem> {
        let offer = self.current_offer.as_ref()?;
        if let Some(cached) = self.cached_read.clone() {
            return Some(cached);
        }

        if offer.has_mime_type(&self.self_mime) {
            return self.contents.clone();
        }

        let item = offer
            .read_text(&self.connection)
            .or_else(|| offer.read_image(&self.connection))?;

        self.cached_read = Some(item.clone());
        Some(item)
    }

    pub fn read_primary(&mut self) -> Option<ClipboardItem> {
        let offer = self.current_primary_offer.as_ref()?;
        if let Some(cached) = self.cached_primary_read.clone() {
            return Some(cached);
        }

        if offer.has_mime_type(&self.self_mime) {
            return self.primary_contents.clone();
        }

        let item = offer
            .read_text(&self.connection)
            .or_else(|| offer.read_image(&self.connection))?;

        self.cached_primary_read = Some(item.clone());
        Some(item)
    }

    pub fn send_bytes(&self, fd: OwnedFd, bytes: Vec<u8>) {
        // GladTerm: the receiver made this pipe, and it can block.
        // SAFETY: the descriptor stays open during both calls.
        let nonblocking = unsafe {
            let flags = libc::fcntl(fd.as_raw_fd(), libc::F_GETFL);
            flags >= 0 && libc::fcntl(fd.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK) >= 0
        };
        if !nonblocking {
            let error = std::io::Error::last_os_error();
            log::error!("cannot send data to another program: {error}");
            return;
        }
        let mut written = 0;
        let inserted = self.loop_handle.insert_source(
            calloop::generic::Generic::new(
                File::from(fd),
                calloop::Interest::WRITE,
                calloop::Mode::Level,
            ),
            move |_, file, _| {
                let file = unsafe { file.get_mut() };
                loop {
                    match file.write(&bytes[written..]) {
                        Ok(n) if written + n == bytes.len() => {
                            written += n;
                            break Ok(PostAction::Remove);
                        }
                        Ok(0) => break Ok(PostAction::Remove),
                        Ok(n) => written += n,
                        Err(err) if err.kind() == ErrorKind::Interrupted => {}
                        Err(err) if err.kind() == ErrorKind::WouldBlock => {
                            break Ok(PostAction::Continue);
                        }
                        Err(_) => break Ok(PostAction::Remove),
                    }
                }
            },
        );
        // A regular file cannot join the event loop.
        if let Err(error) = inserted {
            log::error!("cannot send data to another program: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_offered_as_a_picture_and_text_as_text() {
        let image = Image::from_bytes(ImageFormat::Png, vec![1, 2, 3]);
        let picture = ClipboardItem::new_image(&image);
        assert_eq!(mime_types(&picture), ["image/png"]);
        assert_eq!(contents_as(&picture, "image/png"), Some(vec![1, 2, 3]));
        assert_eq!(contents_as(&picture, "text/plain"), None);
        let text = ClipboardItem::new_string("a".into());
        assert_eq!(mime_types(&text), TEXT_MIME_TYPES);
        assert_eq!(contents_as(&text, "UTF8_STRING"), Some(vec![b'a']));
    }

    #[test]
    fn every_name_of_utf8_text_is_accepted() {
        let best = |offered: &[&str]| {
            let offered: Vec<_> = offered.iter().map(|t| t.to_string()).collect();
            text_mime_type(&offered).cloned()
        };
        for name in ["text/plain", "text/plain;charset=UTF-8", "UTF8_STRING"] {
            assert_eq!(best(&["text/html", name]).as_deref(), Some(name));
        }
        let both = best(&["text/plain", "text/plain;charset=utf-8"]);
        assert_eq!(both.as_deref(), Some("text/plain;charset=utf-8"));
        assert_eq!(best(&["text/html"]), None);
    }
}
