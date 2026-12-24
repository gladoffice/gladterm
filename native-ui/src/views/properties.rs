//! What is known about one entry, in a dialog. Only a click reads a whole folder.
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
        files::{Inspect, MetadataExt},
        process::{self, CancelOnDrop},
    },
    tabs::dialog::{Dialog, Outcome, Prompt},
    theme::Theme,
};
use gpui::{Context, FocusHandle, Render, Task, Window, div, prelude::*, px, rgb};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};

const ROWS: [Column; 11] = [
    Column::Type,
    Column::Path,
    Column::LinkDestination,
    Column::Size,
    Column::SizeOnDisk,
    Column::Modified,
    Column::Created,
    Column::Accessed,
    Column::Permissions,
    Column::Owner,
    Column::UserGroup,
];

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
    rows: Vec<(Column, String)>,
    total: Option<Arc<Total>>,
    adding: Option<(Task<()>, CancelOnDrop)>,
    /// The button that Tab reaches.
    focus: FocusHandle,
    _load: Task<()>,
}

/// None if the entry is gone.
pub(super) fn read(path: &Path) -> Option<Vec<(Column, String)>> {
    let entry = Arc::new(Entry::read(path).ok()?);
    let stats = Stats::read(std::slice::from_ref(&entry), || ())?;
    let known = Known {
        entry: &entry,
        stat: Some((&stats, 0)),
        items: entry.is_dir.then(|| count_items(path, true)).flatten(),
        marks: None,
    };
    let shown = ROWS.into_iter().filter(|column| column.exists());
    let rows = shown.filter_map(|column| {
        let text = match column {
            Column::Path => Some(display_path(path)),
            Column::Size if !entry.is_dir => known.row()?.details.bytes.map(columns::exact_size),
            Column::SizeOnDisk if entry.is_dir => None,
            Column::SizeOnDisk => known.row().map(|row| byte_size(row.on_disk)),
            _ => known.text(column),
        };
        Some((column, text?))
    });
    Some(rows.collect())
}

/// The contents of a folder as in the dialog.
pub(super) fn total(folder: &Path) -> String {
    let total = Total::default();
    total.add(folder);
    total.text()
}

impl Properties {
    fn new(path: PathBuf, is_dir: bool, cx: &mut Context<Self>) -> Self {
        let target = path.clone();
        let job = cx.background_spawn(async move { read(&target) });
        let load = cx.spawn(async move |this, cx| {
            let rows = job.await;
            let _ = this.update(cx, |p, cx| {
                p.rows = rows.unwrap_or_else(|| {
                    let gone = tr("This item changed. Refresh Files and select it again.");
                    vec![(Column::Path, gone.into())]
                });
                cx.notify();
            });
        });
        Self {
            path,
            is_dir,
            rows: Vec::new(),
            total: None,
            adding: None,
            focus: cx.focus_handle().tab_stop(true),
            _load: load,
        }
    }

    fn add_up(&mut self, cx: &mut Context<Self>) {
        let total = Arc::new(Total::default());
        self.total = Some(total.clone());
        let cancel = CancelOnDrop::default();
        let flag = cancel.flag();
        let folder = self.path.clone();
        let job = cx.background_spawn(async move {
            process::cancelable(flag, || total.add(&folder));
        });
        let task = cx.spawn(async move |this, cx| {
            let mut job = job;
            loop {
                // Show the sum while it grows.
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
                        p.adding = None;
                    }
                    cx.notify();
                });
                if done || shown.is_err() {
                    return;
                }
            }
        });
        self.adding = Some((task, cancel));
        cx.notify();
    }
}

impl Render for Properties {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = Theme::get(cx).ui();
        let line = |title: &'static str| {
            div().flex().gap_3().child(
                div()
                    .w(px(130.))
                    .flex_none()
                    .text_color(rgb(ui.muted))
                    .child(tr(title)),
            )
        };
        let mut rows = div().flex().flex_col().gap_1();
        for (column, text) in &self.rows {
            rows = rows
                .child(line(column.title()).child(div().flex_1().min_w_0().child(text.clone())));
        }
        if !self.is_dir || self.rows.is_empty() {
            return rows;
        }
        let action = if self.adding.is_some() {
            first_stop(super::button(ui, "Cancel", false), &self.focus, cx).on_click(cx.listener(
                |p, _, _, cx| {
                    p.adding = None;
                    p.total = None;
                    cx.notify();
                },
            ))
        } else {
            first_stop(super::button(ui, "Calculate", false), &self.focus, cx)
                .on_click(cx.listener(|p, _, _, cx| p.add_up(cx)))
        };
        let text = self.total.as_ref().map(|total| total.text());
        rows.child(
            line("Total size")
                .items_center()
                .child(div().flex_1().min_w_0().children(text))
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
        Dialog::open(
            tr("Properties"),
            name,
            Prompt::View(view.into()),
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
        assert!(rows.iter().any(|(_, text)| text.contains("1000 B")));
    }
}
