//! What is known about one entry, in a dialog. Only a click reads a whole folder.
mod details;

pub(super) use details::{program, read as details};

use super::{
    Entry, Views,
    columns::{self, Known},
    data::byte_size,
    display_path, filename,
    look::Column,
    stats::{Stats, count_items},
    tr,
};
use crate::{
    button::first_stop,
    platform::{
        files::{self, Inspect, MetadataExt},
        process::{self, CancelOnDrop},
    },
    tabs::{
        dialog::{Dialog, Outcome, Prompt},
        tip,
    },
    theme::Theme,
};
use gpui::{
    ClipboardItem, Context, Div, FocusHandle, FontWeight, MouseButton, Render, ScrollHandle,
    Stateful, Task, Window, canvas, div, point, prelude::*, px, relative, rgb,
};
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    collections::HashSet,
    io::{self, Read},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};

pub(super) const GENERAL: &str = "General";

const ROWS: [Column; 14] = [
    Column::Type,
    Column::Path,
    Column::LinkDestination,
    Column::Size,
    Column::SizeOnDisk,
    Column::Modified,
    Column::Created,
    Column::Accessed,
    Column::Changed,
    Column::Permissions,
    Column::Owner,
    Column::UserGroup,
    Column::HardLinks,
    Column::Inode,
];

/// The title of the section and of the row are texts of the interface.
pub(super) struct Row {
    pub(super) section: &'static str,
    pub(super) title: &'static str,
    pub(super) text: String,
    /// The path itself, if the text shows one with marks for hidden characters.
    pub(super) path: Option<PathBuf>,
}

#[derive(Default)]
struct Total {
    bytes: AtomicU64,
    items: AtomicU64,
}

impl Total {
    /// Add up a folder without following links. A file with several names in
    /// the folder counts once.
    fn add(&self, folder: &Path) {
        let mut seen = HashSet::new();
        let mut folders = vec![folder.to_owned()];
        while let Some(folder) = folders.pop() {
            let Ok(entries) = folder.read_dir() else {
                continue;
            };
            for entry in entries.flatten() {
                if process::load_canceled() {
                    return;
                }
                let Ok(meta) = entry.info() else {
                    continue;
                };
                self.items.fetch_add(1, Relaxed);
                if meta.is_dir() {
                    folders.push(entry.path());
                } else if meta.nlink() < 2 || seen.insert((meta.dev(), meta.ino())) {
                    self.bytes.fetch_add(meta.len(), Relaxed);
                }
            }
        }
    }

    fn text(&self) -> String {
        format!(
            "{}, {}",
            columns::exact_size(self.bytes.load(Relaxed)),
            columns::items_text(self.items.load(Relaxed))
        )
    }
}

