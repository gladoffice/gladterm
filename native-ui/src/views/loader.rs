//! Read what visible files contain, or all files of a folder, off the UI
//! thread. Few jobs run at a time and the results stay below a size limit.
//! Thumbnails and facts share this.
use crate::platform::process::{CancelOnDrop, cancelable, trim_heap};
use futures_channel::oneshot;
use gpui::{App, AppContext, Context, EntityId, Global, Priority, Subscription, Task};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    hash::Hash,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, SystemTime},
};

const JOBS: usize = 2;
/// Let a program finish writing a file before reading it.
const QUIET: Duration = Duration::from_secs(2);
/// Decoded photos leave large free buffers. Return them after the last job.
const TRIM: Duration = Duration::from_secs(1);

/// Everything that affects a result, including the version of the file.
pub(super) trait Key: Clone + Eq + Hash + Send + 'static {
    type Item: Send + Sync + 'static;
    /// Free results that no view shows above this size, and any above twice
    /// the size.
    const LIMIT: usize;

    /// Decide from the name alone whether to look into the file.
    fn possible(&self) -> bool;
    /// When the file changed, unless reading it is too cheap to wait.
    fn changed(&self) -> Option<SystemTime>;
    fn load(&self) -> Option<Self::Item>;
    fn bytes(item: &Self::Item) -> usize;
    fn release(_item: Arc<Self::Item>, _cx: &mut App) {}
}

#[derive(Debug)]
pub(crate) enum State<T> {
    Loading,
    Ready(Arc<T>),
    /// There is nothing to show for this file.
    None,
}

type Value<K> = Option<Arc<<K as Key>::Item>>;

struct Entry<K: Key> {
    value: Value<K>,
    bytes: usize,
    used: u64,
}

struct View<K> {
    /// What the view asked for the last time it was drawn.
    wanted: Vec<K>,
    round: u64,
    drawing: bool,
    _release: Option<Subscription>,
}

impl<K> View<K> {
    /// Forget the last redraw with the first request of a new one.
    fn begin(&mut self, round: &mut u64) -> bool {
        let first = !self.drawing;
        if first {
            *round += 1;
            self.wanted.clear();
            self.round = *round;
            self.drawing = true;
        }
        first
    }
}

/// All files of a folder. Dropping the receiver cancels it.
struct Batch<K: Key> {
    queue: VecDeque<K>,
    missing: HashSet<K>,
    values: HashMap<K, Value<K>>,
    done: oneshot::Sender<HashMap<K, Value<K>>>,
}

struct Loader<K: Key> {
    entries: HashMap<K, Entry<K>>,
    views: HashMap<EntityId, View<K>>,
    batches: Vec<Batch<K>>,
    running: HashSet<K>,
    bytes: usize,
    round: u64,
    waiting: bool,
    /// Something was loaded or freed since the memory was last returned.
    untrimmed: bool,
    cancel: CancelOnDrop,
}

impl<K: Key> Global for Loader<K> {}

impl<K: Key> Default for Loader<K> {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            views: HashMap::new(),
            batches: Vec::new(),
            running: HashSet::new(),
            bytes: 0,
            round: 0,
            waiting: false,
            untrimmed: false,
            cancel: CancelOnDrop::default(),
        }
    }
}

impl<K: Key> Loader<K> {
    /// The state and whether this is the first request of a redraw. A redraw
    /// replaces what the view asked for before, so scrolling drops old work.
    fn want(&mut self, id: EntityId, key: K) -> (State<K::Item>, bool) {
        let view = self.views.entry(id).or_insert_with(|| View {
            wanted: Vec::new(),
            round: 0,
            drawing: false,
            _release: None,
        });
        let first = view.begin(&mut self.round);
        let state = match self.entries.get_mut(&key) {
            Some(entry) => {
                entry.used = self.round;
                entry.value.clone().map_or(State::None, State::Ready)
            }
            None => State::Loading,
        };
        view.wanted.push(key);
        (state, first)
    }

    /// Visible files come first, those of the last drawn view before others.
    fn next(&mut self) -> Option<K> {
        if self.running.len() >= JOBS {
            return None;
        }
        let mut views: Vec<_> = self.views.values().collect();
        views.sort_unstable_by_key(|view| std::cmp::Reverse(view.round));
        let missing = |key: &&K| !self.entries.contains_key(*key) && !self.running.contains(*key);
        let visible = views
            .into_iter()
            .flat_map(|view| &view.wanted)
            .filter(missing)
            .find(|key| settled(*key))
            .cloned();
        let key = visible.or_else(|| {
            self.batches.retain(|batch| !batch.done.is_canceled());
            self.batches.iter_mut().find_map(|batch| {
                std::iter::from_fn(|| batch.queue.pop_front())
                    .find(|key| batch.missing.contains(key) && !self.running.contains(key))
            })
        })?;
        self.running.insert(key.clone());
        Some(key)
    }

