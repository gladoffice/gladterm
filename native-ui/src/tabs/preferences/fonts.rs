//! Keep font discovery off the render path. Only visible rows ask GPUI to
//! shape a sample, even on systems with thousands of installed families.
use super::{Control, Editor, Face, Panel, Tabs, tip};
use crate::i18n::tr;
use gpui::{
    App, Context, Div, Modifiers, MouseButton, Role, ScrollStrategy, UniformListScrollHandle,
    Window, deferred, div, prelude::*, px, rgb, uniform_list,
};
use std::collections::HashSet;

struct Monospace(HashSet<String>);
impl gpui::Global for Monospace {}

pub(super) fn load(cx: &mut Context<Tabs>) {
    if cx.has_global::<Monospace>() {
        return;
    }
    cx.set_global(Monospace(HashSet::new()));
    let fonts = cx.background_spawn(async { crate::platform::fonts::monospace() });
    cx.spawn(async move |this, cx| {
        let fonts = fonts.await;
        cx.update(|cx| cx.set_global(Monospace(fonts)));
        let _ = this.update(cx, |tabs, cx| {
            if let Some(Panel::Preferences(p)) = &mut tabs.panel
                && let Some(face) = p.face
                && let Some(menu) = &mut p.picker.menu
            {
                menu.rank(&p.families, face, cx);
                cx.notify();
            }
        });
    })
    .detach();
}

#[derive(Default)]
pub(super) struct Picker {
    text: String,
    menu: Option<Menu>,
}

impl Picker {
    pub(super) fn suggesting(&self) -> bool {
        self.menu.as_ref().is_some_and(|menu| !menu.hits.is_empty())
    }

    pub(super) fn close(&mut self) {
        self.menu = None;
    }
}

#[derive(Default)]
struct Menu {
    query: String,
    hits: Vec<usize>,
    at: usize,
    scroll: UniformListScrollHandle,
}

impl Menu {
    fn rank(&mut self, families: &[String], face: Face, cx: &App) {
        let selected = self.hits.get(self.at).copied();
        let mono = &cx.global::<Monospace>().0;
        // GPUI supplies sorted, unique names. Preserve that order within groups.
        let mut matches = Vec::new();
        for (i, name) in families.iter().enumerate() {
            let lower = name.to_lowercase();
            let aliases = match name.as_str() {
                "Source Han Sans SC" => "思源黑体",
                "Source Han Sans TC" => "思源黑體",
                "Source Han Sans HC" => "思源黑體 香港",
                "Source Han Sans" => "源ノ角ゴシック",
                "Source Han Sans K" => "본고딕",
                _ => "",
            };
            if !lower.contains(&self.query) && !aliases.contains(&self.query) {
                continue;
            }
            let fixed = name == crate::MONO
                || mono.contains(name)
                || (mono.is_empty() && lower.contains("mono"));
            let preferred = if face == Face::Terminal {
                fixed
            } else {
                !fixed && (name == crate::UI_FONT || lower.contains("sans"))
            };
            matches.push((!preferred, !lower.starts_with(&self.query), i));
        }
        matches.sort_unstable();
        self.hits = matches.into_iter().map(|(_, _, i)| i).collect();
        self.at = selected
            .and_then(|id| self.hits.iter().position(|&i| i == id))
            .unwrap_or(0);
        self.scroll.scroll_to_item(self.at, ScrollStrategy::Nearest);
    }
}

const ROW: f32 = 34.;

impl Editor {
    fn show_fonts(&mut self, face: Face, query: String, cx: &App) {
        let mut menu = Menu {
            query,
            ..Menu::default()
        };
        menu.rank(&self.families, face, cx);
        self.picker.menu = Some(menu);
        self.scroll.scroll_to_item(0);
    }

    pub(super) fn font_edited(&mut self, cx: &App) {
        let Some(face) = self.face else { return };
        let field = self.font.read(cx);
        let input = field.text().trim();
        if field.composing() || input == self.picker.text {
            return;
        }
        self.picker.text = input.to_owned();
        if input == face.family(&mut self.options).as_str()
            || self
                .families
                .binary_search_by(|name| name.as_str().cmp(input))
                .is_ok()
        {
            self.picker.close();
        } else {
            self.show_fonts(face, input.to_lowercase(), cx);
        }
    }

    fn set_family(&mut self, name: String, w: &mut Window, cx: &mut Context<Tabs>) {
        self.picker.close();
        self.font.update(cx, |f, cx| f.set_text(name, cx));
        self.focus_field(Control::Font, w, cx);
    }

    pub(super) fn toggle_fonts(&mut self, w: &mut Window, cx: &mut Context<Tabs>) {
        if self.picker.menu.is_some() {
            self.picker.close();
        } else if let Some(face) = self.face {
            self.show_fonts(face, String::new(), cx);
            self.focus_field(Control::Font, w, cx);
        }
    }

    fn visible_fonts(&self) -> usize {
        ((self.scroll.bounds().size.height / px(ROW * 2.)) as usize).clamp(2, 7)
    }

