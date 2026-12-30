//! `gladterm events`. While somebody listens, compare the layout of the window
//! after each of its updates. This finds every change, no matter whether a
//! click, a key, a program or a command caused it. Without a listener none of
//! this exists.
use super::{Answer, Order, changes::Change};
use crate::{
    tabs::{Tabs, docks::Item},
    wire,
};
use anyhow::Result;
use async_channel::{Receiver, Sender};
use async_io::Timer;
use futures_lite::future;
use gladterm_control::{
    commands::{
        Code, Failure,
        events::{Filter, InWindow, event},
    },
    permission::Level,
};
use gpui::{App, AppContext, AsyncApp, Context, Subscription, Task, WeakEntity, Window};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, VecDeque},
    rc::Rc,
    time::Duration,
};

/// Events that wait for a slow reader. More of them are only counted.
const BACKLOG: usize = 1024;

/// Changes that the comparison finds. A report of a command would repeat them.
const COMPARED: [&str; 15] = [
    "window.opened",
    "window.closed",
    "window.focused",
    "window.unfocused",
    "window.title",
    "tab.opened",
    "tab.closed",
    "tab.moved",
    "tab.title",
    "tab.focused",
    "pane.opened",
    "pane.closed",
    "pane.moved",
    "pane.focused",
    "layout.changed",
];

#[derive(Clone, Debug, PartialEq)]
struct Pane {
    key: u64,
    /// The local terminal in it.
    session: Option<u64>,
    /// The service that counts the session. A pane can outlive it.
    instance: Option<String>,
    /// terminal, files, editor, git, sessions, plugin or agent.
    kind: &'static str,
    size: Option<(usize, usize)>,
}

#[derive(Clone, Debug, PartialEq)]
struct Tab {
    title: String,
    panes: Vec<Pane>,
    selected: u64,
    /// How the panes share the tab.
    tree: String,
}

/// What the events of one window compare.
#[derive(Clone, Debug, Default, PartialEq)]
struct Layout {
    title: Option<String>,
    focused: bool,
    tabs: Vec<Tab>,
    current: usize,
    zoomed: Option<u64>,
    docks: String,
}

impl Layout {
    fn pane(&self, key: u64) -> Option<(usize, &Pane)> {
        self.tabs.iter().enumerate().find_map(|(i, tab)| {
            let pane = tab.panes.iter().find(|pane| pane.key == key)?;
            Some((i, pane))
        })
    }

    /// The tab of every pane.
    fn places(&self) -> HashMap<u64, usize> {
        let tabs = self.tabs.iter().enumerate();
        tabs.flat_map(|(i, tab)| tab.panes.iter().map(move |pane| (pane.key, i)))
            .collect()
    }

    fn selected(&self) -> Option<u64> {
        self.tabs.get(self.current).map(|tab| tab.selected)
    }