    /// Whether a visible file has to wait because it is still changing.
    fn unsettled(&self) -> bool {
        self.views
            .values()
            .flat_map(|view| &view.wanted)
            .any(|key| !self.entries.contains_key(key) && !settled(key))
    }

    /// Store a result, or nothing if the job was canceled. Return the views
    /// that show it and the items to release.
    fn finish(&mut self, key: K, value: Option<Value<K>>) -> (Vec<EntityId>, Vec<Arc<K::Item>>) {
        self.running.remove(&key);
        self.untrimmed = true;
        let Some(value) = value else {
            // A folder may have asked for the file after the job was canceled.
            for batch in &mut self.batches {
                if batch.missing.contains(&key) {
                    batch.queue.push_back(key.clone());
                }
            }
            return Default::default();
        };
        for batch in &mut self.batches {
            if batch.missing.remove(&key) {
                batch.values.insert(key.clone(), value.clone());
            }
        }
        for batch in self
            .batches
            .extract_if(.., |batch| batch.missing.is_empty())
        {
            let _ = batch.done.send(batch.values);
        }
        let views = self
            .views
            .iter()
            .filter(|(_, view)| view.wanted.contains(&key))
            .map(|(id, _)| *id)
            .collect();
        let bytes =
            size_of::<Entry<K>>() + 2 * size_of::<K>() + 128 + value.as_deref().map_or(0, K::bytes);
        self.bytes += bytes;
        let entry = Entry {
            value,
            bytes,
            used: self.round,
        };
        self.entries.insert(key, entry);
        (views, self.shrink())
    }

    fn shrink(&mut self) -> Vec<Arc<K::Item>> {
        if self.idle() {
            return self.clear();
        }
        if self.bytes <= K::LIMIT {
            return Vec::new();
        }
        let wanted: HashSet<&K> = self.views.values().flat_map(|view| &view.wanted).collect();
        let mut order: Vec<_> = self
            .entries
            .iter()
            .map(|(key, entry)| (wanted.contains(key), entry.used, key.clone()))
            .collect();
        order.sort_unstable_by_key(|(wanted, used, _)| (*wanted, *used));
        let mut released = Vec::new();
        for (wanted, _, key) in order {
            // Make some room, so that the next result does not sort again.
            let limit = if wanted {
                2 * K::LIMIT
            } else {
                K::LIMIT / 8 * 7
            };
            if self.bytes <= limit {
                break;
            }
            if let Some(entry) = self.entries.remove(&key) {
                self.bytes -= entry.bytes;
                released.extend(entry.value);
            }
        }
        released
    }

    fn idle(&self) -> bool {
        self.views.is_empty() && self.batches.iter().all(|batch| batch.done.is_canceled())
    }

    /// Stop everything and free the results.
    fn clear(&mut self) -> Vec<Arc<K::Item>> {
        self.cancel = CancelOnDrop::default();
        self.batches.clear();
        self.bytes = 0;
        let entries = std::mem::take(&mut self.entries);
        self.untrimmed |= !entries.is_empty();
        entries.into_values().filter_map(|e| e.value).collect()
    }

    fn close(&mut self, id: EntityId) -> Vec<Arc<K::Item>> {
        self.views.remove(&id);
        if self.idle() {
            self.clear()
        } else {
            Vec::new()
        }
    }

    fn batch(&mut self, keys: Vec<K>) -> oneshot::Receiver<HashMap<K, Value<K>>> {
        let (done, receiver) = oneshot::channel();
        let mut values = HashMap::new();
        let mut missing = HashSet::new();
        for key in &keys {
            if !key.possible() {
                values.insert(key.clone(), None);
            } else if let Some(entry) = self.entries.get(key) {
                values.insert(key.clone(), entry.value.clone());
            } else {
                missing.insert(key.clone());
            }
        }
        if missing.is_empty() {
            let _ = done.send(values);
        } else {
            self.batches.push(Batch {
                queue: keys.into(),
                missing,
                values,
                done,
            });
        }
        receiver
    }
}

fn settled(key: &impl Key) -> bool {
    // A time in the future says nothing about when the file changed.
    key.changed()
        .and_then(|time| time.elapsed().ok())
        .is_none_or(|age| age >= QUIET)
}

/// Return at once while the view is drawn. It is drawn again once more is known.
pub(super) fn get<K: Key, V: 'static>(key: K, cx: &mut Context<V>) -> State<K::Item> {
    if !key.possible() {
        return State::None;
    }
    let id = cx.entity_id();
    if !cx.default_global::<Loader<K>>().views.contains_key(&id) {
        let release = cx.on_release(move |_, cx| close::<K>(id, cx));
        let state = request(id, key, cx);
        if let Some(view) = cx.global_mut::<Loader<K>>().views.get_mut(&id) {
            view._release = Some(release);
        }
        return state;
    }
    request(id, key, cx)
}

