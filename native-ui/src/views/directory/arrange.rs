//! Read and order the contents of folders for the chosen look. Sorting never
//! runs on the UI thread, and a plain list by name reads no metadata.
use super::super::{
    Entry, Views,
    columns::{self, Known},
    data::{self, git::status::Marks},
    facts::{Facts, Group},
    look::{Column, Look, Mode, Order, Source},
    msg,
    order::{self, Value},
    stats::{Count, Stat, Stats, count_items},
    thumbnails::Thumbnails,
};
use crate::{platform::process, theme::Preferences};
use gpui::{Context, Task, prelude::*};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

/// Folders with their numbers of items. None could not be read.
type Items = Vec<(PathBuf, Option<u64>)>;

/// One listed folder. The entries keep the order of their paths for lookups.
#[derive(Clone, Default)]
pub(in crate::views) struct Contents {
    pub entries: Arc<Vec<Arc<Entry>>>,
    stats: Option<Arc<Stats>>,
    /// Positions of the visible entries in display order.
    rows: Vec<u32>,
    /// None if the order is missing or outdated.
    arranged: Option<Order>,
}

/// Sorted by a value that a scan does not know, a folder starts with its names.
fn first_order(look: &Look) -> Order {
    let mut order = look.order();
    if matches!(order.key.source(), Source::Git | Source::Facts(_)) {
        order.key = Column::Name;
    }
    order
}

struct Inputs<'a> {
    items: &'a HashMap<PathBuf, u64>,
    marks: Option<&'a HashMap<PathBuf, Marks>>,
    facts: Option<Vec<Option<Value>>>,
}

impl Contents {
    /// `partial` receives the folder as far as it is known while a slow disk is
    /// read. Returns the numbers of items that were counted for the order.
    pub fn load(
        path: &Path,
        look: &Look,
        mut partial: impl FnMut(Self),
    ) -> Result<(Self, Items), String> {
        let order = first_order(look);
        let bare = |entries: Vec<Arc<Entry>>| {
            let mut contents = Self {
                entries: Arc::new(entries),
                ..Self::default()
            };
            contents.arrange(order, &Inputs::none());
            contents
        };
        let entries = data::list_directory(path, |entries| partial(bare(entries.to_vec())))?;
        if !look.needs_stats() {
            return Ok((bare(entries), Vec::new()));
        }
        let started = Instant::now();
        let mut waiting = true;
        let stats = Stats::read(&entries, || {
            if waiting && started.elapsed() > Duration::from_millis(150) {
                waiting = false;
                partial(bare(entries.clone()));
            }
        });
        let mut contents = Self {
            entries: Arc::new(entries),
            stats: stats.map(Arc::new),
            ..Self::default()
        };
        let counts = contents.count(order, &HashMap::new());
        let items = known(&counts);
        contents.arrange(
            order,
            &Inputs {
                items: &items,
                ..Inputs::none()
            },
        );
        Ok((contents, counts))
    }

    /// Count the folders only if the order depends on it.
    fn count(&self, order: Order, fresh: &HashMap<PathBuf, u64>) -> Items {
        if order.key != Column::Size {
            return Vec::new();
        }
        self.entries
            .iter()
            .take_while(|entry| entry.is_dir && !process::load_canceled())
            .filter(|entry| !fresh.contains_key(&entry.path))
            .map(|entry| (entry.path.clone(), count_items(&entry.path, order.hidden)))
            .collect()
    }

    fn arrange(&mut self, order: Order, inputs: &Inputs) {
        let stats = self.stats.as_deref();
        self.rows = order::arrange(&self.entries, order, |i| {
            if let Some(facts) = &inputs.facts {
                return facts[i].clone();
            }
            let entry = &self.entries[i];
            Known {
                entry,
                stat: stats.map(|stats| (stats, i)),
                items: inputs.items.get(&entry.path).copied(),
                marks: inputs.marks.and_then(|marks| marks.get(&entry.path)),
            }
            .value(order.key)
        });
        self.arranged = Some(order);
    }

    /// Keep the order on the screen until a background task knows the new one.
    pub fn keep_order(&mut self, old: &Self, order: Order) {
        if self.arranged == Some(order) {
            return;
        }
        let places: HashMap<_, _> = old
            .shown()
            .enumerate()
            .map(|(i, entry)| (entry.path.as_path(), i))
            .collect();
        let entries = &self.entries;
        self.rows.sort_by_key(|&i| {
            let path = entries[i as usize].path.as_path();
            places.get(path).copied().unwrap_or(usize::MAX)
        });
    }

