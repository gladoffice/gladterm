use super::*;

pub(super) struct Picker {
    pub input: Entity<Draft>,
    query: String,
    hits: Vec<Language>,
    at: usize,
    scroll: gpui::ScrollHandle,
    _changes: Subscription,
}

impl Tabs {
    pub(super) fn open_languages(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.edit_preferences(w, cx, |p, w, cx| {
            let input = cx.new(|cx| Draft::field(tr("Language"), tr("Search"), cx));
            let changes = cx.observe(&input, |tabs, input, cx| {
                let Some(Panel::Preferences(p)) = &mut tabs.panel else {
                    return;
                };
                let Some(menu) = &mut p.languages else { return };
                let input = input.read(cx);
                if !input.composing() && menu.query != input.text() {
                    menu.query = input.text().to_owned();
                    menu.hits = Language::search(&menu.query);
                    menu.at = 0;
                    menu.scroll.scroll_to_item(0);
                    cx.notify();
                }
            });
            let at = p.options.language as usize;
            let scroll = gpui::ScrollHandle::new();
            scroll.scroll_to_item(at);
            p.cursor = Some(Control::Language);
            w.focus(&input.read(cx).focus.clone(), cx);
            p.languages = Some(Picker {
                input,
                query: String::new(),
                hits: Language::ALL.to_vec(),
                at,
                scroll,
                _changes: changes,
            });
        });
    }

    fn close_languages(
        &mut self,
        chosen: Option<Language>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Panel::Preferences(p)) = &mut self.panel {
            p.languages = None;
            if let Some(lang) = chosen {
                p.options.language = lang;
            }
            w.focus(&self.panel_focus, cx);
            cx.notify();
        }
    }

    pub(super) fn language_key(
        &mut self,
        key: &str,
        mods: Modifiers,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(Panel::Preferences(p)) = &mut self.panel else {
            return false;
        };
        let menu = p.languages.as_mut().unwrap();
        if key == "tab" {
            let next = p.next_control(mods.shift);
            self.close_languages(None, w, cx);
            self.focus_preference(next, w, cx);
        } else if mods == Modifiers::default() {
            match key {
                "escape" => self.close_languages(None, w, cx),
                "enter" => {
                    if let Some(&lang) = menu.hits.get(menu.at) {
                        self.close_languages(Some(lang), w, cx);
                    }
                }
                "up" | "down" => {
                    menu.at = if key == "up" {
                        menu.at.saturating_sub(1)
                    } else {
                        (menu.at + 1).min(menu.hits.len().saturating_sub(1))
                    };
                    menu.scroll.scroll_to_item(menu.at);
                    cx.notify();
                }
                _ => return false,
            }
        } else {
            return false;
        }
        true
    }
}

impl Editor {
    pub(super) fn language_choices(&self, cx: &Context<Tabs>) -> Div {
        let ui = self.options.colors().ui();
        let selected = self.options.language;
        let trigger = row()
            .id("language")
            .role(Role::Button)
            .aria_label(format!("{} · {}", tr("Language"), selected.name()))
            .aria_expanded(self.languages.is_some())
            .w(px(250.))
            .h(px(32.))
            .px_3()
            .rounded_md()
            .cursor_pointer()
            .bg(rgb(ui.control))
            .border_1()
            .border_color(rgb(ui.border))
            .hover(|s| s.bg(rgb(ui.hover)).border_color(rgb(ui.accent)))
            .child(div().flex_1().truncate().child(selected.name()))
            .child(crate::icon!("chevron-down", 15.).text_color(rgb(ui.muted)))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default());
        let mut field = div()
            .relative()
            .child(self.command(Control::Language, trigger, cx));
        if let Some(menu) = &self.languages {
            let mut list = div()
                .id("languages")
                .role(Role::ListBox)
                .aria_label(tr("Language"))
                .max_h(px(204.))
                .overflow_y_scroll()
                .track_scroll(&menu.scroll);
            if menu.hits.is_empty() {
                list = list.child(div().p_2().child(tr("No matches")));
            }
            for (i, &lang) in menu.hits.iter().enumerate() {
                let mut name = lang.name().to_owned();
                if name != lang.english() {
                    name.push_str(" · ");
                    name.push_str(lang.english());
                }
                list = list.child(
                    row()
                        .id(("language", i))
                        .role(Role::ListBoxOption)
                        .aria_label(name.clone())
                        .aria_selected(lang == selected)
                        .h(px(34.))
                        .px_2()
                        .rounded_md()
                        .cursor_pointer()
                        .when(i == menu.at, |s| {
                            s.aria_active_descendant().bg(rgb(ui.selected))
                        })
                        .hover(|s| s.bg(rgb(ui.hover)))
                        .child(div().flex_1().min_w_0().truncate().child(name))
                        .when(lang == selected, |s| s.child(crate::icon!("check", 16.)))
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                        .on_click(cx.listener(move |tabs, _, w, cx| {
                            tabs.close_languages(Some(lang), w, cx)
                        })),
                );
            }
            let popup = div()
                .id("language-popup")
                .occlude()
                .w(px(310.))
                .p_1()
                .rounded_lg()
                .shadow_lg()
                .bg(rgb(ui.popup))
                .text_color(rgb(Color(ui.popup).ink(ui.text)))
                .border_1()
                .border_color(rgb(ui.border))
                .child(menu.input.clone())
                .child(list)
                .children(crate::scrollbar::vertical(&menu.scroll, cx))
                .on_mouse_down_out(cx.listener(|tabs, _, w, cx| tabs.close_languages(None, w, cx)));
            field = field.child(
                div().absolute().left_0().top_full().child(
                    gpui::deferred(
                        gpui::anchored()
                            .snap_to_window_with_margin(px(6.))
                            .child(popup),
                    )
                    .priority(2),
                ),
            );
        }
        row()
            .flex_wrap()
            .gap_1()
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Language")),
            )
            .child(field)
    }
}
