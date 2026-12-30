//! Draft a new configuration without running the highlighted program.
mod install;
use super::{
    plugins::{self, Kind},
    settings_window::SettingsWindow,
};
use crate::{
    i18n::{msg, tr},
    packages::{
        self, Found, Place, State,
        installer::{self, Revision},
    },
    theme::{Preferences, UiColors},
};
use gpui::{
    Context, Div, FontWeight, MouseButton, Role, ScrollHandle, SharedString, Stateful, Window, div,
    prelude::*, rgb,
};
use std::path::Path;

pub(super) struct Picker {
    pub(super) files: Vec<(Kind, String)>,
    packages: Vec<Found>,

    cursor: usize,
    scroll: ScrollHandle,
    notice: Option<String>,
    preview: Option<Box<install::Preview>>,
    inspect: Option<gpui::Task<()>>,
}

pub(super) fn button(ui: crate::theme::UiColors, label: &'static str) -> gpui::Stateful<Div> {
    action(ui, label, false)
}

pub(super) fn action(
    ui: crate::theme::UiColors,
    label: &'static str,
    primary: bool,
) -> gpui::Stateful<Div> {
    crate::button::colors(frame(label, tr(label)), ui, primary).child(tr(label))
}

pub(super) fn control(
    ui: crate::theme::UiColors,
    id: &'static str,
    label: impl Into<gpui::SharedString>,
) -> gpui::Stateful<Div> {
    crate::button::colors(frame(id, label), ui, false)
}

pub(super) fn frame(id: &'static str, label: impl Into<gpui::SharedString>) -> gpui::Stateful<Div> {
    crate::button::button(id, label).px_3().py_1().rounded_md()
}

/// A click leaves the keyboard where it was.
pub(super) fn page_button(
    ui: crate::theme::UiColors,
    label: &'static str,
    primary: bool,
) -> gpui::Stateful<Div> {
    action(ui, label, primary).on_mouse_down(gpui::MouseButton::Left, |_, w, _| w.prevent_default())
}

impl Picker {
    pub(super) fn select(&mut self, i: usize) {
        self.cursor = i;
        self.scroll.scroll_to_item(i);
    }
    fn new(files: anyhow::Result<Vec<(Kind, String)>>, packages: Vec<Found>, local: bool) -> Self {
        let (files, notice) = match files {
            Ok(files) if local => (files, None),
            Ok(_) => (vec![], Some(tr("Requires a local launcher").to_owned())),
            Err(e) => (vec![], Some(format!("{e:#}"))),
        };
        Self {
            files,
            packages,
            cursor: 0,
            notice,
            preview: None,
            inspect: None,
            scroll: ScrollHandle::new(),
        }
    }

