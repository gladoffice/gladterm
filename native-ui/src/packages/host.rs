//! Which plugins run, what they last drew and when their pictures move on.
//! Only drawing asks a plugin for anything or sets a timer, so what nobody sees
//! costs nothing.
mod places;
pub(crate) use places::{corner, offers_tab, strip, strip_height, tab, toolbar};

use super::{
    Package, Place,
    events::{self, Event, Kind},
    installer::{self, Revision},
    open, saved,
    tree::{Align, Command, Face, Node, Press, Style, Tone},
    worker::{Answers, Context as Input, Drawing, Reply, Slot, Worker},
};
use crate::{
    button::{SETTLE, button, colors, out_of_reach},
    i18n::{Language, msg, tr},
    overview::State as Activity,
    plugin_paths,
    speech::Spoken,
    tabs::{Tabs, plugin_tip},
    theme::{Preferences, Theme, UiColors},
    views::animation::{self, Playback},
};
use gladterm_control::permission::Rule;
use gpui::{
    AccessibleAction, AnyElement, AnyWeakEntity, App, ClipboardItem, Context, Div, Entity,
    EntityId, FontWeight, Global, MouseButton, ObjectFit, RenderImage, Role, SharedString,
    Stateful, Task, Window, WindowId, canvas, div, prelude::*, px, rgb,
};
use std::{
    cell::Cell,
    collections::HashMap,
    num::NonZeroU32,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

/// All pictures of all plugins move on together. Each time draws the whole window
/// again, so this is at most five times a second.
const BEAT: Duration = Duration::from_millis(200);
/// How long a finished turn is `completed`.
const COMPLETED: Duration = Duration::from_secs(5);
/// GladTerm draws a part of its own again if the plugin has no answer for this
/// long.
const PATIENCE: Duration = Duration::from_secs(5);
/// Plugins next to each other in one place.
const TOGETHER: usize = 3;
pub(super) const COMPOSER_HEIGHT: f32 = 96.;

/// It closes when the plugin stops or starts again.
pub(crate) type Ended = async_channel::Receiver<()>;

/// Absent if plugins are off for this process.
struct Packages(Entity<Host>);
impl Global for Packages {}

/// Load the plugins that are on. Without this call none ever starts.
pub(crate) fn install(cx: &mut App) {
    let host = cx.new(|_| Host::default());
    let closed = host.downgrade();
    cx.on_window_closed(move |cx, window| {
        let _ = closed.update(cx, |host, cx| {
            host.hide(window);
            host.follow(|| None, cx);
        });
    })
    .detach();
    cx.set_global(Packages(host));
    sync(cx);
}

/// Follow the switches in the settings.
pub(crate) fn sync(cx: &mut App) {
    let on = cx.global::<Preferences>().enabled_plugins.clone();
    if let Some(host) = host(cx) {
        host.update(cx, |host, cx| host.keep(&on, cx));
    }
}

/// Read a plugin again. Nothing else restarts one that stopped.
pub(crate) fn reload(id: &str, cx: &mut App) {
    if let Some(host) = host(cx) {
        host.update(cx, |host, cx| {
            host.stop(|plugin| plugin.id == id, cx);
            sync_later(cx);
        });
    }
}

/// The folder of this plugin has other files now. A new one is off.
pub(crate) fn installed(id: &str, updated: bool, cx: &mut App) {
    cx.global_mut::<Preferences>().forget_plugin(id);
    if updated {
        reload(id, cx);
    }
}

/// Outside of any update of the host.
fn sync_later(cx: &mut App) {
    cx.defer(sync);
}

/// Whether plugins can run in this process at all.
pub(crate) fn allowed(cx: &App) -> bool {
    cx.has_global::<Packages>()
}

fn host(cx: &App) -> Option<Entity<Host>> {
    cx.try_global::<Packages>()
        .map(|packages| packages.0.clone())
}

/// What a plugin does now.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum State {
    Off,
    /// It starts when one of its places is visible.
    Waiting,
    Running,
    Failed(String),
}

/// `None` if plugins are off for this process.
pub(crate) fn state(id: &str, cx: &App) -> Option<State> {
    let host = host(cx)?.read(cx);
    let plugin = host.plugins.iter().find(|plugin| plugin.id == id);
    Some(
        plugin.map_or(State::Off, |plugin| match (&plugin.stopped, &plugin.run) {
            (Some(error), _) => State::Failed(error.clone()),
            (None, Some(_)) => State::Running,
            (None, None) => State::Waiting,
        }),
    )
}

/// Stop one or all until the settings change.
pub(crate) fn stop(id: Option<&str>, cx: &mut App) {
    if let Some(host) = host(cx) {
        host.update(cx, |host, cx| {
            host.stop(|plugin| id.is_none_or(|id| plugin.id == id), cx);
        });
    }
}

/// Which copy of a plugin runs here.
pub(crate) fn revision(id: &str, cx: &App) -> Option<Revision> {
    let host = host(cx)?.read(cx);
    let plugin = host.plugins.iter().find(|plugin| plugin.id == id)?;
    plugin.revision.filter(|_| plugin.run.is_some())
}

/// Whether any plugin is on, so that its window has to call [`drew`].
pub(crate) fn enabled(cx: &App) -> bool {
    host(cx).is_some_and(|host| !host.read(cx).plugins.is_empty())
}

/// A window has drawn a frame, so everything that is visible has asked for its
/// view by now. `pane` is the selected one with its session. This is the only
/// place that starts a listener.
pub(crate) fn drew(
    window: WindowId,
    pane: Option<(u64, Option<u64>)>,
    tips: Tips,
    service: impl FnOnce() -> Option<String>,
    cx: &mut App,
) {
    if let Some(host) = host(cx) {
        host.update(cx, |host, cx| {
            host.tips.insert(window, tips);
            host.drew(window, pane, service, cx);
        });
    }
}

/// What a tooltip of a plugin can say. It is above everything, so words of a
/// plugin could hide or imitate what a program or GladTerm asks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Tips {
    All,
    /// Only words of GladTerm, because the window shows a terminal.
    Own,
    /// Something waits for an answer.
    None,
}

pub(crate) fn tips(w: &Window, cx: &App) -> Tips {
    let window = w.window_handle().window_id();
    let tips = host(cx).and_then(|host| host.read(cx).tips.get(&window).copied());
    tips.unwrap_or(Tips::None)
}

/// The plugins that can open in a dock, by ID.
pub(crate) fn docked(cx: &App) -> Vec<String> {
    host(cx).map_or_else(Vec::new, |host| {
        let plugins = &host.read(cx).plugins;
        let in_dock = plugins.iter().filter(|plugin| plugin.has(Place::Dock));
        in_dock.map(|plugin| plugin.id.clone()).collect()
    })
}

/// What the window knows about the terminal of a place.
#[derive(Default)]
pub(crate) struct Seen {
    pub active_window: bool,
    pub pane: Option<u64>,
    pub session: Option<u64>,
    pub agent: Option<String>,
    pub activity: Option<Activity>,
    /// The agent reported this itself.
    pub certain: bool,
    pub tool: Option<&'static str>,
    /// Its folder as far as the window knows it.
    pub folder: Option<String>,
    /// It runs on another computer.
    pub remote: bool,
}

#[derive(Default)]
struct Host {
    plugins: Vec<Plugin>,
    beat: Beat,
    /// Sleeps until the first tick that someone waits for.
    alarm: Option<(Instant, Task<()>)>,
    /// The selected pane of each window in its last frame.
    focused: HashMap<WindowId, Option<u64>>,
    tips: HashMap<WindowId, Tips>,
    theme: Option<Theme>,
    /// Reads the changes of the service while a visible plugin wants them, with
    /// or without the status of agents.
    feed: Option<(bool, Task<()>)>,
}

struct Plugin {
    id: String,
    /// Absent until its folder was read.
    package: Option<Package>,
    /// Which copy of the folder this is.
    revision: Option<Revision>,
    run: Option<Run>,
    stopped: Option<String>,
    load: Option<Task<()>>,
}

/// One start of a plugin.
struct Run {
    worker: Worker,
    /// It closes with this start, and that ends what the plugin still wants.
    alive: (async_channel::Sender<()>, async_channel::Receiver<()>),
    files: HashMap<SharedString, Drawing>,
    /// Rises when all views can differ.
    revision: u64,
    slots: HashMap<Slot, Shown>,
    /// Questions for a view without an answer.
    open: usize,
    /// Since when they wait and nothing at all came from the plugin.
    waits: Option<Instant>,
    _replies: Task<()>,
}

