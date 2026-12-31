//! Byte overwrite editor. The file owner decides when to write the buffer.
use super::{data::HEX_WIDTH, explorer::page_lines, note, tip};
use crate::{
    i18n::tr,
    platform::input::is_command,
    theme::{Theme, UiColors},
};
use gpui::{
    ClipboardItem, Context, Div, FocusHandle, KeyDownEvent, ListHorizontalSizingBehavior,
    MouseButton, MouseDownEvent, ScrollStrategy, UniformListScrollHandle, Window, div, prelude::*,
    px, rgb, uniform_list,
};
use std::{collections::VecDeque, fmt::Write, ops::RangeInclusive};

#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    anchor: usize,
    at: usize,
    low: bool,
    past: VecDeque<(usize, u8)>,
    future: Vec<(usize, u8)>,
    revision: u64,
}

impl Buffer {
    fn select(&mut self, at: usize, extend: bool) {
        self.low = false;
        self.at = at;
        if !extend {
            self.anchor = at;
        }
    }

    /// Move by rows and stay in the column, except in a shorter last row.
    fn move_rows(&mut self, up: bool, rows: usize, extend: bool) {
        let last = self.bytes.len() - 1;
        let row = self.at / HEX_WIDTH;
        let at = if up {
            self.at - HEX_WIDTH * rows.min(row)
        } else {
            (self.at + HEX_WIDTH * rows.min(last / HEX_WIDTH - row)).min(last)
        };
        self.select(at, extend);
    }

    fn selection(&self) -> RangeInclusive<usize> {
        self.at.min(self.anchor)..=self.at.max(self.anchor)
    }

    fn copy(&self) -> String {
        let mut out = String::new();
        for byte in &self.bytes[self.selection()] {
            if !out.is_empty() {
                out.push(' ');
            }
            write!(out, "{byte:02X}").unwrap();
        }
        out
    }

    fn digit(&mut self, value: u8) {
        self.revision += 1;
        // Both nibbles of a byte form one undo step, even if a save occurs midway.
        let byte = &mut self.bytes[self.at];
        if self.low {
            *byte = (*byte & 0xf0) | value;
            if self.past.back() == Some(&(self.at, *byte)) {
                self.past.pop_back();
            }
            self.select((self.at + 1).min(self.bytes.len() - 1), false);
        } else {
            if self.past.len() == 256 {
                self.past.pop_front();
            }
            self.future.clear();
            self.past.push_back((self.at, *byte));
            *byte = (*byte & 0x0f) | (value << 4);
            self.low = true;
            self.anchor = self.at;
        }
    }

    fn undo(&mut self) {
        if let Some((at, byte)) = self.past.pop_back() {
            self.revision += 1;
            self.future.push((at, self.bytes[at]));
            self.bytes[at] = byte;
            self.select(at, false);
        }
    }

    fn redo(&mut self) {
        if let Some((at, byte)) = self.future.pop() {
            self.revision += 1;
            self.past.push_back((at, self.bytes[at]));
            self.bytes[at] = byte;
            self.select(at, false);
        }
    }
}

pub(super) struct HexEditor {
    buffer: Buffer,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
}

impl HexEditor {
    pub(super) fn revision(&self) -> u64 {
        self.buffer.revision
    }

    pub(super) fn follow_file(&mut self, other: &gpui::Entity<Self>, cx: &mut Context<Self>) {
        let other = other.read(cx);
        let b = &mut self.buffer;
        b.bytes.clone_from(&other.buffer.bytes);
        b.past.clone_from(&other.buffer.past);
        b.future.clone_from(&other.buffer.future);
        b.revision = other.buffer.revision;
        b.low = false;
        cx.notify();
    }

    pub(super) fn new(bytes: Vec<u8>, focus: FocusHandle) -> Self {
        Self {
            buffer: Buffer {
                bytes,
                ..Default::default()
            },
            focus,
            scroll: UniformListScrollHandle::default(),
        }
    }