    /// The events that lead from `old` to this layout.
    /// `gave` are panes that left a tab of their own for another one.
    fn changes(&self, old: &Self, gave: &[u64]) -> Vec<(&'static str, Value)> {
        let mut found = Vec::new();
        // Many updates of a window change nothing here.
        if self == old {
            return found;
        }
        let (before, now) = (old.places(), self.places());
        // A tab has no number of its own. It is the one with most of its panes.
        let mut origin = vec![None; self.tabs.len()];
        let mut survived = vec![false; old.tabs.len()];
        let mut pairs = Vec::new();
        for (i, tab) in old.tabs.iter().enumerate() {
            if matches!(&tab.panes[..], [pane] if gave.contains(&pane.key)) {
                continue;
            }
            let mut common = BTreeMap::new();
            for j in tab.panes.iter().filter_map(|pane| now.get(&pane.key)) {
                *common.entry(*j).or_insert(0) += 1;
            }
            let selected = now.get(&tab.selected);
            pairs.extend((common.into_iter()).map(|(j, n)| (n, selected == Some(&j), i, j)));
        }
        // In a merge, let the strongest match claim the surviving tab first.
        pairs.sort_by_key(|&(common, selected, ..)| std::cmp::Reverse((common, selected)));
        for (_, _, i, j) in pairs {
            if origin[j].is_none() && !survived[i] {
                origin[j] = Some(i);
                survived[i] = true;
            }
        }
        for (i, tab) in old.tabs.iter().enumerate() {
            if !survived[i] {
                found.push(("tab.closed", json!({"tab":i + 1, "title":tab.title})));
            }
        }
        let place = |tab: usize, pane: &Pane| json!({"tab":tab + 1, "pane":pane.key, "session":pane.session, "kind":pane.kind});
        for (i, tab) in old.tabs.iter().enumerate() {
            for pane in &tab.panes {
                if !now.contains_key(&pane.key) {
                    found.push(("pane.closed", place(i, pane)));
                }
            }
        }
        let mut last = None;
        for (j, tab) in self.tabs.iter().enumerate() {
            let data = || json!({"tab":j + 1, "title":tab.title, "pane":tab.selected});
            if let Some(i) = origin[j] {
                // Closing or adding a tab shifts the others without moving them.
                if last.is_some_and(|last| i < last) {
                    let mut data = data();
                    data["previous"] = json!(i + 1);
                    found.push(("tab.moved", data));
                }
                last = last.max(Some(i));
                if old.tabs[i].title != tab.title {
                    found.push(("tab.title", data()));
                }
            } else {
                found.push(("tab.opened", data()));
            }
            for pane in &tab.panes {
                match before.get(&pane.key) {
                    None => found.push(("pane.opened", place(j, pane))),
                    Some(i) if origin[j] != Some(*i) => {
                        found.push(("pane.moved", place(j, pane)));
                    }
                    _ => {}
                }
            }
        }
        if let Some(key) = self.selected()
            && old.selected() != Some(key)
            && let Some((i, pane)) = self.pane(key)
        {
            if origin[i].is_none() || origin[i] != Some(old.current) {
                let title = &self.tabs[i].title;
                let data = json!({"tab":i + 1, "pane":key, "title":title});
                found.push(("tab.focused", data));
            }
            found.push(("pane.focused", place(i, pane)));
        }
        let shape = |layout: &Self| {
            let tabs: Vec<_> = layout
                .tabs
                .iter()
                .map(|tab| {
                    let sizes: Vec<_> = tab.panes.iter().map(|pane| pane.size).collect();
                    (tab.tree.clone(), sizes)
                })
                .collect();
            (tabs, layout.zoomed, layout.docks.clone())
        };
        if shape(self) != shape(old) {
            found.push(("layout.changed", json!({"zoomed":self.zoomed})));
        }
        if self.title != old.title {
            found.push(("window.title", json!({"title":self.title})));
        }
        if self.focused != old.focused {
            let name = if self.focused {
                "window.focused"
            } else {
                "window.unfocused"
            };
            found.push((name, json!({})));
        }
        found
    }
}

/// The queue of one listener. Only the UI thread uses it.
struct Queue {
    filter: Filter,
    waiting: VecDeque<Value>,
    dropped: u64,
    /// The last layout of each window, to find the pane of a session.
    layouts: BTreeMap<u64, Layout>,
    /// The instance that sends the events of sessions.
    instance: String,
    wake: Sender<()>,
}

impl Queue {
    fn push(&mut self, event: Value) {
        if event["name"] == "events.dropped" {
            self.dropped += event["count"].as_u64().unwrap_or_default();
        } else if let Some(event) = self.filter.apply(event) {
            // One place is for the notice, which keeps its position.
            if self.waiting.len() + 1 >= BACKLOG {
                self.dropped += 1;
            } else {
                self.notice();
                self.waiting.push_back(event);
            }
        }
        let _ = self.wake.try_send(());
    }

    fn notice(&mut self) {
        if self.dropped > 0 {
            let count = std::mem::take(&mut self.dropped);
            self.waiting
                .push_back(event("events.dropped", json!({"count":count})));
        }
    }

    fn next(&mut self) -> Option<Value> {
        if self.waiting.is_empty() {
            self.notice();
        }
        self.waiting.pop_front()
    }

    /// Something in a window that did not say which tab it means.
    fn window(&mut self, window: u64, name: &str, mut data: Value) {
        data["window"] = window.into();
        if data["tab"].is_null()
            && let Some(pane) = data["pane"].as_u64()
            && let Some((tab, _)) = self.layouts.get(&window).and_then(|l| l.pane(pane))
        {
            data["tab"] = json!(tab + 1);
        }
        self.push(event(name, data));
    }

