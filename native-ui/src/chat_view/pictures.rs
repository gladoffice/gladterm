//! Small previews below the text of a message. Each has a place of one size, so
//! nothing moves when its picture arrives.
use super::{ChatView, Client, Control, Layout, Row, buttons::is_work, tr};
use crate::{
    i18n::msg,
    platform::transcript::picture::Picture,
    tabs::Action,
    theme::Theme,
    views::{ChatPicture, chat_picture, close_chat_pictures, redraw_chat_pictures},
    worker::Pictures,
};
use gpui::{
    AnyElement, App, Context, Div, ObjectFit, Pixels, Window, div, img, prelude::*, px, rgb,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, OnceLock},
};

const WIDTH: f32 = 168.;
const HEIGHT: f32 = 112.;
const GAP: f32 = 8.;

/// Pictures in a transcript have no file. One that the user opens gets one in
/// this folder, which goes away with GladTerm.
#[derive(Default)]
struct Opened(Option<Arc<tempfile::TempDir>>);

impl gpui::Global for Opened {}

/// Where to offer to save them. Finding it can start a program.
static PICTURES: OnceLock<PathBuf> = OnceLock::new();

/// Where a file that goes away with GladTerm should be saved instead.
pub(crate) fn lasting_folder(path: &Path, cx: &App) -> Option<PathBuf> {
    let folder = cx.try_global::<Opened>()?.0.as_ref()?.path().file_name()?;
    path.components().find(|part| part.as_os_str() == folder)?;
    PICTURES.get().cloned().or_else(std::env::home_dir)
}

/// What a row draws below its text.
pub(super) type Tiles = Vec<ChatPicture>;

/// The width of the previews of a message in one row.
pub(super) fn width(count: usize) -> Pixels {
    px(count as f32 * (WIDTH + GAP))
}

impl ChatView {
    /// The pictures of the document that follows.
    pub(crate) fn set_pictures(&mut self, pictures: Pictures) {
        if self.pictures != pictures {
            self.pictures = pictures;
            self.remeasure();
        }
    }

    pub(super) fn section_pictures(&self, section: usize) -> &[Picture] {
        let id = &self.layout.sections[section].id;
        self.pictures.get(id).map_or(&[], |pictures| pictures)
    }

    /// The pictures of a message are below its last row. Those that the agent
    /// looked at stay when its calls are folded, as in the program.
    pub(super) fn row_pictures(&self, row: usize) -> &[Picture] {
        if self.pictures.is_empty() {
            return &[];
        }
        let section = match self.layout.row(row) {
            Row::Header(i) => Some(i).filter(|&i| is_work(&self.layout.sections[i])),
            Row::Text { section, .. } => section,
        };
        section
            .filter(|_| self.layout.section(row + 1) != section)
            .map_or(&[], |section| self.section_pictures(section))
    }

    /// Ask for the pictures of a row that is drawn now.
    pub(super) fn tiles(&mut self, row: usize, w: &Window, cx: &mut Context<Client>) -> Tiles {
        let pictures = self.row_pictures(row);
        if pictures.is_empty() {
            return Vec::new();
        }
        let side = (WIDTH * w.scale_factor()) as u32;
        let tile = |picture: &Picture| match picture {
            Picture::File { path, .. } if let Some(&modified) = self.newer.get(path) => {
                let path = path.clone();
                chat_picture(&Picture::File { path, modified }, side, cx)
            }
            picture => chat_picture(picture, side, cx),
        };
        let tiles = pictures.iter().map(tile).collect();
        self.pictures_open = true;
        tiles
    }

    /// Forget what the last redraw showed, also if this one has no pictures.
    pub(crate) fn redraw_pictures(&self, cx: &mut Context<Client>) {
        if self.pictures_open {
            redraw_chat_pictures(cx);
        }
    }

    /// Free the previews while something else is shown.
    pub(crate) fn close_pictures(&mut self, cx: &mut Context<Client>) {
        if std::mem::take(&mut self.pictures_open) {
            close_chat_pictures(cx);
        }
    }