    pub fn shown(&self) -> impl Iterator<Item = &Arc<Entry>> {
        self.rows.iter().map(|&i| &self.entries[i as usize])
    }

    pub fn position(&self, path: &Path) -> Option<usize> {
        let folders = self.entries.partition_point(|entry| entry.is_dir);
        [
            (0, &self.entries[..folders]),
            (folders, &self.entries[folders..]),
        ]
        .into_iter()
        .find_map(|(start, part)| {
            let found = part.binary_search_by(|entry| entry.path.as_path().cmp(path));
            found.ok().map(|i| start + i)
        })
    }

    pub fn has_folder(&self, path: &Path) -> bool {
        self.position(path).is_some_and(|i| self.entries[i].is_dir)
    }
}

impl Inputs<'_> {
    fn none() -> Self {
        static EMPTY: std::sync::LazyLock<HashMap<PathBuf, u64>> =
            std::sync::LazyLock::new(HashMap::new);
        Self {
            items: &EMPTY,
            marks: None,
            facts: None,
        }
    }
}

fn known(counts: &[(PathBuf, Option<u64>)]) -> HashMap<PathBuf, u64> {
    counts
        .iter()
        .filter_map(|(path, items)| Some((path.clone(), (*items)?)))
        .collect()
}

/// The numbers of items in folders, loaded for rows on the screen.
#[derive(Default)]
pub(in crate::views) struct Counts {
    known: HashMap<PathBuf, Count>,
    wanted: Vec<PathBuf>,
    task: Option<Task<()>>,
}

impl Counts {
    /// The folder or its entries changed. Keep the old numbers on the screen
    /// until the new ones are known.
    pub fn outdate(&mut self, folder: &Path) {
        for (path, count) in &mut self.known {
            if path == folder || path.parent() == Some(folder) {
                count.fresh = false;
            }
        }
    }

    pub fn extend(&mut self, counts: Items) {
        self.known.extend(
            counts
                .into_iter()
                .map(|(path, items)| (path, Count { items, fresh: true })),
        );
    }

    fn fresh(&self) -> HashMap<PathBuf, u64> {
        let fresh = self.known.iter().filter(|(_, count)| count.fresh);
        fresh
            .filter_map(|(path, count)| Some((path.clone(), count.items?)))
            .collect()
    }
}

impl Views {
    /// Change how this pane shows its folder and remember it for new panes.
    pub(in crate::views) fn change_look(
        &mut self,
        change: impl FnOnce(&mut Look),
        cx: &mut Context<Self>,
    ) {
        let old = self.look.clone();
        change(&mut self.look);
        if self.look == old {
            return;
        }
        let mut prefs = cx.global::<Preferences>().clone();
        prefs.files = self.look.clone();
        cx.set_global(prefs);
        self.saving = Some(cx.spawn(async move |this, cx| {
            // One write is enough while a column or the icons change their size.
            async_io::Timer::after(Duration::from_millis(400)).await;
            let Ok(look) = this.update(cx, |v, _| v.look.clone()) else {
                return;
            };
            let saved = cx
                .background_spawn(async move {
                    // Another window may have saved different settings.
                    let mut disk = Preferences::load()?;
                    disk.files = look;
                    disk.save()
                })
                .await;
            if let Err(e) = saved {
                let _ = this.update(cx, |v, cx| {
                    v.notice = Some(msg(
                        "Check write access to gladterm/settings.json. {}",
                        &[&e],
                    ));
                    cx.notify();
                });
            }
        }));
        self.apply_look(&old, cx);
    }