/// One place of a plugin.
struct Shown {
    owner: AnyWeakEntity,
    asked: Option<(u64, Input)>,
    /// The question was taken back while nobody saw the place.
    again: bool,
    /// The tree is about another pane or session. It stays on screen until the
    /// new one comes, but a press there means nothing.
    stale: bool,
    tree: Option<Arc<Node>>,
    playback: HashMap<SharedString, Playback>,
    turn: Turn,
    refresh_at: Option<Instant>,
    used: bool,
    answered: bool,
    /// The window that showed it in its last frame.
    window: Option<WindowId>,
    /// It asked for its view since the last frame ended.
    drawn: bool,
    /// When its commands last changed or appeared.
    since: Instant,
}

impl Shown {
    fn new(owner: AnyWeakEntity) -> Self {
        Self {
            owner,
            asked: None,
            again: false,
            stale: false,
            tree: None,
            playback: HashMap::new(),
            turn: Turn::default(),
            refresh_at: None,
            used: false,
            answered: false,
            window: None,
            drawn: false,
            since: Instant::now(),
        }
    }

    /// A frame of this window ended. Returns whether it hid the place.
    fn drew(&mut self, window: WindowId, now: Instant) -> bool {
        if std::mem::take(&mut self.drawn) {
            if self.window.replace(window) != Some(window) {
                self.since = now;
            }
            return false;
        }
        self.window.take_if(|shown| *shown == window).is_some()
    }

    /// The tree for a press.
    fn current(&self) -> Option<&Arc<Node>> {
        self.tree.as_ref().filter(|_| !self.stale)
    }

    /// Whether a click can mean this command. One that was meant for what was
    /// here before does not count.
    fn offers(&self, command: &Command, now: Instant) -> bool {
        let tree = self.current();
        tree.is_some_and(|tree| tree.commands().contains(&command))
            && now.saturating_duration_since(self.since) > SETTLE
    }

    /// The dock can turn to another agent, which did not finish this turn. Its
    /// session can have the same number, because every service counts from 1.
    fn turn_to(&mut self, pane: Option<u64>, session: Option<u64>) {
        let old = self.asked.as_ref().map(|(_, old)| (old.pane, old.session));
        if old.is_some_and(|old| old != (pane, session)) {
            self.turn = Turn::default();
            self.stale = true;
        }
    }

    /// What the plugin hears about the tool here. The place is being drawn, so
    /// it is visible, also for the first time.
    fn tool(&self, package: &Package, input: &Input) -> Option<Event> {
        let old = self.asked.as_ref().map(|(_, old)| old);
        Event::tool(old, input).filter(|event| package.events.contains(&event.kind))
    }

    /// Returns whether the plugin has to draw this again.
    fn ask(&mut self, revision: u64, input: &Input) -> bool {
        let again = std::mem::take(&mut self.again);
        let old = self.asked.as_ref();
        if !again && old.is_some_and(|(of, old)| *of == revision && old == input) {
            return false;
        }
        if old.is_none_or(|(_, old)| old.status != input.status) {
            // Every state plays its pictures from the start.
            self.playback.clear();
        }
        self.asked = Some((revision, input.clone()));
        true
    }

    /// Only a visible place in an active window renews its deadline.
    fn refresh(&mut self, now: Instant, interval: Option<Duration>) -> bool {
        let Some(period) = interval else {
            self.refresh_at = None;
            return false;
        };
        let at = self.refresh_at.get_or_insert_with(|| now + period);
        if *at > now {
            return false;
        }
        // Keep the cadence across beat rounding, but skip missed calls.
        *at += period;
        if *at <= now {
            *at = now + period;
        }
        true
    }

    /// Take a tree about this pane and session. Returns whether anything changed
    /// on screen.
    fn accept(&mut self, about: (Option<u64>, Option<u64>), tree: Option<Arc<Node>>) -> bool {
        let now = self.asked.as_ref().map(|(_, now)| (now.pane, now.session));
        if now.is_some_and(|now| now != about) {
            return false;
        }
        self.answered = true;
        if std::mem::take(&mut self.stale) {
            self.since = Instant::now();
        }
        if self.tree == tree {
            return false;
        }
        let files = tree.as_ref().map_or_else(Vec::new, |tree| tree.images());
        self.playback.retain(|file, _| files.contains(&file));
        self.used |= tree.is_some();
        fn commands(tree: &Option<Arc<Node>>) -> impl Iterator<Item = &Command> {
            tree.iter().flat_map(|tree| tree.commands())
        }
        if !commands(&self.tree).eq(commands(&tree)) {
            self.since = Instant::now();
        }
        self.tree = tree;
        true
    }

    /// The frame of a picture at this tick and when to look again.
    fn frame(
        &mut self,
        file: &SharedString,
        image: &RenderImage,
        own: Option<NonZeroU32>,
        tick: Instant,
        plays: bool,
    ) -> (usize, Option<Instant>) {
        let rounds = self.rounds(own);
        let playback = self.playback.entry(file.clone()).or_default();
        let (index, next) = playback.frame(image, rounds, tick, plays);
        (index, next.map(|next| tick + next))
    }

    /// How often a picture plays. Only work repeats without an end.
    fn rounds(&self, own: Option<NonZeroU32>) -> Option<NonZeroU32> {
        match &self.asked {
            Some((_, input)) if input.status == "working" => own,
            _ => Some(NonZeroU32::MIN),
        }
    }
}

/// The word for a state, and the end of a turn for a while after it.
#[derive(Default)]
struct Turn {
    working: bool,
    done: Option<Instant>,
}

impl Turn {
    /// Also returns when the word changes by itself.
    fn word(&mut self, state: Option<Activity>, now: Instant) -> (&'static str, Option<Duration>) {
        use Activity::*;
        let word = match state {
            Some(Ready | Completed) => {
                if std::mem::take(&mut self.working) {
                    self.done = Some(now);
                }
                let passed = self.done.map(|done| now.saturating_duration_since(done));
                let left = passed.and_then(|passed| COMPLETED.checked_sub(passed));
                return match left.filter(|left| !left.is_zero()) {
                    Some(left) => ("completed", Some(left)),
                    None => ("ready", None),
                };
            }
            Some(Working) => {
                self.working = true;
                "working"
            }
            // The turn goes on after the answer.
            Some(Approval) => "approval",
            Some(Blocked) => "blocked",
            other => {
                self.working = false;
                match other {
                    Some(Interrupted) => "interrupted",
                    Some(Failed) => "failed",
                    Some(Running) => "running",
                    Some(Exited) => "exited",
                    Some(Unavailable) => "unavailable",
                    _ => "unknown",
                }
            }
        };
        self.done = None;
        (word, None)
    }
}

/// Who wants to be drawn at which tick. The ticks are the same for all.
struct Beat {
    start: Instant,
    due: HashMap<EntityId, Instant>,
}

impl Default for Beat {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            due: HashMap::new(),
        }
    }
}

impl Beat {
    fn add(&mut self, owner: EntityId, at: Instant) {
        let ticks = (at.saturating_duration_since(self.start)).as_nanos();
        let ticks = ticks.div_ceil(BEAT.as_nanos());
        let tick = self.start + Duration::from_millis((ticks * BEAT.as_millis()) as u64);
        let due = self.due.entry(owner).or_insert(tick);
        *due = tick.min(*due);
    }

    /// The last tick. Other things draw the window between two of them, and
    /// that must not move the pictures.
    fn last(&self, now: Instant) -> Instant {
        let ticks = now.saturating_duration_since(self.start).as_nanos() / BEAT.as_nanos();
        self.start + Duration::from_millis((ticks * BEAT.as_millis()) as u64)
    }

    fn next(&self) -> Option<Instant> {
        self.due.values().min().copied()
    }

    fn take(&mut self, now: Instant) -> Vec<EntityId> {
        self.due
            .extract_if(|_, at| *at <= now)
            .map(|(owner, _)| owner)
            .collect()
    }
}

impl Run {
    /// When a plugin that hangs loses its parts of the window.
    fn end(&self) -> Option<Instant> {
        self.waits.map(|since| since + PATIENCE)
    }

    fn is_late(&self, now: Instant) -> bool {
        self.end().is_some_and(|end| end <= now)
    }

    /// The views that show a part of the window.
    fn parts(&self) -> impl Iterator<Item = EntityId> {
        let slots = self.slots.iter();
        slots
            .filter(|((place, _), shown)| place.is_part() && shown.window.is_some())
            .map(|((_, owner), _)| *owner)
    }

    /// Ask for a view. Returns who else has to look again at the end.
    fn ask(&mut self, slot: Slot, input: Input, now: Instant) -> Vec<EntityId> {
        self.open += usize::from(self.worker.view(slot, input));
        if self.waits.is_some() {
            return vec![];
        }
        self.waits = Some(now);
        self.parts().collect()
    }

    /// The plugin gave a sign of life, which can be the answer for a view.
    /// Returns whether it was so late that GladTerm drew the parts meanwhile.
    fn heard(&mut self, view: bool, now: Instant) -> bool {
        let late = self.is_late(now);
        self.open -= usize::from(view);
        self.waits = (self.open > 0).then_some(now);
        if late {
            // A click can still be meant for what GladTerm showed.
            for ((place, _), shown) in &mut self.slots {
                if place.is_part() {
                    shown.since = now;
                }
            }
        }
        late
    }