    pub(super) fn render(&self, card: Div, cx: &Context<SettingsWindow>) -> Div {
        if let Some(preview) = &self.preview {
            return preview.render(card, cx);
        }
        let ui = crate::theme::Theme::get(cx).ui();
        let mut rows = div()
            .id("plugin-list")
            .map(crate::tabs::settings_window::scroll_gutter)
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        for (i, (_, file)) in self.files.iter().enumerate() {
            let name = Path::new(file)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned();
            rows = rows.child(
                div()
                    .id(("adapter", i))
                    .role(gpui::Role::ListBoxOption)
                    .aria_label(name.clone())
                    .aria_selected(i == self.cursor)
                    .when(i == self.cursor, |s| s.aria_active_descendant())
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .cursor_pointer()
                    .when(i == self.cursor, |s| s.bg(rgb(ui.control)))
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .on_click(cx.listener(move |tabs, _, _, cx| {
                        if let Some(picker) = &mut tabs.plugins {
                            picker.cursor = i;
                            cx.notify();
                        }
                    }))
                    .child(name),
            );
        }
        let note = self.notice.as_deref().unwrap_or_else(|| {
            tr("Opens a new tab. Only run adapters you trust with your user permissions.")
        });
        let card = card.py_4().gap_2();
        card.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(crate::theme::ui_text(cx))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(crate::speech::text(tr("Plugins"))),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .text_size(crate::theme::ui_text(cx))
                        .child(
                            page_button(ui, "Install / update…", false)
                                .text_color(rgb(ui.link))
                                .on_click(
                                    cx.listener(|tabs, _, w, cx| tabs.choose_plugin(false, w, cx)),
                                ),
                        )
                        .child(page_button(ui, "Paste path", false).on_click(
                            cx.listener(|tabs, _, w, cx| tabs.choose_plugin(true, w, cx)),
                        )),
                ),
        )
        .when(!self.packages.is_empty(), |card| {
            card.child(self.packages(ui, cx))
        })
        .child(rows)
        .children(crate::scrollbar::vertical(&self.scroll, cx))
        .child(
            div()
                .text_size(crate::theme::ui_text(cx))
                .text_color(rgb(ui.muted))
                .child(note.to_owned()),
        )
        .child(
            div()
                .flex()
                .gap_3()
                .justify_end()
                .child(
                    page_button(ui, "Cancel", false)
                        .on_click(cx.listener(|tabs, _, w, cx| tabs.close(w, cx))),
                )
                .when(!self.files.is_empty(), |bar| {
                    bar.child(
                        page_button(ui, "Open Chat tab", false)
                            .bg(rgb(ui.accent))
                            .text_color(rgb(ui.on_accent))
                            .on_click(cx.listener(|tabs, _, w, cx| tabs.launch_adapter(w, cx))),
                    )
                }),
        )
    }
}

impl Picker {
    /// The plugins in folders, each with its switch.
    fn packages(&self, ui: UiColors, cx: &Context<SettingsWindow>) -> Stateful<Div> {
        let allowed = packages::allowed(cx);
        let note = if allowed {
            tr(
                "Experimental. A plugin draws in the places it names. Only turn on plugins you trust.",
            )
        } else {
            tr("Plugins are off for this start of GladTerm.")
        };
        div()
            .id("package-list")
            .flex()
            .flex_col()
            .flex_none()
            .gap_2()
            .max_h(gpui::relative(0.6))
            .overflow_y_scroll()
            .text_size(crate::theme::ui_text(cx))
            .child(div().text_color(rgb(ui.muted)).child(note))
            .children(self.packages.iter().map(|found| package_row(found, ui, cx)))
    }
}

fn switch(key: String, label: String, on: bool, ui: UiColors) -> Stateful<Div> {
    crate::button::reach(
        div()
            .id(SharedString::from(key))
            .role(Role::Switch)
            .aria_label(label)
            .aria_toggled(on.into())
            .flex_none()
            .p_1()
            .rounded_md()
            .cursor_pointer()
            .child(crate::icons::switch(on, ui)),
    )
    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
}

