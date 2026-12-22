//! Only the main window writes the layout, optionally including its siblings. Terminal state belongs to the
//! running service. Never persist PTY text, drafts, arguments or plugin paths.
use super::{Access, Group, Mode, Panel, Placement, Settings, Tabs, docks, grid, wire};
use crate::{
    i18n::{msg, tr},
    platform::window::Placement as WindowPlacement,
    theme::Preferences,
};
use futures_util::{StreamExt, TryStreamExt, stream};
use gpui::{App, AppContext, Context, TaskExt, Window};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, Write},
    path::PathBuf,
};
use tempfile::NamedTempFile;

#[derive(Serialize, Deserialize)]
struct Tab {
    id: u64,
    access: Access,
    font: u8,
    #[serde(default)]
    chat: bool,
}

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
    #[serde(default)]
    tools: Vec<(u64, docks::Item)>,
    groups: Vec<Group>,
    docks: docks::Snapshot,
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
        let path = location()?;
        let file = match fs::File::open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        Ok(Some(serde_json::from_reader(io::BufReader::new(file))?))
    }

    fn save(&self) -> io::Result<()> {
        let path = location()?;
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut file = NamedTempFile::new_in(dir)?;
        file.write_all(&serde_json::to_vec(self)?)?;
        file.persist(path)?;
        Ok(())
    }
}
impl Workspace {
    // Every window opens and loads on its own. Keep new tools in one of them
    // from taking an ID that another is still about to restore.
    fn reserve_ids(&self) {
        let tools = self.tools.iter().map(|(_, item)| item);
        for item in tools.chain(self.docks.items()) {
            item.reserve_id();
        }
    }