    pub(super) fn bytes(&self) -> &[u8] {
        &self.buffer.bytes
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let b = &mut self.buffer;
        if b.bytes.is_empty() {
            return;
        }
        let k = &event.keystroke;
        let key = k.key.as_str();
        let m = k.modifiers;
        let last = b.bytes.len() - 1;
        if is_command(event, cx) {
            match key {
                "a" => {
                    b.select(0, false);
                    b.select(last, true);
                }
                "c" => cx.write_to_clipboard(ClipboardItem::new_string(b.copy())),
                "z" if !m.shift => b.undo(),
                "z" | "y" => b.redo(),
                "home" => b.select(0, m.shift),
                "end" => b.select(last, m.shift),
                _ => return,
            }
        } else if !m.alt && !m.platform && !m.control {
            let at = b.at;
            let row = at - at % HEX_WIDTH;
            match key {
                "left" => b.select(at.saturating_sub(1), m.shift),
                "right" => b.select((at + 1).min(last), m.shift),
                "up" => b.select(at.saturating_sub(HEX_WIDTH), m.shift),
                "down" => b.select((at + HEX_WIDTH).min(last), m.shift),
                "pageup" | "pagedown" => {
                    let rows = page_lines(&self.scroll, b.bytes.len().div_ceil(HEX_WIDTH));
                    b.move_rows(key == "pageup", rows, m.shift);
                }
                "home" => b.select(row, m.shift),
                "end" => b.select((row + HEX_WIDTH - 1).min(last), m.shift),
                _ => {
                    let text = k.key_char.as_deref().unwrap_or(key);
                    if let Ok(ch) = text.parse::<char>()
                        && let Some(n) = ch.to_digit(16)
                    {
                        b.digit(n as u8);
                    } else {
                        return;
                    }
                }
            }
        } else {
            return;
        }
        self.scroll
            .scroll_to_item(b.at / HEX_WIDTH, ScrollStrategy::Nearest);
        cx.notify();
        cx.stop_propagation();
    }

    fn row(
        &self,
        row: usize,
        ui: UiColors,
        digit: gpui::Pixels,
        height: gpui::Pixels,
        reading: bool,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let start = row * HEX_WIDTH;
        let end = (start + HEX_WIDTH).min(self.bytes().len());
        let byte_width = (digit * 2.65).ceil();
        let mut line = div()
            .id(("hex-row", row))
            .role(gpui::Role::ListItem)
            .aria_position_in_set(row)
            .when(reading, |line| {
                let mut spoken = format!("{start:06X}");
                for byte in &self.bytes()[start..end] {
                    let _ = write!(spoken, " {byte:02X}");
                }
                line.aria_label(spoken)
            })
            .flex()
            .items_center()
            .h(height)
            .px_1()
            .child(
                div()
                    .w(digit * 7.)
                    .flex_none()
                    .text_color(rgb(ui.muted))
                    .child(format!("{start:06X}")),
            );
        for ascii in [false, true] {
            for at in start..end {
                let byte = self.bytes()[at];
                let text = if !ascii {
                    format!("{byte:02X}")
                } else if byte.is_ascii_graphic() || byte == b' ' {
                    char::from(byte).to_string()
                } else {
                    "·".into()
                };
                let active = at == self.buffer.at;
                let id = if ascii { "ascii" } else { "hex" };
                line = line.child(
                    div()
                        .id((id, at))
                        .w(if ascii { digit + px(1.) } else { byte_width })
                        .flex_none()
                        .text_center()
                        .rounded_sm()
                        .cursor_pointer()
                        .when(ascii, |cell| cell.text_color(rgb(ui.muted)))
                        .when(self.buffer.selection().contains(&at), |cell| {
                            cell.bg(rgb(ui.selected)).text_color(rgb(ui.text))
                        })
                        .when(active && !ascii, |cell| {
                            let letter = char::from(byte);
                            let name = match letter.is_ascii_graphic() {
                                true => format!("{byte:02X} · {letter}"),
                                false => format!("{byte:02X}"),
                            };
                            // The arrow keys move this byte, and typing changes it.
                            cell.role(gpui::Role::ListBoxOption)
                                .aria_label(name)
                                .aria_description(format!("{at:06X}"))
                                .aria_selected(true)
                                .aria_active_descendant()
                                .bg(rgb(ui.accent))
                                .text_color(rgb(ui.on_accent))
                        })
                        .when(!active, |cell| cell.hover(move |s| s.bg(rgb(ui.hover))))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |editor, e: &MouseDownEvent, w, cx| {
                                w.prevent_default();
                                w.focus(&editor.focus, cx);
                                editor.buffer.select(at, e.modifiers.shift);
                                cx.notify();
                                cx.stop_propagation();
                            }),
                        )
                        .child(text)
                        .when(active && !ascii, |cell| {
                            cell.relative().child(
                                div()
                                    .absolute()
                                    .bottom_0()
                                    .left(
                                        byte_width / 2.
                                            - if self.buffer.low { px(0.) } else { digit },
                                    )
                                    .w(digit)
                                    .h(px(2.))
                                    .bg(rgb(ui.on_accent)),
                            )
                        }),
                );
            }
            if !ascii {
                line = line.child(
                    div()
                        .flex_none()
                        .w(byte_width * (start + HEX_WIDTH - end) as f32 + digit),
                );
            }
        }
        line
    }
}