fn request<K: Key>(id: EntityId, key: K, cx: &mut App) -> State<K::Item> {
    let (state, first) = cx.global_mut::<Loader<K>>().want(id, key);
    if first {
        drawn::<K>(id, cx);
    }
    state
}

/// Choose what to load once the view has asked for everything.
fn drawn<K: Key>(id: EntityId, cx: &mut App) {
    cx.defer(move |cx| {
        if let Some(view) = cx.global_mut::<Loader<K>>().views.get_mut(&id) {
            view.drawing = false;
        }
        start::<K>(cx);
    });
}

/// Call this first in a redraw that may show nothing of what the last one did.
pub(super) fn redraw<K: Key>(id: EntityId, cx: &mut App) {
    let loader = cx.default_global::<Loader<K>>();
    let view = loader.views.get_mut(&id);
    if view.is_some_and(|view| view.begin(&mut loader.round)) {
        drawn::<K>(id, cx);
    }
}

/// The view no longer shows any results. Closing the last one frees them all.
pub(super) fn close<K: Key>(id: EntityId, cx: &mut App) {
    for item in cx.default_global::<Loader<K>>().close(id) {
        K::release(item, cx);
    }
    start::<K>(cx);
}

/// Load all files after the visible ones. Dropping the task cancels the rest.
pub(super) fn all<K: Key>(keys: Vec<K>, cx: &mut App) -> Task<Vec<Value<K>>> {
    let receiver = cx.default_global::<Loader<K>>().batch(keys.clone());
    start::<K>(cx);
    cx.background_spawn(async move {
        let values = receiver.await.unwrap_or_default();
        keys.iter()
            .map(|key| values.get(key).cloned().flatten())
            .collect()
    })
}

fn start<K: Key>(cx: &mut App) {
    let loader = cx.default_global::<Loader<K>>();
    let mut jobs = Vec::new();
    while let Some(key) = loader.next() {
        jobs.push((key, loader.cancel.flag()));
    }
    let wait = !loader.waiting && loader.unsettled();
    loader.waiting |= wait;
    let trim = loader.running.is_empty() && std::mem::take(&mut loader.untrimmed);
    for (key, canceled) in jobs {
        let job = key.clone();
        let result = cx
            .background_executor()
            .spawn_with_priority(Priority::Low, async move { run(&job, canceled) });
        cx.spawn(async move |cx| {
            let value = result.await;
            cx.update(|cx| {
                let (views, released) = cx.global_mut::<Loader<K>>().finish(key, value);
                for id in views {
                    cx.notify(id);
                }
                for item in released {
                    K::release(item, cx);
                }
                start::<K>(cx);
            });
        })
        .detach();
    }
    if trim {
        let timer = cx.background_executor().timer(TRIM);
        cx.spawn(async move |cx| {
            timer.await;
            cx.update(|cx| {
                let loader = cx.global::<Loader<K>>();
                // Newer jobs trim after their own end.
                if loader.running.is_empty() && !loader.untrimmed {
                    cx.background_spawn(async { trim_heap() }).detach();
                }
            });
        })
        .detach();
    }
    if wait {
        let timer = cx.background_executor().timer(QUIET);
        cx.spawn(async move |cx| {
            timer.await;
            cx.update(|cx| {
                cx.global_mut::<Loader<K>>().waiting = false;
                start::<K>(cx);
            });
        })
        .detach();
    }
}

