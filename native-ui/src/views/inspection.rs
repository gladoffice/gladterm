//! Only the selected file is inspected. Text and ordinary image files do not
//! start a helper process, except for an SVG with patterns or the like. A
//! failed preview leaves the byte editor available.
use super::{browser::tool, image::Picture, *};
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
        /// Kept for the next page of an office document.
        converted: Option<Arc<Pdf>>,
    },
    /// A text that LibreOffice converts once the user asks for the preview.
    Convertible,
    /// The names, or why they are missing.
    Archive(Result<Vec<String>, String>),
    Sound(Sound),
    /// With its first picture.
    Video(Video, Picture),
    Description(String),
}

pub(super) fn mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"ttcf\0") {
        return Some("application/font-sfnt");
    }
    if transport_stream(bytes) {
        return Some("video/mp2t");
    }
    infer::get(bytes).map(|t| t.mime_type())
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
    pub(super) fn binary(file: &File, mime: Option<&'static str>, page: usize) -> Self {
        let Some(mime) = mime else {
            return Self::Description(tr("Unknown file type").to_owned());
        };
        let result = if let Some(video) = media::video(file, mime) {
            video.map(|(video, first)| Self::Video(video, first))
        } else if media::supports(mime) {
            media::render(file, mime, page).map(|(image, total)| Self::Media {
                image,
                page,
                total,
                mime,
                converted: None,
            })
        } else if Kind::supports(mime) {
            Ok(Self::Archive(archive::list(file, mime)))
        } else if let Some(sound) = Sound::read(file, mime) {
            Ok(Self::Sound(sound))
        } else {
            return Self::Description(mime.to_owned());
        };
        result.unwrap_or_else(|e| Self::Description(format!("{mime} · {e}")))
    }

    /// A page of an office document.
    pub(super) fn office(file: &File, mime: &'static str, page: usize) -> Self {
        let open = || {
            let pdf = office::convert(file).map_err(|e| {
                let text = match e.kind() {
                    ErrorKind::InvalidData => tr(
                        "LibreOffice cannot read this file. It may be damaged or protected with a password.",
                    ),
                    ErrorKind::TimedOut => tr("LibreOffice takes too long to convert this file."),
                    ErrorKind::FileTooLarge => tr("This file is too large to convert."),
                    _ => return msg("LibreOffice cannot convert this file. {}", &[&e]),
                };
                text.to_owned()
            })?;
            let (image, total) = media::render(&pdf.file, "application/pdf", page)?;
            Ok::<_, String>(Self::Media {
                image,
                page,
                total,
                mime,
                converted: Some(pdf),
            })
        };
        open().unwrap_or_else(|e| Self::Description(format!("{mime} · {e}")))
    }

    /// Whether it opens before the text or the bytes.
    pub(super) fn first(&self) -> bool {
        !matches!(self, Self::Description(_) | Self::Convertible)
    }

    pub(super) fn converted(&self) -> Option<Arc<Pdf>> {
        match self {
            Self::Media { converted, .. } => converted.clone(),
            _ => None,
        }
    }

    /// A description belongs under the bytes, so it is not a mode of its own.
    pub(super) fn mode(&self) -> Option<(&'static str, Div)> {
        match self {
            Self::Image(_) => Some(("Image", crate::icon!("image", 16.))),
            Self::Media { .. } | Self::Archive(_) | Self::Convertible => {
                Some(("Preview", crate::icon!("eye", 16.)))
            }
            Self::Sound(_) => Some(("Player", crate::icon!("audio-lines", 16.))),
            Self::Video(..) => Some(("Player", crate::icon!("play", 16.))),
            Self::Description(_) => None,
        }
    }

    pub(super) fn render(&self, views: &Views, ui: UiColors, cx: &Context<Views>) -> AnyElement {
        let viewport = &views.viewport;
        match self {
            Self::Image(picture) => picture.render(viewport, true, ui, cx),
            Self::Sound(sound) => views.player(sound, ui, cx),
            Self::Video(video, first) => views.video(video, first, ui, cx),
            Self::Description(s) => note(ui, s).into_any_element(),
            Self::Convertible => note(ui, tr("Loading…")).into_any_element(),
            Self::Archive(list) => div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .children(views.extract_buttons(ui, cx))
                .children(views.notice.as_ref().map(|text| note(ui, text)))
                .child(match list {
                    Err(message) => note(ui, message).into_any_element(),
                    Ok(entries) => uniform_list(
                        "archive-entries",
                        entries.len(),
                        cx.processor(move |views, range: std::ops::Range<usize>, _, _| {
                            let Some(Load::Ready(page)) = views.page.as_ref() else {
                                return Vec::new();
                            };
                            let Some(Self::Archive(Ok(entries))) = page.inspection() else {
                                return Vec::new();
                            };
                            range
                                .map(|i| {
                                    let row = entries[i].clone();
                                    div()
                                        .id(("entry", i))
                                        .role(gpui::Role::ListItem)
                                        .aria_label(row.clone())
                                        .px_2()
                                        .py_1()
                                        .truncate()
                                        .cursor_pointer()
                                        .tooltip(tip(row.clone()))
                                        .hover(move |s| s.bg(rgb(ui.hover)))
                                        .child(row.clone())
                                        .on_click(move |_, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                row.clone(),
                                            ))
                                        })
                                })
                                .collect()
                        }),
                    )
                    .track_scroll(&viewport.archive)
                    .flex_1()
                    .min_h_0()
                    .into_any_element(),
                })
                .children(crate::scrollbar::vertical(&viewport.archive, cx))
                .into_any_element(),
            Self::Media {
                image,
                page,
                total,
                mime,
                ..
            } => {
                let (page, total) = (*page, *total);
                let mut header = div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .py_1();
                if total > 1 {
                    let turn = |target| {
                        cx.listener(move |views: &mut Views, _, _, cx| {
                            views.load_page(View::Pdf(target), cx)
                        })
                    };
                    header = header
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
                        );
                } else {
                    header = header.child(*mime);
                }
                div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .child(header)
                    .child(image.render(viewport, false, ui, cx))
                    .into_any_element()
            }
        }
    }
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
                    let mut input = Draft::pane_field("", cx);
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
        .child(format!("/ {total}"))
        .on_mouse_down_out(cx.listener(|v: &mut Views, _, w, cx| {
            if crate::tabs::input_menu::active(w, cx) {
                return;
            }
            v.viewport.page_field = None;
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