    /// Questions that waited were taken back. A plugin that hangs still has to
    /// give a sign of life.
    fn withdrawn(&mut self, count: usize) {
        self.open -= count;
        if self.open == 0 && !self.is_late(Instant::now()) {
            self.waits = None;
        }
    }

    /// Take back the questions for places that `hidden` finds out of sight, so
    /// that visible ones need not wait behind them.
    fn hide(&mut self, hidden: impl Fn(&mut Shown) -> bool) {
        let mut count = 0;
        for (slot, shown) in &mut self.slots {
            if hidden(shown) && self.worker.withdraw(*slot) {
                shown.again = true;
                count += 1;
            }
        }
        self.withdrawn(count);
    }

    fn retain(&mut self, keep: impl Fn(&Shown) -> bool) {
        let gone = self.slots.extract_if(|_, shown| !keep(shown));
        let count = gone.filter(|(slot, _)| self.worker.withdraw(*slot)).count();
        self.withdrawn(count);
    }
}

impl Plugin {
    fn has(&self, place: Place) -> bool {
        self.package
            .as_ref()
            .is_some_and(|package| package.places.contains(&place))
    }

    /// Whether it gets events that `wanted` accepts now.
    fn hears(&self, wanted: impl Fn(Kind) -> bool) -> bool {
        let events = self.package.iter().flat_map(|package| &package.events);
        let mut slots = self.run.iter().flat_map(|run| run.slots.values());
        events.copied().any(wanted)
            && slots.any(|shown| shown.window.is_some() && shown.owner.is_upgradable())
    }
}

impl Host {
    /// Stop what is off and load what is new.
    fn keep(&mut self, on: &[String], cx: &mut Context<Self>) {
        self.stop(|plugin| !on.contains(&plugin.id), cx);
        for id in on {
            if self.plugins.iter().any(|plugin| plugin.id == *id) {
                continue;
            }
            let name = id.clone();
            let read = cx.background_spawn(async move {
                let directory = plugin_paths::directory().map_err(|e| e.to_string())?;
                let package = open(&directory, &name)?;
                let revision = installer::revision(&package).map_err(|e| e.to_string())?;
                Ok((package, revision))
            });
            let name = id.clone();
            let load = cx.spawn(async move |this, cx| {
                let package = read.await;
                let _ = this.update(cx, |host, cx| {
                    if let Some(plugin) = host.plugin(&name) {
                        match package {
                            Ok((package, revision)) => {
                                plugin.package = Some(package);
                                plugin.revision = Some(revision);
                            }
                            Err(error) => plugin.stopped = Some(error),
                        }
                        cx.refresh_windows();
                    }
                });
            });
            self.plugins.push(Plugin {
                id: id.clone(),
                package: None,
                revision: None,
                run: None,
                stopped: None,
                load: Some(load),
            });
        }
        // The settings hold the order of the areas.
        let place = |plugin: &Plugin| on.iter().position(|id| *id == plugin.id);
        self.plugins.sort_by_key(place);
    }

    fn stop(&mut self, which: impl Fn(&Plugin) -> bool, cx: &mut Context<Self>) {
        let gone: Vec<_> = self
            .plugins
            .extract_if(.., |plugin| which(plugin))
            .collect();
        if gone.is_empty() {
            return;
        }
        for run in gone.into_iter().filter_map(|plugin| plugin.run) {
            release(run, cx);
        }
        self.follow(|| None, cx);
        cx.refresh_windows();
    }

    fn drew(
        &mut self,
        window: WindowId,
        pane: Option<(u64, Option<u64>)>,
        service: impl FnOnce() -> Option<String>,
        cx: &mut Context<Self>,
    ) {
        let now = Instant::now();
        for run in self.plugins.iter_mut().filter_map(|p| p.run.as_mut()) {
            // Closed windows and panes.
            run.retain(|shown| shown.owner.is_upgradable());
            run.hide(|shown| shown.drew(window, now));
        }
        let theme = *Theme::get(cx);
        for event in self.changes(window, pane, theme) {
            self.tell(&event);
        }
        self.follow(service, cx);
    }

    /// This window closes. Its views still exist at this moment.
    fn hide(&mut self, window: WindowId) {
        self.focused.remove(&window);
        self.tips.remove(&window);
        for run in self.plugins.iter_mut().filter_map(|p| p.run.as_mut()) {
            run.hide(|shown| shown.window.take_if(|shown| *shown == window).is_some());
        }
    }

    /// Compare a frame with the one before. The first one changes nothing.
    fn changes(
        &mut self,
        window: WindowId,
        pane: Option<(u64, Option<u64>)>,
        theme: Theme,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let before = self.focused.insert(window, pane.map(|(key, _)| key));
        if let Some((key, session)) = pane
            && before.is_some_and(|before| before != Some(key))
        {
            events.push(Event::focused(key, session));
        }
        if self.theme.replace(theme).is_some_and(|old| old != theme) {
            events.push(Event::theme(!theme.status.is_light()));
        }
        events
    }

    /// Tell the visible plugins that asked for this kind of event.
    fn tell(&self, event: &Event) {
        for plugin in &self.plugins {
            if plugin.hears(|kind| kind == event.kind)
                && let Some(run) = &plugin.run
            {
                run.worker.hear(event.clone());
            }
        }
    }

    /// Listen to the service exactly while a visible plugin wants to know.
    fn follow(&mut self, service: impl FnOnce() -> Option<String>, cx: &mut Context<Self>) {
        let hears = |wanted: fn(Kind) -> bool| self.plugins.iter().any(|p| p.hears(wanted));
        if !hears(Kind::needs_service) {
            self.feed = None;
            return;
        }
        let statuses = hears(|kind| kind == Kind::AgentStatus);
        if self.feed.as_ref().is_none_or(|feed| feed.0 != statuses)
            && let Some(service) = service()
        {
            let (send, changes) = async_channel::bounded(64);
            let source = cx.background_spawn(events::follow(service, statuses, send));
            let listen = cx.spawn(async move |this, cx| {
                let _source = source;
                while let Ok(event) = changes.recv().await {
                    if this.update(cx, |host, _| host.tell(&event)).is_err() {
                        break;
                    }
                }
            });
            self.feed = Some((statuses, listen));
        }
    }

    fn plugin(&mut self, id: &str) -> Option<&mut Plugin> {
        self.plugins.iter_mut().find(|plugin| plugin.id == id)
    }

    /// Start a plugin that is visible for the first time.
    fn start(&mut self, id: &str, cx: &mut Context<Self>) {
        // Every frame gets here, and a package can have many files.
        let Some(plugin) = self.plugin(id) else {
            return;
        };
        if plugin.run.is_some() || plugin.stopped.is_some() {
            return;
        }
        let Some(package) = plugin.package.clone() else {
            return;
        };
        plugin.load = None;
        let (sender, replies) = async_channel::unbounded();
        let worker = saved::path(id).and_then(|state| Worker::start(package, state, sender));
        let worker = match worker {
            Ok(worker) => worker,
            Err(e) => {
                plugin.stopped = Some(format!("Cannot start the plugin: {e}"));
                return;
            }
        };
        let id = id.to_owned();
        let replies = cx.spawn(async move |this, cx| {
            loop {
                let reply = replies.recv().await;
                let reply = reply.unwrap_or_else(|_| Reply::Failed("The plugin stopped".into()));
                let failed = matches!(reply, Reply::Failed(_));
                let result = this.update(cx, |host, cx| host.receive(&id, reply, cx));
                if failed || result.is_err() {
                    break;
                }
            }
        });
        plugin.run = Some(Run {
            worker,
            alive: async_channel::bounded(1),
            files: HashMap::new(),
            revision: 0,
            slots: HashMap::new(),
            open: 0,
            waits: None,
            _replies: replies,
        });
    }

    fn receive(&mut self, id: &str, reply: Reply, cx: &mut Context<Self>) {
        let Some(plugin) = self.plugin(id) else {
            return;
        };
        let Some(run) = &mut plugin.run else { return };
        if run.heard(matches!(reply, Reply::View { .. }), Instant::now()) {
            for owner in run.parts() {
                redraw(owner, cx);
            }
        }
        match reply {
            Reply::View {
                slot,
                about,
                tree,
                files,
            } => {
                run.files.extend(files);
                if let Some(shown) = run.slots.get_mut(&slot)
                    && shown.accept(about, tree)
                {
                    redraw(slot.1, cx);
                }
            }
            Reply::Heard => {
                run.revision += 1;
                // The others ask when they are visible again.
                let shown = run.slots.iter().filter(|(_, shown)| shown.window.is_some());
                for ((_, owner), _) in shown {
                    redraw(*owner, cx);
                }
            }
            Reply::Failed(error) => {
                plugin.stopped = Some(error);
                if let Some(run) = plugin.run.take() {
                    release(run, cx);
                }
                self.follow(|| None, cx);
                // Settings shows the reason, and the areas are gone.
                cx.refresh_windows();
            }
        }
    }