    fn apply_look(&mut self, old: &Look, cx: &mut Context<Self>) {
        cx.notify();
        if old.hidden != self.look.hidden {
            for count in self.counts.known.values_mut() {
                count.fresh = false;
            }
        }
        if self.look.needs_stats() {
            let bare: Vec<_> = self
                .dirs
                .iter()
                .filter(|(_, dir)| dir.contents.stats.is_none())
                .map(|(path, _)| path.clone())
                .collect();
            for path in bare {
                self.scan(path, cx);
            }
        } else {
            for dir in self.dirs.values_mut() {
                dir.contents.stats = None;
            }
        }
        if old.mode != self.look.mode {
            if self.look.mode != Mode::Icons {
                Thumbnails::close(cx);
            }
            self.tree_scroll = Default::default();
            self.rebuild_tree();
            self.show_selection();
        }
        let facts = |look: &Look| {
            let shown = look.columns.iter().map(|(c, _)| *c);
            look.mode == Mode::Details
                && shown
                    .chain([look.sort])
                    .any(|c| matches!(c.source(), Source::Facts(_)))
        };
        if facts(old) && !facts(&self.look) {
            Facts::close(cx);
        }
        self.arrange_folders(cx);
    }

    /// Order every folder again whose rows do not follow the current look.
    pub(in crate::views) fn arrange_folders(&mut self, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        let order = self.look.order();
        if matches!(&self.sorting, Some((running, _)) if *running == order) {
            return;
        }
        let folders: Vec<_> = self
            .dirs
            .iter()
            .filter(|(_, dir)| {
                dir.complete && dir.task.is_none() && dir.contents.arranged != Some(order)
            })
            .map(|(path, dir)| (path.clone(), dir.contents.clone()))
            .collect();
        if folders.is_empty() {
            self.sorting = None;
            return;
        }
        let marks = (order.key == Column::Git).then(|| self.file_status.snapshot.paths.clone());
        let items = if order.key == Column::Size {
            self.counts.fresh()
        } else {
            HashMap::new()
        };
        let cancel = process::CancelOnDrop::default();
        let task = cx.spawn(async move |this, cx| {
            let mut results = Vec::new();
            for (path, mut contents) in folders {
                let mut facts = None;
                if let Source::Facts(groups) = order.key.source() {
                    facts = Some(vec![None; contents.entries.len()]);
                    for &group in groups {
                        let files = contents.files(group);
                        let Ok(loaded) = this.update(cx, |_, cx| Facts::all(files, group, cx))
                        else {
                            return;
                        };
                        let loaded = loaded.await;
                        let files = contents.regular_files();
                        for (i, value) in files.zip(loaded) {
                            let value = value.and_then(|f| columns::fact_value(order.key, &f));
                            let slot = &mut facts.as_mut().unwrap()[i];
                            *slot = slot.take().or(value);
                        }
                    }
                }
                let flag = cancel.flag();
                let (marks, mut items) = (marks.clone(), items.clone());
                let job = cx.background_spawn(async move {
                    process::cancelable(flag, || {
                        let counts = contents.count(order, &items);
                        items.extend(known(&counts));
                        contents.arrange(
                            order,
                            &Inputs {
                                items: &items,
                                marks: marks.as_ref(),
                                facts,
                            },
                        );
                        (path, contents, counts)
                    })
                });
                results.push(job.await);
            }
            let _ = this.update(cx, |v, cx| {
                v.sorting = None;
                for (path, contents, counts) in results {
                    v.counts.extend(counts);
                    // A newer listing has its own order.
                    if let Some(dir) = v.dirs.get_mut(&path)
                        && dir.contents.same_source(&contents)
                    {
                        dir.contents = contents;
                    }
                }
                v.rebuild_tree();
                cx.notify();
                v.arrange_folders(cx);
            });
        });
        self.sorting = Some((order, task));
    }

    pub(super) fn git_sorted(&mut self, cx: &mut Context<Self>) {
        if self.look.sort == Column::Git {
            for dir in self.dirs.values_mut() {
                dir.contents.arranged = None;
            }
            self.sorting = None;
            self.arrange_folders(cx);
        }
    }