    /// An event of the service. Add the pane that shows the session.
    fn service(&mut self, mut event: Value) {
        if let Some(session) = event["session"].as_u64() {
            let found = self.layouts.iter().find_map(|(window, layout)| {
                layout.tabs.iter().enumerate().find_map(|(i, tab)| {
                    let shows = |pane: &&Pane| {
                        pane.session == Some(session)
                            && pane.instance.as_ref() == Some(&self.instance)
                    };
                    let pane = tab.panes.iter().find(shows)?;
                    Some((*window, i + 1, pane.key))
                })
            });
            if let Some((window, tab, pane)) = found {
                event["window"] = window.into();
                event["tab"] = tab.into();
                event["pane"] = pane.into();
            }
        }
        self.push(event);
    }
}

type Shared = Rc<RefCell<Queue>>;

/// The parts that follow one window. Dropping it stops them.
struct Watch {
    _reader: Task<()>,
    _observers: [Subscription; 3],
}

/// What the task of a listener waits for.
enum Step {
    Wake,
    Left,
    Timeout,
    Service(std::io::Error),
}

impl Tabs {
    pub(super) fn events_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let InWindow::Follow {
            names,
            pane,
            session,
            tab,
            all_windows,
            text,
            once,
            timeout,
        } = request;
        let place = [("pane", pane), ("session", session), ("tab", tab)];
        let filter = Filter::new(names, place, text)?;
        let limit = timeout
            .map(Duration::try_from_secs_f64)
            .transpose()
            .map_err(|_| Failure::usage("Use a time limit of zero or more seconds."))?;
        let allowed = text
            .then(|| self.permit(order, Level::Read, None, w, cx))
            .transpose()?;
        let service = self.command_service()?;
        let window = order.window;
        let (send, items) = async_channel::bounded(1);
        cx.spawn_in(w, async move |tabs, cx| {
            let result = async {
                if let Some(allowed) = allowed {
                    allowed.await?;
                }
                let service = wire::Changes::open(&service).await.map_err(|e| {
                    let message = if e.to_string().starts_with("unknown variant `changes`") {
                        "The running GladTerm service is older than this command. Restart it with gladterm restart service.".into()
                    } else {
                        e.to_string()
                    };
                    Failure::new(Code::Failed, message)
                })?;
                let (wake, woken) = async_channel::bounded(1);
                let queue = Rc::new(RefCell::new(Queue {
                    filter,
                    waiting: VecDeque::new(),
                    dropped: 0,
                    layouts: BTreeMap::new(),
                    instance: service.instance.clone(),
                    wake,
                }));
                let watches = Rc::new(RefCell::new(BTreeMap::new()));
                let _new = cx
                    .update(|w, cx| {
                        follow(&tabs, window, &queue, &watches, false, w, cx);
                        all_windows.then(|| follow_others(window, &queue, &watches, cx))
                    })
                    .map_err(|e| Failure::missing(e.to_string()))?;
                if !once {
                    let started = event("events.started", json!({"window":window}));
                    let _ = send.send(Ok(started)).await;
                }
                forward(service, &queue, &woken, &send, once, limit, cx).await
            }
            .await;
            if let Err(failure) = result {
                let _ = send.send(Err(failure)).await;
            }
        })
        .detach();
        Ok(Answer::Stream(items))
    }

    fn event_layout(&self, w: &Window, cx: &App) -> Layout {
        let pane = |key: u64| {
            let Some(item) = self.tools.get(&key) else {
                let page = self.terminal_in(key).map(|client| client.read(cx));
                let local = page.filter(|page| page.route.host().is_none());
                return Pane {
                    key,
                    session: local.map(|page| page.view.id),
                    instance: local.map(|page| page.view.instance.clone()),
                    kind: "terminal",
                    size: page.map(|page| (page.frame.cols, page.frame.rows)),
                };
            };
            Pane {
                key,
                session: None,
                instance: None,
                kind: item.kind(),
                size: None,
            }
        };
        let tab = |(i, group): (usize, &crate::tabs::Group)| {
            let mut panes = Vec::new();
            group.tree.for_each_pane(&mut |key| panes.push(pane(key)));
            Tab {
                title: self.tab_title(i, cx),
                panes,
                selected: group.selected,
                tree: format!("{:?}", group.tree),
            }
        };
        let docks = self.docks.slots.iter().map(|slot| {
            let items: Vec<_> = slot.visible().map(Item::kind).collect();
            (items, slot.size)
        });
        Layout {
            title: self.window_title.clone(),
            focused: w.is_window_active(),
            tabs: self.groups.iter().enumerate().map(tab).collect(),
            current: self.group,
            zoomed: self.zoomed,
            docks: format!("{:?}", docks.collect::<Vec<_>>()),
        }
    }
}