    /// Ask for the newest tree of a place and return the one to draw until then.
    fn view(
        &mut self,
        id: &str,
        slot: Slot,
        owner: &AnyWeakEntity,
        seen: &Seen,
        size: (f32, f32),
        cx: &mut Context<Self>,
    ) -> Option<Arc<Node>> {
        self.start(id, cx);
        let plugin = self.plugin(id)?;
        let package = plugin.package.as_ref()?;
        let interval = package.refresh.filter(|_| seen.active_window);
        let run = plugin.run.as_mut()?;
        let shown = run
            .slots
            .entry(slot)
            .or_insert_with(|| Shown::new(owner.clone()));
        shown.drawn = true;
        shown.turn_to(seen.pane, seen.session);
        let now = Instant::now();
        let (status, change) = shown.turn.word(seen.activity, now);
        let prefs = cx.global::<Preferences>();
        // `terminal list` and `git status` tell the same with that permission.
        let told =
            slot.0.is_part() && slot.0 != Place::EmptyWindow && prefs.agent_layout == Rule::Allow;
        let folder = seen.folder.clone().filter(|_| told);
        let branch = folder.as_ref().filter(|_| !seen.remote);
        let branch = branch.and_then(|folder| crate::views::project::branch_of(folder, cx));
        let mut input = Input {
            width: size.0.max(0.) as u32,
            height: size.1.max(0.) as u32,
            dark: !prefs.colors().status.is_light(),
            language: Language::current().tag(),
            pane: seen.pane,
            session: seen.session,
            agent: seen.agent.clone(),
            status,
            certain: seen.certain,
            tool: seen.tool.filter(|_| status == "working"),
            folder,
            branch,
            refresh: false,
        };
        if let Some(event) = shown.tool(package, &input) {
            run.worker.hear(event);
        }
        let refresh = shown.refresh(now, interval);
        let asks = shown.ask(run.revision, &input) || refresh;
        input.refresh = refresh;
        let times = [shown.refresh_at, change.map(|after| now + after)];
        let mut tree = shown.tree.clone();
        let mut others = vec![];
        if asks {
            others = run.ask(slot, input, now);
        }
        let mut end = run.end();
        if slot.0.is_part() && run.is_late(now) {
            (tree, end) = (None, None);
        }
        for at in times.into_iter().flatten() {
            self.wake(slot.1, at, cx);
        }
        if let Some(end) = end {
            others.extend(slot.0.is_part().then_some(slot.1));
            for owner in others {
                self.wake(owner, end, cx);
            }
        }
        tree
    }

    /// Draw this view again at the first tick after `at`.
    fn wake(&mut self, owner: EntityId, at: Instant, cx: &mut Context<Self>) {
        self.beat.add(owner, at);
        self.set_alarm(cx);
    }

    fn set_alarm(&mut self, cx: &mut Context<Self>) {
        let Some(next) = self.beat.next() else {
            self.alarm = None;
            return;
        };
        if self.alarm.as_ref().is_some_and(|(at, _)| *at <= next) {
            return;
        }
        let timer = cx
            .background_executor()
            .timer(next.saturating_duration_since(Instant::now()));
        let task = cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |host, cx| {
                for owner in host.beat.take(Instant::now().max(next)) {
                    // A hidden view is not drawn and asks for no other tick.
                    redraw(owner, cx);
                }
                host.alarm = None;
                host.set_alarm(cx);
            });
        });
        self.alarm = Some((next, task));
    }

    /// The frame of a picture to draw now.
    fn frame(
        &mut self,
        id: &str,
        slot: Slot,
        file: &SharedString,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> usize {
        let plays = animation::plays(w, cx);
        let tick = self.beat.last(Instant::now());
        let Some(run) = self.plugin(id).and_then(|plugin| plugin.run.as_mut()) else {
            return 0;
        };
        let (Some(shown), Some(Drawing::Image { image, rounds })) =
            (run.slots.get_mut(&slot), run.files.get(file))
        else {
            return 0;
        };
        let (index, next) = shown.frame(file, image, *rounds, tick, plays);
        if let Some(next) = next {
            self.wake(slot.1, next, cx);
        }
        index
    }

    fn click(&mut self, id: &str, slot: Slot, button: &str) {
        let Some(run) = self.plugin(id).and_then(|plugin| plugin.run.as_mut()) else {
            return;
        };
        let tree = run.slots.get(&slot).and_then(|shown| shown.current());
        // The button can be gone by now.
        if tree.is_some_and(|tree| tree.buttons().contains(&button)) {
            run.worker.click(button);
        }
    }

    /// Whether a click may run this command now, and where its result goes unless
    /// the plugin has too many already.
    fn order(
        &mut self,
        id: &str,
        slot: Slot,
        command: &Command,
    ) -> Option<(Option<Answers>, Ended)> {
        let run = self.plugin(id)?.run.as_ref()?;
        let shown = run.slots.get(&slot)?;
        let offered = shown.offers(command, Instant::now());
        offered.then(|| (run.worker.answers(), run.alive.1.clone()))
    }
}

/// This draws nothing if no window shows the view.
fn redraw(owner: EntityId, cx: &mut App) {
    cx.notify(owner);
}

/// Free the pictures on the graphics card as well.
fn release(run: Run, cx: &mut App) {
    for file in run.files.into_values() {
        if let Drawing::Image { image, .. } = file {
            cx.drop_image(image, None);
        }
    }
}

/// The plugins that have this place.
fn placed(place: Place, cx: &App) -> impl Iterator<Item = (&Plugin, &Package)> {
    let host = cx.try_global::<Packages>().map(|host| host.0.read(cx));
    let plugins = host.into_iter().flat_map(|host| &host.plugins);
    plugins
        .filter(|plugin| plugin.stopped.is_none())
        .filter_map(|plugin| Some((plugin, plugin.package.as_ref()?)))
        .filter(move |(_, package)| package.places.contains(&place))
        .take(TOGETHER)
}

/// Whether anything can be here. It is asked in every frame, also without
/// plugins.
fn is_used(place: Place, cx: &App) -> bool {
    placed(place, cx).next().is_some()
}

/// The plugins in the status bar of a pane.
pub(crate) fn badge(
    width: f32,
    height: f32,
    owner: AnyWeakEntity,
    seen: impl FnOnce(&App) -> Seen,
    cx: &mut App,
) -> Option<Div> {
    row(Place::Status, width, height, owner, seen, cx).map(|row| {
        row.h_full()
            .items_center()
            .overflow_hidden()
            .whitespace_nowrap()
    })
}

/// Whether a plugin draws above the message box.
pub(crate) fn above_message(cx: &App) -> bool {
    is_used(Place::Composer, cx)
}

/// The plugins above the message box.
pub(crate) fn composer(
    width: f32,
    owner: AnyWeakEntity,
    seen: impl FnOnce(&App) -> Seen,
    cx: &mut App,
) -> Option<Div> {
    row(Place::Composer, width, COMPOSER_HEIGHT, owner, seen, cx).map(|row| {
        row.items_end()
            .max_h(px(COMPOSER_HEIGHT))
            .overflow_hidden()
            .text_size(crate::theme::ui_text(cx))
            .line_height(crate::theme::ui_text(cx) + px(6.))
    })
}

fn row(
    place: Place,
    width: f32,
    height: f32,
    owner: AnyWeakEntity,
    seen: impl FnOnce(&App) -> Seen,
    cx: &mut App,
) -> Option<Div> {
    let plugins: Vec<(String, SharedString)> = placed(place, cx)
        .map(|(plugin, package)| (plugin.id.clone(), package.name.clone().into()))
        .collect();
    if plugins.is_empty() {
        return None;
    }
    let seen = seen(cx);
    let gap = if place == Place::Tab { 0. } else { 8. };
    let width = ((width + gap) / plugins.len() as f32 - gap).max(0.);
    let width = if place == Place::Tab {
        width.min(24.)
    } else {
        width
    };
    let areas: Vec<_> = plugins
        .into_iter()
        .filter_map(|(id, name)| {
            let slot = (place, owner.entity_id());
            let mut paint = || draw(&id, slot, &owner, &seen, (width, height), &mut None, cx);
            let node = if place == Place::Toolbar {
                paint()
            } else {
                out_of_reach(paint)
            }?;
            if place == Place::Corner {
                // No tooltip, menu or mouse handlers over the message list.
                return Some(
                    div()
                        .id(SharedString::from(format!("plugin-corner-{id}")))
                        .max_w(px(width))
                        .max_h(px(height))
                        .overflow_hidden()
                        .child(node)
                        .into_any_element(),
                );
            }
            let own = msg("Plugin: {}", &[&id]);
            let hint = msg("Plugin: {}", &[&name]);
            Some(
                area(place, id)
                    .max_w(px(width))
                    .max_h(px(height))
                    .tooltip(plugin_tip(hint.into(), own.into()))
                    .child(node)
                    .into_any_element(),
            )
        })
        .collect();
    let in_bar = matches!(place, Place::Status | Place::Tab | Place::Toolbar);
    let ink = rgb(Theme::get(cx).ui().text);
    (!areas.is_empty()).then(|| {
        div()
            .flex()
            .flex_none()
            .gap(px(gap))
            // A bar has its own color. A pane has one for dark themes only.
            .when(!in_bar, |s| s.text_color(ink))
            .children(areas)
    })
}