fn package_row(found: &Found, ui: UiColors, cx: &Context<SettingsWindow>) -> Div {
    let (id, package) = found;
    let on = cx.global::<Preferences>().enabled_plugins.contains(id);
    let name = package.as_ref().map_or(id, |package| &package.name);
    let error = match (packages::state(id, cx), package) {
        (Some(State::Failed(error)), _) => Some(error),
        (_, Err(error)) => Some(error.clone()),
        _ => None,
    };
    let muted = |text: String| {
        div()
            .text_color(rgb(ui.muted))
            .child(crate::speech::text(text))
    };
    let switched = id.clone();
    let toggle = switch(format!("package-{id}"), name.clone(), on, ui).on_click(cx.listener(
        move |settings, _, _, cx| {
            settings.switch_package(switched.clone(), !on, cx);
        },
    ));
    let mut details = div().flex_1().min_w_0().flex().flex_col();
    details = match package {
        Ok(package) => {
            let places: Vec<_> = package.places.iter().map(|place| place.name()).collect();
            let files = package.files.join(", ");
            details
                .child(crate::speech::text(format!(
                    "{}  {}",
                    package.name, package.version
                )))
                .child(muted([&[id.as_str()], &*places].concat().join("  ·  ")))
                .children(package.replaces.iter().map(|&part| {
                    let parts = &cx.global::<Preferences>().plugin_parts;
                    let on = parts.get(part.name()) == Some(id);
                    let label = tr(part.part().unwrap_or_default());
                    let plugin = id.clone();
                    let key = format!("part-{id}-{}", part.name());
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(switch(key, format!("{name}: {label}"), on, ui).on_click(
                            cx.listener(move |settings, _, _, cx| {
                                settings.replace_part(part, plugin.clone(), !on, cx);
                            }),
                        ))
                        .child(label)
                }))
                .when(!package.program.is_empty(), |details| {
                    let on = cx.global::<Preferences>().plugin_programs.contains_key(id);
                    let label = tr("Run its program");
                    let (plugin, shown) = (id.clone(), package.shown);
                    let toggle =
                        switch(format!("program-{id}"), format!("{name}: {label}"), on, ui);
                    details
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(toggle.on_click(cx.listener(move |settings, _, _, cx| {
                                    settings.allow_program(plugin.clone(), shown, !on, cx);
                                })))
                                .child(label),
                        )
                        .child(muted(packages::command(&package.program)))
                        .child(div().text_color(rgb(ui.warning)).child(crate::speech::text(tr(
                            "This plugin can do everything you can do. GladTerm cannot limit it.",
                        ))))
                })
                .when(!package.events.is_empty(), |details| {
                    let events: Vec<_> = package.events.iter().map(|e| e.name()).collect();
                    details.child(muted(msg("Events: {}", &[&events.join(", ")])))
                })
                .child(muted(msg("Files: {}", &[&files])))
                .children(package.themes.iter().map(|name| {
                    let folder = package.folder.clone();
                    let name = name.clone();
                    let label = format!("{} · {name}", tr("Import theme"));
                    let key = SharedString::from(format!("theme-{id}/{name}"));
                    crate::button::button(key, label.clone())
                        .text_color(rgb(ui.link))
                        .child(label)
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                        .on_click(cx.listener(move |settings, _, w, cx| {
                            settings.plugin_theme(&folder, &name, w, cx);
                        }))
                }))
        }
        Err(_) => details.child(crate::speech::text(id.clone())),
    };
    let reloaded = id.clone();
    let failed = error.is_some() && on;
    details = details.children(error.map(|error| {
        div()
            .text_color(rgb(ui.error))
            .child(crate::speech::news(error))
    }));
    div()
        .flex()
        .items_start()
        .gap_3()
        .px_3()
        .child(toggle)
        .child(details.id(SharedString::from(format!("plugin-{id}"))))
        .when(failed, |row| {
            let id = SharedString::from(format!("reload-{reloaded}"));
            row.child(
                crate::button::colors(crate::button::button(id, tr("Reload")), ui, false)
                    .flex_none()
                    .px_3()
                    .rounded_md()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(move |_, _, cx| packages::reload(&reloaded, cx))
                    .child(tr("Reload")),
            )
        })
}

