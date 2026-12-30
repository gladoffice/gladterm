//! Only the main window writes the layout, optionally including its siblings. Terminal state belongs to the
//! running service. Never persist PTY text, drafts, arguments or plugin paths. An agent pane adds only the ID
//! and directory of its conversation.
pub(super) mod portable;
use super::{
    Access, Group, Mode, Panel, Placement, Settings, Tabs, docks, grid,
    resume::{Sleeping, within},
    wire,
};
use crate::{
    i18n::{msg, tr},
    platform::window::Placement as WindowPlacement,
    theme::Preferences,
};
use futures_util::{StreamExt, TryStreamExt, stream};
use gladterm_control::Conversation;
use gpui::{App, AppContext, Context, Task, TaskExt, Window, WindowHandle};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, Write},
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tempfile::NamedTempFile;

#[derive(Serialize, Deserialize)]
struct Tab {
    id: u64,
    access: Access,
    font: u8,
    #[serde(default)]
    chat: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    agent: Option<Conversation>,
    /// Only in a layout of `gladterm layout save`, to start a shell there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    directory: Option<PathBuf>,
}

// The service counts sessions from 1. Panes that wait to continue a
// conversation have no session, so their IDs start above any real one.
const SLEEPING: u64 = 1 << 32;

/// After this the user can close without saving.
const WRITE: Duration = Duration::from_secs(5);
#[cfg(target_os = "macos")]
pub(super) const LOGOUT: Duration = Duration::from_secs(2);

#[derive(Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(crate) enum SavedWindow {
    Layout {
        #[serde(flatten)]
        layout: Box<Workspace>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        windows: Vec<Workspace>,
    },
    Geometry {
        window: WindowPlacement,
    },
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Workspace {
    #[serde(skip_serializing_if = "Option::is_none")]
    window: Option<WindowPlacement>,
    instance: String,
    active: Option<u64>,
    tabs: Vec<Tab>,
    #[serde(default, deserialize_with = "docks::stored_tools")]
    tools: Vec<(u64, docks::Item)>,
    groups: Vec<Group>,
    docks: docks::Snapshot,
    /// Tabs without a session whose agents can continue.
    #[serde(skip)]
    sleeping: Vec<Tab>,
}

fn location() -> io::Result<PathBuf> {
    Ok(crate::platform::files::state_dir()?.join("last-window.json"))
}

impl SavedWindow {
    pub(crate) fn placement(&self) -> Option<WindowPlacement> {
        match self {
            Self::Layout { layout, .. } => layout.window,
            Self::Geometry { window } => Some(*window),
        }
    }

    pub(crate) fn read() -> io::Result<Option<Self>> {
        Self::read_from(&location()?)
    }

    fn read_from(path: &std::path::Path) -> io::Result<Option<Self>> {
        let file = match fs::File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        Ok(Some(serde_json::from_reader(io::BufReader::new(file))?))
    }
}