struct Properties {
    path: PathBuf,
    is_dir: bool,
    /// Not a link or a device, so it has a checksum.
    regular: bool,
    rows: Vec<Row>,
    /// Tab reaches the value of each row, except for a message.
    values: Vec<FocusHandle>,
    /// The contents of the file take a while.
    waiting: bool,
    work: Option<Arc<Work>>,
    working: Option<(Task<()>, CancelOnDrop)>,
    /// The button that calculates, and what it found.
    focus: FocusHandle,
    result: FocusHandle,
    /// The last value that was clicked, and what happened.
    copied: Option<(usize, &'static str)>,
    scroll: ScrollHandle,
    /// The value or button that was last brought into view for the keyboard.
    revealed: Rc<Cell<Option<usize>>>,
    _load: (Task<()>, CancelOnDrop),
}

/// Places of the last line, after those of the rows.
const RESULT: usize = usize::MAX - 1;
const BUTTON: usize = usize::MAX;

/// What the state of the entry tells at once. None if the entry is gone.
pub(super) fn read(path: &Path) -> Option<Vec<Row>> {
    let entry = Arc::new(Entry::read(path).ok()?);
    let stats = Stats::read(std::slice::from_ref(&entry), || ())?;
    let known = Known {
        entry: &entry,
        stat: Some((&stats, 0)),
        items: entry.is_dir.then(|| count_items(path, true)).flatten(),
        marks: None,
    };
    let mut rows = details::Rows::new();
    for column in ROWS.into_iter().filter(|column| column.exists()) {
        let text = match column {
            Column::Path => Some(display_path(path)),
            Column::Size if !entry.is_dir => {
                let bytes = known.row().and_then(|row| row.details.bytes);
                bytes.map(columns::exact_size)
            }
            Column::SizeOnDisk if entry.is_dir => None,
            Column::SizeOnDisk => known.row().map(|row| byte_size(row.on_disk)),
            // Folders count the ones inside them on many file systems.
            Column::HardLinks if entry.is_dir || known.row().is_none_or(|row| row.links < 2) => {
                None
            }
            _ => known.text(column),
        };
        let shown = text.is_some();
        rows.add(column.title(), text);
        if let Some(row) = rows.rows.last_mut().filter(|_| shown) {
            row.path = match column {
                Column::Path => Some(path.to_owned()),
                Column::LinkDestination => stats.targets.get(&0).cloned(),
                _ => None,
            };
        }
    }
    Some(rows.rows)
}

/// The contents of a folder as in the dialog.
pub(super) fn total(folder: &Path) -> String {
    let total = Total::default();
    total.add(folder);
    total.text()
}

pub(super) const CHECKSUM: &str = "SHA-256";

#[derive(Default)]
struct Checksum {
    read: AtomicU64,
    size: AtomicU64,
    /// The digits, or why there are none.
    result: OnceLock<String>,
}

impl Checksum {
    fn add(&self, path: &Path) -> io::Result<String> {
        let file = files::open_no_follow(path)?;
        let info = file.metadata()?;
        // A device could go on forever.
        if !info.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.size.store(info.len(), Relaxed);
        // A file that grows has an end too.
        let mut content = (&file).take(info.len());
        let mut hash = Sha256::new();
        let mut bytes = vec![0; 1024 * 1024];
        loop {
            if process::load_canceled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let count = match content.read(&mut bytes) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                count => count?,
            };
            if count == 0 {
                break;
            }
            hash.update(&bytes[..count]);
            self.read.fetch_add(count as u64, Relaxed);
        }
        let now = file.metadata()?;
        if now.len() != info.len() || now.modified()? != info.modified()? {
            let changed = tr("This item changed. Refresh Files and select it again.");
            return Err(io::Error::other(changed));
        }
        let hash = hash.finalize();
        Ok(hash.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    fn text(&self) -> String {
        self.result.get().cloned().unwrap_or_else(|| {
            let size = self.size.load(Relaxed).max(1);
            let part = self.read.load(Relaxed).saturating_mul(100) / size;
            format!("{} %", part.min(100))
        })
    }
}

/// Of a regular file.
pub(super) fn checksum(path: &Path) -> io::Result<String> {
    Checksum::default().add(path)
}

/// What only a click calculates.
enum Work {
    Total(Total),
    Checksum(Checksum),
}

impl Work {
    fn run(&self, path: &Path) {
        match self {
            Self::Total(total) => total.add(path),
            Self::Checksum(checksum) => {
                let text = checksum.add(path).unwrap_or_else(|e| e.to_string());
                let _ = checksum.result.set(text);
            }
        }
    }

    fn text(&self) -> String {
        match self {
            Self::Total(total) => total.text(),
            Self::Checksum(checksum) => checksum.text(),
        }
    }
}

impl Properties {
    fn new(path: PathBuf, is_dir: bool, cx: &mut Context<Self>) -> Self {
        let cancel = CancelOnDrop::default();
        let (flag, target) = (cancel.flag(), path.clone());
        let job = cx.background_spawn(async move {
            process::cancelable(flag, || {
                let regular = target.symlink_metadata().is_ok_and(|info| info.is_file());
                (self::read(&target), regular)
            })
        });
        let (flag, target) = (cancel.flag(), path.clone());
        let load = cx.spawn(async move |this, cx| {
            let (rows, regular) = job.await;
            let gone = rows.is_none();
            let shown = this.update(cx, |p, cx| {
                p.regular = regular;
                let count = rows.as_ref().map_or(0, Vec::len);
                p.add_values(count, cx);
                p.rows = rows.unwrap_or_else(|| {
                    let gone = tr("This item changed. Refresh Files and select it again.");
                    vec![Row {
                        section: GENERAL,
                        title: Column::Path.title(),
                        text: gone.into(),
                        path: None,
                    }]
                });
                cx.notify();
            });
            if gone || shown.is_err() {
                return;
            }
            let job =
                cx.background_spawn(
                    async move { process::cancelable(flag, || details::read(&target)) },
                );
            let note = async {
                // Most files are ready before anybody could read the note.
                async_io::Timer::after(Duration::from_millis(300)).await;
                let _ = this.update(cx, |p, cx| {
                    p.waiting = true;
                    cx.notify();
                });
                std::future::pending().await
            };
            let rows = futures_lite::future::or(job, note).await;
            let _ = this.update(cx, |p, cx| {
                p.waiting = false;
                p.add_values(rows.len(), cx);
                p.rows.extend(rows);
                cx.notify();
            });
        });
        Self {
            path,
            is_dir,
            regular: false,
            rows: Vec::new(),
            values: Vec::new(),
            waiting: false,
            work: None,
            working: None,
            focus: cx.focus_handle().tab_stop(true),
            result: cx.focus_handle().tab_stop(true),
            copied: None,
            scroll: ScrollHandle::new(),
            revealed: Rc::default(),
            _load: (load, cancel),
        }
    }

