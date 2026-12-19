//! Keep font discovery off the render path. Only visible rows ask GPUI to
//! shape a sample, even on systems with thousands of installed families.
use super::{Control, Editor, Face, SettingsWindow, tip};
use crate::{
    fonts::{MONO, SANS},
    i18n::tr,
};
use gpui::{
    App, Context, Div, Modifiers, MouseButton, Role, ScrollStrategy, UniformListScrollHandle,
    Window, deferred, div, prelude::*, px, rgb, uniform_list,
};
use std::collections::HashSet;

struct Monospace(HashSet<String>);
impl gpui::Global for Monospace {}

pub(super) fn load(cx: &mut Context<SettingsWindow>) {
    if cx.has_global::<Monospace>() {
        return;
    }
    cx.set_global(Monospace(HashSet::new()));
    let fonts = cx.background_spawn(async { crate::platform::fonts::monospace() });
    cx.spawn(async move |this, cx| {
        let fonts = fonts.await;
        cx.update(|cx| cx.set_global(Monospace(fonts)));
        let _ = this.update(cx, |tabs, cx| {
            let p = &mut tabs.editor;
            if let Some(face) = p.face
                && let Some(menu) = &mut p.picker.menu
            {
                menu.rank(&p.families, face, &cx.global::<Monospace>().0);
                cx.notify();
            }
        });
    })
    .detach();
}

#[derive(Default)]
pub(super) struct Picker {
    text: [String; 3],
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
    slot: usize,
    query: String,
    hits: Vec<usize>,
    at: usize,
    scroll: UniformListScrollHandle,
}

impl Menu {
    fn rank(&mut self, families: &[String], face: Face, mono: &HashSet<String>) {
        let selected = self.hits.get(self.at).copied();
        let fixed_first = matches!(face, Face::Terminal | Face::Editor | Face::Status);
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
            let fixed = MONO.contains(&name.as_str())
                || mono.contains(name)
                || (mono.is_empty() && lower.contains("mono"));
            let bundled = if fixed { MONO } else { SANS };
            let rank = bundled
                .iter()
                .position(|&family| name == family)
                .unwrap_or(bundled.len());
            matches.push((
                fixed != fixed_first,
                rank,
                !lower.starts_with(&self.query),
                i,
            ));
        }
        matches.sort_unstable();
        self.hits = matches.into_iter().map(|(_, _, _, i)| i).collect();
        self.at = selected
            .and_then(|id| self.hits.iter().position(|&i| i == id))
            .unwrap_or(0);
        self.scroll.scroll_to_item(self.at, ScrollStrategy::Nearest);
    }
}

const ROW: f32 = 34.;

impl Editor {
    fn show_fonts(&mut self, face: Face, slot: usize, query: String, cx: &App) {
        let mut menu = Menu {
            slot,
            query,
            ..Menu::default()
        };
        menu.rank(&self.families, face, &cx.global::<Monospace>().0);
        self.picker.menu = Some(menu);
        self.scroll.scroll_to_item(0);
    }

    pub(super) fn font_edited(&mut self, slot: usize, cx: &App) {
        let face = self.face.unwrap_or(Face::Terminal);
        let field = self.font[slot].read(cx);
        let input = field.text().trim();
        if field.composing() || input == self.picker.text[slot] {
            return;
        }
        self.picker.text[slot] = input.to_owned();
        if (slot > 0 && input.is_empty())
            || input == face.fields(&mut self.options)[slot].as_str()
            || self
                .families
                .binary_search_by(|name| name.as_str().cmp(input))
                .is_ok()
        {
            self.picker.close();
        } else {
            self.show_fonts(face, slot, input.to_lowercase(), cx);
        }
    }

    fn set_family(
        &mut self,
        slot: usize,
        name: String,
        w: &mut Window,
        cx: &mut Context<SettingsWindow>,
    ) {
        self.picker.close();
        self.font[slot].update(cx, |f, cx| f.set_text(name, cx));
        self.focus_field(Control::FIELDS[slot], w, cx);
    }