/// Copy a layout that this version cannot read before it gets replaced. A
/// newer version may have written it.
fn keep_damaged(path: &std::path::Path) -> io::Result<()> {
    match fs::read(path) {
        Ok(bytes) if serde_json::from_slice::<SavedWindow>(&bytes).is_err() => {
            crate::platform::files::backup(path, &bytes)
        }
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// What the layout file should hold from now on. Without a layout it goes away.
pub(super) struct Snapshot {
    number: u64,
    saved: Option<SavedWindow>,
}

impl Snapshot {
    /// Take it in the thread of the interface, where the layout changes.
    fn new(saved: Option<SavedWindow>) -> Self {
        static TAKEN: AtomicU64 = AtomicU64::new(1);
        let number = TAKEN.fetch_add(1, Ordering::Relaxed);
        Self { number, saved }
    }

    /// Note what the agent in a session shows at the end, if anything. Only the
    /// pane that controls the session knows, not those that watch it.
    fn learn(&mut self, instance: &str, id: u64, access: Access, agent: Option<&Conversation>) {
        let Some(SavedWindow::Layout { layout, windows }) = &mut self.saved else {
            return;
        };
        for layout in std::iter::once(&mut **layout).chain(windows) {
            for tab in &mut layout.tabs {
                if layout.instance == instance && (tab.id, tab.access) == (id, access) {
                    tab.agent = agent.cloned();
                }
            }
        }
    }

    /// Windows can wait for a file that another program has open. Whichever
    /// thread gets here first, an older layout never replaces a newer one.
    pub fn store(&self, closing: bool) -> io::Result<()> {
        static STORED: Mutex<(u64, Option<Vec<u8>>)> = Mutex::new((0, None));
        let data = self.saved.as_ref().map(serde_json::to_vec).transpose()?;
        let mut stored = STORED.lock().unwrap();
        let first = stored.0 == 0;
        if !must_write(&mut stored, self.number, &data, closing) {
            return Ok(());
        }
        let path = location()?;
        // Later in this run the file is one of ours.
        if first {
            keep_damaged(&path)?;
        }
        write(&path, data.as_deref())?;
        *stored = (self.number, data);
        Ok(())
    }
}

/// Skip what this process wrote last, unless a window closes: another process
/// can have replaced the file. A skipped layout still is the newest one.
fn must_write(
    stored: &mut (u64, Option<Vec<u8>>),
    number: u64,
    data: &Option<Vec<u8>>,
    closing: bool,
) -> bool {
    if stored.0 > number {
        return false;
    }
    let same = stored.0 != 0 && !closing && stored.1 == *data;
    if same {
        stored.0 = number;
    }
    !same
}

fn write(path: &std::path::Path, data: Option<&[u8]>) -> io::Result<()> {
    if let Some(data) = data {
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut file = NamedTempFile::new_in(dir)?;
        file.write_all(data)?;
        crate::platform::files::publish(file, path)?;
    } else if let Err(e) = fs::remove_file(path)
        && e.kind() != io::ErrorKind::NotFound
    {
        return Err(e);
    }
    Ok(())
}

/// A pane and its session, by service and number.
pub(super) type OpenPane = (u64, Option<(String, u64)>);

impl Workspace {
    // Every window opens and loads on its own. Keep new tools in one of them
    // from taking an ID that another is still about to restore.
    fn reserve_ids(&self) {
        let tools = self.tools.iter().map(|(_, item)| item);
        for item in tools.chain(self.docks.items()) {
            item.reserve_id();
        }
    }

    fn retain_sessions(&mut self, instance: &str, live: &[wire::Entry], resume: bool) -> bool {
        // Built-in tools are local. A replacement daemon may reuse PTY numbers.
        let same_service = self.instance == instance;
        let had_sessions = !self.tabs.is_empty();
        // On the same service a missing session was ended on purpose. Another
        // window gets here twice and keeps what the first time found.
        self.sleeping.extend(self.tabs.extract_if(.., |tab| {
            resume && tab.agent.is_some() && (!same_service || tab.id >= SLEEPING)
        }));
        if !same_service {
            self.tabs.clear();
            instance.clone_into(&mut self.instance);
        }
        let mut seen = HashSet::new();
        self.tabs.retain_mut(|tab| {
            let Ok(i) = live.binary_search_by_key(&tab.id, |s| s.id) else {
                return false;
            };
            // Never promote a saved observer, even if the owner went away.
            if live[i].controlled {
                tab.access = Access::Watch;
            }
            seen.insert(tab.id)
        });
        had_sessions && self.is_empty()
    }

    fn is_empty(&self) -> bool {
        self.tabs.is_empty() && self.tools.is_empty() && self.sleeping.is_empty()
    }

    async fn connect(&self, path: &str) -> io::Result<Vec<wire::Session>> {
        // Bound simultaneous SSH channel opens, preserving the saved order.
        // On any failure drop all partial claims before offering Retry.
        let instance = self.instance.as_str();
        let mut requests = Vec::with_capacity(self.tabs.len());
        for tab in &self.tabs {
            requests.push(wire::Session::connect(
                path,
                tab.id,
                tab.access,
                Some(instance),
            ));
        }
        stream::iter(requests).buffered(8).try_collect().await
    }
}

// Save PTYs by daemon ID and allocate unused IDs for built-in views.
fn saved_tools(
    tools: &HashMap<u64, docks::Item>,
    ids: &mut HashMap<u64, u64>,
) -> Vec<(u64, docks::Item)> {
    let sessions: HashSet<_> = ids.values().copied().collect();
    tools
        .iter()
        .filter(|(_, item)| !matches!(item, docks::Item::Plugin(_) | docks::Item::Agent(..)))
        .zip((0..).filter(|id| !sessions.contains(id)))
        .map(|((&key, item), id)| {
            ids.insert(key, id);
            (id, item.clone())
        })
        .collect()
}

// A stack or split can contain local terminals, other hosts and tools.
// Keep the active group when only its focused view was removed.
fn mapped_groups(
    groups: impl IntoIterator<Item = Group>,
    active: Option<u64>,
    ids: &HashMap<u64, u64>,
) -> (Vec<Group>, Option<u64>) {
    let mut remaining = ids.keys().copied().collect();
    let mut selected = None;
    let mut mapped = Vec::new();
    for group in groups {
        let focused = Some(group.selected) == active;
        if let Some(mut group) = group.retain(&mut remaining) {
            group.remap(ids);
            if focused {
                selected = Some(group.selected);
            }
            mapped.push(group);
        }
    }
    for id in remaining {
        mapped.push(Group::new(ids[&id]));
    }
    let selected = selected.or_else(|| mapped.first().map(|g| g.selected));
    (mapped, selected)
}

impl Tabs {
    fn layout(&self, instance: &str, window: Option<WindowPlacement>, cx: &App) -> Workspace {
        let local: Vec<_> = self
            .pages
            .iter()
            .filter_map(|(key, page)| {
                let page = page.read(cx);
                (page.route == self.primary).then_some((*key, page))
            })
            .collect();
        let resume = self.can_resume(cx);
        let mut asleep = SLEEPING..;
        let mut ids = local
            .iter()
            .map(|(key, page)| {
                // The number belongs to a service that has been replaced. The new
                // one uses it for another session.
                let lost = page.view.instance != instance;
                let id = asleep.by_ref().take(lost.into()).next();
                (*key, id.unwrap_or(page.view.id))
            })
            .collect::<HashMap<_, _>>();
        let tools = saved_tools(&self.tools, &mut ids);
        let sleeping: Vec<_> = self
            .tools
            .iter()
            .filter_map(|(&key, item)| match item {
                docks::Item::Agent(_, saved) if resume => Some((key, saved)),
                _ => None,
            })
            .zip(asleep)
            .map(|((key, saved), id)| {
                ids.insert(key, id);
                Tab {
                    id,
                    access: Access::Control,
                    font: saved.font,
                    chat: saved.chat,
                    agent: Some(saved.conversation.clone()),
                    directory: None,
                }
            })
            .collect();
        let (groups, active) = mapped_groups(
            self.groups.iter().cloned(),
            self.groups.get(self.group).map(|g| g.selected),
            &ids,
        );
        Workspace {
            window,
            instance: instance.to_owned(),
            active,
            groups,
            tools,
            docks: self.docks.snapshot(cx),
            sleeping: Vec::new(),
            tabs: local
                .into_iter()
                .map(|(key, page)| Tab {
                    id: ids[&key],
                    access: page.view.access,
                    font: page.grid.metrics.font as u8,
                    chat: matches!(page.mode, Mode::Chat(_) | Mode::Sleeping),
                    agent: page.agent.conversation().filter(|_| resume).cloned(),
                    directory: None,
                })
                .chain(sleeping)
                .collect(),
        }
    }

    pub(super) fn reset_layout(
        &mut self,
        sidebar: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let keep = self
            .active_page()
            .or_else(|| {
                self.pages
                    .iter()
                    .find(|(id, _)| Some(*id) == self.last_terminal)
            })
            .or_else(|| self.pages.first())
            .map(|(id, _)| *id);
        self.check_reset(&keep.into_iter().collect(), cx)?;
        self.keep_only(&keep.into_iter().collect(), w, cx);
        if sidebar {
            self.default_sidebar();
        }
        if let Some(id) = keep {
            self.select_view(id, w, cx);
        } else {
            self.refresh_layout(w, cx);
            self.connect(None, Placement::Tab, w, cx);
        }
        Ok(())
    }

    /// Whether everything except these terminals can leave the window.
    fn check_reset(&self, keep: &HashSet<u64>, cx: &App) -> anyhow::Result<()> {
        let busy = tr("Finish the current operation before resetting the layout.");
        anyhow::ensure!(
            self.dialog.is_none()
                && self.panel.is_none()
                && !self.tool_composing(cx)
                && self.pages.iter().all(|(_, p)| {
                    let p = p.read(cx);
                    p.handoff.is_none()
                        && !p.composing(cx)
                        && !matches!(p.mode, Mode::Review { .. } | Mode::Sending { .. })
                }),
            busy
        );
        anyhow::ensure!(
            self.pages
                .iter()
                .all(|(id, p)| keep.contains(id) || !p.read(cx).conversation.has_draft(cx)),
            tr("Save or clear drafts in other tabs before resetting the layout.")
        );
        self.docks.check_reset(cx)
    }

    /// Remove all views and the other terminals. Their sessions keep running.
    fn keep_only(&mut self, keep: &HashSet<u64>, w: &mut Window, cx: &mut Context<Self>) {
        let remove = self
            .pages
            .iter()
            .map(|(id, _)| *id)
            .chain(self.tools.keys().copied())
            .filter(|id| !keep.contains(id))
            .collect();
        self.dismiss_menu(w, cx);
        self.input_menu = None;
        self.drag = None;
        self.zoomed = None;
        self.remember_closed(&remove, cx);
        self.docks = docks::Docks::new(self.docks.project.clone());
        self.remove_pages(&remove, w, cx);
    }

    /// Save the layout as it is now, before a window closes. Only the task waits
    /// for the service and the file system.
    pub(super) fn save_closing(&self, w: &Window, cx: &mut Context<Self>) -> Task<io::Result<()>> {
        let mut snapshot = match self.snapshot(w, cx) {
            Ok(Some(snapshot)) => snapshot,
            Ok(None) => return Task::ready(Ok(())),
            Err(e) => return Task::ready(Err(e)),
        };
        let agents = self.read_all_agents(true, cx);
        cx.spawn(async move |_, cx| {
            let agents = agents.await;
            cx.update(|cx| {
                for page in agents {
                    let page = page.read(cx);
                    let (view, agent) = (&page.view, page.agent.conversation());
                    snapshot.learn(&view.instance, view.id, view.access, agent);
                }
            });
            let store = cx.background_spawn(async move { snapshot.store(true) });
            within(WRITE, store)
                .await
                .unwrap_or_else(|| Err(io::ErrorKind::TimedOut.into()))
        })
    }

    /// None leaves the file alone.
    pub(super) fn snapshot(&self, w: &Window, cx: &mut App) -> io::Result<Option<Snapshot>> {
        let Some(instance) = self.primary_instance.clone().filter(|_| !self.temporary) else {
            return Ok(None);
        };
        let preferences = cx.global::<Preferences>();
        let geometry = preferences.remember_window;
        let window = geometry.then(|| WindowPlacement::capture(w, cx));
        let saved = if preferences.restore_layout {
            let mut windows = Vec::new();
            if preferences.restore_windows && self.primary.host().is_none() {
                for other in cx.windows().iter().filter_map(|h| h.downcast::<Tabs>()) {
                    if other.window_id() == w.window_handle().window_id() {
                        continue;
                    }
                    let snapshot = other
                        .update(cx, |tabs, window, cx| {
                            if tabs.primary != self.primary
                                || tabs
                                    .primary_instance
                                    .as_deref()
                                    .is_some_and(|id| *id != *instance)
                            {
                                return None;
                            }
                            let bounds = geometry.then(|| WindowPlacement::capture(window, cx));
                            let layout = tabs.layout(&instance, bounds, cx);
                            (!layout.groups.is_empty() || layout.docks.has_tools())
                                .then_some(layout)
                        })
                        .map_err(|e| io::Error::other(e.to_string()))?;
                    windows.extend(snapshot);
                }
            }
            Some(SavedWindow::Layout {
                layout: Box::new(self.layout(&instance, window, cx)),
                windows,
            })
        } else {
            window.map(|window| SavedWindow::Geometry { window })
        };
        Ok(Some(Snapshot::new(saved)))
    }

    /// The panes of all tabs with their sessions. A saved agent that wakes has a
    /// session that an older layout does not name.
    pub(super) fn panes(&self, cx: &App) -> HashSet<OpenPane> {
        let terminals = self.pages.iter().map(|(key, page)| {
            let view = &page.read(cx).view;
            (*key, Some((view.instance.clone(), view.id)))
        });
        let tools = self.tools.keys().map(|key| (*key, None));
        terminals.chain(tools).collect()
    }

    /// Returns true if the window can close at once. Otherwise it closes after
    /// its layout is saved, or shows why that failed.
    pub(super) fn save_before_close(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // A replacement can start while a question about closing is open.
        if self.search_saving(cx) {
            self.show(window, cx);
            return false;
        }
        if !self.window_answered(window, cx) {
            return false;
        }
        if self.temporary || self.primary_instance.is_none() {
            return !self.stop_transfer(window, cx);
        }
        let panes = self.panes(cx);
        let save = self.save_closing(window, cx);
        self.present(Panel::Closing, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let saved = save.await;
            let _ = this.update_in(cx, |tabs, w, cx| {
                if let Err(e) = saved {
                    tabs.present(Panel::SaveFailed(e.to_string()), w, cx);
                } else if tabs.may_go(&panes, w, cx) && !tabs.stop_transfer(w, cx) {
                    w.remove_window();
                }
            });
        })
        .detach();
        false
    }

    /// Whether the window can go after its layout was saved with these panes.
    /// Commands and other windows can change something meanwhile.
    pub(super) fn may_go(
        &mut self,
        panes: &HashSet<OpenPane>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.search_saving(cx) {
            self.show(w, cx);
            return false;
        }
        if !self.panes(cx).is_subset(panes) {
            return self.save_before_close(w, cx);
        }
        self.window_answered(w, cx)
    }

    /// The system ends the program right after this answer, so here alone the
    /// window has to wait, but not for long.
    #[cfg(target_os = "macos")]
    pub(super) fn save_at_logout(
        &mut self,
        until: std::time::Instant,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let saved = self.snapshot(w, cx).and_then(|snapshot| {
            let Some(snapshot) = snapshot else {
                return Ok(());
            };
            let store = cx.background_spawn(async move { snapshot.store(true) });
            async_io::block_on(within(
                until.saturating_duration_since(std::time::Instant::now()),
                store,
            ))
            .unwrap_or_else(|| Err(io::ErrorKind::TimedOut.into()))
        });
        // A full or missing disk must not stop the logout.
        if let Err(e) = saved {
            eprintln!("Cannot save the window layout. {e}");
        }
        !self.stop_transfer(w, cx)
    }

    fn reopen_window(&self, layout: Workspace, cx: &mut Context<Self>) {
        let placement = layout
            .window
            .filter(|_| cx.global::<Preferences>().remember_window);
        let opened = self.open_blank(placement, false, cx, move |tabs, w, cx| {
            tabs.reopen(
                Ok(Some(SavedWindow::Layout {
                    layout: Box::new(layout),
                    windows: Vec::new(),
                })),
                w,
                cx,
            );
        });
        match opened {
            Ok(task) => task.detach_and_log_err(cx),
            Err(e) => eprintln!("Cannot reopen GladTerm window: {e}"),
        }
    }

    /// Open another window of this service and fill it before it is drawn.
    fn open_blank(
        &self,
        placement: Option<WindowPlacement>,
        focus: bool,
        cx: &mut Context<Self>,
        fill: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> io::Result<Task<anyhow::Result<WindowHandle<Self>>>> {
        let app_id = gladterm_control::app_id()?;
        let bounds = crate::window_bounds(placement, cx);
        let mut options = crate::desktop_options(app_id, bounds, cx);
        options.focus = focus;
        let primary = self.primary.clone();
        let project = self.docks.project.clone();
        Ok(cx.open_window(options, move |w, cx| {
            cx.new(|cx| {
                let mut tabs = Self::blank(primary, project, true, w, cx);
                fill(&mut tabs, w, cx);
                tabs
            })
        }))
    }

    pub(super) fn reopen(
        &mut self,
        saved: io::Result<Option<SavedWindow>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.present(Panel::Busy, window, cx);
        let path = self.primary.path().to_owned();
        let saved = if cx.global::<Preferences>().restore_layout {
            saved
        } else {
            Ok(None)
        };
        if let Ok(Some(SavedWindow::Layout { layout, windows })) = &saved {
            layout.reserve_ids();
            windows.iter().for_each(Workspace::reserve_ids);
        }
        let resume = self.can_resume(cx);
        let job = cx.background_spawn(async move {
            let list = wire::SessionList::load(&path).await?;
            let layout = saved.map_err(|error| {
                io::Error::other(msg(
                    "Cannot read last-window.json ({}). Open Sessions or repair the file and reopen GladTerm.",
                    &[&error],
                ))
            })?;
            let saved = if let Some(SavedWindow::Layout { mut layout, mut windows }) = layout {
                let needs_shell = layout.retain_sessions(&list.instance, &list.entries, resume);
                let sessions = layout.connect(&path).await?;
                // Do not open an empty window for a shell the user has ended.
                windows.retain_mut(|extra| {
                    extra.retain_sessions(&list.instance, &list.entries, resume);
                    !extra.is_empty() || extra.docks.has_tools()
                });
                Some((layout, sessions, needs_shell, windows))
            } else {
                None
            };
            Ok::<_, io::Error>((list.instance, saved))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if matches!(this.panel, Some(Panel::Closing)) {
                    return this.finish_pending(None, window, cx);
                }
                let (layout, sessions, needs_shell, windows) = match result {
                    Ok((_, Some(saved))) => saved,
                    Ok((instance, None)) => {
                        if cx.global::<Preferences>().default_sidebar {
                            this.default_sidebar();
                        }
                        return this.connect(None, Placement::First(instance), window, cx);
                    }
                    Err(e) => {
                        this.display_sessions();
                        return this.present(Panel::Error(e.to_string()), window, cx);
                    }
                };
                if cx.global::<Preferences>().restore_windows {
                    for extra in windows {
                        this.reopen_window(extra, cx);
                    }
                }
                if needs_shell {
                    this.restore_docks(layout.docks, cx);
                    return this.connect(None, Placement::First(layout.instance), window, cx);
                }
                this.adopt(*layout, true, HashMap::new(), sessions, window, cx);
            });
        })
        .detach();
    }

    /// Add the tabs of a layout. `keys` names terminals that are here already.
    /// The sessions belong to `layout.tabs` in the same order.
    fn adopt(
        &mut self,
        layout: Workspace,
        docks: bool,
        mut keys: HashMap<u64, u64>,
        sessions: Vec<wire::Session>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if docks {
            self.restore_docks(layout.docks, cx);
        } else {
            self.remember_views(layout.docks);
        }
        self.primary_instance = Some(layout.instance);
        for (tab, session) in layout.tabs.into_iter().zip(sessions) {
            self.next_key += 1;
            keys.insert(tab.id, self.next_key);
            let agent = tab.agent;
            self.push(
                self.next_key,
                self.primary.clone(),
                session,
                Settings {
                    rich: tab.chat,
                    metrics: grid::Metrics::configured(cx, Some(tab.font.into())),
                },
                window,
                cx,
            );
            if let Some((_, page)) = self.pages.last() {
                page.update(cx, |page, _| page.restore_agent(agent));
            }
        }
        for tab in layout.sleeping {
            let Some(conversation) = tab.agent else {
                continue;
            };
            self.next_key += 1;
            keys.insert(tab.id, self.next_key);
            let saved = Sleeping::new(conversation, tab.chat, tab.font);
            self.tools.insert(self.next_key, docks::Item::agent(saved));
        }
        for (id, item) in layout.tools {
            if keys.contains_key(&id)
                || self.docks.edge(&item).is_some()
                || self.tools.values().any(|other| other == &item)
            {
                continue;
            }
            self.next_key += 1;
            keys.insert(id, self.next_key);
            self.tools.insert(self.next_key, item);
        }
        let (groups, active) = mapped_groups(layout.groups, layout.active, &keys);
        self.groups.extend(groups);
        if let Some(key) = active {
            self.panel = None;
            self.select_view(key, window, cx);
        } else {
            self.show(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::Kind;

    #[test]
    fn upgrade_restores_an_alpha_tab_and_protects_the_previous_layout() -> io::Result<()> {
        let slot = serde_json::json!({"size":252,"items":[],"selected":null});
        let alpha = serde_json::json!({
            "instance":"demo","active":7,
            "tabs":[{"id":7,"font":19,"access":"control","chat":false}],
            "groups":[{"tree":{"Pane":7},"selected":7}],
            "docks":{"root":"/","slots":[slot,slot,slot],"panes":[]}
        });
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("last-window.json");
        fs::write(&file, alpha.to_string())?;
        let read = || SavedWindow::read_from(&file);
        let mut current = serde_json::to_value(read()?.unwrap())?;
        current["tabs"][0]["future"] = true.into();
        let current = serde_json::to_vec(&current)?;
        write(&file, Some(&current))?;
        let Some(SavedWindow::Layout { mut layout, .. }) = read()? else {
            panic!()
        };
        let live: Vec<wire::Entry> =
            serde_json::from_str(r#"[{"id":7,"command":"sh","pid":11,"controlled":false}]"#)?;
        layout.retain_sessions("demo", &live, false);
        assert_eq!(layout.active, Some(layout.tabs[0].id));
        assert_eq!(layout.tabs[0].font, 19);
        assert_eq!(layout.groups[0].selected, 7);

        keep_damaged(&file)?;
        assert_eq!(fs::read_dir(dir.path())?.count(), 1);
        let copy = |end: &str| fs::read(file.with_added_extension(end)).ok();
        let damage = |bad: &[u8]| {
            fs::write(&file, bad)?;
            assert!(read().is_err());
            keep_damaged(&file)?;
            write(&file, Some(&current))?;
            assert!(read()?.is_some());
            io::Result::Ok(())
        };
        // An empty file has nothing to keep, and one copy of the same is enough.
        damage(b"")?;
        assert_eq!(copy("backup"), None);
        for n in [1, 1, 2, 3, 4, 5, 6] {
            damage(format!("broken {n}").as_bytes())?;
        }
        assert_eq!(copy("backup").unwrap(), b"broken 1");
        for (end, n) in [(2, 2), (3, 3), (4, 4), (5, 6)] {
            let expected = format!("broken {n}");
            assert_eq!(copy(&format!("backup-{end}")).unwrap(), expected.as_bytes());
        }
        assert_eq!(fs::read_dir(dir.path())?.count(), 6);
        Ok(())
    }

    #[test]
    fn published_layout_and_numbered_panes_keep_their_own_ids() {
        let saved = NamedTempFile::new().unwrap();
        let data = serde_json::json!({
            "instance":"demo","tabs":[],"groups":[],"active":null,
            "tools":[[0,{"Builtin":"Files"}],[1,"Sessions"],[2,{"Tool":["Files",18]}]],
            "docks":{"root":"/","slots":(0..3).map(|_|serde_json::json!({"size":252,"items":[],"selected":null})).collect::<Vec<_>>()}
        });
        serde_json::to_writer(saved.as_file(), &data).unwrap();
        let SavedWindow::Layout { layout: w, .. } =
            serde_json::from_reader(saved.reopen().unwrap()).unwrap()
        else {
            panic!()
        };
        assert_eq!(w.tools[0].1, docks::Item::Builtin(Kind::Files, 1));
        assert_eq!(w.tools[1].1, docks::Item::Sessions(0));
        assert_eq!(w.tools[2].1, docks::Item::Builtin(Kind::Files, 18));
    }

    #[test]
    fn an_old_layout_opens_without_its_notification_panes() {
        let empty = serde_json::json!({"size":252,"items":[],"selected":null});
        let saved = |tools, dock| {
            serde_json::from_value::<Workspace>(serde_json::json!({
                "instance":"demo","tabs":[],"groups":[],"active":null,"tools":tools,
                "docks":{"root":"/","slots":[dock, empty, empty]}
            }))
            .unwrap()
        };
        let tree = serde_json::json!({"Split":{"axis":"Down","fraction":0.5,"panes":[
            {"Stack":{"tabs":[0,1],"selected":0}},{"Stack":{"tabs":[2,3],"selected":3}}]}});
        let layout = saved(
            serde_json::json!([[0,"Inbox"],[1,{"Tool":["Files",7]}]]),
            serde_json::json!({"size":304,"selected":"Inbox","tree":tree,
                "items":["Inbox",{"Tool":["Files",5]},{"Tool":["Git",6]},{"SessionPane":9}]}),
        );
        assert_eq!(layout.tools, [(1, docks::Item::Builtin(Kind::Files, 7))]);
        let dock = &serde_json::to_value(&layout.docks).unwrap()["slots"][0];
        assert_eq!(
            *dock,
            serde_json::json!({"size":304.0,"selected":null,
                "items":[{"Tool":["Files",5]},{"Tool":["Git",6]},{"SessionPane":9}],
                "tree":{"Split":{"axis":"Down","fraction":0.5,"panes":[
                    {"Pane":0},{"Stack":{"tabs":[1,2],"selected":2}}]}}})
        );
        let alone = serde_json::json!({"size":304,"items":["Inbox"],"selected":"Inbox",
            "tree":{"Pane":0}});
        let layout = saved(serde_json::json!([]), alone);
        assert!(layout.is_empty() && !layout.docks.has_tools());
    }

    #[test]
    fn an_older_layout_stays_out_after_an_unchanged_one() {
        let (a, b) = (Some(b"a".to_vec()), Some(b"b".to_vec()));
        assert!(must_write(&mut (0, None), 1, &None, false));
        let mut stored = (1, a.clone());
        assert!(must_write(&mut stored, 2, &b, false));
        assert!(must_write(&mut stored, 2, &a, true));
        // A closing window took layout 2 and still waits for its agents.
        assert!(!must_write(&mut stored, 3, &a, false));
        assert!(!must_write(&mut stored, 2, &b, true));
    }

    #[test]
    fn a_closing_window_saves_what_its_agents_show_at_the_end() {
        let agent = |id: &str| serde_json::json!({"agent":"claude","directory":"/tmp","launcher":true,"id":id});
        let known = agent("0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01");
        let later = agent("0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f02");
        let slot = serde_json::json!({"size":252,"items":[],"selected":null});
        let layout = |ids: &[u64]| {
            let tabs: Vec<_> = ids
                .iter()
                .map(|id| serde_json::json!({"id":id,"access":"control","font":14,"agent":known}))
                .collect();
            serde_json::from_value::<Workspace>(serde_json::json!({
                "instance":"demo","tabs":tabs,"groups":[],"active":null,
                "docks":{"root":"/","slots":[slot, slot, slot]}
            }))
            .unwrap()
        };
        let mut snapshot = Snapshot::new(Some(SavedWindow::Layout {
            layout: Box::new(layout(&[1, 2, 3])),
            windows: vec![layout(&[4])],
        }));
        let mut show = |instance: &str, id, agent: Option<&serde_json::Value>| {
            let agent = agent.map(|agent| serde_json::from_value(agent.clone()).unwrap());
            snapshot.learn(instance, id, Access::Control, agent.as_ref());
        };
        show("demo", 1, Some(&later));
        show("demo", 2, None);
        show("other", 3, Some(&later));
        show("demo", 4, Some(&later));
        let saved = serde_json::to_value(&snapshot.saved).unwrap();
        let agent = |tabs: &serde_json::Value, i: usize| tabs[i]["agent"].clone();
        assert_eq!(agent(&saved["tabs"], 0), later);
        assert!(agent(&saved["tabs"], 1).is_null());
        // Without an answer the last known conversation stays.
        assert_eq!(agent(&saved["tabs"], 2), known);
        assert_eq!(agent(&saved["windows"][0]["tabs"], 0), later);
    }

    #[test]
    fn only_agents_of_a_lost_service_wait_to_continue() {
        let agent = serde_json::json!({"agent":"claude","directory":"/tmp","launcher":true,
            "id":"0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01"});
        let tab = |id: u64| serde_json::json!({"id":id,"access":"control","font":14});
        let resumable = |id: u64| {
            let mut tab = tab(id);
            tab["agent"] = agent.clone();
            tab
        };
        let slot = serde_json::json!({"size":252,"items":[],"selected":null});
        let saved = serde_json::json!({
            "instance":"old","tabs":[tab(1),resumable(2),resumable(3),resumable(SLEEPING)],
            "groups":[],"active":null,"tools":[],
            "docks":{"root":"/","slots":[slot, slot, slot]}
        });
        let restore = |instance: &str, resume| {
            let live = serde_json::json!([{"id":2,"command":"bash","pid":9,"controlled":false}]);
            let live: Vec<wire::Entry> = serde_json::from_value(live).unwrap();
            let mut saved: Workspace = serde_json::from_value(saved.clone()).unwrap();
            let shell = saved.retain_sessions(instance, &live, resume);
            let ids = |tabs: Vec<Tab>| tabs.iter().map(|tab| tab.id).collect::<Vec<_>>();
            (ids(saved.tabs), ids(saved.sleeping), shell)
        };
        assert_eq!(restore("new", true), (vec![], vec![2, 3, SLEEPING], false));
        assert_eq!(restore("new", false), (vec![], vec![], true));
        // Session 2 still runs. The user ended session 3.
        assert_eq!(restore("old", true), (vec![2], vec![SLEEPING], false));
        assert_eq!(restore("old", false), (vec![2], vec![], false));
        // The main window prepares the layouts of the others, which do it again.
        let mut other: Workspace = serde_json::from_value(saved.clone()).unwrap();
        for _ in 0..2 {
            other.retain_sessions("new", &[], true);
            let waiting: Vec<_> = other.sleeping.iter().map(|tab| tab.id).collect();
            assert_eq!(waiting, [2, 3, SLEEPING]);
            assert!(!other.is_empty());
        }
    }

    #[test]
    fn reserved_ids_cover_tools_and_docks_that_have_not_opened_yet() {
        let slot = |items| serde_json::json!({"size":252,"items":items,"selected":null});
        let saved: Workspace = serde_json::from_value(serde_json::json!({
            "instance":"demo","tabs":[],"groups":[],"active":null,
            "tools":[[0,{"Tool":["Files",9000]}]],
            "docks":{"root":"/","slots":[
                slot(serde_json::json!([])),
                slot(serde_json::json!([{"Tool":["Editor",9005]}])),
                slot(serde_json::json!([])),
            ]}
        }))
        .unwrap();
        saved.reserve_ids();
        let docks::Item::Builtin(_, id) = docks::Item::Builtin(Kind::Editor, 0).fresh() else {
            panic!()
        };
        assert!(id > 9005);
    }

    #[test]
    fn reopening_after_the_last_shell_exits_keeps_the_focused_tool_group() {
        let tools = HashMap::from([
            (1, docks::Item::Builtin(Kind::Files, 8)),
            (2, docks::Item::Builtin(Kind::Editor, 9)),
            (3, docks::Item::Plugin("custom".into())),
        ]);
        let mut mixed = Group::new(2);
        mixed.tree.stack(2, 3);
        mixed.tree.stack(3, 4);
        mixed.selected = 4;
        let mut ids = HashMap::from([(4, 1)]);
        let saved = saved_tools(&tools, &mut ids);
        let (groups, active) = mapped_groups([Group::new(1), mixed], Some(4), &ids);
        assert_eq!(saved.len(), 2);
        assert_eq!(groups[1].tree.members(1), [ids[&2], 1]);
        assert_eq!(active, Some(1));

        let file = NamedTempFile::new().unwrap();
        serde_json::to_writer(file.as_file(), &(groups, active)).unwrap();
        let (groups, active): (Vec<Group>, Option<u64>) =
            serde_json::from_reader(file.reopen().unwrap()).unwrap();
        let keys = saved
            .iter()
            .enumerate()
            .map(|(i, (id, _))| (*id, i as u64 + 1))
            .collect();
        let (groups, active) = mapped_groups(groups, active, &keys);
        assert_eq!(groups.len(), 2);
        assert_eq!(active, Some(groups[1].selected));
        assert_eq!(
            saved[active.unwrap() as usize - 1].1,
            docks::Item::Builtin(Kind::Editor, 9)
        );
    }
}