    fn retain_sessions(&mut self, list: &wire::SessionList) -> bool {
        // Built-in tools are local. A replacement daemon may reuse PTY numbers.
        let same_service = self.instance == list.instance;
        let had_sessions = !self.tabs.is_empty();
        if !same_service {
            self.tabs.clear();
            self.instance.clone_from(&list.instance);
        }
        let mut seen = HashSet::new();
        self.tabs.retain_mut(|tab| {
            let Ok(i) = list.entries.binary_search_by_key(&tab.id, |s| s.id) else {
                return false;
            };
            // Never promote a saved observer, even if the owner went away.
            if list.entries[i].controlled {
                tab.access = Access::Watch;
            }
            seen.insert(tab.id)
        });
        had_sessions && self.tabs.is_empty() && self.tools.is_empty()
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
        .filter(|(_, item)| !matches!(item, docks::Item::Plugin(_)))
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
        let mut ids = local
            .iter()
            .map(|(key, page)| (*key, page.view.id))
            .collect::<HashMap<_, _>>();
        let tools = saved_tools(&self.tools, &mut ids);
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
            tabs: local
                .into_iter()
                .map(|(_, page)| Tab {
                    id: page.view.id,
                    access: page.view.access,
                    font: page.grid.metrics.font as u8,
                    chat: matches!(page.mode, Mode::Chat(_) | Mode::Sleeping),
                })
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
                .all(|(id, p)| Some(*id) == keep || !p.read(cx).conversation.has_draft(cx)),
            tr("Save or clear drafts in other tabs before resetting the layout.")
        );
        self.docks.check_reset(cx)?;
        let remove = self
            .pages
            .iter()
            .map(|(id, _)| *id)
            .chain(self.tools.keys().copied())
            .filter(|id| Some(*id) != keep)
            .collect();
        self.dismiss_menu(w, cx);
        self.input_menu = None;
        self.drag = None;
        self.zoomed = None;
        self.docks = docks::Docks::new(self.docks.project.clone());
        self.remove_pages(&remove, w, cx);
        if sidebar {
            self.default_sidebar(None);
        }
        if let Some(id) = keep {
            self.select_view(id, w, cx);
        } else {
            self.refresh_layout(w, cx);
            self.connect(None, Placement::Tab, w, cx);
        }
        Ok(())
    }

    fn save_workspace(&self, w: &Window, cx: &mut App) -> io::Result<()> {
        let Some(instance) = self.primary_instance.as_deref().filter(|_| !self.temporary) else {
            return Ok(());
        };
        let preferences = cx.global::<Preferences>();
        let geometry = preferences.remember_window;
        let window = geometry.then(|| WindowPlacement::capture(w, cx));
        if preferences.restore_layout {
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
                                    .is_some_and(|id| id != instance)
                            {
                                return None;
                            }
                            let bounds = geometry.then(|| WindowPlacement::capture(window, cx));
                            let layout = tabs.layout(instance, bounds, cx);
                            (!layout.groups.is_empty() || layout.docks.has_tools())
                                .then_some(layout)
                        })
                        .map_err(|e| io::Error::other(e.to_string()))?;
                    windows.extend(snapshot);
                }
            }
            SavedWindow::Layout {
                layout: Box::new(self.layout(instance, window, cx)),
                windows,
            }
            .save()
        } else if let Some(window) = window {
            SavedWindow::Geometry { window }.save()
        } else {
            match fs::remove_file(location()?) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                result => result,
            }
        }
    }

    pub(super) fn save_before_close(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Err(e) = self.save_workspace(window, cx) {
            self.present(Panel::SaveFailed(e.to_string()), window, cx);
            return false;
        }
        !self.stop_transfer(window, cx)
    }

    fn reopen_window(&self, layout: Workspace, cx: &mut Context<Self>) {
        let app_id = match gladterm_control::app_id() {
            Ok(id) => id,
            Err(e) => {
                eprintln!("Cannot reopen GladTerm window: {e}");
                return;
            }
        };
        let bounds = layout
            .window
            .filter(|_| cx.global::<Preferences>().remember_window)
            .map_or_else(
                || {
                    gpui::WindowBounds::Windowed(gpui::Bounds::centered(
                        None,
                        grid::initial_size(),
                        cx,
                    ))
                },
                |placement| placement.restore(cx),
            );
        let mut options = crate::desktop_options(app_id, bounds, cx);
        options.focus = false;
        let primary = self.primary.clone();
        let project = self.docks.project.clone();
        cx.open_window(options, move |w, cx| {
            cx.new(|cx| {
                let mut tabs = Self::blank(primary, project, true, w, cx);
                tabs.reopen(
                    Ok(Some(SavedWindow::Layout {
                        layout: Box::new(layout),
                        windows: Vec::new(),
                    })),
                    w,
                    cx,
                );
                tabs
            })
        })
        .detach_and_log_err(cx);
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
        let job = cx.background_spawn(async move {
            let list = wire::SessionList::load(&path).await?;
            let layout = saved.map_err(|error| {
                io::Error::other(msg(
                    "Cannot read last-window.json ({}). Open Sessions or repair the file and reopen GladTerm.",
                    &[&error],
                ))
            })?;
            let saved = if let Some(SavedWindow::Layout { mut layout, mut windows }) = layout {
                let needs_shell = layout.retain_sessions(&list);
                let sessions = layout.connect(&path).await?;
                // Do not open an empty window for a shell the user has ended.
                windows.retain_mut(|extra| !extra.retain_sessions(&list) || extra.docks.has_tools());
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
                            this.default_sidebar(None);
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
                this.restore_docks(layout.docks);
                if needs_shell {
                    return this.connect(None, Placement::First(layout.instance), window, cx);
                }
                this.primary_instance = Some(layout.instance);
                let mut keys = HashMap::with_capacity(sessions.len() + layout.tools.len());
                for (tab, session) in layout.tabs.into_iter().zip(sessions) {
                    this.next_key += 1;
                    keys.insert(tab.id, this.next_key);
                    this.push(
                        this.next_key,
                        this.primary.clone(),
                        session,
                        Settings {
                            rich: tab.chat,
                            metrics: grid::Metrics::configured(cx, Some(tab.font.into())),
                        },
                        window,
                        cx,
                    );
                }
                for (id, item) in layout.tools {
                    if keys.contains_key(&id)
                        || this.docks.edge(&item).is_some()
                        || this.tools.values().any(|other| other == &item)
                    {
                        continue;
                    }
                    this.next_key += 1;
                    keys.insert(id, this.next_key);
                    this.tools.insert(this.next_key, item);
                }
                let (groups, active) = mapped_groups(layout.groups, layout.active, &keys);
                this.groups = groups;
                if let Some(key) = active {
                    this.panel = None;
                    this.select_view(key, window, cx);
                } else {
                    this.show(window, cx);
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::Kind;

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
            (1, docks::Item::Inbox),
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
