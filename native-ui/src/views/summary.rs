//! The line below every viewer of Editor. It is the shortest form of Properties,
//! made from what the viewer knows anyway. What is not known is left out, and so
//! is what a control beside it shows, such as the length of a sound.
use super::{
    Div, Load, Page, UiColors, Views,
    browser::tool,
    columns::{dimensions, file_type},
    data::byte_size,
    facts::line,
    inspection::Inspection,
    status_bar,
};
use crate::{
    i18n::{msg, tr},
    speech::Spoken,
};
use gpui::{Context, MouseButton, Stateful, div, prelude::*, relative};
use std::path::Path;

/// The facts of a file with this size. The viewers of a text have no such line.
fn summary(inspection: Option<&Inspection>, path: &Path, bytes: Option<u64>) -> String {
    use Inspection::*;
    let mut last = None;
    let (mut facts, sized) = match inspection {
        Some(Image(picture)) => {
            let (facts, frames) = picture.facts();
            last = frames;
            (facts, true)
        }
        Some(Video(video, _)) => {
            let (width, height) = video.size;
            let facts = vec![dimensions(width, height), video.format.into()];
            (facts, false)
        }
        Some(Sound(sound)) => {
            let tags = [&sound.facts.title, &sound.facts.artist];
            let tags = tags.into_iter().flatten().filter_map(|tag| line(tag));
            (tags.chain([sound.format.into()]).collect(), false)
        }
        Some(Media {
            facts, total, mime, ..
        }) => {
            if *mime == "application/pdf" && *total == 1 {
                last = Some(tr("1 page").to_owned());
            }
            (facts.clone(), !mime.starts_with("application/font"))
        }
        Some(Archive { format, listing }) => {
            let mut facts = vec![format.clone()];
            let sum = listing.as_ref().ok().and_then(|list| list.sum.as_ref());
            if let Some(sum) = sum {
                facts.push(match sum.files {
                    1 => tr("1 file").into(),
                    n => msg("{} files", &[&n]),
                });
                let size = sum.bytes.map(byte_size);
                facts.extend(size.map(|size| msg("{} unpacked", &[&size])));
            }
            (facts, sum.is_none())
        }
        Some(Description { facts, .. }) => (facts.clone(), true),
        Some(Convertible) | None => (Vec::new(), true),
    };
    if facts.is_empty() {
        facts.push(file_type(path));
    }
    facts.extend(bytes.filter(|_| sized).map(byte_size));
    facts.extend(last);
    facts.join(" · ")
}

pub(super) fn properties_button(ui: UiColors, cx: &Context<Views>) -> Stateful<Div> {
    tool("Properties", crate::icon!("ellipsis", 16.), ui)
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .on_click(cx.listener(|views, _, w, cx| {
            if let Some(path) = views.file.clone() {
                views.show_properties(path, false, w, cx);
            }
        }))
}

impl Views {
    /// Why the shown file has no preview, if it could have one.
    pub(super) fn preview_error(&self) -> Option<&str> {
        let Some(Load::Ready(page)) = &self.page else {
            return None;
        };
        match page.inspection()? {
            Inspection::Description { error, .. } => error.as_deref(),
            _ => None,
        }
    }

    /// The facts, and the button for all of them. Only the text gives way in a
    /// narrow pane.
    pub(super) fn facts_line(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let row = div().flex().flex_1().min_w_0().items_center().gap_1();
        let (Some(Load::Ready(page)), Some(path)) = (&self.page, &self.file) else {
            return row;
        };
        let text = summary(page.inspection(), path, page.bytes());
        row.child(
            div()
                .id("facts")
                .min_w_0()
                .truncate()
                .spoken(text.clone())
                .child(text),
        )
        .child(properties_button(ui, cx))
    }

    /// The row with the line, unless the viewer has it beside its own controls or
    /// shows a text.
    pub(super) fn facts_bar(&self, ui: UiColors, cx: &Context<Self>) -> Option<Div> {
        use Inspection::{Image, Media};
        let Some(Load::Ready(page)) = &self.page else {
            return None;
        };
        let preview = page.inspection().filter(|_| self.show_preview);
        let shown = match preview {
            Some(Image(picture) | Media { image: picture, .. }) => picture.size().is_none(),
            Some(_) => true,
            None => page.binary(),
        };
        let status = match page {
            Page::Preview(page) if preview.is_none() => Some(page.status(ui)),
            _ => None,
        };
        shown.then(|| {
            status_bar(ui, cx)
                .child(self.facts_line(ui, cx))
                .children(status.map(|status| status.min_w_0().max_w(relative(0.5))))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::data::{View, inspection, load_view};
    use std::{fs, io::Write as _};

    fn of(path: &Path) -> String {
        let folder = path.parent().unwrap();
        let doc = load_view(folder, Some(path), View::Code).unwrap();
        let bytes = fs::metadata(path).unwrap().len();
        summary(doc.inspection.as_ref(), path, Some(bytes))
    }

    #[test]
    fn the_line_is_the_shortest_form_of_properties() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name| dir.path().join(name);
        let picture = path("a.bmp");
        ::image::RgbImage::new(20, 10).save(&picture).unwrap();
        assert_eq!(of(&picture), "20 × 10 · BMP · 654 B");

        // A file whose picture is damaged still has a type and a size.
        let start = fs::read(&picture).unwrap()[..40].to_vec();
        fs::write(&picture, start).unwrap();
        assert_eq!(of(&picture), "BMP file · 40 B");

        fs::write(path("a.xyz"), b"\0\x01\x02\xff").unwrap();
        assert_eq!(of(&path("a.xyz")), "XYZ file · 4 B");
        fs::write(path("a"), [b"SQLite format 3\0", &[0; 16][..]].concat()).unwrap();
        assert_eq!(of(&path("a")), "application/vnd.sqlite3 · 32 B");

        let mut program = vec![0; 300];
        program[..8].copy_from_slice(b"\x7fELF\x02\x01\x01\x03");
        program[16..20].copy_from_slice(&[2, 0, 62, 0]);
        fs::write(path("tool"), &program).unwrap();
        assert_eq!(of(&path("tool")), "Linux · x86-64 · 300 B");

        let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/fonts");
        let font = of(&fonts.join("Geist-Regular.ttf"));
        assert!(font.starts_with("Geist · Regular · "), "{font}");
        assert!(font.ends_with(" glyphs"), "{font}");
    }

    #[test]
    fn bytes_saved_in_another_editor_show_themselves() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.zip");
        fs::write(&path, b"PK\x05\x06\0\0\x01\x02\xff").unwrap();
        let doc = load_view(dir.path(), Some(&path), View::Code).unwrap();
        // An empty description would cover them.
        assert!(inspection(doc.source.as_ref().unwrap()).is_none());
        assert_eq!(summary(None, &path, Some(9)), "ZIP file · 9 B");
    }

    #[test]
    fn an_archive_adds_up_its_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for name in ["one", "two"] {
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file(name, options).unwrap();
            zip.write_all(&[b'a'; 1024]).unwrap();
        }
        zip.finish().unwrap();
        assert_eq!(of(&path), "ZIP · 2 files · 2.0 KiB unpacked");
    }
}