impl SettingsWindow {
    fn switch_package(&mut self, id: String, on: bool, cx: &mut Context<Self>) {
        let main = self.main;
        // Saving also updates this window, which must not be in use then.
        cx.spawn(async move |this, cx| {
            let result = main.update(cx, |tabs, w, cx| tabs.switch_plugin(&id, on, w, cx));
            let _ = this.update(cx, |settings, cx| {
                if let Some(picker) = &mut settings.plugins {
                    picker.notice = result.flatten().err().map(|e| format!("{e:#}"));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn replace_part(&mut self, part: Place, id: String, on: bool, cx: &mut Context<Self>) {
        let change = move |p: &mut Preferences| {
            if on {
                p.plugin_parts.insert(part.name().into(), id);
            } else {
                p.plugin_parts.remove(part.name());
            }
        };
        self.change_plugins(
            |in_use| Preferences::change(&Preferences::path()?, in_use, change),
            cx,
        );
    }

    fn allow_program(
        &mut self,
        id: String,
        shown: Option<Revision>,
        on: bool,
        cx: &mut Context<Self>,
    ) {
        packages::permit(&id, on, cx);
        let change = move |in_use| match on {
            true => installer::allow_program(&id, shown, in_use),
            false => Preferences::change(&Preferences::path()?, in_use, |p| {
                p.plugin_programs.remove(&id);
            }),
        };
        self.change_plugins(change, cx);
    }

    /// Save without waiting for the disk, and look again after a failure.
    fn change_plugins(
        &mut self,
        change: impl FnOnce(Preferences) -> anyhow::Result<Preferences> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let in_use = cx.global::<Preferences>().clone();
        let work = cx.background_spawn(async move {
            change(in_use).map_err(|e| (e, packages::discover().unwrap_or_default()))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            if let Ok(saved) = &result {
                cx.update(|cx| {
                    saved.copy_plugins_to(cx.global_mut::<Preferences>());
                    packages::sync(cx);
                    cx.refresh_windows();
                });
            }
            let _ = this.update(cx, |settings, cx| {
                let failure = match result {
                    Ok(saved) => {
                        settings.editor.adopt_plugins(&saved);
                        None
                    }
                    Err(failure) => Some(failure),
                };
                if let Some(picker) = &mut settings.plugins {
                    picker.notice = failure.as_ref().map(|(e, _)| format!("{e:#}"));
                    if let Some((_, packages)) = failure {
                        picker.packages = packages;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn open_plugins_folder(&mut self, cx: &mut Context<Self>) {
        let result = crate::plugin_paths::directory().and_then(|path| {
            std::fs::create_dir_all(&path)?;
            cx.open_with_system(&path);
            Ok(())
        });
        if let Err(e) = result
            && let Some(p) = self.plugins.as_mut()
        {
            p.notice = Some(e.to_string());
            cx.notify();
        }
    }

    pub(super) fn pick_plugins(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let found = cx.background_spawn(async { (plugins::installed(), packages::discover()) });
        self.plugin_load = Some(cx.spawn_in(window, async move |this, cx| {
            let (files, packages) = found.await;
            // Both lists are in the same folder.
            let packages = packages.unwrap_or_default();
            let _ = this.update_in(cx, |this, _, cx| {
                // This starts while drawing, which must not read the tabs.
                this.plugins = Some(Picker::new(files, packages, this.local(cx)));
                cx.notify();
            });
        }));
    }

    fn launch_adapter(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = &self.plugins else {
            return;
        };
        let Some((_, file)) = p.files.get(p.cursor) else {
            return;
        };
        if !self.local(cx) {
            self.plugins.as_mut().unwrap().notice = Some(tr("Requires a local launcher").into());
            cx.notify();
            return;
        }
        let placement = super::Placement::Chat(file.clone());
        self.workspace(w, cx, |tabs, w, cx| tabs.connect(None, placement, w, cx));
    }

    pub(super) fn plugin_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = &mut self.plugins else {
            return;
        };
        if p.preview.is_some() {
            match key {
                "y" => return self.confirm_install(cx),
                "backspace" => {
                    p.preview = None;
                    cx.notify();
                }
                _ => {}
            }
            return;
        }
        let last = p.files.len().saturating_sub(1);
        match key {
            "p" | "i" => return self.choose_plugin(key == "p", window, cx),
            "up" => p.cursor = p.cursor.saturating_sub(1),
            "down" => p.cursor = (p.cursor + 1).min(last),
            "home" => p.cursor = 0,
            "end" => p.cursor = last,

            "enter" => return self.launch_adapter(window, cx),

            _ => return,
        }
        if !p.files.is_empty() {
            p.scroll.scroll_to_item(p.cursor);
        }
        cx.notify();
    }
}
