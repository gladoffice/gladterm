//! Only the last window layout lives here. Terminal state belongs to the
//! running service. Never persist PTY text, drafts, arguments or plugin paths.
use super::{Access, Group, Mode, Panel, Placement, Settings, Tabs, docks, grid, wire};
use crate::i18n::msg;
use futures_util::{StreamExt, TryStreamExt, stream};
use gpui::{App, AppContext, Context, Window};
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
pub(crate) struct Workspace {
    pub(crate) window: Option<crate::platform::window::Placement>,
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

impl Workspace {
    pub(crate) fn read() -> io::Result<Option<Self>> {
        let path = location()?;
        let file = match fs::File::open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        Ok(Some(serde_json::from_reader(io::BufReader::new(file))?))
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

    fn save(&self) -> io::Result<()> {
        let path = location()?;
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut file = NamedTempFile::new_in(dir)?;
        file.write_all(&serde_json::to_vec(self)?)?;
        file.persist(path)?;
        Ok(())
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
    fn layout(&self, window: &Window, cx: &App) -> Option<Workspace> {
        let instance = self.primary_instance.clone()?;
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
        let editor_local = tools
            .iter()
            .any(|(_, item)| *item == docks::Item::Builtin(crate::views::Kind::Editor));
        let (groups, active) = mapped_groups(
            self.groups.iter().cloned(),
            self.groups.get(self.group).map(|g| g.selected),
            &ids,
        );
        Some(Workspace {
            window: Some(crate::platform::window::Placement::capture(window, cx)),
            instance,
            active,
            groups,
            tools,
            docks: self.docks.snapshot(cx, editor_local),
            tabs: local
                .into_iter()
                .map(|(_, page)| Tab {
                    id: page.view.id,
                    access: page.view.access,
                    font: page.grid.metrics.font as u8,
                    chat: matches!(page.mode, Mode::Chat(_) | Mode::Sleeping),
                })
                .collect(),
        })
    }

    pub(super) fn save_before_close(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(layout) = self.layout(window, cx)
            && let Err(e) = layout.save()
        {
            self.present(Panel::SaveFailed(e.to_string()), window, cx);
            return false;
        }
        !self.stop_transfer(window, cx)
    }

    pub(super) fn reopen(
        &mut self,
        saved: io::Result<Option<Workspace>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.present(Panel::Busy, window, cx);
        let path = self.primary.path().to_owned();
        let job = cx.background_spawn(async move {
            let list = wire::SessionList::load(&path).await?;
            let layout = saved.map_err(|error| {
                io::Error::other(msg(
                    "Cannot read last-window.json ({}). Open Sessions or repair the file and reopen GladTerm.",
                    &[&error],
                ))
            })?;
            let saved = if let Some(mut layout) = layout {
                let needs_shell = layout.retain_sessions(&list);
                let sessions = layout.connect(&path).await?;
                Some((layout, sessions, needs_shell))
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
                let (layout, sessions, needs_shell) = match result {
                    Ok((_, Some(saved))) => saved,
                    Ok((instance, None)) => {
                        this.default_sidebar();
                        return this.connect(None, Placement::First(instance), window, cx);
                    }
                    Err(e) => {
                        this.display_sessions();
                        return this.present(Panel::Error(e.to_string()), window, cx);
                    }
                };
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
    fn reopening_after_the_last_shell_exits_keeps_the_focused_tool_group() {
        let tools = HashMap::from([
            (1, docks::Item::Inbox),
            (2, docks::Item::Builtin(Kind::Editor)),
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
            docks::Item::Builtin(Kind::Editor)
        );
    }
}