    pub(super) fn picture_strip(
        &self,
        row: usize,
        line: impl IntoElement,
        tiles: Tiles,
        cx: &Context<Client>,
    ) -> Div {
        let ui = Theme::get(cx).ui();
        let mut strip = div().w_full().flex().flex_wrap().gap(px(GAP)).px_3().py_2();
        for (n, (picture, tile)) in self.row_pictures(row).iter().zip(tiles).enumerate() {
            let name = picture.name();
            let inner: AnyElement = match tile {
                // Without a ratio of its own, a tall picture goes beyond its place.
                ChatPicture::Ready(image) => img(image)
                    .size_full()
                    .aspect_ratio(WIDTH / HEIGHT)
                    .object_fit(ObjectFit::ScaleDown)
                    .into_any_element(),
                ChatPicture::Loading => div().into_any_element(),
                ChatPicture::None => div()
                    .size_full()
                    .p_2()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .text_color(rgb(ui.muted))
                    .child(crate::icon!("image", 18.))
                    .child(div().max_w_full().truncate().child(name.clone()))
                    .into_any_element(),
            };
            let source = self.layout.clone();
            let control = Control::Picture(n);
            let tile = div()
                .id(("picture", n))
                .role(gpui::Role::Button)
                .aria_label(format!("{}: {name}", tr("Image")))
                .cursor_pointer()
                .flex_none()
                .w(px(WIDTH))
                .max_w_full()
                .h(px(HEIGHT))
                .overflow_hidden()
                .rounded_md()
                .border_1()
                .border_color(rgb(ui.border))
                .bg(rgb(ui.panel))
                .hover(|s| s.border_color(rgb(ui.accent)))
                .tooltip(crate::tabs::tip(name))
                .child(inner)
                .on_mouse_down(gpui::MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(cx.listener(move |client, _, w, cx| {
                    client.press_control(&source, row, control, w, cx);
                }));
            strip = strip.child(self.control(tile, row, control, cx));
        }
        // Every tile has a number only within its strip.
        let strip = strip.id(("pictures", row));
        div().w_full().child(line).child(strip)
    }
}

/// Write a pasted picture to a file of its own. The same one keeps its file.
fn unpack(folder: &tempfile::TempDir, picture: &Picture) -> io::Result<PathBuf> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    PICTURES.get_or_init(|| {
        let pictures = crate::platform::files::pictures();
        pictures.or_else(std::env::home_dir).unwrap_or_default()
    });
    let bytes = picture.bytes().ok_or(io::ErrorKind::NotFound)?;
    let format = image::guess_format(&bytes).map_err(io::Error::other)?;
    let mut hasher = DefaultHasher::new();
    picture.hash(&mut hasher);
    let folder = folder.path().join(format!("{:x}", hasher.finish()));
    fs::create_dir_all(&folder)?;
    let name = picture.name().replace(['[', ']', '#'], "");
    let name = Path::new(&name).file_stem().unwrap_or_default().display();
    let path = folder.join(format!("{name}.{}", format.extensions_str()[0]));
    if !path.exists() {
        fs::write(&path, bytes)?;
    }
    Ok(path)
}

impl Client {
    /// Show a picture of a message in the Editor.
    pub(super) fn open_picture(
        &mut self,
        source: &Rc<Layout>,
        row: usize,
        number: usize,
        cx: &mut Context<Self>,
    ) {
        debug_assert!(Rc::ptr_eq(source, &self.conversation.layout));
        let Some(picture) = self.conversation.row_pictures(row).get(number).cloned() else {
            return;
        };
        let folder = match &picture {
            Picture::File { .. } => Ok(None),
            Picture::Kept { .. } => opened(cx).map(Some),
        };
        cx.spawn(async move |this, cx| {
            let name = picture.name();
            let found = cx.background_spawn(async move {
                match (picture, folder?) {
                    (Picture::File { path, modified }, _) => {
                        let now = path.metadata()?.modified()?;
                        Ok((path, Some(now).filter(|now| *now != modified)))
                    }
                    (picture, folder) => Ok((unpack(&folder.unwrap(), &picture)?, None)),
                }
            });
            let found = found.await;
            let _ = this.update(cx, |client, cx| match found {
                _ if !client.active || !client.in_chat() => {}
                Ok((path, newer)) => {
                    if let Some(newer) = newer {
                        // The preview shows what opens.
                        client.conversation.newer.insert(path.clone(), newer);
                        cx.notify();
                    }
                    cx.emit(Action::ShowPicture(path));
                }
                Err::<_, io::Error>(error) => {
                    client.status(msg("Cannot preview {}. {}", &[&name, &error]), cx)
                }
            });
        })
        .detach();
    }
}

fn opened(cx: &mut App) -> io::Result<Arc<tempfile::TempDir>> {
    let opened = cx.default_global::<Opened>();
    if let Some(folder) = &opened.0 {
        return Ok(folder.clone());
    }
    let folder = Arc::new(
        tempfile::Builder::new()
            .prefix("gladterm-pictures-")
            .tempdir()?,
    );
    opened.0 = Some(folder.clone());
    cx.on_app_quit(|cx| {
        cx.default_global::<Opened>().0 = None;
        async {}
    })
    .detach();
    Ok(folder)
}
