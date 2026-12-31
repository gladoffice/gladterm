//! Only the selected file is inspected. Text and ordinary image files do not
//! start a helper process, except for a HEIC photo or an SVG with patterns or the
//! like. A failed preview leaves the byte editor available.
use super::{browser::tool, image::Picture, properties::program, *};
use crate::platform::{
    archive::Kind,
    office::{self, Pdf},
};
use crate::{
    chat_view::{Draft, TextEdit},
    sound::player::Sound,
    video::Video,
};
use std::{fs::File, io::ErrorKind, sync::Arc};

#[derive(Debug)]
pub(crate) enum Inspection {
    Image(Picture),
    Media {
        image: Picture,
        page: usize,
        total: usize,
        mime: &'static str,
        /// For the line below it, without the size of the file.
        facts: Vec<String>,
        /// Kept for the next page of an office document.
        converted: Option<Arc<Pdf>>,
    },
    /// A text that LibreOffice converts once the user asks for the preview.
    Convertible,
    Archive {
        format: String,
        /// The members, or why they are missing.
        listing: Result<archive::Listing, String>,
    },
    Sound(Sound),
    /// With its first picture.
    Video(Video, Picture),
    Description {
        /// What the contents tell. It can be nothing.
        facts: Vec<String>,
        /// Why there is no preview, if one was possible.
        error: Option<String>,
    },
}

pub(super) fn mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"ttcf\0") {
        return Some("application/font-sfnt");
    }
    if transport_stream(bytes) {
        return Some("video/mp2t");
    }
    // An audiobook is like any other M4A file.
    if bytes.get(4..12) == Some(b"ftypM4B ") {
        return Some("audio/m4a");
    }
    let known = infer::get(bytes).map(|t| t.mime_type());
    known.or_else(|| image::heif::has_brand(bytes).then_some("image/heif"))
}

/// Digital television and camcorders. Each packet starts with the same letter,
/// after four other bytes in an M2TS file.
fn transport_stream(bytes: &[u8]) -> bool {
    // A text has no zeros.
    bytes.contains(&0)
        && [(0, 188), (4, 192)].iter().any(|(start, packet)| {
            (0..5).all(|number| bytes.get(start + number * packet) == Some(&b'G'))
        })
}

impl Inspection {
    /// `start` has the first bytes of the file.
    pub(super) fn binary(
        file: &File,
        start: &[u8],
        mime: Option<&'static str>,
        page: usize,
    ) -> Self {
        let Some(mime) = mime else {
            return Self::unknown(file, start, None);
        };
        let result = if let Some(player) = media::player(file, mime) {
            player
        } else if let Some(photo) = media::still(file, mime) {
            photo.map(Self::Image)
        } else if media::supports(mime) {
            media::render(file, mime, page).map(|(image, total, facts)| Self::Media {
                image,
                page,
                total,
                mime,
                facts,
                converted: None,
            })
        } else if Kind::supports(mime) {
            let listing = archive::list(file, mime);
            let tar = listing.as_ref().is_ok_and(|listing| listing.tar);
            Ok(Self::Archive {
                format: archive::format(mime, tar),
                listing,
            })
        } else if let Some(sound) = Sound::read(file, mime) {
            Ok(Self::Sound(sound))
        } else {
            return Self::unknown(file, start, Some(mime));
        };
        result.unwrap_or_else(|error| Self::failed(mime, error))
    }

    /// Only the bytes can be shown.
    fn unknown(file: &File, start: &[u8], mime: Option<&str>) -> Self {
        let program = program::short(file, start);
        Self::Description {
            facts: program.unwrap_or_else(|| mime.map(str::to_owned).into_iter().collect()),
            error: None,
        }
    }

    fn failed(mime: &str, error: String) -> Self {
        Self::Description {
            facts: vec![mime.to_owned()],
            error: Some(error),
        }
    }

