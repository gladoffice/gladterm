//! Weak registrations let a Files pane follow an editor across GPUI windows.
use super::{Kind, Views, tr};
use crate::tabs::Tabs;
use gpui::{App, Context, Entity, EntityId, WeakEntity, WindowHandle};

#[derive(Default)]
struct Registry(Vec<Pane>);
impl gpui::Global for Registry {}

struct Pane {
    id: u64,
    kind: Kind,
    window: WindowHandle<Tabs>,
    view: WeakEntity<Views>,
    number: usize,
}

fn panes(cx: &App) -> &[Pane] {
    cx.try_global::<Registry>().map_or(&[], |r| &r.0)
}

pub(crate) fn editor_views(cx: &App) -> Vec<Entity<Views>> {
    views(Kind::Editor, cx)
}

/// Whether an Editor is in a window that stays. The views of a removed window
/// live on until the running update ends.
pub(super) fn has_window(view: EntityId, cx: &App) -> bool {
    let windows = cx.windows();
    panes(cx)
        .iter()
        .filter(|p| p.view.entity_id() == view)
        .any(|p| {
            windows
                .iter()
                .any(|w| w.window_id() == p.window.window_id())
        })
}

pub(crate) fn git_views(cx: &App) -> Vec<Entity<Views>> {
    views(Kind::Git, cx)
}

pub(crate) fn files_views(cx: &App) -> Vec<Entity<Views>> {
    views(Kind::Files, cx)
}

fn views(kind: Kind, cx: &App) -> Vec<Entity<Views>> {
    panes(cx)
        .iter()
        .filter(|p| p.kind == kind)
        .filter_map(|p| p.view.upgrade())
        .collect()
}

pub(crate) fn register(kind: Kind, id: u64, window: WindowHandle<Tabs>, cx: &mut Context<Views>) {
    let view = cx.weak_entity();
    let entries = &mut cx.default_global::<Registry>().0;
    if let Some(p) = entries.iter_mut().find(|p| p.id == id) {
        p.window = window;
        return;
    }
    let number = entries
        .iter()
        .filter(|p| p.kind == kind)
        .map(|p| p.number)
        .max()
        .unwrap_or(0)
        + 1;
    entries.push(Pane {
        id,
        kind,
        window,
        view,
        number,
    });
    cx.on_release(move |_, cx| {
        cx.default_global::<Registry>().0.retain(|p| p.id != id);
        cx.refresh_windows();
    })
    .detach();
    cx.refresh_windows();
}

pub(crate) fn used_editor(id: u64, cx: &mut App) {
    let entries = &mut cx.default_global::<Registry>().0;
    if let Some(i) = entries.iter().position(|p| p.id == id) {
        let recent = entries.remove(i);
        entries.push(recent);
    }
}

pub(crate) fn number(kind: Kind, id: u64, cx: &App) -> Option<usize> {
    let entries = panes(cx);
    if !entries.iter().any(|p| p.kind == kind && p.id != id) {
        return None;
    }
    entries.iter().find(|p| p.id == id).map(|p| p.number)
}

pub(crate) fn target(id: Option<u64>, cx: &App) -> Option<(u64, WindowHandle<Tabs>)> {
    let editors = || {
        panes(cx)
            .iter()
            .rev()
            .filter(|p| p.kind == Kind::Editor && p.view.upgrade().is_some())
    };
    editors()
        .find(|p| Some(p.id) == id)
        .or_else(|| editors().next())
        .map(|p| (p.id, p.window))
}

pub(crate) fn files(id: u64, cx: &App) -> Option<Entity<Views>> {
    panes(cx)
        .iter()
        .find(|p| p.kind == Kind::Files && p.id == id)?
        .view
        .upgrade()
}

/// The editors with their names, and whether they are in another window.
pub(super) fn choices(source: &Entity<Views>, cx: &App) -> Vec<(u64, String, bool)> {
    let entries = panes(cx);
    let home = entries
        .iter()
        .find(|p| p.view.entity_id() == source.entity_id())
        .map(|p| p.window);
    let mut choices: Vec<_> = entries.iter().filter(|p| p.kind == Kind::Editor).collect();
    choices.sort_by_key(|p| p.number);
    let multiple = choices.len() > 1;
    choices
        .into_iter()
        .filter_map(|p| {
            let view = p.view.upgrade()?;
            let mut title = tr("Editor").to_owned();
            if multiple {
                title.push_str(&format!(" {}", p.number));
            }
            if let Some(file) = view.read(cx).file() {
                title.push_str(" · ");
                title.push_str(&super::filename(file));
            }
            Some((p.id, title, Some(p.window) != home))
        })
        .collect()
}