    /// Read the changed files again, without listing their folders.
    pub(super) fn refresh_stats(&mut self, changed: &HashSet<PathBuf>, cx: &mut Context<Self>) {
        let entries: Vec<_> = changed
            .iter()
            .filter_map(|path| {
                let contents = &self.dirs.get(path.parent()?)?.contents;
                contents.stats.as_ref()?;
                Some(contents.entries[contents.position(path)?].clone())
            })
            .collect();
        if entries.is_empty() {
            return;
        }
        let job = cx.background_spawn(async move {
            entries
                .into_iter()
                .filter_map(|entry| {
                    let stats = Stats::read(std::slice::from_ref(&entry), || ())?;
                    Some((entry, stats))
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let rows = job.await;
            let _ = this.update(cx, |v, cx| {
                let sorted = matches!(v.look.sort.source(), Source::Stat | Source::Facts(_));
                for (entry, new) in rows {
                    let Some(dir) = entry.path.parent().and_then(|p| v.dirs.get_mut(p)) else {
                        continue;
                    };
                    let Some(i) = dir.contents.position(&entry.path) else {
                        continue;
                    };
                    let Some(stats) = &mut dir.contents.stats else {
                        continue;
                    };
                    Arc::make_mut(stats).replace(i, new);
                    if sorted {
                        dir.contents.arranged = None;
                    }
                }
                v.arrange_folders(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::views) fn known<'a>(&'a self, entry: &'a Entry) -> Known<'a> {
        let contents = entry
            .path
            .parent()
            .and_then(|folder| Some(&self.dirs.get(folder)?.contents));
        Known {
            entry,
            stat: contents.and_then(|c| Some((c.stats.as_deref()?, c.position(&entry.path)?))),
            items: self.counts.known.get(&entry.path).and_then(|c| c.items),
            marks: self.file_status.snapshot.paths.get(&entry.path),
        }
    }

    /// Remember a visible folder without a current number of items.
    pub(in crate::views) fn want_count(&mut self, folder: &Path) {
        if !self.counts.known.get(folder).is_some_and(|c| c.fresh) {
            self.counts.wanted.push(folder.to_owned());
        }
    }

    /// Count what the last frame showed. The next frame asks for the rest.
    pub(in crate::views) fn load_counts(&mut self, cx: &mut Context<Self>) {
        let wanted = std::mem::take(&mut self.counts.wanted);
        if wanted.is_empty() || self.counts.task.is_some() {
            return;
        }
        let hidden = self.look.hidden;
        let cancel = process::CancelOnDrop::default();
        let flag = cancel.flag();
        let job = cx.background_spawn(async move {
            process::cancelable(flag, || {
                wanted
                    .into_iter()
                    .map(|path| {
                        let items = count_items(&path, hidden);
                        (path, items)
                    })
                    .collect::<Vec<_>>()
            })
        });
        self.counts.task = Some(cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            let counts = job.await;
            let _ = this.update(cx, |v, cx| {
                v.counts.task = None;
                if v.look.hidden == hidden {
                    v.counts.extend(counts);
                }
                cx.notify();
            });
        }));
    }
}

impl Contents {
    fn regular_files(&self) -> impl Iterator<Item = usize> + use<> {
        let entries = self.entries.clone();
        (0..entries.len()).filter(move |&i| !entries[i].is_dir && !entries[i].link)
    }

    fn files(&self, group: Group) -> Vec<(PathBuf, std::time::SystemTime)> {
        self.regular_files()
            .map(|i| {
                let stat = self.stats.as_ref().and_then(|s| s.rows[i].as_ref());
                let time = stat.map_or(std::time::UNIX_EPOCH, |stat| fact_time(stat, group));
                (self.entries[i].path.clone(), time)
            })
            .collect()
    }

    fn same_source(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.entries, &other.entries)
            && match (&self.stats, &other.stats) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (a, b) => a.is_none() && b.is_none(),
            }
    }
}

/// Tags can change without the contents of a file.
pub(in crate::views) fn fact_time(stat: &Stat, group: Group) -> std::time::SystemTime {
    if group == Group::Attributes {
        stat.changed
    } else {
        stat.modified
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refresh_keeps_the_order_until_the_new_one_is_known() {
        let dir = tempfile::tempdir().unwrap();
        let look = Look {
            sort: Column::Git,
            ..Look::default()
        };
        let load = || Contents::load(dir.path(), &look, |_| ()).unwrap().0;
        for name in ["a", "b", "c"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        let mut old = load();
        old.rows = vec![2, 0, 1];
        std::fs::remove_file(dir.path().join("a")).unwrap();
        std::fs::write(dir.path().join("aa"), "").unwrap();
        let mut new = load();
        new.keep_order(&old, look.order());
        let names: Vec<_> = new.shown().map(|e| e.path.file_name().unwrap()).collect();
        assert_eq!(names, ["c", "b", "aa"]);
    }
}