type Watches = Rc<RefCell<BTreeMap<u64, Watch>>>;

/// Follow one window until it closes or the listener leaves.
fn follow(
    tabs: &WeakEntity<Tabs>,
    window: u64,
    queue: &Shared,
    watches: &Watches,
    opened: bool,
    w: &mut Window,
    cx: &mut App,
) {
    let Some(entity) = tabs.upgrade() else { return };
    if opened {
        queue
            .borrow_mut()
            .window(window, "window.opened", json!({}));
    }
    let watch = entity.update(cx, |tabs, cx| {
        let layout = if opened {
            Layout::default()
        } else {
            tabs.event_layout(w, cx)
        };
        queue.borrow_mut().layouts.insert(window, layout);
        let (changed, update) = async_channel::bounded(1);
        if opened {
            let _ = changed.try_send(());
        }
        let repeated = changed.clone();
        // This closure lives in the window. A strong reference would keep the
        // watch, and so itself, after the listener has left.
        let closing = (queue.clone(), Rc::downgrade(watches));
        let observers = [
            // Several updates before the next turn of the UI thread count once.
            cx.observe_self(move |_, _| {
                let _ = changed.try_send(());
            }),
            cx.observe_window_activation(w, move |_, _, _| {
                let _ = repeated.try_send(());
            }),
            cx.on_release(move |_, _| {
                let (queue, watches) = closing;
                let mut queue = queue.borrow_mut();
                queue.layouts.remove(&window);
                queue.window(window, "window.closed", json!({}));
                if let Some(watches) = watches.upgrade() {
                    watches.borrow_mut().remove(&window);
                }
            }),
        ];
        let reports = tabs.watch_changes();
        let queue = queue.clone();
        let reader = cx.spawn_in(w, async move |tabs, cx| {
            loop {
                let report = future::or(async { update.recv().await.map(|()| None) }, async {
                    reports.recv().await.map(Some)
                })
                .await;
                let Ok(report) = report else { return };
                let compared = tabs.update_in(cx, |tabs, w, cx| {
                    let layout = tabs.event_layout(w, cx);
                    let mut queue = queue.borrow_mut();
                    let old = queue.layouts.insert(window, layout.clone());
                    // The comparison can run before the reports of its changes.
                    let mut said: Vec<Change> = report.into_iter().collect();
                    said.extend(std::iter::from_fn(|| reports.try_recv().ok()));
                    let gave = said.iter().filter(|change| change.name == "tab.closed");
                    let gave: Vec<_> = gave.filter_map(|c| c.data["pane"].as_u64()).collect();
                    for (name, data) in layout.changes(&old.unwrap_or_default(), &gave) {
                        queue.window(window, name, data);
                    }
                    for Change { name, data } in said {
                        if !COMPARED.contains(&name) {
                            queue.window(window, name, data);
                        }
                    }
                });
                if compared.is_err() {
                    return;
                }
            }
        });
        Watch {
            _reader: reader,
            _observers: observers,
        }
    });
    watches.borrow_mut().insert(window, watch);
}

/// Follow the other windows of this process, also those that open later.
fn follow_others(own: u64, queue: &Shared, watches: &Watches, cx: &mut App) -> Subscription {
    for handle in cx.windows() {
        let Some(handle) = handle.downcast::<Tabs>() else {
            continue;
        };
        // The window of the listener is busy with this call and fails here.
        let _ = handle.update(cx, |tabs, w, cx| {
            if let Some(window) = tabs.window_number().filter(|window| *window != own) {
                let (tabs, queue, watches) = (cx.weak_entity(), queue.clone(), watches.clone());
                w.defer(cx, move |w, cx| {
                    follow(&tabs, window, &queue, &watches, false, w, cx);
                });
            }
        });
    }
    let (queue, watches) = (queue.clone(), watches.clone());
    cx.observe_new::<Tabs>(move |_, w, cx| {
        let Some(w) = w else { return };
        let (tabs, queue, watches) = (cx.weak_entity(), queue.clone(), watches.clone());
        // The window gets its number while it is built.
        w.defer(cx, move |w, cx| {
            let number = tabs.read_with(cx, |tabs, _| tabs.window_number());
            if let Ok(Some(window)) = number {
                follow(&tabs, window, &queue, &watches, true, w, cx);
            }
        });
    })
}