impl Render for HexEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = Theme::get(cx).ui();
        let pane = div()
            .id("hex-editor")
            .role(gpui::Role::List)
            .aria_label(tr("Hex"))
            .aria_size_of_set(self.bytes().len().div_ceil(HEX_WIDTH))
            .track_focus(&self.focus)
            .size_full()
            .min_h_0()
            .on_key_down(cx.listener(Self::key));
        if self.bytes().is_empty() {
            return pane.child(note(ui, tr("This file is empty.")));
        }
        let prefs = cx.global::<crate::theme::Preferences>();
        let font = crate::fonts::Face::Editor.font(prefs);
        let size = px(f32::from(prefs.editor_size));
        let height = size + px(6.);
        let system = cx.text_system();
        let digit = system
            .ch_advance(system.resolve_font(&font), size)
            .unwrap_or(size * 0.6);
        pane.font(font)
            .text_size(size)
            .line_height(height)
            .whitespace_nowrap()
            .text_color(rgb(ui.text))
            .tooltip(tip(tr(
                "Type hex digits to overwrite · Shift+arrows to select",
            )))
            .child(
                uniform_list(
                    "hex-rows",
                    self.bytes().len().div_ceil(HEX_WIDTH),
                    cx.processor(move |editor, range: std::ops::Range<usize>, w, cx| {
                        let reading = w.is_a11y_active();
                        range
                            .map(|i| editor.row(i, ui, digit, height, reading, cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.scroll)
                .with_width_from_item(Some(0))
                .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                .size_full(),
            )
            .children(crate::scrollbar::vertical(&self.scroll, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_digits_replace_one_byte_and_undo_together() {
        let mut b = Buffer {
            bytes: vec![0x34, 0x00],
            ..Default::default()
        };
        b.digit(0xa);
        assert_eq!(b.copy(), "A4");
        b.digit(0xb);
        assert_eq!(b.at, 1);
        b.undo();
        assert_eq!(b.copy(), "34");
        b.redo();
        assert_eq!(b.copy(), "AB");
        b.select(1, false);
        b.digit(0xf);
        b.digit(0xf);
        assert_eq!(b.at, 1);
        b.select(0, true);
        assert_eq!(b.copy(), "AB FF");
        b.undo();
        assert_eq!(b.bytes, [0xab, 0x00]);
    }

    #[test]
    fn pages_stay_in_the_column_and_stop_at_both_ends() {
        let mut b = Buffer {
            bytes: vec![0; 10 * HEX_WIDTH + 3],
            ..Default::default()
        };
        b.select(5, false);
        for (up, row, column) in [
            (false, 4, 5),
            (false, 8, 5),
            (false, 10, 2),
            (false, 10, 2),
            (true, 6, 2),
            (true, 2, 2),
            (true, 0, 2),
            (true, 0, 2),
        ] {
            b.move_rows(up, 4, false);
            assert_eq!(b.at, row * HEX_WIDTH + column);
        }
        b.move_rows(false, 4, true);
        assert_eq!(b.selection(), 2..=4 * HEX_WIDTH + 2);
    }

    #[test]
    fn moving_after_one_digit_resets_nibble_and_new_edit_discards_redo() {
        let mut b = Buffer {
            bytes: vec![1, 2],
            ..Default::default()
        };
        b.digit(3);
        b.select(1, false);
        b.digit(4);
        b.undo();
        b.digit(5);
        b.redo();
        assert_eq!(b.bytes, [0x31, 0x52]);
    }
}
