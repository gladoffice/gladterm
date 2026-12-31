//! Settings owns the interactive job. The automatic updater runs independently.
use super::{SettingsWindow, scroll_gutter};
use crate::{
    button::{once, reach},
    file_index::manager::{self, Action, Catalog},
    i18n::{msg, shortcut, tr},
    platform::{process::CancelOnDrop, shortcuts::alt_key},
    tabs::{
        dialog::{Dialog, Outcome, Prompt},
        preferences::{button, primary_button},
        tip,
    },
    theme::Theme,
    views::data::byte_size,
};
use gpui::{
    Context, Div, FontWeight, KeyDownEvent, Modifiers, MouseButton, PathPromptOptions, Role,
    ScrollHandle, Task, Window, div, prelude::*, rgb,
};
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct Indexes {
    catalog: Option<Catalog>,
    selected: Option<PathBuf>,
    contents: bool,
    job: Option<(CancelOnDrop, Task<()>)>,
    error: Option<String>,
    /// The remembered inputs of the search window were just reset.
    reset: bool,
    scroll: ScrollHandle,
}

impl Indexes {
    pub(super) fn run(&mut self, action: Option<Action>, cx: &mut Context<SettingsWindow>) {
        if self.job.is_some() {
            return;
        }
        let cancel = CancelOnDrop::default();
        let flag = cancel.flag();
        self.error = None;
        self.reset = false;
        let work = cx.background_spawn(async move {
            let result = match action {
                Some(action) => manager::apply(action, &flag),
                None => return (manager::load(), None),
            };
            match result {
                Ok(data) => (Ok(data), None),
                // A failed or canceled exclusion can have already removed snapshots.
                Err(error) => (manager::load(), Some(error)),
            }
        });
        let task = cx.spawn(async move |this, cx| {
            let (catalog, failure) = work.await;
            let _ = this.update(cx, |s, cx| {
                let state = &mut s.indexes;
                state.job = None;
                let error = match catalog {
                    Ok(catalog) => {
                        state.catalog = Some(catalog);
                        failure
                    }
                    Err(error) => Some(error),
                };
                if let Some(error) = error.filter(|e| e.kind() != std::io::ErrorKind::Interrupted) {
                    use std::io::ErrorKind;
                    let advice = match error.kind() {
                        ErrorKind::InvalidInput
                        | ErrorKind::NotFound
                        | ErrorKind::NotADirectory => tr("Enter a local folder path."),
                        _ => tr("Check your state directory permissions and available space."),
                    };
                    state.error = Some(format!("{advice} {error}"));
                }
                cx.notify();
            });
        });
        self.job = Some((cancel, task));
        cx.notify();
    }

    fn select(&mut self, root: PathBuf, contents: bool) {
        self.selected = Some(root);
        self.contents = contents;
        self.error = None;
        self.scroll.set_offset(Default::default());
    }