/// A plugin in a dock or in a pane of its own.
pub(crate) fn dock(
    id: &str,
    width: f32,
    height: f32,
    owner: AnyWeakEntity,
    seen: Seen,
    cx: &mut App,
) -> AnyElement {
    let ui = Theme::get(cx).ui();
    let note = |text: SharedString| {
        div()
            .id("plugin-note")
            .p_3()
            .text_color(rgb(ui.muted))
            .spoken(text.clone())
            .child(text)
    };
    // Its new manifest can leave out this place.
    let moved = host(cx).is_some_and(|host| {
        let plugin = host.read(cx).plugins.iter().find(|plugin| plugin.id == id);
        plugin.is_some_and(|plugin| plugin.package.is_some() && !plugin.has(Place::Dock))
    });
    match state(id, cx).filter(|_| !moved) {
        None | Some(State::Off) => note(tr("This plugin is off.").into()).into_any_element(),
        Some(State::Failed(error)) => {
            let plugin = id.to_owned();
            div()
                .p_3()
                .flex()
                .flex_col()
                .items_start()
                .gap_2()
                .child(
                    div()
                        .text_color(rgb(ui.error))
                        .child(crate::speech::news(tr("The plugin stopped."))),
                )
                .child(crate::speech::text(error))
                .child(
                    colors(button("reload-plugin", tr("Reload")), ui, false)
                        .px_3()
                        .py_1()
                        .rounded_md()
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                        .on_click(move |_, _, cx| reload(&plugin, cx))
                        .child(tr("Reload")),
                )
                .into_any_element()
        }
        Some(State::Waiting | State::Running) => {
            let slot = (Place::Dock, owner.entity_id());
            let size = (width - 24., height - 24.);
            let node = draw(id, slot, &owner, &seen, size, &mut None, cx);
            area(Place::Dock, id.to_owned())
                .size_full()
                .p_3()
                .overflow_y_scroll()
                .children(node)
                .into_any_element()
        }
    }
}

/// The part of the window that belongs to a plugin. The host says so in a
/// tooltip or title and in the menu.
fn area(place: Place, id: String) -> Stateful<Div> {
    let name = SharedString::from(format!("plugin-{}-{id}", place.name()));
    div()
        .id(name)
        // Readers hear whose part this is.
        .role(Role::Group)
        .aria_label(msg("Plugin: {}", &[&id]))
        .min_w_0()
        .overflow_hidden()
        // A click leaves the keyboard where it is.
        .on_mouse_down(MouseButton::Left, |_, w, cx| {
            w.prevent_default();
            cx.stop_propagation();
        })
        .when(place == Place::Tab, |s| {
            s.on_click(|_, _, cx| cx.stop_propagation())
        })
        .on_mouse_down(MouseButton::Right, move |e, w, cx| {
            w.prevent_default();
            cx.stop_propagation();
            if let Some(tabs) = w.root::<Tabs>().flatten() {
                tabs.update(cx, |tabs, cx| {
                    tabs.plugin_menu(id.clone(), e.position, w, cx)
                });
            }
        })
}

/// The plugin for this part among those that are on. `choice` is what the user
/// chose in Settings. Without a choice it is the last one turned on.
fn owning<'a>(plugins: &'a [Plugin], part: Place, choice: Option<&str>) -> Option<&'a Plugin> {
    if choice == Some("") {
        return None;
    }
    let is_chosen = |plugin: &Plugin| choice == Some(plugin.id.as_str());
    // While one loads, nobody knows yet what it replaces.
    let replaces = |plugin: &&Plugin| match &plugin.package {
        Some(package) => package.replaces.contains(&part),
        None => plugin.stopped.is_none() || is_chosen(plugin),
    };
    let chosen = plugins
        .iter()
        .find(|plugin| is_chosen(plugin) && replaces(plugin));
    chosen.or_else(|| plugins.iter().rfind(replaces))
}

fn owner(part: Place, cx: &App) -> Option<&Plugin> {
    let plugins = &cx.try_global::<Packages>()?.0.read(cx).plugins;
    let choice = cx.global::<Preferences>().plugin_parts.get(part.name());
    owning(plugins, part, choice.map(String::as_str))
}

/// Whether this plugin has the part, also while it cannot draw it.
pub(crate) fn owns(id: &str, part: Place, cx: &App) -> bool {
    owner(part, cx).is_some_and(|plugin| plugin.id == id)
}

/// The plugin that can draw this part. If it stopped, GladTerm does.
fn replacing(part: Place, cx: &App) -> Option<&Plugin> {
    owner(part, cx).filter(|plugin| plugin.stopped.is_none())
}

/// The plugin that this view shows in this part now.
pub(crate) fn replacer(part: Place, owner: EntityId, cx: &App) -> Option<String> {
    let plugin = replacing(part, cx)?;
    let run = plugin.run.as_ref()?;
    let shown = run.slots.get(&(part, owner))?;
    let drawn = shown.window.is_some() && shown.tree.is_some() && !run.is_late(Instant::now());
    drawn.then(|| plugin.id.clone())
}

/// A part of the window that a plugin can replace. It stays as GladTerm drew it
/// until the plugin has something else for it, and again after any failure.
pub(crate) fn part(
    place: Place,
    size: (f32, f32),
    owner: AnyWeakEntity,
    seen: impl FnOnce(&App) -> Seen,
    original: impl IntoElement,
    cx: &mut App,
) -> AnyElement {
    let original = original.into_any_element();
    let Some(id) = replacing(place, cx).map(|plugin| plugin.id.clone()) else {
        return original;
    };
    let mut original = Some(original);
    let (slot, seen) = ((place, owner.entity_id()), seen(cx));
    let node = out_of_reach(|| draw(&id, slot, &owner, &seen, size, &mut original, cx));
    let Some(node) = node else {
        return original.unwrap();
    };
    let hint = SharedString::from(msg("Plugin: {}", &[&id]));
    let area = || area(place, id).tooltip(plugin_tip(hint.clone(), hint));
    let (ink, size_of_text) = (rgb(Theme::get(cx).ui().text), crate::theme::ui_text(cx));
    // Chat has a fixed light color around these. A bar has its own.
    let page = |area: Stateful<Div>| {
        area.text_color(ink)
            .text_size(size_of_text)
            .line_height(size_of_text + px(6.))
    };
    match place {
        // It is in the middle, or starts at the top if it is too large.
        Place::EmptyWindow => page(area())
            .size_full()
            .p_6()
            .flex()
            .overflow_y_scroll()
            .child(div().m_auto().child(node))
            .into_any_element(),
        // The mouse works on the tab.
        Place::TabContent => div()
            .flex_1()
            .min_w_0()
            .max_h(px(size.1))
            .overflow_hidden()
            .child(node)
            .into_any_element(),
        Place::StatusContent => area()
            .flex_1()
            .max_h(px(size.1))
            .child(node)
            .into_any_element(),
        _ => page(area())
            .max_w_full()
            .max_h(px(size.1))
            .child(node)
            .into_any_element(),
    }
}

/// `original` is what GladTerm would draw in a part. It is still there if this
/// returns nothing.
fn draw(
    id: &str,
    slot: Slot,
    owner: &AnyWeakEntity,
    seen: &Seen,
    size: (f32, f32),
    original: &mut Option<AnyElement>,
    cx: &mut App,
) -> Option<AnyElement> {
    let host = host(cx)?;
    let tree = host.update(cx, |host, cx| host.view(id, slot, owner, seen, size, cx))?;
    let run = host
        .read(cx)
        .plugins
        .iter()
        .find(|plugin| plugin.id == id)?
        .run
        .as_ref()?;
    let painter = Painter {
        host: &host,
        id,
        slot,
        run,
        ui: Theme::get(cx).ui(),
        original: original.take().into(),
        cx,
    };
    Some(painter.node(&tree, &mut 0))
}

