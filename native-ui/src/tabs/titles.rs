//! A name belongs to an entire split tree. A tab search only changes focus
//! within this window, never attaching or claiming another session.
use super::{Panel, Tabs, layout::Tile};
use crate::{
    i18n::tr,
    reader::{Draft, TextEdit},
};
use gpui::{
    App, Context, Div, Entity, FontWeight, KeyDownEvent, Modifiers, MouseButton, ScrollHandle,
    Subscription, Window, div, prelude::*, px, rgb,
};

pub(super) struct Titles {
    input: Entity<Draft>,
    _subscription: Subscription,
    pub rename: Option<usize>,
    labels: Vec<String>,
    matches: Vec<usize>,
    selected: usize,
    scroll: ScrollHandle,
}

impl Titles {
    fn filter(&mut self, cx: &App) {
        let query = self.input.read(cx).text().trim().to_lowercase();
        self.matches = self
            .labels
            .iter()
            .enumerate()
            .filter_map(|(i, label)| label.contains(&query).then_some(i))
            .collect();
        self.selected = 0;
        if !self.matches.is_empty() {
            self.scroll.scroll_to_item(0);
        }
    }

    fn valid(&self, cx: &App) -> bool {
        let name = self.input.read(cx).text().trim();
        name.is_empty() || crate::worker::caption(name, 80)
    }
}

impl Tabs {
    fn default_title(&self, index: usize, cx: &App) -> String {
        let id = self.groups[index].selected;
        let page = self.pages[self.index(id)].1.read(cx);
        let name = page
            .chat
            .as_ref()
            .map_or("PTY", |chat| chat.harness.title.as_str());
        format!("{name} {}", page.view.id)
    }

    pub(super) fn tab_title(&self, index: usize, cx: &App) -> String {
        let group = &self.groups[index];
        let title = group
            .name
            .clone()
            .unwrap_or_else(|| self.default_title(index, cx));
        let page = self.pages[self.index(group.selected)].1.read(cx);
        match page.route.host() {
            Some(host) => format!("{title} · {}", host.target),
            None => title,
        }
    }