    pub(super) fn render(&self, card: Div, cx: &Context<SettingsWindow>) -> Div {
        let ui = Theme::get(cx).ui();
        let mut header = row().child(heading("Search"));
        if let Some((cancel, _)) = &self.job {
            header = header
                .child(if cancel.canceled() {
                    tr("Canceling…")
                } else {
                    tr("Loading…")
                })
                .child(
                    button(cx, ui, tr("Cancel"))
                        .tooltip(tip(shortcut("Esc")))
                        .on_click(cx.listener(|s, _, _, cx| s.indexes.cancel(cx))),
                );
        } else {
            header = header.child(
                button(cx, ui, tr("Refresh"))
                    .tooltip(tip("F5"))
                    .on_click(cx.listener(|s, _, _, cx| s.indexes.run(None, cx))),
            );
        }
        let card = card
            .child(header)
            .when_some(self.error.clone(), |card, error| {
                card.child(
                    div()
                        .text_color(rgb(ui.error))
                        .child(crate::speech::news(error)),
                )
            });
        let remembered = row()
            .flex_wrap()
            .id("search-memory")
            .child(heading("Last inputs and filters of the search window"))
            .when(self.reset, |row| {
                row.child(
                    div()
                        .text_color(rgb(ui.link))
                        .child(crate::speech::news(tr("Inputs and filters were reset."))),
                )
            })
            .child(
                button(cx, ui, tr("Reset"))
                    .tooltip(tip(shortcut("Alt+R")))
                    .on_click(cx.listener(|s, _, _, cx| s.reset_searches(cx))),
            );
        let Some(data) = &self.catalog else {
            return card.child(remembered);
        };
        let mut body = div()
            .id("search-indexes")
            .map(scroll_gutter)
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_3()
            .when(self.job.is_some(), |s| s.opacity(0.55));
        let action = |label, key: &'static str, keys| {
            let draw = if key == "b" { primary_button } else { button };
            draw(cx, ui, tr(label))
                .when(self.job.is_some(), crate::button::disabled)
                .tooltip(tip(shortcut(keys)))
                .on_click(cx.listener(move |s, _, w, cx| s.index_action(key, w, cx)))
        };
        let automatic = tr("Update indexes automatically at low priority");
        // A click leaves the keyboard where it was.
        let stop = |s| reach(s).on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default());
        body = body.child(
            stop(row().id("auto-index"))
                .role(Role::CheckBox)
                .aria_label(automatic)
                .aria_toggled(data.automatic.into())
                .cursor_pointer()
                .rounded_md()
                .hover(|s| s.bg(rgb(ui.hover)))
                .tooltip(tip(shortcut("Alt+A")))
                .child(crate::icons::checkbox(data.automatic, ui))
                .child(div().min_w_0().child(automatic))
                .on_click(cx.listener(|s, _, w, cx| s.index_action("a", w, cx))),
        );
        let mut disks = row().flex_wrap().child(heading("Local disks"));
        for (i, path) in data.disks.iter().enumerate() {
            let root = path.clone();
            let text = root.display().to_string();
            let active = self.selected.as_ref() == Some(path);
            disks = disks.child(
                stop(row().id(("disk", i)))
                    .role(Role::Button)
                    .aria_label(text.clone())
                    .aria_toggled(active.into())
                    .max_w_full()
                    .rounded_md()
                    .py_1()
                    .px_2()
                    .cursor_pointer()
                    .bg(rgb(if active { ui.selected } else { ui.control }))
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .tooltip(tip(text.clone()))
                    .child(crate::icon!("monitor", 16.))
                    .child(div().min_w_0().truncate().child(text))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if s.indexes.job.is_none() {
                            s.indexes.select(root.clone(), s.indexes.contents);
                            cx.notify();
                        }
                    })),
            );
        }
        body = body.when(!data.disks.is_empty(), |s| s.child(disks)).child(
            row()
                .flex_wrap()
                .id("index-folder")
                .child(heading("Folder path"))
                .child(action("Add folder…", "o", "Alt+O"))
                .child(action("Paste path", "paste", "Ctrl+V")),
        );
        if let Some(path) = self.selected.as_ref() {
            let text = path.display().to_string();
            body = body.child(
                div()
                    .id("index-path")
                    .flex_none()
                    .truncate()
                    .tooltip(tip(text.clone()))
                    .text_color(rgb(ui.link))
                    .child(text),
            );
            let tab = |label, key, keys, active: bool| {
                action(label, key, keys)
                    .aria_toggled(active.into())
                    .when(active, |s| s.bg(rgb(ui.selected)).text_color(rgb(ui.link)))
            };
            let mut controls = row()
                .flex_wrap()
                .child(tab("File names", "1", "Alt+1", !self.contents))
                .child(tab("File contents", "2", "Alt+2", self.contents))
                .child(div().flex_1())
                .child(action("Build index", "b", "Alt+B"));
            if data
                .entries
                .iter()
                .any(|entry| &entry.root == path && entry.contents == self.contents)
            {
                controls = controls.child(action("Delete index", "d", "Alt+D"));
            }
            body = body.child(controls);
        }
        if !data.entries.is_empty() {
            body = body.child(heading("Indexed").flex_none());
            for (i, entry) in data.entries.iter().enumerate() {
                let root = entry.root.clone();
                let text = root.display().to_string();
                let contents = entry.contents;
                let active = self.selected.as_ref() == Some(&root) && contents == self.contents;
                let kind = tr(if contents {
                    "File contents"
                } else {
                    "File names"
                });
                let stats = msg(
                    "{} entries · {} skipped",
                    &[&entry.stats.entries, &entry.stats.skipped],
                );
                body = body.child(
                    stop(row().id(("index-entry", i)))
                        .role(Role::Button)
                        .aria_label(format!("{text} · {kind}"))
                        .aria_toggled(active.into())
                        .cursor_pointer()
                        .rounded_md()
                        .px_2()
                        .py_1()
                        .when(active, |s| s.bg(rgb(ui.selected)))
                        .hover(|s| s.bg(rgb(ui.hover)))
                        .tooltip(tip(format!("{text}\n{stats}")))
                        .child(div().flex_1().min_w_0().truncate().child(text))
                        .child(div().text_color(rgb(ui.muted)).child(kind))
                        .child(byte_size(entry.stats.bytes))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if s.indexes.job.is_none() {
                                s.indexes.select(root.clone(), contents);
                                cx.notify();
                            }
                        })),
                );
            }
        }
        body = body.child(
            row()
                .flex_wrap()
                .id("index-exclusions")
                .child(heading("Excluded folders"))
                .child(action("Exclude folder…", "e", "Alt+E"))
                .child(action("Paste path", "v", "Alt+V")),
        );
        for (i, path) in data.excluded.iter().enumerate() {
            let path = path.clone();
            let text = path.display().to_string();
            body = body.child(
                row()
                    .id(("excluded", i))
                    .tooltip(tip(text.clone()))
                    .child(div().flex_1().min_w_0().truncate().child(text.clone()))
                    .child(
                        button(cx, ui, tr("Remove"))
                            .aria_description(text)
                            .on_click(once(cx.listener(move |s, _, _, cx| {
                                s.indexes.run(Some(Action::Include(path.clone())), cx);
                            }))),
                    ),
            );
        }
        card.child(body)
            .children(crate::scrollbar::vertical(&self.scroll, cx))
            .child(remembered)
    }

    fn cancel(&self, cx: &mut Context<SettingsWindow>) {
        if let Some((cancel, _)) = &self.job {
            cancel.cancel();
            cx.notify();
        }
    }
}