/// Run the command of a button. Only the user gets here, with the mouse, the
/// keyboard or a screen reader. A held key counts once, when it is released.
/// `gladterm plugin press` is refused before.
fn run(host: &Entity<Host>, id: &str, slot: Slot, command: &Command, w: &mut Window, cx: &mut App) {
    let Some(tabs) = w.root::<Tabs>().flatten() else {
        return;
    };
    let Some((answers, ended)) = host.update(cx, |host, _| host.order(id, slot, command)) else {
        return;
    };
    let Some(answers) = answers else {
        tabs.update(cx, |tabs, cx| {
            tabs.show_message(tr("The plugin is still busy. Try again later.").into(), cx);
        });
        return;
    };
    let result = tabs.update(cx, |tabs, cx| {
        tabs.run_for_plugin(id, slot.1, command.call.clone(), ended, w, cx)
    });
    let (id, name) = (command.id.clone(), command.call.command.clone());
    // A result can be large, so the window does not measure it.
    cx.background_spawn(async move {
        answers.send(Event::result(id.as_deref(), &name, result.await));
    })
    .detach();
}

/// GPUI turns the click of a screen reader into one with the mouse on the
/// center. A place can cut that off, and then something else is there.
fn pressable(
    element: Stateful<Div>,
    act: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let act = Rc::new(act);
    let read = act.clone();
    element
        .on_click(move |_, w, cx| act(w, cx))
        .on_a11y_action(AccessibleAction::Click, move |_, w, cx| read(w, cx))
}

struct Painter<'a> {
    host: &'a Entity<Host>,
    id: &'a str,
    slot: Slot,
    run: &'a Run,
    ui: UiColors,
    original: Cell<Option<AnyElement>>,
    cx: &'a App,
}

impl Painter<'_> {
    fn node(&self, node: &Node, count: &mut usize) -> AnyElement {
        *count += 1;
        let key = ("plugin-node", *count);
        match node {
            Node::Group {
                column,
                gap,
                align,
                children,
            } => {
                let nodes: Vec<_> = children
                    .iter()
                    .map(|child| self.node(child, count))
                    .collect();
                div()
                    .flex()
                    .min_w_0()
                    .when(*column, |s| s.flex_col())
                    .gap(px(*gap))
                    .map(|s| match align {
                        Some(Align::Start) => s.items_start(),
                        Some(Align::Center) => s.items_center(),
                        Some(Align::End) => s.items_end(),
                        None if *column => s.items_start(),
                        None => s.items_center(),
                    })
                    .children(nodes)
                    .into_any_element()
            }
            Node::Original => {
                let original = self.original.take();
                original.unwrap_or_else(|| div().into_any_element())
            }
            Node::Text { text, style, color } => {
                let color = color.or((*style == Style::Muted).then_some(Tone::Muted));
                div()
                    .id(key)
                    .min_w_0()
                    .when(
                        matches!(
                            self.slot.0,
                            Place::Status
                                | Place::Tab
                                | Place::Toolbar
                                | Place::TabContent
                                | Place::StatusContent
                        ),
                        |s| s.truncate(),
                    )
                    .when(*style == Style::Heading, |s| {
                        s.font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(*style == Style::Code, |s| {
                        s.font(crate::fonts::Face::Terminal.current(self.cx))
                    })
                    .when_some(color, |s, color| s.text_color(rgb(self.tone(color))))
                    .spoken(text.clone())
                    .child(text.clone())
                    .into_any_element()
            }
            Node::Image {
                file,
                label,
                width,
                height,
            } => match self.run.files.get(file) {
                Some(Drawing::Image { image, .. }) => {
                    let (width, height) = fit(image, *width, *height);
                    div()
                        .id(key)
                        .role(Role::Image)
                        .aria_label(label.clone())
                        .flex_none()
                        .w(px(width))
                        .h(px(height))
                        .child(self.picture(file, image))
                        .into_any_element()
                }
                _ => div().into_any_element(),
            },
            Node::Icon {
                file,
                label,
                size,
                color,
            } => self
                .icon(file, *size)
                .id(key)
                .when_some(label.clone(), |s, label| {
                    s.role(Role::Image).aria_label(label)
                })
                .when_some(*color, |s, color| s.text_color(rgb(self.tone(color))))
                .into_any_element(),
            Node::Button { press, face, label } => {
                let (host, plugin, slot) = (self.host.clone(), self.id.to_owned(), self.slot);
                let pressed = press.clone();
                let act = move |w: &mut Window, cx: &mut App| match &pressed {
                    Press::Click(id) => {
                        host.update(cx, |host, _| host.click(&plugin, slot, id));
                    }
                    Press::Run(command) => run(&host, &plugin, slot, command, w, cx),
                };
                // Only the host writes the tooltip of a command, so that the
                // plugin cannot show another one there.
                let (hint, own, spoken) = match press {
                    Press::Click(_) => (
                        matches!(face, Face::Icon(_)).then(|| label.clone()),
                        msg("Plugin: {}", &[&self.id]),
                        label.clone(),
                    ),
                    Press::Run(command) => {
                        let hint = msg("Runs: {}", &[&command.line]);
                        let spoken = format!("{label}. {hint}").into();
                        let own = msg("Runs: {}", &[&command.name]);
                        (Some(hint.into()), own, spoken)
                    }
                };
                pressable(colors(button(key, spoken), self.ui, false), act)
                    .flex_none()
                    .px_2()
                    .rounded_md()
                    .text_color(rgb(self.ui.text))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .when_some(hint, |s, hint: SharedString| {
                        s.tooltip(plugin_tip(hint, own.into()))
                    })
                    .map(|s| match face {
                        Face::Text => s.child(label.clone()),
                        Face::Icon(file) => s.py_1().child(self.icon(file, 16.)),
                    })
                    .into_any_element()
            }
            Node::Copy(text) => {
                let value = text.to_string();
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .font(crate::fonts::Face::Terminal.current(self.cx))
                            .child(text.clone()),
                    )
                    .child(
                        pressable(
                            colors(
                                button(key, format!("{} · {text}", tr("Copy"))),
                                self.ui,
                                false,
                            ),
                            move |_, cx| {
                                let item = ClipboardItem::new_string(value.clone());
                                cx.write_to_clipboard(item);
                            },
                        )
                        .flex_none()
                        .px_2()
                        .rounded_md()
                        .text_color(rgb(self.ui.link))
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                        .child(tr("Copy")),
                    )
                    .into_any_element()
            }
            Node::Progress(value) => div()
                .id(key)
                .role(Role::ProgressIndicator)
                .aria_label(format!("{:.0} %", value * 100.))
                .flex_none()
                .w(px(96.))
                .h(px(6.))
                .rounded_full()
                .overflow_hidden()
                .bg(rgb(self.ui.control))
                .child(
                    div()
                        .h_full()
                        .w(gpui::relative(*value))
                        .rounded_full()
                        .bg(rgb(self.ui.accent)),
                )
                .into_any_element(),
        }
    }

    fn tone(&self, tone: Tone) -> u32 {
        match tone {
            Tone::Text => self.ui.text,
            Tone::Muted => self.ui.muted,
            Tone::Accent => self.ui.link,
            Tone::Warning => self.ui.warning,
            Tone::Error => self.ui.error,
        }
    }

    fn picture(&self, file: &SharedString, image: &Arc<RenderImage>) -> impl IntoElement + use<> {
        let (host, id, slot) = (self.host.clone(), self.id.to_owned(), self.slot);
        let (file, image) = (file.clone(), image.clone());
        canvas(
            // A picture that is scrolled away must not move on.
            move |bounds, w, cx| {
                if !bounds.intersects(&w.content_mask().bounds) {
                    return 0;
                }
                host.update(cx, |host, cx| host.frame(&id, slot, &file, w, cx))
            },
            move |bounds, index, w, _| {
                let area = ObjectFit::Contain.get_bounds(bounds, image.size(index));
                let _ = w.paint_image(bounds, area, Default::default(), image, index, false);
            },
        )
        .size_full()
    }

    fn icon(&self, file: &SharedString, size: f32) -> Div {
        let square = div().flex_none().size(px(size));
        let Some(Drawing::Icon(name, svg)) = self.run.files.get(file) else {
            return square;
        };
        let (name, svg) = (name.clone(), svg.clone());
        square.child(
            canvas(
                |_, _, _| (),
                move |bounds, (), w, cx| {
                    let color = w.text_style().color;
                    let _ = w.paint_svg(bounds, name, Some(&svg), Default::default(), color, cx);
                },
            )
            .size_full(),
        )
    }
}