    pub(super) fn open_titles(
        &mut self,
        rename: Option<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| {
            let mut field = Draft::new(cx);
            field.composer = Some(gladterm_plugin::Composer {
                label: tr("Tab").into(),
                placeholder: rename.map_or_else(
                    || tr("Filter by name or session number").into(),
                    |i| self.default_title(i, cx),
                ),
                rows: 1,
                monospace: false,
                side: false,
            });
            if let Some(i) = rename
                && let Some(name) = &self.groups[i].name
            {
                field.set_text(name.clone(), cx);
                field.edit(TextEdit::SelectAll, w, cx);
            }
            field
        });
        let focus = input.read(cx).focus.clone();
        let subscription = cx.observe(&input, |tabs, _, cx| {
            if let Some(Panel::Titles(panel)) = &mut tabs.panel {
                if panel.rename.is_none() {
                    panel.filter(cx);
                }
                cx.notify();
            }
        });
        let mut panel = Titles {
            input,
            _subscription: subscription,
            rename,
            labels: vec![],
            matches: vec![],
            selected: 0,
            scroll: ScrollHandle::new(),
        };
        if rename.is_none() {
            panel.labels = self
                .groups
                .iter()
                .enumerate()
                .map(|(i, _)| {
                    let name = self.tab_title(i, cx);
                    format!("{name} {}", self.default_title(i, cx)).to_lowercase()
                })
                .collect();
            panel.filter(cx);
        }
        self.present(Panel::Titles(panel), w, cx);
        w.focus(&focus, cx);
    }

    fn save_name(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Titles(panel)) = &self.panel else {
            return;
        };
        let Some(i) = panel.rename else { return };
        if panel.input.read(cx).composing() || !panel.valid(cx) {
            return;
        }
        let text = panel.input.read(cx).text().trim();
        self.groups[i].name = (!text.is_empty()).then(|| text.to_owned());
        self.show(w, cx);
    }

    fn jump_to_tab(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(Panel::Titles(panel)) = &self.panel
            && !panel.input.read(cx).composing()
        {
            self.current = self.index(self.groups[i].selected);
            self.show(w, cx);
        }
    }

    pub(super) fn title_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Panel::Titles(panel)) = &mut self.panel else {
            return;
        };
        if !w.is_window_active() || panel.input.read(cx).composing() || event.prefer_character_input
        {
            return;
        }
        let key = &event.keystroke;
        if key.key == "enter" {
            cx.stop_propagation();
            if event.is_held || key.modifiers != Modifiers::default() {
                return;
            }
            if panel.rename.is_some() {
                self.save_name(w, cx);
            } else if let Some(&i) = panel.matches.get(panel.selected) {
                self.jump_to_tab(i, w, cx);
            }
            return;
        }
        if key.modifiers != Modifiers::default() {
            return;
        }
        match key.key.as_str() {
            "escape" => self.show(w, cx),
            "up" | "down" if !panel.matches.is_empty() => {
                let n = panel.matches.len();
                panel.selected = (panel.selected + if key.key == "down" { 1 } else { n - 1 }) % n;
                panel.scroll.scroll_to_item(panel.selected);
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn render_titles(&self, panel: &Titles, card: Div, cx: &Context<Self>) -> Div {
        let header = div().flex().gap_3().items_center();
        let title = div()
            .flex_1()
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(20.));
        let hint = || div().text_size(px(13.)).text_color(rgb(0x9eb3ce));
        if let Some(i) = panel.rename {
            let button = |label: &'static str| {
                div()
                    .id(label)
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(rgb(0x24364b))
                    .hover(|s| s.bg(rgb(0x304962)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .child(tr(label))
            };
            let valid = panel.valid(cx);
            return card
                .child(
                    header
                        .child(title.child(tr("Rename tab")))
                        .child(hint().child(self.default_title(i, cx)))
                        .child(Self::panel_close(cx)),
                )
                .child(panel.input.clone())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            hint()
                                .flex_1()
                                .when(!valid, |s| s.text_color(rgb(0xffbc74)))
                                .child(tr(if valid {
                                    "Leave blank to restore the default name."
                                } else {
                                    "Use one line of up to 80 characters."
                                })),
                        )
                        .child(
                            button("Cancel")
                                .on_click(cx.listener(|tabs, _, w, cx| tabs.show(w, cx))),
                        )
                        .child(button("Save").when(valid, |s| {
                            s.bg(rgb(crate::SKY))
                                .text_color(rgb(0x082439))
                                .hover(|s| s.bg(rgb(0x7dd3fc)))
                                .on_click(cx.listener(|tabs, _, w, cx| tabs.save_name(w, cx)))
                        })),
                );
        }

        let mut rows = div()
            .id("tab-results")
            .track_scroll(&panel.scroll)
            .overflow_y_scroll()
            .min_h_0()
            .max_h(px(328.));
        for (row, &i) in panel.matches.iter().enumerate() {
            let group = &self.groups[i];
            rows = rows.child(
                div()
                    .id(("tab-result", i))
                    .h(px(41.))
                    .flex()
                    .items_center()
                    .px_3()
                    .gap_3()
                    .rounded_md()
                    .cursor_pointer()
                    .when(row == panel.selected, |s| s.bg(rgb(0x293d54)))
                    .hover(|s| s.bg(rgb(0x314861)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |tabs, _, w, cx| tabs.jump_to_tab(i, w, cx)))
                    .child(
                        hint()
                            .text_color(rgb(crate::SKY))
                            .w(px(23.))
                            .child((i + 1).to_string()),
                    )
                    .when_some(
                        self.pages[self.index(group.selected)]
                            .1
                            .read(cx)
                            .chat
                            .as_ref(),
                        |s, chat| s.child(chat.harness.mark(18.)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(self.tab_title(i, cx)),
                    )
                    .when(matches!(group.tree, Tile::Split { .. }), |s| {
                        s.child(hint().child(tr("Split")))
                    })
                    .when(group.name.is_some(), |s| {
                        s.child(hint().child(self.default_title(i, cx)))
                    })
                    .when(i == self.group, |s| {
                        s.child(hint().text_color(rgb(crate::SKY)).child(tr("Current")))
                    }),
            );
        }
        card.child(
            header
                .child(title.child(tr("Search tabs")))
                .child(hint().child(format!("{} / {}", panel.matches.len(), self.groups.len())))
                .child(Self::panel_close(cx)),
        )
        .child(panel.input.clone())
        .when(panel.matches.is_empty(), |s| {
            s.child(tr("No matching tabs. Try a shorter name."))
        })
        .child(rows)
        .child(hint().child(tr("↑ ↓   Select     Enter   Switch     Esc   Back")))
    }
}