    /// A page of an office document.
    pub(super) fn office(file: &File, mime: &'static str, page: usize) -> Self {
        let open = || {
            if !office::poppler() {
                return Err(msg("Install {} to preview this file.", &[&"Poppler"]));
            }
            let pdf = office::convert(file).map_err(|e| {
                let text = match e.kind() {
                    ErrorKind::InvalidData => tr(
                        "LibreOffice cannot convert this file. It may be damaged, too large or protected with a password.",
                    ),
                    ErrorKind::TimedOut => tr("LibreOffice takes too long to convert this file."),
                    ErrorKind::FileTooLarge => tr("This file is too large to convert."),
                    _ => return msg("LibreOffice cannot convert this file. {}", &[&e]),
                };
                text.to_owned()
            })?;
            let (image, total, _) = media::render(&pdf.file, "application/pdf", page)?;
            Ok::<_, String>(Self::Media {
                image,
                page,
                total,
                mime,
                facts: vec![document_type(mime).to_owned()],
                converted: Some(pdf),
            })
        };
        open().unwrap_or_else(|error| Self::failed(mime, error))
    }

    /// Whether it opens before the text or the bytes.
    pub(super) fn first(&self) -> bool {
        !matches!(self, Self::Description { .. } | Self::Convertible)
    }

    /// Whether the player shows it now, which has the keyboard on its slider.
    pub(super) fn in_player(&self, views: &Views) -> bool {
        match self {
            Self::Sound(_) | Self::Video(..) => true,
            Self::Image(_) => views.viewport.live.is_some() && views.viewport.player.moving(),
            _ => false,
        }
    }

    pub(super) fn converted(&self) -> Option<Arc<Pdf>> {
        match self {
            Self::Media { converted, .. } => converted.clone(),
            _ => None,
        }
    }

    /// A description belongs to the bytes, so it is not a mode of its own.
    pub(super) fn mode(&self) -> Option<(&'static str, Div)> {
        match self {
            Self::Image(_) => Some(("Image", crate::icon!("image", 16.))),
            Self::Media { .. } | Self::Archive { .. } | Self::Convertible => {
                Some(("Preview", crate::icon!("eye", 16.)))
            }
            Self::Sound(_) => Some(("Player", crate::icon!("audio-lines", 16.))),
            Self::Video(..) => Some(("Player", crate::icon!("play", 16.))),
            Self::Description { .. } => None,
        }
    }

    pub(super) fn render(&self, views: &Views, ui: UiColors, cx: &Context<Views>) -> AnyElement {
        let viewport = &views.viewport;
        match self {
            Self::Image(picture) => picture.render(views, true, ui, cx),
            Self::Sound(sound) => views.player(sound, ui, cx),
            Self::Video(video, first) => views.video(video, first, ui, cx),
            // The reason is below.
            Self::Description { .. } => div().flex_1().into_any_element(),
            Self::Convertible => note(ui, tr("Loading…")).into_any_element(),
            Self::Archive { listing, .. } => {
                views.archive_table(listing, ui, cx).into_any_element()
            }
            Self::Media {
                image, page, total, ..
            } => {
                let (page, total) = (*page, *total);
                let header = (total > 1).then(|| {
                    let turn = |target| {
                        cx.listener(move |views: &mut Views, _, _, cx| {
                            views.load_page(View::Pdf(target), cx)
                        })
                    };
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .py_1()
                        .child(
                            tool("Previous page", crate::icon!("chevron-left", 16.), ui)
                                .when(page > 1, |b| b.on_click(turn(page - 1)))
                                .when(page == 1, |b| crate::button::disabled(b).opacity(0.35)),
                        )
                        .child(page_number(viewport, page, total, ui, cx))
                        .child(
                            tool("Next page", crate::icon!("chevron-right", 16.), ui)
                                .when(page < total, |b| b.on_click(turn(page + 1)))
                                .when(page == total, |b| crate::button::disabled(b).opacity(0.35)),
                        )
                });
                div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .children(header)
                    .child(image.render(views, false, ui, cx))
                    .into_any_element()
            }
        }
    }
}

/// A short name for people of a format that LibreOffice converts.
fn document_type(mime: &str) -> &'static str {
    let names = [
        ("word", "Word"),
        ("excel", "Excel"),
        ("spreadsheetml", "Excel"),
        ("powerpoint", "PowerPoint"),
        ("presentationml", "PowerPoint"),
        ("opendocument.text", "ODT"),
        ("opendocument.spreadsheet", "ODS"),
        ("opendocument.presentation", "ODP"),
        ("rtf", "RTF"),
    ];
    let known = names.iter().find(|(part, _)| mime.contains(part));
    known.map_or("OpenDocument", |(_, name)| name)
}