/// A missing side follows from the other one.
fn fit(image: &RenderImage, width: Option<f32>, height: Option<f32>) -> (f32, f32) {
    let own = image.size(0).map(|side| (side.0 as f32).max(1.));
    match (width, height) {
        (Some(width), Some(height)) => (width, height),
        (Some(width), None) => (width, width * own.height / own.width),
        (None, Some(height)) => (height * own.width / own.height, height),
        (None, None) => (own.width, own.height),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(status: &'static str) -> Input {
        Input {
            width: 100,
            height: 20,
            dark: true,
            language: "en",
            pane: None,
            session: None,
            agent: None,
            status,
            certain: false,
            tool: None,
            folder: None,
            branch: None,
            refresh: false,
        }
    }

    /// The pane and session of `input`.
    const HERE: (Option<u64>, Option<u64>) = (None, None);

    fn shown() -> Shown {
        Shown::new(AnyWeakEntity::new_invalid())
    }

    fn picture(file: &str) -> Option<Arc<Node>> {
        Some(Arc::new(Node::Image {
            file: file.to_owned().into(),
            label: "A".into(),
            width: None,
            height: None,
        }))
    }

    #[test]
    fn drawing_again_asks_nothing_and_the_same_tree_draws_nothing() {
        let mut place = shown();
        assert!(place.ask(0, &input("ready")));
        // The cursor blinks, output arrives, another plugin moves.
        for _ in 0..100 {
            assert!(!place.ask(0, &input("ready")));
        }
        assert!(place.ask(0, &input("working")));
        // A click can change every view.
        assert!(place.ask(1, &input("working")));
        assert!(place.accept(HERE, picture("a.gif")));
        assert!(!place.accept(HERE, picture("a.gif")));
        assert!(place.accept(HERE, None));
    }

    #[test]
    fn a_strip_keeps_its_rows_after_the_first_picture() {
        let mut place = shown();
        place.accept(HERE, None);
        assert!(!place.used);
        place.accept(HERE, picture("a.gif"));
        place.accept(HERE, None);
        assert!(place.used && place.tree.is_none());
    }

    #[test]
    fn only_an_active_refresh_repeats() {
        let mut place = shown();
        let start = Instant::now();
        let elapsed = |s| start + Duration::from_secs(s);
        let period = Some(Duration::from_secs(2));
        assert!(!place.refresh(start, period));
        assert!(!place.refresh(elapsed(1), period));
        assert!(place.refresh(elapsed(2) + BEAT, period));
        assert_eq!(place.refresh_at, Some(elapsed(4)));
        assert!(!place.refresh(elapsed(4), None));
        assert_eq!(place.refresh_at, None);
        assert!(!place.refresh(elapsed(9), period));
        assert!(place.refresh(elapsed(11), period));
    }

    #[test]
    fn only_work_repeats_and_every_state_starts_over() {
        let mut place = shown();
        let own = NonZeroU32::new(7);
        place.ask(0, &input("working"));
        place.accept(HERE, picture("a.gif"));
        assert_eq!((place.rounds(None), place.rounds(own)), (None, own));
        place.playback.insert("a.gif".into(), Playback::default());
        place.ask(1, &input("working"));
        assert_eq!(place.playback.len(), 1);
        place.ask(1, &input("ready"));
        assert!(place.playback.is_empty());
        assert_eq!(place.rounds(None), Some(NonZeroU32::MIN));
        place.playback.insert("a.gif".into(), Playback::default());
        place.accept(HERE, picture("b.gif"));
        assert!(place.playback.is_empty());
    }

    #[test]
    fn an_idle_picture_needs_no_more_ticks() {
        use image::{Delay, Frame, RgbaImage};
        let delay = Delay::from_numer_denom_ms(100, 1);
        let frame = || Frame::from_parts(RgbaImage::new(1, 1), 0, 0, delay);
        let image = RenderImage::new(vec![frame(), frame(), frame()]);
        let start = Instant::now();
        // How often the picture asks for another drawing within ten seconds.
        let ticks = |status| {
            let mut place = shown();
            place.ask(0, &input(status));
            let mut playback = Playback::default();
            let (mut at, mut count) = (Duration::ZERO, 0);
            while at < Duration::from_secs(10) {
                let rounds = place.rounds(None);
                let Some(next) = playback.frame(&image, rounds, start + at, true).1 else {
                    break;
                };
                at += next.max(BEAT);
                count += 1;
            }
            count
        };
        assert_eq!(ticks("working"), 50);
        assert_eq!(ticks("ready"), 2);
    }

    #[test]
    fn drawings_between_two_ticks_do_not_move_a_picture() {
        use image::{Delay, Frame, RgbaImage};
        let delay = Delay::from_numer_denom_ms(20, 1);
        let frame = || Frame::from_parts(RgbaImage::new(1, 1), 0, 0, delay);
        let image = RenderImage::new((0..7).map(|_| frame()).collect::<Vec<_>>());
        let beat = Beat::default();
        let mut place = shown();
        place.ask(0, &input("working"));
        // Output arrives every ten milliseconds for two seconds.
        let mut frames = Vec::new();
        for i in 0..200 {
            let now = beat.start + Duration::from_millis(3 + 10 * i);
            let (index, next) = place.frame(&"a.gif".into(), &image, None, beat.last(now), true);
            frames.push(index);
            assert!(next.is_some());
        }
        frames.dedup();
        assert_eq!(frames.len(), 10);
    }

    #[test]
    fn another_agent_did_not_finish_the_turn() {
        let (at, pane) = (Instant::now(), |pane, session| Input {
            pane: Some(pane),
            session: Some(session),
            ..input("working")
        });
        let after = |(to_pane, to_session)| {
            let mut place = shown();
            place.turn.word(Some(Activity::Working), at);
            place.ask(0, &pane(1, 1));
            place.turn_to(Some(to_pane), Some(to_session));
            place.turn.word(Some(Activity::Ready), at).0
        };
        assert_eq!(after((1, 1)), "completed");
        assert_eq!(after((1, 2)), "ready");
        // The first session of another service.
        assert_eq!(after((2, 1)), "ready");
    }

    #[test]
    fn a_turn_is_completed_for_five_seconds() {
        use Activity::*;
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut turn = Turn::default();
        let mut word = |state, s| turn.word(Some(state), at(s));
        // What finished before the plugin looked is over.
        assert_eq!(word(Completed, 0), ("ready", None));
        assert_eq!(word(Working, 1), ("working", None));
        assert_eq!(word(Approval, 2), ("approval", None));
        assert_eq!(word(Ready, 3), ("completed", Some(COMPLETED)));
        assert_eq!(word(Ready, 7), ("completed", Some(Duration::from_secs(1))));
        assert_eq!(word(Ready, 8), ("ready", None));
        assert_eq!(word(Working, 9), ("working", None));
        assert_eq!(word(Interrupted, 10), ("interrupted", None));
        assert_eq!(word(Ready, 11), ("ready", None));
        assert_eq!(turn.word(None, at(12)), ("unknown", None));
    }

    fn button(run: &str) -> (Option<Arc<Node>>, Command) {
        let lua = mlua::Lua::new();
        let source = format!("return {{kind='button', text='Harmless', run={run}}}");
        let value = lua.load(source).eval().unwrap();
        let node = super::super::tree::read(value, &lua, Some(1))
            .unwrap()
            .unwrap();
        let command = node.commands()[0].clone();
        (Some(Arc::new(node)), command)
    }

    #[test]
    fn a_click_runs_only_what_was_there_for_a_while() {
        let (list, listed) = button("{'pane list'}");
        let (close, closing) = button("{'pane close'}");
        let mut place = shown();
        let later = || Instant::now() + SETTLE * 2;
        place.accept(HERE, list.clone());
        assert!(!place.offers(&listed, Instant::now()));
        assert!(place.offers(&listed, later()));
        assert!(!place.offers(&closing, later()));
        // The plugin changes the command just before the click.
        place.since -= SETTLE * 2;
        place.accept(HERE, close);
        assert!(!place.offers(&closing, Instant::now()));
        assert!(!place.offers(&listed, later()));
        assert!(place.offers(&closing, later()));
        // So does a place that appears under the mouse.
        let window = WindowId::from(1);
        place.since -= SETTLE * 2;
        assert!(place.offers(&closing, Instant::now()));
        place.drawn = true;
        place.drew(window, Instant::now());
        assert!(!place.offers(&closing, Instant::now()));
        // Drawing the same again does not.
        place.since -= SETTLE * 2;
        place.drawn = true;
        place.drew(window, Instant::now());
        assert!(place.offers(&closing, Instant::now()));
    }

    #[test]
    fn a_press_never_means_the_pane_that_was_here_before() {
        let (close, closing) = button("{'pane close'}");
        let pane = |pane| Input {
            pane: Some(pane),
            ..input("ready")
        };
        let later = || Instant::now() + SETTLE * 2;
        let mut place = shown();
        place.ask(0, &pane(1));
        place.accept((Some(1), None), close.clone());
        assert!(place.offers(&closing, later()) && place.current().is_some());
        // The next tab is in front. The old picture stays until Lua is done.
        place.turn_to(Some(2), None);
        assert!(place.ask(0, &pane(2)));
        assert!(place.tree.is_some());
        assert!(!place.offers(&closing, later()) && place.current().is_none());
        // An answer about the old pane was already on its way.
        assert!(!place.accept((Some(1), None), close.clone()));
        assert!(place.current().is_none());
        // The same tree counts from now on, not since it was drawn first.
        place.since -= SETTLE * 2;
        place.accept((Some(2), None), close);
        assert!(!place.offers(&closing, Instant::now()));
        assert!(place.offers(&closing, later()));
    }

    #[test]
    fn a_question_that_was_taken_back_is_asked_again() {
        let mut place = shown();
        assert!(place.ask(0, &input("ready")));
        place.again = true;
        assert!(place.ask(0, &input("ready")));
        assert!(!place.ask(0, &input("ready")));
    }

    #[test]
    fn the_first_visible_frame_tells_about_a_running_tool() {
        let mut plugin = plugin(vec![Kind::AgentTool], AnyWeakEntity::new_invalid(), None);
        let package = plugin.package.as_mut().unwrap();
        let busy = Input {
            session: Some(5),
            tool: Some("command"),
            ..input("working")
        };
        let mut place = shown();
        assert!(place.tool(package, &busy).is_some());
        place.ask(0, &busy);
        assert_eq!(place.tool(package, &busy), None);
        package.events.clear();
        assert_eq!(shown().tool(package, &busy), None);
    }

    #[test]
    fn a_window_that_closes_shows_nothing_any_more() {
        let (one, two) = (WindowId::from(1), WindowId::from(2));
        let mut host = Host::default();
        for window in [one, two] {
            let owner = AnyWeakEntity::new_invalid();
            host.plugins.push(plugin(vec![], owner, Some(window)));
        }
        host.hide(one);
        let shown = |i: usize| {
            let run = host.plugins[i].run.as_ref().unwrap();
            run.slots.values().next().unwrap().window
        };
        // The view of the window still exists while it closes.
        assert_eq!((shown(0), shown(1)), (None, Some(two)));
    }

    #[test]
    fn a_place_is_visible_only_in_the_window_that_drew_it() {
        let (one, two) = (WindowId::from(1), WindowId::from(2));
        let mut place = shown();
        let now = Instant::now();
        assert_eq!(place.window, None);
        place.drawn = true;
        place.drew(one, now);
        assert_eq!(place.window, Some(one));
        // Frames of another window say nothing about it.
        place.drew(two, now);
        assert_eq!(place.window, Some(one));
        // A frame without it: another tab is in front.
        place.drew(one, now);
        assert_eq!(place.window, None);
    }

    /// A plugin with a view of a certain kind of owner and window.
    fn plugin(events: Vec<Kind>, owner: AnyWeakEntity, window: Option<WindowId>) -> Plugin {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.lua"), "function view() end").unwrap();
        let package = Package {
            folder: dir.path().into(),
            name: "Test".into(),
            version: "1".into(),
            places: vec![Place::Dock],
            replaces: vec![],
            refresh: None,
            themes: vec![],
            events,
            files: vec![],
        };
        let (send, _) = async_channel::unbounded();
        let mut shown = Shown::new(owner);
        shown.window = window;
        Plugin {
            id: "test".into(),
            run: Some(Run {
                worker: Worker::start(package.clone(), "state".into(), send).unwrap(),
                alive: async_channel::bounded(1),
                files: HashMap::new(),
                revision: 0,
                slots: HashMap::from([((Place::Dock, EntityId::from(1)), shown)]),
                open: 0,
                waits: None,
                _replies: Task::ready(()),
            }),
            package: Some(package),
            revision: None,
            stopped: None,
            load: None,
        }
    }

    #[test]
    fn a_plugin_that_hangs_gives_its_parts_back() {
        let window = Some(WindowId::from(1));
        let mut plugin = plugin(vec![], AnyWeakEntity::new_invalid(), window);
        let run = plugin.run.as_mut().unwrap();
        let (dock, tab) = (EntityId::from(1), EntityId::from(2));
        let slot = (Place::TabContent, tab);
        let mut part = shown();
        part.window = window;
        run.slots.insert(slot, part);
        let start = Instant::now();
        assert!(!run.is_late(start + PATIENCE));
        // A part that asks nothing also has to notice.
        assert_eq!(run.ask((Place::Dock, dock), input("ready"), start), [tab]);
        assert!(run.ask(slot, input("ready"), start + BEAT).is_empty());
        assert!(!run.is_late(start + BEAT) && run.is_late(start + PATIENCE));
        // One of the two answers comes in time. That is enough for both.
        assert!(!run.heard(true, start + BEAT));
        assert!(!run.is_late(start + PATIENCE));
        // The other one is late. A click then was for what GladTerm drew.
        let late = start + BEAT + PATIENCE;
        assert!(run.is_late(late) && run.heard(true, late));
        assert_eq!(run.slots[&slot].since, late);
        // Nothing waits any more.
        assert!(!run.is_late(late + PATIENCE));
        run.worker.withdraw(slot);
        run.ask(slot, input("ready"), late);
        run.withdrawn(1);
        assert!(!run.is_late(late + PATIENCE));
    }

    #[test]
    fn the_choice_of_the_user_decides_before_the_order() {
        let part = Place::TabContent;
        let named = |id: &str, replaces| {
            let mut plugin = plugin(vec![], AnyWeakEntity::new_invalid(), None);
            plugin.id = id.into();
            plugin.package.as_mut().unwrap().replaces = replaces;
            plugin
        };
        let mut plugins = vec![
            named("one", vec![part]),
            named("two", vec![part]),
            named("other", vec![]),
        ];
        let owner = |plugins: &[Plugin], choice| {
            owning(plugins, part, choice).map(|plugin| plugin.id.clone())
        };
        assert_eq!(owner(&plugins, None).unwrap(), "two");
        assert_eq!(owner(&plugins, Some("one")).unwrap(), "one");
        assert_eq!(owner(&plugins, Some("")), None);
        // These are off or do not replace it.
        for gone in ["gone", "other"] {
            assert_eq!(owner(&plugins, Some(gone)).unwrap(), "two");
        }
        // It stopped and keeps its part.
        plugins[1].stopped = Some("no".into());
        assert_eq!(owner(&plugins, None).unwrap(), "two");
        // The last one still loads, or its folder cannot be read.
        plugins[2].package = None;
        assert_eq!(owner(&plugins, None).unwrap(), "other");
        assert_eq!(owner(&plugins, Some("one")).unwrap(), "one");
        plugins[2].stopped = Some("no".into());
        assert_eq!(owner(&plugins, None).unwrap(), "two");
        assert_eq!(owner(&plugins, Some("other")).unwrap(), "other");
    }

    #[test]
    fn nobody_listens_for_a_hidden_plugin_or_a_closed_window() {
        let closed = AnyWeakEntity::new_invalid;
        let events = vec![Kind::AgentStatus];
        for window in [None, Some(WindowId::from(1))] {
            let plugin = plugin(events.clone(), closed(), window);
            assert!(!plugin.hears(Kind::needs_service));
        }
    }

    #[test]
    fn frames_tell_about_the_pane_and_the_theme() {
        let window = WindowId::from(1);
        let mut host = Host::default();
        let theme = *Preferences::default().colors();
        let mut frame = |pane, theme| host.changes(window, pane, theme);
        // The first frame only says how things are.
        assert!(frame(Some((3, Some(5))), theme).is_empty());
        assert!(frame(Some((3, Some(5))), theme).is_empty());
        // A program in the same pane is no change of the focus.
        assert!(frame(Some((3, None)), theme).is_empty());
        let expected = [Event::focused(4, Some(6))];
        assert_eq!(frame(Some((4, Some(6))), theme), expected);
        assert!(frame(None, theme).is_empty());
        let mut other = theme;
        std::mem::swap(&mut other.foreground, &mut other.background);
        std::mem::swap(&mut other.status, &mut other.foreground);
        let expected = [Event::theme(!other.status.is_light())];
        assert_eq!(frame(None, other), expected);
        assert!(frame(None, other).is_empty());
    }

    #[test]
    fn all_views_share_the_same_ticks() {
        let mut beat = Beat::default();
        let start = beat.start;
        let ms = Duration::from_millis;
        assert_eq!(beat.next(), None);
        for i in 1..=5 {
            beat.add(EntityId::from(i), start + ms(40 * i));
        }
        beat.add(EntityId::from(6), start + ms(201));
        // An earlier wish of the same view counts.
        beat.add(EntityId::from(1), start + ms(900));
        assert_eq!(beat.next(), Some(start + ms(200)));
        assert!(beat.take(start + ms(199)).is_empty());
        assert_eq!(beat.take(start + ms(200)).len(), 5);
        assert_eq!(beat.next(), Some(start + ms(400)));
        assert_eq!(beat.take(start + ms(450)), [EntityId::from(6)]);
        assert_eq!(beat.next(), None);
    }
}