    pub(super) fn toggle_fonts(
        &mut self,
        slot: usize,
        w: &mut Window,
        cx: &mut Context<SettingsWindow>,
    ) {
        if self.picker.menu.as_ref().is_some_and(|m| m.slot == slot) {
            self.picker.close();
        } else {
            let face = self.face.unwrap_or(Face::Terminal);
            self.show_fonts(face, slot, String::new(), cx);
            self.focus_field(Control::FIELDS[slot], w, cx);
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
        cx: &mut Context<SettingsWindow>,
    ) -> bool {
        let face = self.face.unwrap_or(Face::Terminal);
        if mods != Modifiers::default() {
            return false;
        }
        let page = self.visible_fonts();
        if let Some(menu) = &mut self.picker.menu {
            let slot = menu.slot;
            let last = menu.hits.len().saturating_sub(1);
            let next = match key {
                "escape" | "tab" => {
                    let name = face.fields(&mut self.options)[slot].to_string();
                    self.set_family(slot, name, w, cx);
                    return true;
                }
                "enter" => {
                    if let Some(&id) = menu.hits.get(menu.at) {
                        self.set_family(slot, self.families[id].clone(), w, cx);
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
        } else if matches!(key, "up" | "down")
            && let Some(slot) = self
                .cursor
                .and_then(Control::font_slot)
                .or_else(|| self.face.and(self.cursor.is_none().then_some(0)))
        {
            self.show_fonts(face, slot, String::new(), cx);
        } else {
            return false;
        }
        cx.notify();
        true
    }

    fn font_list(&self, menu: &Menu, cx: &Context<SettingsWindow>) -> Div {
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
                    let p = &tabs.editor;
                    let Some(menu) = &p.picker.menu else {
                        return vec![];
                    };
                    let slot = menu.slot;
                    let current = p.font[slot].read(cx).text().trim();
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
                                        p.set_family(slot, name.clone(), w, cx)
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

    pub(super) fn font_dropdown(&self, slot: usize, cx: &Context<SettingsWindow>) -> Div {
        let ui = self.options.colors().ui();
        let title = tr(&Control::Font.spec().parts[slot]);
        let menu = self.picker.menu.as_ref().filter(|m| m.slot == slot);
        let control = div()
            .id(("font-open", slot))
            .role(Role::Button)
            .aria_label(title)
            .aria_expanded(menu.is_some())
            .size(super::Draft::field_height(cx))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .cursor_pointer()
            .bg(rgb(ui.control))
            .text_color(rgb(ui.text))
            .hover(|s| s.bg(rgb(ui.hover)))
            .child(if menu.is_some() {
                crate::icon!("chevron-up", 15.)
            } else {
                crate::icon!("chevron-down", 15.)
            })
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default());
        let field = div().relative().mt_2().child(
            div()
                .flex()
                .gap_2()
                .items_center()
                .h(super::Draft::field_height(cx))
                .child(
                    div()
                        .id(("font-title", slot))
                        .w((crate::theme::ui_text(cx) * 7.).max(px(130.)))
                        .truncate()
                        .tooltip(tip(title))
                        .child(title),
                )
                .child(self.text_field(Control::FIELDS[slot], cx).h_full())
                .when(
                    slot > 0 && !self.font[slot].read(cx).text().is_empty(),
                    |s| {
                        s.child(
                            div()
                                .id(("auto-font", slot))
                                .role(Role::Button)
                                .aria_label(tr("Auto"))
                                .tooltip(tip(tr("Auto")))
                                .cursor_pointer()
                                .child(crate::icon!("x", 16.))
                                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                                .on_click(cx.listener(move |tabs, _, w, cx| {
                                    tabs.edit_preferences(w, cx, |p, w, cx| {
                                        p.set_family(slot, String::new(), w, cx)
                                    })
                                })),
                        )
                    },
                )
                .child(self.command(Control::LISTS[slot], control, cx)),
        );
        if let Some(menu) = menu {
            field.child(
                div().absolute().top_0().left_0().right_0().child(
                    deferred(
                        div()
                            .pt(super::Draft::field_height(cx))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_font_group_starts_with_its_own_bundled_families() {
        let names = [
            "Arial",
            "Cascadia Code",
            "Courier",
            "Geist",
            "Geist Mono",
            "IBM Plex Sans",
            "Inter",
            "JetBrains Mono",
            "Noto Serif",
            "Ubuntu Mono",
        ]
        .map(String::from);
        let installed = HashSet::from(["Courier".to_owned(), "Ubuntu Mono".to_owned()]);
        let mono = [
            "JetBrains Mono",
            "Geist Mono",
            "Cascadia Code",
            "Courier",
            "Ubuntu Mono",
        ];
        let sans = ["Inter", "IBM Plex Sans", "Geist", "Arial", "Noto Serif"];
        for face in Face::ALL {
            let mut menu = Menu::default();
            menu.rank(&names, face, &installed);
            let choices = menu
                .hits
                .iter()
                .map(|&i| names[i].as_str())
                .collect::<Vec<_>>();
            let groups = if matches!(face, Face::Terminal | Face::Editor | Face::Status) {
                [mono, sans]
            } else {
                [sans, mono]
            };
            assert_eq!(choices, groups.concat());
        }
    }
}