    pub(super) fn font_key(
        &mut self,
        key: &str,
        mods: Modifiers,
        w: &mut Window,
        cx: &mut Context<Tabs>,
    ) -> bool {
        let Some(face) = self.face else { return false };
        if mods != Modifiers::default() {
            return false;
        }
        let page = self.visible_fonts();
        if let Some(menu) = &mut self.picker.menu {
            let last = menu.hits.len().saturating_sub(1);
            let next = match key {
                "escape" | "tab" => {
                    let name = face.family(&mut self.options).to_string();
                    self.set_family(name, w, cx);
                    return true;
                }
                "enter" => {
                    if let Some(&id) = menu.hits.get(menu.at) {
                        self.set_family(self.families[id].clone(), w, cx);
                    }
                    return true;
                }
                "up" => menu.at.saturating_sub(1),
                "down" => (menu.at + 1).min(last),
                "pageup" => menu.at.saturating_sub(page),
                "pagedown" => (menu.at + page).min(last),
                "home" => 0,
                "end" => last,
                _ => return false,
            };
            menu.at = next;
            menu.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
        } else if matches!(key, "up" | "down") && matches!(self.cursor, None | Some(Control::Font))
        {
            self.show_fonts(face, String::new(), cx);
        } else {
            return false;
        }
        cx.notify();
        true
    }

    fn font_list(&self, menu: &Menu, cx: &Context<Tabs>) -> Div {
        let ui = self.options.colors().ui();
        let list = div()
            .occlude()
            .p_1()
            .rounded_lg()
            .shadow_lg()
            .bg(rgb(ui.popup))
            .border_1()
            .border_color(rgb(ui.border));
        if menu.hits.is_empty() {
            return list.child(
                div()
                    .px_2()
                    .line_height(px(ROW))
                    .text_color(rgb(ui.muted))
                    .child(tr("No matches")),
            );
        }
        let height = self.visible_fonts().min(menu.hits.len()) as f32 * ROW;
        list.child(
            uniform_list(
                "font-matches",
                menu.hits.len(),
                cx.processor(move |tabs, range: std::ops::Range<usize>, _, cx| {
                    let Some(Panel::Preferences(p)) = &tabs.panel else {
                        return vec![];
                    };
                    let Some(menu) = &p.picker.menu else {
                        return vec![];
                    };
                    let current = p.font.read(cx).text().trim();
                    range
                        .map(|i| {
                            let name = p.families[menu.hits[i]].clone();
                            div()
                                .id(("font-row", i))
                                .role(Role::ListBoxOption)
                                .aria_label(name.clone())
                                .aria_selected(i == menu.at)
                                .flex()
                                .w_full()
                                .items_center()
                                .h(px(ROW))
                                .px_3()
                                .gap_3()
                                .rounded_md()
                                .cursor_pointer()
                                .tooltip(tip(name.clone()))
                                .text_color(rgb(ui.text))
                                .when(i == menu.at, |s| s.bg(rgb(ui.selected)))
                                .hover(|s| s.bg(rgb(ui.hover)))
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .truncate()
                                        .font_family(name.clone())
                                        .child(name.clone()),
                                )
                                .child(
                                    div()
                                        .text_color(rgb(ui.muted))
                                        .font_family(name.clone())
                                        .child("Aa 0O 1Il"),
                                )
                                .when(name == current, |s| {
                                    s.child(crate::icon!("check", 16.).text_color(rgb(ui.link)))
                                })
                                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                                .on_click(cx.listener(move |tabs, _, w, cx| {
                                    tabs.edit_preferences(w, cx, |p, w, cx| {
                                        p.set_family(name.clone(), w, cx)
                                    })
                                }))
                        })
                        .collect()
                }),
            )
            .track_scroll(&menu.scroll)
            .h(px(height))
            .w_full(),
        )
    }

    pub(super) fn font_dropdown(&self, cx: &Context<Tabs>) -> Div {
        let ui = self.options.colors().ui();
        let name = self.font.read(cx).text().trim();
        let control = div()
            .id("font-open")
            .role(Role::Button)
            .aria_label(tr("Installed"))
            .aria_expanded(self.picker.menu.is_some())
            .h(px(46.))
            .px_3()
            .flex()
            .items_center()
            .gap_2()
            .text_size(px(13.))
            .rounded_md()
            .cursor_pointer()
            .bg(rgb(ui.control))
            .text_color(rgb(ui.text))
            .hover(|s| s.bg(rgb(ui.hover)))
            .child(tr("Installed"))
            .child(if self.picker.menu.is_some() {
                crate::icon!("chevron-up", 15.)
            } else {
                crate::icon!("chevron-down", 15.)
            })
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default());
        let field = div()
            .relative()
            .mt_2()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .h(px(46.))
                    .child(self.text_field(Control::Font, cx))
                    .child(self.command(Control::FontList, control, cx)),
            )
            .child(
                div()
                    .mt_2()
                    .px_2()
                    .h(px(28.))
                    .line_height(px(28.))
                    .truncate()
                    .text_color(rgb(ui.muted))
                    .when(self.error.is_none(), |s| s.font_family(name.to_owned()))
                    .child("Aa Bb Cc   0O 1Il   0123456789   != => {} []"),
            );
        if let Some(menu) = &self.picker.menu {
            field.child(
                div().absolute().top_0().left_0().right_0().child(
                    deferred(
                        div()
                            .pt(px(46.))
                            .on_mouse_down_out(cx.listener(|tabs, _, w, cx| {
                                tabs.edit_preferences(w, cx, |p, _, _| p.picker.close())
                            }))
                            .child(self.font_list(menu, cx))
                            .children(crate::scrollbar::vertical(&menu.scroll, cx)),
                    )
                    .priority(2),
                ),
            )
        } else {
            field
        }
    }
}
