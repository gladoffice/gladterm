//! Read and order the contents of folders for the chosen look. Sorting never
//! runs on the UI thread, and a plain list by name reads no metadata.
use super::super::{
    Entry, Views,
    columns::{self, Known},
    data::{self, git::status::Marks},
    facts::{Facts, Group},
    icons::Icons,
    look::{Column, Look, Mode, Order, Source},
    order::{self, Value},
    stats::{Count, Stat, Stats, count_all},
    thumbnails::Thumbnails,
};
use super::ignored::{Found, Ignored, Places, Rules};
use crate::{platform::process, theme::Preferences};
use gpui::{Context, Task, prelude::*};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Folders with their numbers of items. None could not be read.
type Items = Vec<(PathBuf, Option<u64>)>;

/// Sorted values from the contents of files, with the change time of each file.
type FactValues = HashMap<PathBuf, (SystemTime, Option<Value>)>;

/// One listed folder. The entries keep the order of their paths for lookups.
#[derive(Clone, Default)]
pub(in crate::views) struct Contents {
    pub entries: Arc<Vec<Arc<Entry>>>,
    stats: Option<Arc<Stats>>,
    /// Empty unless the pane hides these entries.
    pub(super) ignored: Ignored,
    pub(super) places: Places,
    /// Positions of the visible entries in display order.
    rows: Vec<u32>,
    /// None if the order is missing or outdated.
    pub(super) arranged: Option<Order>,
    /// One changed file must not read all others again.
    facts: Option<(Column, Arc<FactValues>)>,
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
    facts: Option<&'a FactValues>,
}

impl Contents {
    /// `partial` receives the folder as far as it is known while a slow disk is
    /// read. Returns the numbers of items that were counted for the order.
    pub fn load(
        path: &Path,
        look: &Look,
        old: Option<&Self>,
        mut partial: impl FnMut(Self),
    ) -> Result<(Self, Items, Found), String> {
        let order = first_order(look);
        let mut rules = (!look.ignored).then(Rules::quick);
        let bare = |entries: Vec<Arc<Entry>>, ignored: Ignored| {
            let mut contents = Self {
                entries: Arc::new(entries),
                ignored,
                ..Self::default()
            };
            contents.arrange(order, &Inputs::none());
            contents
        };
        let entries = data::list_directory(path, |entries| {
            let rules = rules.as_mut();
            let ignored = rules.map(|rules| rules.guess(path, entries));
            partial(bare(entries.to_vec(), ignored.unwrap_or_default()));
        })?;
        let found = rules.map(|mut rules| rules.find(path, &entries, old));
        let found = found.unwrap_or_default();
        let ignored = found.ignored.clone();
        if !look.needs_stats() {
            return Ok((bare(entries, ignored), Vec::new(), found));
        }
        let started = Instant::now();
        let mut waiting = true;
        let stats = Stats::read(&entries, || {
            if waiting && started.elapsed() > Duration::from_millis(150) {
                waiting = false;
                partial(bare(entries.clone(), ignored.clone()));
            }
        });
        let mut contents = Self {
            entries: Arc::new(entries),
            stats: stats.map(Arc::new),
            ignored,
            ..Self::default()
        };
        let (counts, all) = contents.count(order, &HashMap::new(), true);
        let items = known(&counts);
        contents.arrange(
            order,
            &Inputs {
                items: &items,
                ..Inputs::none()
            },
        );
        // The folders without a number are counted for the next order.
        contents.arranged = contents.arranged.filter(|_| all);
        Ok((contents, counts, found))
    }

    /// Count the folders only if the order depends on it. A `quick` count can
    /// miss some, and then returns false.
    fn count(&self, order: Order, fresh: &HashMap<PathBuf, u64>, quick: bool) -> (Items, bool) {
        if order.key != Column::Size {
            return (Vec::new(), true);
        }
        let folders: Vec<_> = (0..)
            .zip(self.entries.iter())
            .take_while(|(_, entry)| entry.is_dir)
            .filter(|(i, entry)| self.lists(*i, order) && !fresh.contains_key(&entry.path))
            .map(|(_, entry)| entry.path.clone())
            .collect();
        let wanted = folders.len();
        let counts = count_all(folders, order.hidden, order.ignored, quick);
        let all = counts.len() == wanted;
        (counts, all)
    }