fn row() -> Div {
    div().flex().flex_none().items_center().gap_2()
}

#[track_caller]
fn heading(label: &'static str) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .font_weight(FontWeight::SEMIBOLD)
        .child(crate::speech::text(tr(label)))
}

impl SettingsWindow {
    pub(super) fn index_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        if e.is_held {
            return;
        }
        if mods == Modifiers::default() && key == "escape" {
            if self.indexes.job.is_some() {
                self.indexes.cancel(cx);
            } else {
                self.close(w, cx);
            }
        } else if mods == Modifiers::default() && key == "f5" {
            self.indexes.run(None, cx);
        } else if mods == Modifiers::secondary_key(cx) && key == "v" {
            self.index_action("paste", w, cx);
        } else if alt_key(e) == Some("r") {
            self.reset_searches(cx);
        } else if let Some(key) = alt_key(e) {
            self.index_action(key, w, cx);
        } else {
            return;
        }
        cx.stop_propagation();
    }

    fn reset_searches(&mut self, cx: &mut Context<Self>) {
        crate::tabs::search_window::memory::reset(cx);
        self.indexes.reset = true;
        cx.notify();
    }

    fn index_action(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.indexes;
        if state.job.is_some() {
            return;
        }
        let Some(data) = &state.catalog else {
            return;
        };
        match key {
            "a" => state.run(Some(Action::Automatic(!data.automatic)), cx),
            "1" | "2" => state.contents = key == "2",
            "paste" | "v" => {
                let path = cx
                    .read_from_clipboard()
                    .and_then(|item| item.text())
                    .unwrap_or_default();
                let root = PathBuf::from(path.trim_end_matches(['\n', '\r']));
                if !root.is_absolute() {
                    state.error = Some(tr("Enter a local folder path.").into());
                } else if key == "v" {
                    self.confirm_index(Action::Exclude(root), w, cx);
                } else {
                    state.select(root, state.contents);
                }
            }
            "o" | "e" => self.choose_index_folder(key == "e", w, cx),
            "b" | "d" => {
                let Some(path) = state.selected.clone() else {
                    return;
                };
                if key == "b" && state.contents {
                    self.confirm_index(Action::Build(path, true), w, cx);
                } else if key == "b" {
                    state.run(Some(Action::Build(path, false)), cx);
                } else {
                    state.run(Some(Action::Delete(path, state.contents)), cx);
                }
            }
            _ => return,
        }
        cx.notify();
    }

    fn choose_index_folder(&mut self, exclude: bool, w: &mut Window, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            directories: true,
            files: false,
            multiple: false,
            prompt: Some(
                tr(if exclude {
                    "Exclude folder…"
                } else {
                    "Add folder…"
                })
                .into(),
            ),
        });
        cx.spawn_in(w, async move |this, cx| {
            let picked = picker.await.map_err(anyhow::Error::from).and_then(|r| r);
            let _ = this.update_in(cx, |s, w, cx| {
                if s.indexes.job.is_some() || s.dialog.is_some() {
                    return;
                }
                match picked {
                    Ok(Some(paths)) => {
                        if let Some(path) = paths.into_iter().next() {
                            if exclude {
                                s.confirm_index(Action::Exclude(path), w, cx);
                            } else {
                                s.indexes.select(path, s.indexes.contents);
                            }
                        }
                    }
                    Ok(None) => return,
                    Err(error) => s.indexes.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn confirm_index(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        let (path, title, warning) = match &action {
            Action::Exclude(path) => (
                path,
                tr("Exclude folder…"),
                tr(
                    "Excluding this folder removes its indexes and rebuilds affected parent indexes.",
                ),
            ),
            Action::Build(path, true) => (
                path,
                tr("Build index"),
                tr("Save a local content index? It can reveal private information."),
            ),
            _ => unreachable!(),
        };
        let parent = cx.weak_entity();
        Dialog::open(
            title,
            path.display().to_string(),
            Prompt::Confirm {
                action: title,
                warning: Some(warning.into()),
            },
            w,
            cx,
            move |_, _, _, cx| {
                parent.update(cx, |s, cx| s.indexes.run(Some(action.clone()), cx))?;
                Ok(Outcome::Done)
            },
        );
    }
}