/// Send the queue to the caller until it leaves, or the time or the service ends.
async fn forward(
    mut service: wire::Changes,
    queue: &Shared,
    woken: &Receiver<()>,
    send: &Sender<Result<Value, Failure>>,
    once: bool,
    limit: Option<Duration>,
    cx: &mut AsyncApp,
) -> Result<(), Failure> {
    let mut timer = limit.map_or_else(Timer::never, Timer::after);
    // Read the service also while the caller is slow. Parse off the UI thread.
    let (parsed, changes) = async_channel::bounded(64);
    let source = cx.background_spawn(async move {
        loop {
            let change = match service.next().await {
                Ok(change) => change,
                Err(e) => return e,
            };
            if parsed.send(change).await.is_err() {
                return std::io::ErrorKind::BrokenPipe.into();
            }
        }
    });
    let receiver = queue.clone();
    let _pump = cx.spawn(async move |_| {
        while let Ok(change) = changes.recv().await {
            receiver.borrow_mut().service(change);
        }
    });
    let mut source = std::pin::pin!(source);
    loop {
        let next = queue.borrow_mut().next();
        // A notice about missing events is not what --once waits for.
        if let Some(item) = next {
            let last = once && item["name"] != "events.dropped";
            if once && !last {
                continue;
            }
            let sent = future::or(async { Some(send.send(Ok(item)).await) }, async {
                (&mut timer).await;
                None
            })
            .await;
            match sent {
                Some(Ok(())) if !last => continue,
                Some(_) => return Ok(()),
                None => return expired(once),
            }
        }
        if queue.borrow().layouts.is_empty() {
            return if once {
                Err(Failure::missing("The window closed."))
            } else {
                Ok(())
            };
        }
        let caller = async {
            future::or(
                async {
                    let _ = woken.recv().await;
                    Step::Wake
                },
                async {
                    send.closed().await;
                    Step::Left
                },
            )
            .await
        };
        let ends = async {
            future::or(
                async {
                    (&mut timer).await;
                    Step::Timeout
                },
                async { Step::Service((&mut source).await) },
            )
            .await
        };
        match future::or(caller, ends).await {
            Step::Wake => {}
            Step::Left => return Ok(()),
            Step::Timeout => return expired(once),
            Step::Service(e) => {
                return Err(Failure::new(
                    Code::Failed,
                    format!("The connection to the GladTerm service ended ({e})."),
                ));
            }
        }
    }
}

