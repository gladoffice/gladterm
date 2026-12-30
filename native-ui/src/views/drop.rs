//! Where a dragged entry goes: a folder, the folder around a file or, beside
//! the entries, the root of the pane.
use super::{
    Entry, Mode, UiColors, Views,
    explorer::TILE_GAP,
    filename,
    multi::{self, Batch},
    transfer::{Change, Transfer},
};
use crate::platform::files;
use futures_util::FutureExt;
use gpui::{
    App, Bounds, Context, Div, DragMoveEvent, ExternalDragPayload, FileDragPaths, Pixels, Point,
    Stateful, Task, Window, div, prelude::*, px, rgb,
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

/// A drag starts after two pixels. A shaking hand could then drop an entry on
/// the next row, so a drop this close to the press does nothing.
const MIN_DRAG: f64 = 12.;
/// The list scrolls while the pointer is this close to its upper or lower edge.
const EDGE: Pixels = px(24.);

/// Where the mouse button went down on an entry.
pub(super) struct Press(pub Point<Pixels>, pub gpui::WeakEntity<Views>);

impl gpui::Global for Press {}

/// A drag of entries while this pane is visible.
pub(super) struct Drag {
    entries: Batch,
    pointer: Point<Pixels>,
    /// The folder for a drop on a file or beside the entries.
    target: Option<PathBuf>,
    /// The entries fill the pane, so the root needs a place of its own.
    strip: bool,
    scrolling: Option<Task<()>>,
}

fn far(w: &Window, cx: &App) -> bool {
    cx.try_global::<Press>()
        .is_some_and(|press| (w.mouse_position() - press.0).magnitude() > MIN_DRAG)
}

/// Whether a move would change something. A folder never goes into itself.
fn takes(folder: &Path, entries: &[Entry]) -> bool {
    !entries.iter().all(|e| e.path.parent() == Some(folder))
        && !entries.iter().any(|e| folder.starts_with(&e.path))
}

/// GPUI requests the payload synchronously when the pointer leaves the window.
pub(crate) struct Offer {
    source: gpui::WeakEntity<Views>,
    job: Task<Vec<Entry>>,
}

impl Offer {
    pub fn prepare(entries: &Batch, cx: &App) -> Self {
        let entries = entries.clone();
        let source = cx.global::<Press>().1.clone();
        let job = cx.background_spawn(async move { local_files(&entries, &files::mount_points()) });
        Self { source, job }
    }

    pub fn payload(self, cx: &mut App) -> Option<ExternalDragPayload> {
        let source = self.source.upgrade()?;
        let Some(files) = self.job.now_or_never() else {
            source.update(cx, |v, cx| {
                v.notice = Some(
                    super::tr("Files was still preparing the drag. Try dragging more slowly.")
                        .into(),
                );
                cx.notify();
            });
            return None;
        };
        let view = source.read(cx);
        // A refresh during the drag can remove or replace selected entries.
        let current = files.into_iter().filter_map(|entry| {
            let folder = &view.dirs.get(entry.path.parent()?)?.contents;
            let row = &folder.entries[folder.position(&entry.path)?];
            (row.inode == entry.inode).then_some((entry.path, entry.is_dir))
        });
        let paths = FileDragPaths::new(current);
        (!paths.entries().is_empty()).then_some(ExternalDragPayload::Files(paths))
    }
}

/// Files and folders that still exist on this computer, and whether each is a
/// folder. A selected folder already contains the selected entries below it.
/// Asking a server that is away could stop the window, so check the mounts first.
fn local_files(entries: &[Entry], mounts: &[(PathBuf, bool)]) -> Vec<Entry> {
    let mut entries = multi::roots(entries);
    entries.retain(|entry| {
        !files::on_slow_mount(mounts, &entry.path)
            && files::link_info(&entry.path).is_ok_and(|meta| entry.identifies(&meta))
            // Another program could wait forever for data from a pipe.
            && (!entry.link || std::fs::metadata(&entry.path).is_ok_and(|kind| kind.is_file() || kind.is_dir()))
    });
    entries
}

/// How far to scroll in one step. Closer to the edge is faster.
fn speed(pointer: Point<Pixels>, list: Bounds<Pixels>) -> Pixels {
    let near = |distance: Pixels| (EDGE - distance).clamp(px(0.), EDGE) / 2.5;
    near(pointer.y - list.top()) - near(list.bottom() - pointer.y)
}

impl Views {
    pub(super) fn drop_folder(
        row: Stateful<Div>,
        folder: PathBuf,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let target = folder.clone();
        row.drag_over::<Batch>(move |s, entries, w, cx| {
            if !far(w, cx) || !takes(&target, entries) {
                s
            } else {
                s.bg(rgb(ui.selected))
                    .text_color(rgb(ui.link))
                    .border_1()
                    .border_color(rgb(ui.accent))
            }
        })
        .on_drop(cx.listener(move |v, items: &Batch, w, cx| {
            cx.stop_propagation();
            v.drop_into(&folder, items, w, cx);
        }))
    }

    fn drop_into(&mut self, folder: &Path, items: &Batch, w: &Window, cx: &mut Context<Self>) {
        self.drag = None;
        cx.notify();
        if !far(w, cx) || !takes(folder, items) {
            return;
        }
        let mut entries = multi::roots(items);
        entries.retain(|item| item.path.parent() != Some(folder));
        if !entries.is_empty() {
            // A drop can be an accident, so even one file asks.
            let change = Change::Transfer(Transfer::Move, folder.to_owned());
            self.review_change(entries, change, true, w, cx);
        }
    }

    /// The list takes what its folder rows do not take.
    pub(super) fn drop_list(list: Div, cx: &Context<Self>) -> Div {
        list.on_drag_move(cx.listener(|v, e: &DragMoveEvent<Batch>, w, cx| {
            let far = far(w, cx);
            let inside = far && e.bounds.contains(&e.event.position);
            let entries = e.drag(cx).clone();
            let strip = far && v.fills_pane() && takes(&v.root, &entries);
            let scrolling = v.drag.take().and_then(|drag| drag.scrolling);
            v.drag = Some(Drag {
                target: v.target(&entries, e.event.position).filter(|_| inside),
                entries,
                pointer: e.event.position,
                strip,
                scrolling: scrolling.filter(|_| inside),
            });
            if inside && speed(e.event.position, e.bounds) != px(0.) {
                v.scroll_during_drag(cx);
            }
            cx.notify();
        }))
        .on_drop(cx.listener(|v, items: &Batch, w, cx| {
            cx.stop_propagation();
            if let Some(folder) = v.target(items, w.mouse_position()) {
                v.drop_into(&folder, items, w, cx);
            }
        }))
    }

    /// None on a folder, which takes drops itself, and where nothing would move.
    fn target(&self, entries: &[Entry], pointer: Point<Pixels>) -> Option<PathBuf> {
        let at = pointer - self.list_origin();
        let line = (at.y / self.line_height()?).max(0.) as usize;
        let index = if self.look.mode == Mode::Icons {
            let lanes = self.lanes();
            let width = (self.width.get() - px(2. * TILE_GAP)) / lanes as f32;
            let lane = ((at.x - px(TILE_GAP)) / width).max(0.) as usize;
            line * lanes + lane.min(lanes - 1)
        } else {
            line
        };
        let folder: &Path = match self.tree.get(index) {
            Some((_, entry)) if entry.is_dir => return None,
            Some((_, entry)) => entry.path.parent()?,
            None => &self.root,
        };
        takes(folder, entries).then(|| folder.to_owned())
    }

    fn line_height(&self) -> Option<Pixels> {
        let size = self.tree_scroll.0.borrow().last_item_size?;
        Some(size.contents.height / self.lines.max(1) as f32).filter(|h| *h > px(0.))
    }

    fn fills_pane(&self) -> bool {
        let size = self.tree_scroll.0.borrow().last_item_size;
        size.zip(self.line_height())
            .is_some_and(|(size, line)| size.contents.height + line > size.item.height)
    }

    fn scroll_during_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.as_mut().filter(|d| d.scrolling.is_none()) else {
            return;
        };
        drag.scrolling = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                if !this.update(cx, Self::scroll_step).unwrap_or(false) {
                    break;
                }
            }
        }));
    }

    /// The pointer can rest, so the entries below it change without an event.
    fn scroll_step(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(drag) = &self.drag else { return false };
        let (pointer, entries) = (drag.pointer, drag.entries.clone());
        let handle = self.tree_scroll.0.borrow().base_handle.clone();
        let old = handle.offset();
        let y = (old.y + speed(pointer, handle.bounds())).clamp(-handle.max_offset().y, px(0.));
        let moving = cx.has_active_drag() && y != old.y;
        if moving {
            handle.set_offset(gpui::point(old.x, y));
        }
        let target = self.target(&entries, pointer);
        if let Some(drag) = &mut self.drag {
            drag.target = target;
            if !moving {
                drag.scrolling = None;
            }
        }
        cx.notify();
        moving
    }

    /// Whether this entry is in the folder that a drop would go to.
    pub(super) fn in_drop_folder(&self, path: &Path) -> bool {
        let target = self.drag.as_ref().and_then(|drag| drag.target.as_ref());
        target.is_some_and(|folder| *folder != self.root && path.starts_with(folder))
    }

    /// A frame around the list for a drop into the root.
    pub(super) fn root_frame(&self, ui: UiColors) -> Option<Div> {
        let target = self.drag.as_ref()?.target.as_ref()?;
        (*target == self.root).then(|| {
            div()
                .absolute()
                .inset_0()
                .border_1()
                .border_color(rgb(ui.accent))
                .bg(gpui::Rgba {
                    a: 0.1,
                    ..rgb(ui.accent)
                })
        })
    }

    pub(super) fn root_strip(&self, ui: UiColors, cx: &Context<Self>) -> Option<Stateful<Div>> {
        self.drag.as_ref().filter(|drag| drag.strip)?;
        let strip = div()
            .id("drop-root")
            .flex_none()
            .h(px(30.))
            .px_3()
            .flex()
            .items_center()
            .gap_2()
            .bg(rgb(ui.control))
            .child(crate::icon!("folder-input", 14.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(filename(&self.root)),
            );
        Some(Self::drop_folder(strip, self.root.clone(), ui, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    fn entry(path: &str, is_dir: bool) -> Entry {
        Entry {
            details: None,
            inode: 0,
            path: path.into(),
            is_dir,
            link: false,
        }
    }

    #[test]
    fn a_folder_takes_only_entries_that_would_move() {
        let inside = entry("/a/b/c", false);
        let folder = entry("/a/b", true);
        for (target, entries, expected) in [
            ("/a", vec![inside.clone()], true),
            ("/a/b", vec![inside.clone()], false),
            ("/a", vec![folder.clone(), inside.clone()], true),
            ("/a", vec![folder.clone()], false),
            ("/a/b", vec![folder.clone()], false),
            ("/a/b/d", vec![folder], false),
        ] {
            assert_eq!(takes(Path::new(target), &entries), expected, "{target}");
        }
    }

    #[test]
    fn other_programs_get_only_files_of_this_computer() {
        let home = files::tempdir().unwrap();
        let path = |name: &str| home.path().join(name);
        let item = |name: &str| Entry::read(&path(name)).unwrap();
        for folder in ["folder", "host"] {
            std::fs::create_dir(path(folder)).unwrap();
            std::fs::write(path(folder).join("inside"), "").unwrap();
        }
        std::fs::write(path("file"), "").unwrap();
        files::symlink(path("file"), path("link")).unwrap();
        files::symlink(path("host/inside"), path("remote-link")).unwrap();
        std::fs::write(path("changed"), "selected").unwrap();
        let entries = [
            item("folder"),
            item("folder/inside"),
            item("host/inside"),
            entry(path("missing").to_str().unwrap(), false),
            item("remote-link"),
            item("link"),
            item("file"),
            item("changed"),
        ];
        std::fs::rename(path("changed"), path("moved")).unwrap();
        std::fs::write(path("changed"), "unselected replacement").unwrap();
        assert_eq!(
            local_files(&entries, &[(path("host"), true)]),
            [item("folder"), item("link"), item("file")]
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn uris_keep_every_character_of_a_name() {
        let uris = |names: &[&str]| {
            let paths = names.iter().map(|name| (PathBuf::from(name), false));
            gpui_platform_linux::file_uri_list(&FileDragPaths::new(paths))
        };
        for (path, uri) in [
            ("/a/b c.txt", "/a/b%20c.txt"),
            ("/a/\u{4e2d}", "/a/%E4%B8%AD"),
            ("/a/\"it's\"", "/a/%22it's%22"),
            ("/a/100%25#1?", "/a/100%2525%231%3F"),
            ("/a/two\r\nlines", "/a/two%0D%0Alines"),
        ] {
            assert_eq!(uris(&[path]), format!("file://{uri}\r\n"));
        }
        assert_eq!(
            uris(&["/a", "relative", "/b"]),
            "file:///a\r\nfile:///b\r\n"
        );
        assert_eq!(uris(&[]), "");
    }

    #[cfg(windows)]
    #[test]
    fn windows_gets_a_header_and_names_that_end_with_zero() {
        let list = |names: &[&str]| {
            let paths = names.iter().map(|name| (PathBuf::from(name), false));
            gpui_platform_windows::file_list(&FileDragPaths::new(paths))
        };
        let bytes = list(&[r"\\?\C:\a b", "C:\\\u{4e2d}#%"]);
        let (header, names) = bytes.split_at(20);
        let mut expected = [0; 20];
        // The names start after 20 bytes and use UTF-16.
        (expected[0], expected[16]) = (20, 1);
        assert_eq!(header, expected);
        let names: Vec<_> = names
            .as_chunks()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        assert_eq!(
            String::from_utf16(&names).unwrap(),
            "C:\\a b\0C:\\\u{4e2d}#%\0\0"
        );
    }

    #[test]
    fn the_list_scrolls_only_near_its_edges() {
        let list = Bounds::new(point(px(0.), px(100.)), size(px(200.), px(400.)));
        let at = |y: f32| speed(point(px(50.), px(y)), list);
        assert_eq!(at(300.), px(0.));
        assert!(at(110.) > px(0.) && at(102.) > at(110.));
        assert!(at(490.) < px(0.) && at(499.) < at(490.));
    }
}