    fn lists(&self, i: u32, order: Order) -> bool {
        order.ignored || self.ignored.binary_search(&i).is_err()
    }

    /// Whether an entry of this folder is known to be ignored.
    pub(super) fn ignores(&self, path: &Path) -> Option<bool> {
        let i = self.position(path)? as u32;
        Some(self.ignored.binary_search(&i).is_ok())
    }

    pub(super) fn hides(&self, path: &Path, order: Order) -> bool {
        let dot = !order.hidden && path.file_name().is_some_and(order::is_hidden);
        self.position(path)
            .is_some_and(|i| dot || !self.lists(i as u32, order))
    }

    fn arrange(&mut self, order: Order, inputs: &Inputs) {
        let stats = self.stats.as_deref();
        self.rows = order::arrange(&self.entries, order, |i| {
            let entry = &self.entries[i];
            if let Some(facts) = inputs.facts {
                return facts.get(&entry.path)?.1.clone();
            }
            Known {
                entry,
                stat: stats.map(|stats| (stats, i)),
                items: inputs.items.get(&entry.path).copied(),
                marks: inputs.marks.and_then(|marks| marks.get(&entry.path)),
            }
            .value(order.key)
        });
        let mut rows = std::mem::take(&mut self.rows);
        rows.retain(|&i| self.lists(i, order));
        self.rows = rows;
        self.arranged = Some(order);
    }

