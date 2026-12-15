//! Search a single snapshot. Typing, selecting and copying never move the PTY.
use super::{Panel, Tabs, wire::Transcript};
use crate::reader::Draft;
use gpui::{
    App, ClipboardItem, Context, Div, Entity, FontWeight, HighlightStyle, KeyDownEvent, Modifiers,
    MouseButton, ScrollStrategy, StyledText, Subscription, Task, UniformListScrollHandle, Window,
    div, prelude::*, px, rgb, uniform_list,
};
use std::ops::Range;

pub(super) struct Find {
    input: Entity<Draft>,
    _subscription: Subscription,
    _load: Task<()>,
    snapshot: Option<Transcript>,
    query: String,
    hits: Vec<(usize, usize)>,
    selected: usize,
    scroll: UniformListScrollHandle,
    message: String,
}

impl Find {
    fn filter(&mut self, cx: &App) {
        self.query = self.input.read(cx).text().to_owned();
        self.selected = 0;
        self.hits.clear();
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        self.message.clear();
        for (i, (_, line)) in snapshot.lines.iter().enumerate().rev() {
            if !line.is_empty()
                && let Some(byte) = line.find(&self.query)
            {
                self.hits.push((i, byte));
            }
        }
        if !self.hits.is_empty() {
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
    }

    fn copy(&mut self, cx: &mut Context<Tabs>) {
        if let Some(&(i, _)) = self.hits.get(self.selected) {
            let text = &self.snapshot.as_ref().unwrap().lines[i].1;
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            self.message = "Copied full line".into();
            cx.notify();
        }
    }

    fn render_rows(&self, range: Range<usize>, cx: &Context<Tabs>) -> Vec<gpui::Stateful<Div>> {
        range
            .map(|index| {
                let (i, at) = self.hits[index];
                let line = &self.snapshot.as_ref().unwrap().lines[i].1;
                // Keep the first match visible even on a very long wrapped line.
                let start = line.ceil_char_boundary(at.saturating_sub(24));
                let end = line.floor_char_boundary(line.len().min(at + 240));
                let len = self.query.len().min(end - at);
                let text = StyledText::new(line[start..end].to_owned()).with_highlights(
                    (len > 0).then_some((
                        at - start..at - start + len,
                        HighlightStyle {
                            background_color: Some(rgb(0x65502b).into()),
                            color: Some(rgb(0xffdf8c).into()),
                            ..Default::default()
                        },
                    )),
                );
                div()
                    .id(("match", index))
                    .h(px(36.))
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0x1e3046)))
                    .when(index == self.selected, |s| s.bg(rgb(0x243b56)))
                    .child(
                        div()
                            .w(px(42.))
                            .flex_none()
                            .text_size(px(12.))
                            .text_color(rgb(crate::SKY))
                            .child(format!("{}", i + 1)),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(text))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |tabs, _, _, cx| {
                        if let Some(Panel::Find(f)) = &mut tabs.panel {
                            f.selected = index;
                            f.message.clear();
                            cx.notify();
                        }
                    }))
            })
            .collect()
    }

    pub(super) fn render(&self, card: Div, watching: bool, cx: &Context<Tabs>) -> Div {
        let count = if self.snapshot.is_none() {
            String::new()
        } else if self.hits.is_empty() {
            "No matches".to_owned()
        } else {
            format!("{} / {} lines", self.selected + 1, self.hits.len())
        };
        let action = |id: &'static str| {
            div()
                .id(id)
                .px_3()
                .py_1()
                .rounded_md()
                .bg(rgb(0x28415a))
                .text_color(rgb(0xd0e6ff))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0x375979)))
                .child(id)
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        };
        card.max_w(px(840.)).h_full()
            .child(div().flex().gap_3().items_center()
                .child(div().flex_1().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child("Find in terminal"))
                .child(div().text_size(px(13.)).text_color(rgb(crate::SKY)).child(count))
                .child(action("Copy line").on_click(cx.listener(|tabs,_,_,cx|if let Some(Panel::Find(f))=&mut tabs.panel{ f.copy(cx) }))))
            .child(self.input.clone())
            .child(uniform_list("results",self.hits.len(),cx.processor(|tabs,range,_,cx|{
                let Some(Panel::Find(f))=&tabs.panel else { return vec![] };
                f.render_rows(range,cx)
            })).track_scroll(&self.scroll).flex_1())
            .child(div().text_color(rgb(0xa6c2dd)).text_size(px(13.)).child(if self.message.is_empty() {
                if watching { "Read only   ·   ↑ ↓   Select     Ctrl Shift C   Copy     F5   Refresh     Esc   Back" }
                else { "↑ ↓   Select     Enter   Jump     Ctrl Shift C   Copy     F5   Refresh     Esc   Back" }.to_owned()
            } else {self.message.clone()}))
    }
}