fn expired(once: bool) -> Result<(), Failure> {
    if once {
        Err(Failure::new(Code::Timeout, "No such event in time."))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(title: &str, keys: &[u64]) -> Tab {
        let pane = |key: &u64| Pane {
            key: *key,
            session: Some(key + 100),
            instance: Some("a".into()),
            kind: "terminal",
            size: Some((80, 24)),
        };
        Tab {
            title: title.into(),
            panes: keys.iter().map(pane).collect(),
            selected: keys[0],
            tree: format!("{keys:?}"),
        }
    }

    fn layout(tabs: Vec<Tab>, current: usize) -> Layout {
        Layout {
            tabs,
            current,
            ..Layout::default()
        }
    }

    fn names(new: &Layout, old: &Layout) -> Vec<&'static str> {
        new.changes(old, &[])
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    }

    #[test]
    fn closing_a_tab_does_not_move_the_others() {
        let old = layout(vec![tab("a", &[1]), tab("b", &[2]), tab("c", &[3])], 2);
        assert_eq!(names(&old, &old), Vec::<&str>::new());
        let new = layout(vec![tab("b", &[2]), tab("c", &[3])], 1);
        assert_eq!(
            names(&new, &old),
            ["tab.closed", "pane.closed", "layout.changed"]
        );
    }

    #[test]
    fn a_merge_closes_the_tab_that_gave_its_pane_away() {
        let old = layout(vec![tab("a", &[1]), tab("b", &[2, 3])], 1);
        let new = layout(vec![tab("b", &[2, 3, 1])], 0);
        let changes = new.changes(&old, &[]);
        assert_eq!(
            names(&new, &old),
            ["tab.closed", "pane.moved", "layout.changed"]
        );
        assert_eq!(changes[0].1, json!({"tab":1, "title":"a"}));
        assert_eq!(changes[1].1["pane"], 1);
        assert_eq!(changes[1].1["tab"], 1);
        // Two tabs of one pane look the same. The report of the move decides,
        // also if the pane that moved is selected now.
        let old = layout(vec![tab("a", &[1]), tab("b", &[2])], 1);
        for panes in [[2, 1], [1, 2]] {
            let new = layout(vec![tab("b", &panes)], 0);
            assert_eq!(new.changes(&old, &[1])[0].1, json!({"tab":1, "title":"a"}));
            assert_eq!(new.changes(&old, &[2])[0].1, json!({"tab":2, "title":"b"}));
        }
    }

    #[test]
    fn a_pane_that_becomes_a_tab_moves_and_stays_open() {
        let old = layout(vec![tab("a", &[1, 2])], 0);
        let new = layout(vec![tab("a", &[1]), tab("b", &[2])], 1);
        let changes = new.changes(&old, &[]);
        let expected = [
            "tab.opened",
            "pane.moved",
            "tab.focused",
            "pane.focused",
            "layout.changed",
        ];
        assert_eq!(names(&new, &old), expected);
        assert_eq!(changes[1].1["pane"], 2);
        assert_eq!(changes[1].1["tab"], 2);
        assert_eq!(changes[1].1["session"], 102);
    }

    #[test]
    fn moved_and_renamed_tabs_keep_their_identity() {
        let old = layout(vec![tab("a", &[1]), tab("b", &[2])], 0);
        let new = layout(vec![tab("b", &[2]), tab("x", &[1])], 1);
        assert_eq!(
            names(&new, &old),
            ["tab.moved", "tab.title", "layout.changed"]
        );
    }

    fn queue(names: Vec<String>) -> Queue {
        let place = [("pane", None), ("session", None), ("tab", None)];
        Queue {
            filter: Filter::new(names, place, false).unwrap(),
            waiting: VecDeque::new(),
            dropped: 0,
            layouts: BTreeMap::new(),
            instance: "a".into(),
            wake: async_channel::bounded(1).0,
        }
    }

    #[test]
    fn an_event_never_names_the_pane_of_another_service() {
        let mut queue = queue(vec![]);
        let mut old = tab("old", &[1]);
        old.panes[0].instance = Some("before".into());
        let mut new = tab("new", &[2]);
        new.panes[0].session = Some(101);
        let ended = || json!({"name":"command.finished", "session":101});
        queue.layouts.insert(1, layout(vec![old.clone()], 0));
        queue.service(ended());
        assert_eq!(queue.next().unwrap()["pane"], Value::Null);
        queue.layouts.insert(1, layout(vec![old, new], 0));
        queue.service(ended());
        let event = queue.next().unwrap();
        assert_eq!((&event["pane"], &event["tab"]), (&json!(2), &json!(2)));
    }

    #[test]
    fn a_slow_reader_gets_the_number_of_missing_events_in_its_place() {
        let mut queue = queue(vec!["tab".into()]);
        for _ in 0..BACKLOG + 4 {
            queue.window(1, "tab.title", json!({}));
            queue.window(1, "pane.opened", json!({}));
        }
        assert_eq!(queue.waiting.len(), BACKLOG - 1);
        for _ in 0..BACKLOG - 1 {
            assert_eq!(queue.next().unwrap()["name"], "tab.title");
        }
        queue.window(1, "tab.closed", json!({}));
        let notice = queue.next().unwrap();
        assert_eq!(notice["name"], "events.dropped");
        assert_eq!(notice["count"], 5);
        assert_eq!(queue.next().unwrap()["name"], "tab.closed");
        assert_eq!(queue.next(), None);
    }
}