/// One bad file must not end the program. A canceled job has no result.
fn run<K: Key>(key: &K, canceled: Arc<AtomicBool>) -> Option<Value<K>> {
    cancelable(canceled, || {
        let item = catch_unwind(AssertUnwindSafe(|| key.load())).unwrap_or_default();
        (!crate::platform::process::load_canceled()).then(|| item.map(Arc::new))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq, Hash)]
    struct Number(u32, Option<SystemTime>);

    impl Key for Number {
        type Item = Vec<u8>;
        const LIMIT: usize = 100_000;

        fn possible(&self) -> bool {
            self.0 != 0
        }
        fn changed(&self) -> Option<SystemTime> {
            self.1
        }
        fn load(&self) -> Option<Vec<u8>> {
            assert_ne!(self.0, 13);
            Some(vec![0; 10_000])
        }
        fn bytes(item: &Vec<u8>) -> usize {
            item.len()
        }
    }

    fn number(n: u32) -> Number {
        Number(n, None)
    }

    fn draw(loader: &mut Loader<Number>, id: u64, numbers: std::ops::Range<u32>) {
        let id = EntityId::from(id);
        for n in numbers {
            loader.want(id, number(n));
        }
        loader.views.get_mut(&id).unwrap().drawing = false;
    }

    fn work(loader: &mut Loader<Number>) -> Vec<u32> {
        std::iter::from_fn(|| {
            let key = loader.next()?;
            let value = run(&key, loader.cancel.flag());
            loader.finish(key.clone(), value);
            Some(key.0)
        })
        .collect()
    }

    #[test]
    fn scrolling_on_drops_requests_that_have_not_started() {
        let mut loader = Loader::default();
        draw(&mut loader, 1, 1..5);
        assert_eq!(loader.next(), Some(number(1)));
        assert_eq!(loader.next(), Some(number(2)));
        assert_eq!(loader.next(), None);
        draw(&mut loader, 1, 20..22);
        draw(&mut loader, 2, 30..32);
        let value = run(&number(1), loader.cancel.flag());
        assert!(loader.finish(number(1), value).0.is_empty());
        // The view drawn last comes first.
        assert_eq!(work(&mut loader), [30, 31, 20, 21]);
        // Also if the next redraw shows none.
        draw(&mut loader, 1, 40..42);
        let view = loader.views.get_mut(&EntityId::from(1)).unwrap();
        assert!(view.begin(&mut loader.round));
        assert!(work(&mut loader).is_empty());
        // Nothing is left to do after scrolling stops.
        loader.finish(number(2), None);
        assert!(work(&mut loader).is_empty());
    }

    #[test]
    fn results_stay_below_the_limit_and_visible_ones_stay_longest() {
        let mut loader = Loader::default();
        draw(&mut loader, 1, 40..43);
        work(&mut loader);
        for top in (100..1000).step_by(3) {
            draw(&mut loader, 2, top..top + 3);
            work(&mut loader);
            assert!(loader.bytes <= Number::LIMIT);
        }
        let kept = |loader: &Loader<Number>, n| loader.entries.contains_key(&number(n));
        assert!((40..43).all(|n| kept(&loader, n)));
        assert!((997..1000).all(|n| kept(&loader, n)));
        // One view can show more than the limit, but never without a bound.
        draw(&mut loader, 2, 2000..2015);
        work(&mut loader);
        assert!((2000..2015).all(|n| kept(&loader, n)));
        assert!(loader.bytes <= 2 * Number::LIMIT);

        loader.close(EntityId::from(1));
        assert!(!loader.entries.is_empty());
        let canceled = loader.cancel.flag();
        assert!(!loader.close(EntityId::from(2)).is_empty());
        assert!(loader.entries.is_empty() && loader.bytes == 0);
        assert_eq!(run(&number(1), canceled), None);
    }

    #[test]
    fn a_folder_loads_after_visible_files_until_it_is_dropped() {
        let mut loader = Loader::default();
        let mut all = loader.batch((0..5).chain([13, 4]).map(number).collect());
        draw(&mut loader, 1, 3..5);
        assert_eq!(work(&mut loader), [3, 4, 1, 2, 13]);
        let values = all.try_recv().unwrap().unwrap();
        assert_eq!(values.len(), 6);
        // One name without contents and one file that made its reader panic.
        assert!(values[&number(0)].is_none() && values[&number(13)].is_none());
        assert!(values[&number(4)].is_some());

        let all = loader.batch((50..60).map(number).collect());
        assert_eq!(loader.next(), Some(number(50)));
        drop(all);
        assert_eq!(loader.next(), None);

        // Closing the last view cancels a job that a new folder still needs.
        let mut loader = Loader::default();
        draw(&mut loader, 1, 1..2);
        assert_eq!(loader.next(), Some(number(1)));
        let canceled = loader.cancel.flag();
        loader.close(EntityId::from(1));
        let mut all = loader.batch(vec![number(1), number(2)]);
        assert_eq!(loader.next(), Some(number(2)));
        let value = run(&number(2), loader.cancel.flag());
        loader.finish(number(2), value);
        assert_eq!(loader.next(), None);
        loader.finish(number(1), run(&number(1), canceled));
        assert_eq!(work(&mut loader), [1]);
        assert_eq!(all.try_recv().unwrap().unwrap().len(), 2);
    }

    #[test]
    fn a_file_that_is_still_written_waits() {
        let mut loader = Loader::default();
        let id = EntityId::from(1);
        let now = SystemTime::now();
        loader.want(id, Number(1, Some(now)));
        loader.want(id, Number(2, Some(now - 2 * QUIET)));
        loader.want(id, Number(3, Some(now + 2 * QUIET)));
        assert_eq!(work(&mut loader), [2, 3]);
        assert!(loader.unsettled());
    }
}
