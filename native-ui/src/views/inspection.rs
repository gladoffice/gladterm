//! Only the selected file is inspected. Text and ordinary image files do not
//! start a helper process. A failed preview leaves the byte editor available.
use super::{browser::tool, image::Picture, *};
use std::fs::File;

#[derive(Debug)]
pub(crate) enum Inspection {
    Image(Picture),
    Media {
        image: Picture,
        page: usize,
        total: usize,
        mime: &'static str,
    },
    Archive(Vec<String>),
    Description(String),
}

pub(super) fn mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"ttcf\0") {
        return Some("application/font-sfnt");
    }
    infer::get(bytes).map(|t| t.mime_type())
}

impl Inspection {
    pub(super) fn binary(file: &File, mime: Option<&'static str>, page: usize) -> Self {
        let Some(mime) = mime else {
            return Self::Description(tr("Unknown file type").to_owned());
        };
        let result = if media::supports(mime) {
            media::render(file, mime, page).map(|(image, total)| Self::Media {
                image,
                page,
                total,
                mime,
            })
        } else if archive::supports(mime) {
            archive::list(file, mime).map(Self::Archive)
        } else {
            return Self::Description(mime.to_owned());
        };
        result.unwrap_or_else(|e| Self::Description(format!("{mime} · {e}")))
    }

    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Image(_) => "Image",
            _ => "Preview",
        }
    }

    pub(super) fn render(
        &self,
        viewport: &image::Viewport,
        ui: UiColors,
        cx: &Context<Views>,
    ) -> AnyElement {
        match self {
            Self::Image(picture) => picture.render(viewport, 1, 1, ui, cx),
            Self::Description(s) => note(ui, s).into_any_element(),
            Self::Archive(entries) => uniform_list(
                "archive-entries",
                entries.len(),
                cx.processor(move |views, range: std::ops::Range<usize>, _, _| {
                    let Some(Load::Ready(page)) = views.pages.get(&Kind::Editor) else {
                        return Vec::new();
                    };
                    let Some(Self::Archive(entries)) = page.inspection() else {
                        return Vec::new();
                    };
                    range
                        .map(|i| {
                            let row = entries[i].clone();
                            div()
                                .id(("entry", i))
                                .px_2()
                                .py_1()
                                .truncate()
                                .cursor_pointer()
                                .font_family(crate::MONO)
                                .tooltip(tip(row.clone()))
                                .hover(move |s| s.bg(rgb(ui.hover)))
                                .child(row.clone())
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(row.clone()))
                                })
                        })
                        .collect()
                }),
            )
            .flex_1()
            .min_h_0()
            .into_any_element(),
            Self::Media {
                image,
                page,
                total,
                mime,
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
                            views.load_page(Kind::Editor, View::Pdf(target), cx)
                        })
                    };
                    header = header
                        .child(
                            tool("Previous page", crate::icon!("chevron-left", 16.), ui)
                                .when(page > 1, |b| b.on_click(turn(page - 1)))
                                .when(page == 1, |b| b.opacity(0.35).cursor_default()),
                        )
                        .child(msg("Page {} of {}", &[&page, &total]))
                        .child(
                            tool("Next page", crate::icon!("chevron-right", 16.), ui)
                                .when(page < total, |b| b.on_click(turn(page + 1)))
                                .when(page == total, |b| b.opacity(0.35).cursor_default()),
                        );
                } else {
                    header = header.child(*mime);
                }
                div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .child(header)
                    .child(image.render(viewport, page, total, ui, cx))
                    .into_any_element()
            }
        }
    }
}
