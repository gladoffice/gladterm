use super::*;

pub(super) struct Picker {
    pub input: Entity<Draft>,
    query: String,
    hits: Vec<Language>,
    at: usize,
    scroll: gpui::ScrollHandle,
    _changes: Subscription,
}

fn display_name(lang: Language) -> String {
    if lang.name() == lang.english() {
        lang.name().to_owned()
    } else {
        format!("{} · {}", lang.name(), lang.english())
    }
}

impl SettingsWindow {
    pub(super) fn open_languages(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.edit_preferences(w, cx, |p, w, cx| {
            let input = cx.new(|cx| Draft::field("Language", "Search", cx).localized());
            let changes = cx.observe(&input, |tabs, input, cx| {
                let p = &mut tabs.editor;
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
        let p = &mut self.editor;
        p.languages = None;
        if let Some(lang) = chosen {
            p.options.language = lang;
            p.chosen(Control::Language);
        }
        w.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn language_key(
        &mut self,
        key: &str,
        mods: Modifiers,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let p = &mut self.editor;
        let menu = p.languages.as_mut().unwrap();
        if key == "tab" {
            let next = p.next_control(self.page, mods.shift);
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
    pub(super) fn language_choices(&self, cx: &Context<SettingsWindow>) -> Div {
        let ui = self.options.colors().ui();
        let selected = self.options.language;
        let name = display_name(selected);
        let trigger = row()
            .id("language")
            .role(Role::Button)
            .aria_label(format!("{} · {}", tr("Language"), name))
            .aria_expanded(self.languages.is_some())
            .w(px(310.))
            .min_w_0()
            .min_h(px(32.))
            .px_3()
            .rounded_md()
            .cursor_pointer()
            .bg(rgb(ui.control))
            .border_1()
            .border_color(rgb(ui.border))
            .hover(|s| s.bg(rgb(ui.hover)).border_color(rgb(ui.accent)))
            .child(div().flex_1().truncate().child(name))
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
                .aria_size_of_set(menu.hits.len())
                .max_h(px(204.))
                .overflow_y_scroll()
                .track_scroll(&menu.scroll);
            if menu.hits.is_empty() {
                list = list.child(div().p_2().child(crate::speech::news(tr("No matches"))));
            }
            for (i, &lang) in menu.hits.iter().enumerate() {
                let name = display_name(lang);
                list = list.child(
                    row()
                        .id(("language", i))
                        .role(Role::ListBoxOption)
                        .aria_label(name.clone())
                        .aria_selected(lang == selected)
                        .aria_position_in_set(i)
                        .said_when(i == menu.at, name.clone())
                        .min_h(px(34.))
                        .px_2()
                        .rounded_md()
                        .cursor_pointer()
                        .when(i == menu.at, |s| s.bg(rgb(ui.selected)))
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
                .on_mouse_down_out(cx.listener(|tabs, _, w, cx| {
                    if tabs.input_menu.is_none() && tabs.dialog.is_none() {
                        tabs.close_languages(None, w, cx);
                    }
                }));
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
        let picker = row()
            .gap_2()
            .child(crate::icon!("languages", 18.))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Language")),
            )
            .child(field);
        if !matches!(selected, Language::Ar | Language::Fa | Language::He) {
            return picker;
        }
        div().min_w_0().flex().flex_col().gap_2().child(picker).child(
            div().flex().gap_2().text_size(crate::theme::ui_text(cx)).text_color(rgb(ui.warning))
                .child(crate::icon!("info", 16.))
                .child(div().flex_1().min_w_0().child(crate::speech::text(tr("Right-to-left (RTL) support is still limited. Some text and controls may appear out of order."))))
        )
    }
}