impl Tabs {
    pub(super) fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = self.pages[self.current].1.read(cx);
        let path = page.route.path().to_owned();
        let instance = page.view.instance.clone();
        let id = page.view.id;
        let input = if let Some(Panel::Find(f)) = &self.panel {
            f.input.clone()
        } else {
            cx.new(|cx| {
                let mut draft = Draft::new(cx);
                draft.composer = Some(gladterm_plugin::Composer {
                    label: "Find".into(),
                    placeholder: "Search recent output · case sensitive".into(),
                    rows: 1,
                    monospace: false,
                    side: false,
                });
                draft
            })
        };
        let subscription = cx.observe(&input, |tabs, input, cx| {
            if let Some(Panel::Find(f)) = &mut tabs.panel
                && f.query != input.read(cx).text()
            {
                f.filter(cx);
                cx.notify();
            }
        });
        let job = cx.background_spawn(async move { Transcript::load(&path, &instance, id).await });
        let load = cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |tabs, cx| {
                if let Some(Panel::Find(f)) = &mut tabs.panel {
                    match result {
                        Ok(snapshot) => {
                            f.snapshot = Some(snapshot);
                            f.filter(cx);
                        }
                        Err(e) => f.message = format!("{e}  ·  F5 to retry or Esc to go back."),
                    }
                    cx.notify();
                }
            });
        });
        let focus = input.read(cx).focus.clone();
        self.present(
            Panel::Find(Box::new(Find {
                input,
                _subscription: subscription,
                _load: load,
                snapshot: None,
                query: String::new(),
                hits: vec![],
                selected: 0,
                scroll: Default::default(),
                message: "Reading terminal history…".into(),
            })),
            window,
            cx,
        );
        window.focus(&focus, cx);
    }

    pub(super) fn find_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Panel::Find(f)) = &mut self.panel else {
            return;
        };
        if !window.is_window_active() || f.input.read(cx).composing() {
            return;
        }
        let k = &event.keystroke;
        if k.modifiers == (Modifiers::secondary_key(cx) | Modifiers::shift()) && k.key == "c" {
            f.copy(cx);
            cx.stop_propagation();
            return;
        }
        if k.modifiers != Modifiers::default() {
            return;
        }
        match k.key.as_str() {
            "escape" => self.show(window, cx),
            "f5" if !event.is_held => self.find(window, cx),
            "up" | "down" if !f.hits.is_empty() => {
                let n = f.hits.len();
                f.selected = if k.key == "up" {
                    (f.selected + n - 1) % n
                } else {
                    (f.selected + 1) % n
                };
                f.scroll.scroll_to_item(f.selected, ScrollStrategy::Center);
                f.message.clear();
                cx.notify();
            }
            "enter" => {
                cx.stop_propagation();
                let page = self.pages[self.current].1.read(cx);
                if page.view.watching() || event.is_held {
                    return;
                }
                let Some(&(i, _)) = f.hits.get(f.selected) else {
                    return;
                };
                let snapshot = f.snapshot.as_ref().unwrap();
                let delta = snapshot.lines[i].0.saturating_sub(snapshot.offset);
                let result = page.view.jump(delta, snapshot.seq);
                let rx = match result {
                    Ok(rx) => rx,
                    Err(error) => {
                        f.message = error;
                        cx.notify();
                        return;
                    }
                };
                self.present(Panel::Busy, window, cx);
                cx.spawn_in(window, async move |this, cx| {
                    let reply = rx.recv().await.unwrap_or_else(|_| {
                        Err("Disconnected. Reconnect before searching.".into())
                    });
                    let _ = this.update_in(cx, |tabs, w, cx| {
                        tabs.finish_pending(None, w, cx);
                        if let Err(e) = reply {
                            tabs.pages[tabs.current]
                                .1
                                .update(cx, |page, cx| page.status(e, cx));
                        }
                    });
                })
                .detach();
                return;
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}