    /// Keep the order on the screen until a background task knows the new one.
    pub fn keep_order(&mut self, old: &Self, order: Order) {
        self.facts.clone_from(&old.facts);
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
    pub fn refresh(&mut self, folder: &Path, contents: &Contents) {
        self.known.retain(|path, count| {
            if path == folder || path.parent() == Some(folder) {
                count.fresh = false;
            }
            // Closed children have no listing but can still have cached counts.
            let child = path.ancestors().find(|p| p.parent() == Some(folder));
            child.is_none_or(|child| contents.has_folder(child))
        });
    }

    pub fn outdate_all(&mut self) {
        for count in self.known.values_mut() {
            count.fresh = false;
        }
    }

    pub fn extend(&mut self, counts: Items, dirs: &HashMap<PathBuf, super::Listing>) {
        self.known.extend(
            counts
                .into_iter()
                .filter(|(path, _)| {
                    path.parent()
                        .and_then(|p| dirs.get(p))
                        .is_some_and(|dir| dir.contents.has_folder(path))
                })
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
            let Ok(save) = this.update(cx, |v, cx| {
                let look = v.look.clone();
                super::super::preferences::change(cx, move |prefs| prefs.files = look)
            }) else {
                return;
            };
            if let Err(error) = save.await {
                let _ = this.update(cx, |v, cx| {
                    v.notice = Some(error);
                    cx.notify();
                });
            }
        }));
        self.apply_look(&old, cx);
    }

    fn apply_look(&mut self, old: &Look, cx: &mut Context<Self>) {
        cx.notify();
        if (old.hidden, old.ignored) != (self.look.hidden, self.look.ignored) {
            self.counts.outdate_all();
        }
        if old.ignored != self.look.ignored {
            self.ignored_switched(cx);
        }
        self.sync_watches(cx);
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
        if old.sort != self.look.sort {
            for dir in self.dirs.values_mut() {
                dir.contents.facts = None;
            }
        }
        if old.icon_size != self.look.icon_size || old.mode != self.look.mode {
            Icons::forget(old.icon_size, cx);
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
        // A scan knows the other orders itself. It must not delay these, because
        // a busy folder is scanned again and again.
        let separate = first_order(&self.look) != order;
        let bare = !self.look.needs_stats();
        let folders: Vec<_> = self
            .dirs
            .iter()
            .filter(|(_, dir)| {
                let ready = separate && (bare || dir.contents.stats.is_some());
                dir.complete
                    && (dir.task.is_none() || ready)
                    && dir.contents.arranged != Some(order)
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
                if let Source::Facts(groups) = order.key.source() {
                    let mut facts = match contents.facts.take() {
                        Some((key, facts)) if key == order.key => facts,
                        _ => Default::default(),
                    };
                    let missing = contents.without_facts(&facts);
                    let mut values = vec![None; missing.len()];
                    for &group in groups.iter().filter(|_| !missing.is_empty()) {
                        let files = contents.files(&missing, group);
                        let Ok(loaded) = this.update(cx, |_, cx| Facts::all(files, group, cx))
                        else {
                            return;
                        };
                        for (slot, value) in values.iter_mut().zip(loaded.await) {
                            let value = value.and_then(|f| columns::fact_value(order.key, &f));
                            *slot = slot.take().or(value);
                        }
                    }
                    if !missing.is_empty() {
                        let new = missing.iter().zip(values).map(|(&i, value)| {
                            let path = contents.entries[i].path.clone();
                            (path, (contents.changed(i), value))
                        });
                        Arc::make_mut(&mut facts).extend(new);
                    }
                    contents.facts = Some((order.key, facts));
                }
                let flag = cancel.flag();
                let (marks, mut items) = (marks.clone(), items.clone());
                let job = cx.background_spawn(async move {
                    process::cancelable(flag, || {
                        let (counts, _) = contents.count(order, &items, false);
                        items.extend(known(&counts));
                        contents.forget_removed();
                        let facts = contents.facts.clone();
                        contents.arrange(
                            order,
                            &Inputs {
                                items: &items,
                                marks: marks.as_ref(),
                                facts: facts.as_ref().map(|(_, facts)| &**facts),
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
                    v.counts.extend(counts, &v.dirs);
                    if let Some(dir) = v.dirs.get_mut(&path) {
                        dir.contents.take_order(contents, order);
                    }
                }
                v.rebuild_tree();
                cx.notify();
                v.arrange_folders(cx);
                v.finish_reveal();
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
        let (hidden, ignored) = (self.look.hidden, self.look.ignored);
        let cancel = process::CancelOnDrop::default();
        let flag = cancel.flag();
        let job = cx.background_spawn(async move {
            process::cancelable(flag, || count_all(wanted, hidden, ignored, false))
        });
        self.counts.task = Some(cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            let counts = job.await;
            let _ = this.update(cx, |v, cx| {
                v.counts.task = None;
                if (v.look.hidden, v.look.ignored) == (hidden, ignored) {
                    v.counts.extend(counts, &v.dirs);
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

    fn stat(&self, i: usize) -> Option<&Stat> {
        self.stats.as_ref()?.rows[i].as_ref()
    }

    fn changed(&self, i: usize) -> SystemTime {
        self.stat(i).map_or(UNIX_EPOCH, |stat| stat.changed)
    }

    /// The files that are new or have changed since their facts were read.
    fn without_facts(&self, facts: &FactValues) -> Vec<usize> {
        let current = |&i: &usize| {
            let known = facts.get(&self.entries[i].path);
            known.is_some_and(|(time, _)| *time == self.changed(i))
        };
        self.regular_files().filter(|i| !current(i)).collect()
    }

    fn files(&self, files: &[usize], group: Group) -> Vec<(PathBuf, SystemTime)> {
        files
            .iter()
            .map(|&i| {
                let time = self
                    .stat(i)
                    .map_or(UNIX_EPOCH, |stat| fact_time(stat, group));
                (self.entries[i].path.clone(), time)
            })
            .collect()
    }

    fn forget_removed(&mut self) {
        if let Some((_, facts)) = &mut self.facts
            && facts.len() > self.entries.len()
        {
            let entries = &self.entries;
            let files: HashSet<_> = entries.iter().map(|entry| entry.path.as_path()).collect();
            Arc::make_mut(facts).retain(|path, _| files.contains(path.as_path()));
        }
    }

    /// Use a finished order even if files changed in the meantime. Waiting for
    /// a quiet moment could take forever. An outdated order is sorted again.
    fn take_order(&mut self, sorted: Self, order: Order) {
        if !Arc::ptr_eq(&self.entries, &sorted.entries) {
            return self.keep_order(&sorted, order);
        }
        let current = match (&self.stats, &sorted.stats) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        self.rows = sorted.rows;
        self.facts = sorted.facts;
        self.arranged = sorted.arranged.filter(|_| current);
    }
}

/// Tags can change without the contents of a file.
pub(in crate::views) fn fact_time(stat: &Stat, group: Group) -> SystemTime {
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
    fn removed_folders_lose_counts_even_when_a_count_arrives_late() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        let child = root.join("child");
        let nested = child.join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        let listing = |path: &Path| super::super::Listing {
            contents: Contents::load(path, &Look::default(), None, |_| ())
                .unwrap()
                .0,
            ..Default::default()
        };
        let mut dirs = HashMap::from([
            (root.to_owned(), listing(root)),
            (child.clone(), listing(&child)),
        ]);
        let mut counts = Counts::default();
        let items = vec![(child.clone(), Some(1)), (nested, Some(0))];
        counts.extend(items.clone(), &dirs);
        assert_eq!(counts.fresh().len(), 2);
        dirs.remove(&child);
        std::fs::rename(&child, root.join("renamed")).unwrap();
        dirs.insert(root.to_owned(), listing(root));
        counts.refresh(root, &dirs[root].contents);
        counts.extend(items, &dirs);
        assert!(counts.known.is_empty());
    }

    #[test]
    fn a_refresh_keeps_the_order_until_the_new_one_is_known() {
        let dir = tempfile::tempdir().unwrap();
        let look = Look {
            sort: Column::Git,
            ..Look::default()
        };
        let load = || Contents::load(dir.path(), &look, None, |_| ()).unwrap().0;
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

    #[test]
    fn a_file_that_keeps_changing_does_not_undo_a_sort() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a", "b", "c"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        let look = Look {
            sort: Column::WordCount,
            ..Look::default()
        };
        let order = look.order();
        let mut shown = Contents::load(dir.path(), &look, None, |_| ()).unwrap().0;
        let mut sorted = shown.clone();
        let words = [3, 1, 2].map(Value::Number);
        let facts = std::iter::zip(sorted.entries.iter().enumerate(), words)
            .map(|((i, entry), n)| (entry.path.clone(), (sorted.changed(i), Some(n))))
            .collect::<FactValues>();
        let inputs = Inputs {
            facts: Some(&facts),
            ..Inputs::none()
        };
        sorted.arrange(order, &inputs);
        sorted.facts = Some((order.key, Arc::new(facts.clone())));

        // One file changed while the others were read.
        let entry = shown.entries[1].clone();
        std::fs::write(&entry.path, "new").unwrap();
        let mut new = Stats::read(std::slice::from_ref(&entry), || ()).unwrap();
        new.rows[0].as_mut().unwrap().changed += Duration::from_secs(1);
        Arc::make_mut(shown.stats.as_mut().unwrap()).replace(1, new);
        shown.take_order(sorted.clone(), order);
        assert_eq!(shown.rows, [1, 2, 0]);
        assert_eq!(shown.arranged, None);
        assert_eq!(shown.without_facts(&facts), [1]);

        // A new listing takes over the order and the facts.
        let mut listed = Contents::load(dir.path(), &look, None, |_| ()).unwrap().0;
        listed.take_order(sorted, order);
        assert_eq!(listed.rows, [1, 2, 0]);
        assert!(listed.facts.is_some());
    }
}
