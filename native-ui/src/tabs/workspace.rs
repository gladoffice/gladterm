//! Only the last window layout lives here. Terminal state belongs to the
//! running service. Never persist PTY text, drafts, arguments or plugin paths.
use super::{Access, Mode, Panel, Placement, Settings, Tabs, docks, grid, wire};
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
    observe: bool,
    #[serde(default)]
    rich: bool,
}

#[derive(Serialize, Deserialize)]
struct Workspace {
    instance: String,
    active: Option<u64>,
    tabs: Vec<Tab>,
    groups: Vec<super::Group>,
    docks: Option<docks::Snapshot>,
}

fn location() -> io::Result<PathBuf> {
    Ok(crate::platform::files::state_dir()?.join("last-window.json"))
}

impl Workspace {
    fn load(list: &wire::SessionList) -> io::Result<Option<Self>> {
        let path = location()?;
        let file = match fs::File::open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let mut layout: Self = serde_json::from_reader(io::BufReader::new(file))?;
        if layout.instance != list.instance {
            return Ok(None);
        }
        let was_empty = layout.tabs.is_empty();
        let mut seen = HashSet::new();
        layout.tabs.retain_mut(|tab| {
            let Ok(i) = list.entries.binary_search_by_key(&tab.id, |s| s.id) else {
                return false;
            };
            // Never promote a saved observer, even if the owner went away.
            if list.entries[i].controlled {
                tab.access = Access::Watch;
            }
            seen.insert(tab.id)
        });
        if !was_empty && layout.tabs.is_empty() {
            return Ok(None);
        }
        let has_active = layout.active.is_some_and(|id| seen.contains(&id));
        layout.groups = layout
            .groups
            .into_iter()
            .filter_map(|g| g.retain(&mut seen))
            .collect();
        for t in &layout.tabs {
            if seen.remove(&t.id) {
                layout.groups.push(super::Group::new(t.id));
            }
        }
        if !has_active {
            layout.active = layout.groups.first().map(|g| g.selected);
        }
        Ok(Some(layout))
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

// Saved groups use daemon session numbers. Live groups use window pane keys.
fn remap_group(group: &mut super::Group, ids: &HashMap<u64, u64>) {
    use super::layout::Tile;
    fn remap_tree(tree: &mut Tile, ids: &HashMap<u64, u64>) {
        match tree {
            Tile::Pane(key) => *key = ids[key],
            Tile::Split { panes, .. } => {
                for child in panes.iter_mut() {
                    remap_tree(child, ids);
                }
            }
        }
    }
    group.selected = ids[&group.selected];
    remap_tree(&mut group.tree, ids);
}

impl Tabs {
    fn layout(&self, cx: &App) -> Option<Workspace> {
        let instance = self.primary_instance.clone()?;
        let local: Vec<_> = self
            .pages
            .iter()
            .filter_map(|(key, page)| {
                let page = page.read(cx);
                (page.route == self.primary).then_some((*key, page))
            })
            .collect();
        let ids = local
            .iter()
            .map(|(key, page)| (*key, page.view.id))
            .collect::<HashMap<_, _>>();
        // A split always inherits the selected pane's route.
        let groups: Vec<_> = self
            .groups
            .iter()
            .filter(|g| ids.contains_key(&g.selected))
            .cloned()
            .map(|mut g| {
                remap_group(&mut g, &ids);
                g
            })
            .collect();
        Some(Workspace {
            instance,
            active: self
                .pages
                .get(self.current)
                .and_then(|(key, _)| ids.get(key).copied())
                .or_else(|| groups.first().map(|g| g.selected)),
            groups,
            docks: Some(self.docks.snapshot(cx)),
            tabs: local
                .into_iter()
                .map(|(_, page)| Tab {
                    id: page.view.id,
                    access: page.view.access,
                    font: page.grid.metrics.font as u8,
                    observe: page.observe,
                    rich: matches!(page.mode, Mode::Reader(_) | Mode::Sleeping),
                })
                .collect(),
        })
    }

    pub(super) fn save_before_close(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(layout) = self.layout(cx)
            && let Err(e) = layout.save()
        {
            if self.panel.is_none()
                && let Some((_, page)) = self.pages.get(self.current)
            {
                page.update(cx, |page, cx| page.hide(window, cx));
            }
            self.present(Panel::SaveFailed(e.to_string()), window, cx);
            return false;
        }
        true
    }

    pub(super) fn reopen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.present(Panel::Busy, window, cx);
        let path = self.primary.path().to_owned();
        let job = cx.background_spawn(async move {
            let list = wire::SessionList::load(&path).await?;
            let layout = Workspace::load(&list).map_err(|error| {
                io::Error::other(msg(
                    "Cannot read last-window.json ({}). Open Sessions or repair the file and reopen GladTerm.",
                    &[&error],
                ))
            })?;
            let saved = if let Some(layout) = layout {
                let sessions = layout.connect(&path).await?;
                Some((layout, sessions))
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
                let (layout, sessions) = match result {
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
                this.primary_instance = Some(layout.instance);
                let mut keys = HashMap::with_capacity(sessions.len());
                for (tab, session) in layout.tabs.into_iter().zip(sessions) {
                    if Some(tab.id) == layout.active {
                        this.current = this.pages.len();
                    }
                    this.next_key += 1;
                    keys.insert(tab.id, this.next_key);
                    this.push(
                        this.next_key,
                        this.primary.clone(),
                        session,
                        Settings {
                            observe: tab.observe,
                            rich: tab.rich,
                            metrics: grid::Metrics::configured(cx, Some(tab.font.into())),
                            ..Settings::default()
                        },
                        window,
                        cx,
                    );
                }
                this.groups = layout.groups;
                for group in &mut this.groups {
                    remap_group(group, &keys);
                }
                if let Some(docks) = layout.docks {
                    this.restore_docks(docks);
                } else {
                    this.default_sidebar();
                }
                this.show(window, cx);
            });
        })
        .detach();
    }
}
