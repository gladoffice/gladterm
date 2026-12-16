//! Only the last multi-tab layout lives here. Terminal state belongs to the
//! running service. Never persist PTY text, drafts, arguments or plugin paths.
use super::{
    Access, Panel, Settings, Tabs,
    docks::{Item, Side},
    grid, wire,
};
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
}

#[derive(Serialize, Deserialize)]
struct DockedYazi {
    id: u64,
    side: Side,
    size: f32,
    visible: bool,
    main: u64,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Workspace {
    instance: String,
    active: u64,
    tabs: Vec<Tab>,
    groups: Vec<super::Group>,
    yazi: Option<DockedYazi>,
}

fn location() -> io::Result<PathBuf> {
    Ok(crate::platform::files::state_dir()?.join("last-window.json"))
}

impl Workspace {
    pub(super) fn load(list: &wire::SessionList) -> io::Result<Option<Self>> {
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
        if layout.tabs.is_empty() {
            return Ok(None);
        }
        let has_active = seen.contains(&layout.active);
        layout.groups = layout
            .groups
            .into_iter()
            .filter_map(|g| g.retain(&mut seen))
            .collect();
        layout.yazi = layout
            .yazi
            .filter(|y| !layout.groups.is_empty() && seen.remove(&y.id));
        for t in &layout.tabs {
            if seen.remove(&t.id) {
                layout.groups.push(super::Group::new(t.id));
            }
        }
        // The first surviving PTY could be a hidden dock.
        if !has_active {
            layout.active = layout.groups[0].selected;
        }
        Ok(Some(layout))
    }

    pub(super) fn summary(&self) -> String {
        let count = self.groups.len();
        let watching = self
            .tabs
            .iter()
            .filter(|t| t.access == Access::Watch)
            .count();
        msg(
            if count == 1 {
                "{} tab   ·   session {} active   ·   {} read only"
            } else {
                "{} tabs   ·   session {} active   ·   {} read only"
            },
            &[&count, &self.active, &watching],
        )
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

    async fn connect(self, path: &str) -> io::Result<Vec<(Tab, wire::Session)>> {
        // Bound simultaneous SSH channel opens, preserving the saved order.
        // On any failure drop all partial claims before offering Retry.
        let instance = self.instance.as_str();
        stream::iter(self.tabs)
            .map(|tab| async move {
                let session =
                    wire::Session::connect(path, tab.id, tab.access, Some(instance)).await?;
                Ok((tab, session))
            })
            .buffered(8)
            .try_collect()
            .await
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
        let local: Vec<_> = self
            .pages
            .iter()
            .filter_map(|(key, page)| {
                let page = page.read(cx);
                (page.route == self.primary).then_some((*key, page))
            })
            .collect();
        if local.len() < 2 {
            return None;
        }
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
        let main = ids
            .get(&self.groups[self.group].selected)
            .copied()
            .unwrap_or(groups[0].selected);
        Some(Workspace {
            instance: local[0].1.view.instance.clone(),
            active: ids
                .get(&self.pages[self.current].0)
                .copied()
                .unwrap_or(main),
            groups,
            yazi: self.docks.yazi.and_then(|key| ids.get(&key)).map(|&id| {
                let side = self.docks.edge(&Item::Yazi).unwrap();
                let slot = &self.docks.slots[side as usize];
                DockedYazi {
                    id,
                    side,
                    size: slot.size,
                    visible: slot.active() == Some(&Item::Yazi),
                    main,
                }
            }),
            tabs: local
                .into_iter()
                .map(|(_, page)| Tab {
                    id: page.view.id,
                    access: page.view.access,
                    font: page.grid.metrics.font as u8,
                    observe: page.observe,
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
            if self.panel.is_none() {
                self.pages[self.current]
                    .1
                    .update(cx, |page, cx| page.hide(window, cx));
            }
            self.present(Panel::SaveFailed(e.to_string()), window, cx);
            return false;
        }
        true
    }

    pub(super) fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Sessions {
            workspace: Ok(saved),
            ..
        }) = &mut self.panel
        else {
            return;
        };
        let Some(mut layout) = saved.take() else {
            return;
        };
        let path = self.primary.path().to_owned();
        let active = layout.active;
        let groups = std::mem::take(&mut layout.groups);
        let dock = layout.yazi.take();
        let batch = cx.background_spawn(async move { layout.connect(&path).await });
        let job = cx.spawn_in(window, async move |this, cx| {
            let result = batch.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let tabs = match result {
                    Ok(tabs) => tabs,
                    Err(e) => return this.present(Panel::Error(e.to_string()), window, cx),
                };
                // This picker can reopen after the last pane was detached.
                // An automation client may still hold any of those pane IDs.
                let mut keys = HashMap::with_capacity(tabs.len());
                for (tab, session) in tabs {
                    if tab.id == active {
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
                            metrics: grid::Metrics::configured(cx, Some(tab.font.into())),
                            ..Settings::default()
                        },
                        window,
                        cx,
                    );
                }
                this.groups = groups;
                if let Some(yazi) = dock {
                    this.group = this
                        .groups
                        .iter()
                        .position(|g| g.tree.contains(yazi.main))
                        .unwrap_or(0);
                    this.docks.yazi = Some(keys[&yazi.id]);
                    let slot = &mut this.docks.slots[yazi.side as usize];
                    slot.select(Item::Yazi);
                    slot.visible = yazi.visible;
                    slot.size = yazi.size;
                }
                for group in &mut this.groups {
                    remap_group(group, &keys);
                }
                this.show(window, cx);
            });
        });
        self.present(Panel::Restoring { _job: job }, window, cx);
    }
}