    fn add_values(&mut self, count: usize, cx: &mut Context<Self>) {
        let values = (0..count).map(|_| cx.focus_handle().tab_stop(true));
        self.values.extend(values);
    }

    fn calculate(&mut self, cx: &mut Context<Self>) {
        let work = Arc::new(if self.is_dir {
            Work::Total(Total::default())
        } else {
            Work::Checksum(Checksum::default())
        });
        self.work = Some(work.clone());
        self.copied = None;
        let cancel = CancelOnDrop::default();
        let flag = cancel.flag();
        let path = self.path.clone();
        let job = cx.background_spawn(async move {
            process::cancelable(flag, || work.run(&path));
        });
        let task = cx.spawn(async move |this, cx| {
            let mut job = job;
            loop {
                // Show how far it is.
                let pause = async {
                    async_io::Timer::after(Duration::from_millis(200)).await;
                    false
                };
                let done = futures_lite::future::or(
                    async {
                        (&mut job).await;
                        true
                    },
                    pause,
                )
                .await;
                let shown = this.update(cx, |p, cx| {
                    if done {
                        p.working = None;
                    }
                    cx.notify();
                });
                if done || shown.is_err() {
                    return;
                }
            }
        });
        self.working = Some((task, cancel));
        cx.notify();
    }
}

impl Properties {
    /// Scroll to the control that Tab reached.
    fn reveal(&self, place: usize, focus: &FocusHandle) -> impl IntoElement + use<> {
        let (focus, scroll) = (focus.clone(), self.scroll.clone());
        let revealed = self.revealed.clone();
        canvas(
            move |bounds, w, _| {
                if !focus.is_focused(w) {
                    if revealed.get() == Some(place) {
                        revealed.set(None);
                    }
                    return;
                }
                if revealed.replace(Some(place)) == Some(place) {
                    return;
                }
                let view = scroll.bounds();
                let hidden = if bounds.top() < view.top() {
                    view.top() - bounds.top()
                } else {
                    (view.bottom() - bounds.bottom()).min(px(0.))
                };
                if hidden != px(0.) {
                    scroll.set_offset(scroll.offset() + point(px(0.), hidden));
                    w.on_next_frame(|w, _| w.refresh());
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// A press copies the text.
    fn value(
        &self,
        place: usize,
        title: &'static str,
        text: String,
        path: Option<PathBuf>,
        focus: &FocusHandle,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let ui = Theme::get(cx).ui();
        let result = self.copied.filter(|(at, _)| *at == place);
        let action = result.map_or(tr("Copy"), |(_, result)| result);
        let copied = action == tr("Copied");
        let refused = result.is_some() && !copied;
        let label = format!("{action} · {}: {text}", tr(title));
        let button = crate::button::button(("value", place), label);
        first_stop(button, focus, cx)
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .gap_2()
            .rounded_sm()
            .hover(move |s| s.bg(rgb(ui.hover)))
            .tooltip(tip(action))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .child(self.reveal(place, focus))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(text.clone())
                    .when(refused, |s| {
                        s.child(div().text_color(rgb(ui.error)).child(action))
                    }),
            )
            .when(copied, |s| {
                s.child(crate::icon!("check", 14.).flex_none().mt(px(3.)))
            })
            .on_click(cx.listener(move |p, _, _, cx| {
                let text = match &path {
                    Some(path) => path.to_str().map(str::to_owned),
                    None => Some(text.clone()),
                };
                let result = if let Some(text) = text {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    tr("Copied")
                } else {
                    tr("Cannot copy a non-UTF-8 path.")
                };
                p.copied = Some((place, result));
                cx.notify();
            }))
    }
}

impl Render for Properties {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = Theme::get(cx).ui();
        let line = |title: &'static str| {
            div().flex().gap_3().child(
                div()
                    // Long titles wrap, so that a narrow window keeps room for the value.
                    .w(relative(0.32))
                    .flex_none()
                    .text_color(rgb(ui.muted))
                    .child(tr(title)),
            )
        };
        let mut rows = div().flex().flex_col().gap_1();
        let mut section = "";
        for (i, row) in self.rows.iter().enumerate() {
            if row.section != section {
                rows = rows.child(
                    div()
                        .when(!section.is_empty(), |title| title.mt_3())
                        .text_color(rgb(ui.muted))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr(row.section)),
                );
                section = row.section;
            }
            rows = rows.child(match self.values.get(i) {
                Some(focus) => line(row.title).child(self.value(
                    i,
                    row.title,
                    row.text.clone(),
                    row.path.clone(),
                    focus,
                    cx,
                )),
                None => line(row.title).child(div().flex_1().min_w_0().child(row.text.clone())),
            });
        }
        if self.waiting {
            rows = rows.child(div().mt_3().text_color(rgb(ui.muted)).child(tr("Loading…")));
        }
        if !(self.is_dir || self.regular) || self.rows.is_empty() {
            return rows;
        }
        let action = if self.working.is_some() {
            first_stop(super::button(ui, "Cancel", false), &self.focus, cx).on_click(cx.listener(
                |p, _, _, cx| {
                    p.working = None;
                    p.work = None;
                    cx.notify();
                },
            ))
        } else {
            first_stop(super::button(ui, "Calculate", false), &self.focus, cx)
                .on_click(cx.listener(|p, _, _, cx| p.calculate(cx)))
        };
        let title = if self.is_dir { "Total size" } else { CHECKSUM };
        let text = self.work.as_ref().map(|work| work.text());
        let text = match text {
            Some(text) if self.working.is_none() => self
                .value(RESULT, title, text, None, &self.result, cx)
                .into_any_element(),
            text => div().flex_1().min_w_0().children(text).into_any_element(),
        };
        let action = action.relative().child(self.reveal(BUTTON, &self.focus));
        rows.child(
            line(title)
                .mt_3()
                .items_center()
                .child(text)
                .child(action.flex_none()),
        )
    }
}

impl Views {
    pub(super) fn show_properties(
        &mut self,
        path: PathBuf,
        is_dir: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = if path.file_name().is_some() {
            filename(&path)
        } else {
            display_path(&path)
        };
        let view = cx.new(|cx| Properties::new(path, is_dir, cx));
        let scroll = view.read(cx).scroll.clone();
        Dialog::open(
            tr("Properties"),
            name,
            Prompt::View(view.into(), scroll),
            w,
            cx,
            |_, _, _, _| Ok(Outcome::Done),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_checksum_reads_the_whole_file_unless_it_is_canceled() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("a");
        fs::write(&path, "abc").unwrap();
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(checksum(&path).unwrap(), abc);
        fs::write(&path, vec![0; 3 * 1024 * 1024]).unwrap();
        let sum = Checksum::default();
        assert_eq!(sum.text(), "0 %");
        sum.add(&path).unwrap();
        assert_eq!(sum.text(), "100 %");
        let cancel = CancelOnDrop::default();
        cancel.cancel();
        assert!(process::cancelable(cancel.flag(), || checksum(&path)).is_err());
        assert!(checksum(&home.path().join("gone")).is_err());
        assert!(checksum(home.path()).is_err());
    }

    #[test]
    fn a_folder_adds_up_without_links_or_second_names() {
        let home = tempfile::tempdir().unwrap();
        let inner = home.path().join("inner");
        fs::create_dir(&inner).unwrap();
        fs::write(inner.join("a"), [0; 1000]).unwrap();
        fs::hard_link(inner.join("a"), home.path().join("b")).unwrap();
        crate::platform::files::symlink("/", home.path().join("root")).unwrap();
        let total = Total::default();
        total.add(home.path());
        assert_eq!(total.items.load(Relaxed), 4);
        // Links have the length of their target's path, on Windows none.
        let link = u64::from(cfg!(unix));
        assert_eq!(total.bytes.load(Relaxed), 1000 + link);
        assert!(read(&home.path().join("gone")).is_none());
        let rows = read(&inner.join("a")).unwrap();
        let text = |title| {
            rows.iter()
                .find(|row| row.title == title)
                .map(|row| &*row.text)
        };
        assert_eq!(text("Size"), Some("1000 B"));
        assert_eq!(text("Hard links"), Some("2"));
        let rows = read(&inner).unwrap();
        assert!(rows.iter().all(|row| row.title != "Hard links"));
    }
}