fn page_number(
    viewport: &image::Viewport,
    page: usize,
    total: usize,
    ui: UiColors,
    cx: &Context<Views>,
) -> AnyElement {
    let Some(field) = &viewport.page_field else {
        return crate::button::reach(div().id("pdf-page"))
            .role(gpui::Role::Button)
            .aria_label(msg("Page {} of {}", &[&page, &total]))
            .cursor_text()
            .rounded_sm()
            .hover(move |d| d.bg(rgb(ui.hover)))
            .child(msg("Page {} of {}", &[&page, &total]))
            .on_click(cx.listener(move |v: &mut Views, _, w, cx| {
                let field = cx.new(|cx| {
                    let mut input = Draft::pane_field(msg("Page {} of {}", &[&page, &total]), cx);
                    input.set_text(page.to_string(), cx);
                    input
                });
                w.focus(&field.read(cx).focus.clone(), cx);
                field.update(cx, |f, cx| f.edit(TextEdit::SelectAll, w, cx));
                v.viewport.page_field = Some(field);
                cx.notify();
            }))
            .into_any_element();
    };
    div()
        .id("pdf-jump")
        .flex()
        .items_center()
        .gap_1()
        .child(div().w(px(74.)).child(field.clone()))
        .child(crate::speech::text(format!("/ {total}")))
        .on_mouse_down_out(cx.listener(|v: &mut Views, _, w, cx| {
            if crate::tabs::input_menu::active(w, cx) {
                return;
            }
            let field = v.viewport.page_field.take();
            if field.is_some_and(|field| field.read(cx).focus.is_focused(w)) {
                // What was clicked can still take the keyboard after this.
                w.focus(&v.editor_focus, cx);
            }
            cx.notify();
        }))
        .capture_key_down(
            cx.listener(move |v: &mut Views, event: &gpui::KeyDownEvent, w, cx| {
                let Some(field) = &v.viewport.page_field else {
                    return;
                };
                let input = field.read(cx);
                if input.composing() {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "enter" => {
                        let target = input
                            .text()
                            .trim()
                            .parse::<usize>()
                            .ok()
                            .filter(|n| (1..=total).contains(n));
                        cx.stop_propagation();
                        let Some(target) = target else {
                            field.update(cx, |f, cx| f.edit(TextEdit::SelectAll, w, cx));
                            return;
                        };
                        if target != page {
                            v.load_page(View::Pdf(target), cx);
                        }
                    }
                    "escape" => cx.stop_propagation(),
                    _ => return,
                }
                v.viewport.page_field = None;
                w.focus(&v.editor_focus, cx);
                cx.notify();
            }),
        )
        .into_any_element()
}

#[test]
fn a_transport_stream_is_a_video_but_a_text_is_not() {
    for (start, packet) in [(0, 188), (4, 192)] {
        let mut bytes = vec![0; 8192];
        for at in (start..bytes.len()).step_by(packet) {
            bytes[at] = b'G';
        }
        assert_eq!(mime(&bytes), Some("video/mp2t"));
        assert_eq!(mime(&bytes[..500]), None);
    }
    assert_eq!(mime(&[b'G'; 8192]), None);
}

#[test]
fn documents_have_short_names() {
    let office = "application/vnd.openxmlformats-officedocument.";
    let open = "application/vnd.oasis.opendocument.";
    for (mime, name) in [
        (format!("{office}wordprocessingml.document"), "Word"),
        (format!("{office}spreadsheetml.sheet"), "Excel"),
        (format!("{office}presentationml.presentation"), "PowerPoint"),
        ("application/msword".into(), "Word"),
        ("application/vnd.ms-excel".into(), "Excel"),
        (format!("{open}text"), "ODT"),
        (format!("{open}spreadsheet"), "ODS"),
        (office::RTF.into(), "RTF"),
    ] {
        assert_eq!(document_type(&mime), name);
    }
}
