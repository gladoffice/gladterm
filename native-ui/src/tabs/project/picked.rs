//! Text that the user selects with the mouse on a conversation page.
use super::conversation::Conversation;
use crate::tabs::search_window::{SearchWindow, Section};
use gpui::{
    Context, InteractiveElement, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point,
    TextLayout, px,
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// A selection stays in the part of the page where it began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Area {
    /// The title and the facts below it. Each is an item with one part.
    Session,
    /// Each message is an item with its author, time and text.
    Messages,
}

/// An item and one of its parts.
pub(super) type Part = (usize, usize);

#[derive(Debug)]
pub(super) struct Picked {
    pub area: Area,
    anchor: (Part, usize),
    head: (Part, usize),
    /// The mouse button is still down.
    dragging: bool,
}

impl Picked {
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// The items that the selection touches.
    pub fn items(&self) -> std::ops::RangeInclusive<usize> {
        let (start, end) = (self.anchor.min(self.head), self.anchor.max(self.head));
        start.0.0..=end.0.0
    }

    /// The selected bytes of a part with this text.
    pub fn within(&self, part: Part, text: &str) -> Range<usize> {
        let local = |(at, byte): (Part, usize)| match at.cmp(&part) {
            std::cmp::Ordering::Less => 0,
            std::cmp::Ordering::Equal => text.floor_char_boundary(byte),
            std::cmp::Ordering::Greater => text.len(),
        };
        local(self.anchor.min(self.head))..local(self.anchor.max(self.head))
    }

    /// The selected text of these parts in order.
    pub fn text<'a>(&self, parts: impl IntoIterator<Item = (Part, &'a str)>) -> String {
        let mut text = String::new();
        let mut last = None;
        for (part, whole) in parts {
            let chosen = &whole[self.within(part, whole)];
            if chosen.is_empty() {
                continue;
            }
            text.push_str(match last {
                None => "",
                Some((item, _)) if item != part.0 && self.area == Area::Messages => "\n\n",
                // The time stands beside the author.
                Some((item, 0)) if item == part.0 && part.1 == 1 => " ",
                Some(_) => "\n",
            });
            text.push_str(chosen);
            last = Some(part);
        }
        text
    }

    /// Older messages came before the first one.
    pub fn shift(&mut self, count: usize) {
        if self.area == Area::Messages {
            self.anchor.0.0 += count;
            self.head.0.0 += count;
        }
    }
}

/// The word, or the space between words, around this byte.
fn word(text: &str, at: usize) -> Range<usize> {
    let words = text.split_word_bound_indices();
    let mut found = words.map(|(start, word)| start..start + word.len());
    found.rfind(|word| word.start <= at).unwrap_or_default()
}

fn page(search: &mut SearchWindow) -> Option<&mut Conversation> {
    match &mut search.section {
        Section::Project(project) => project.detail.as_mut(),
        _ => None,
    }
}

/// Let the mouse select text in these parts of the element.
pub(super) fn selectable<E: InteractiveElement>(
    element: E,
    area: Area,
    parts: Vec<(Part, TextLayout)>,
    cx: &Context<SearchWindow>,
) -> E {
    // The empty margin around a text selects up to its nearest letter.
    let hit = move |p: Point<Pixels>, clicks: usize| {
        let (part, layout) = parts.iter().min_by_key(|(_, layout)| {
            let b = layout.bounds();
            let dy = (b.top() - p.y).max(p.y - b.bottom()).max(px(0.));
            let dx = (b.left() - p.x).max(p.x - b.right()).max(px(0.));
            (dy, dx)
        })?;
        Some((*part, crate::platform::text::clicked(layout, p, clicks)))
    };
    let drag = hit.clone();
    element
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |search, e: &MouseDownEvent, w, cx| {
                // These keys select whole messages. A button prevents the default.
                if w.default_prevented() || e.modifiers.shift || e.modifiers.secondary(cx) {
                    return;
                }
                let Some(page) = page(search) else { return };
                let Some((part, at)) = hit(e.position, e.click_count) else {
                    return;
                };
                let range = match e.click_count {
                    1 => at..at,
                    n => page.part(area, part).map_or(at..at, |text| match n {
                        2 => word(&text, at),
                        _ => 0..text.len(),
                    }),
                };
                page.pick(Picked {
                    area,
                    anchor: (part, range.start),
                    head: (part, range.end),
                    dragging: e.click_count == 1,
                });
                cx.notify();
            }),
        )
        .on_mouse_move(cx.listener(move |search, e: &MouseMoveEvent, _, cx| {
            let Some(page) = page(search) else { return };
            let Some(picked) = &mut page.picked else {
                return;
            };
            picked.dragging &= e.dragging() && !cx.has_active_drag();
            if picked.dragging
                && picked.area == area
                && let Some(head) = drag(e.position, 1)
                && picked.head != head
            {
                picked.head = head;
                if !picked.is_empty() {
                    // Copy takes what is highlighted, the text or whole messages.
                    page.marked.clear();
                }
                cx.notify();
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|search, _, _, _| {
                if let Some(picked) = page(search).and_then(|page| page.picked.as_mut()) {
                    picked.dragging = false;
                }
            }),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picked(area: Area, anchor: (Part, usize), head: (Part, usize)) -> Picked {
        Picked {
            area,
            anchor,
            head,
            dragging: false,
        }
    }

    #[test]
    fn selected_text_keeps_its_lines_and_can_run_backwards() {
        let parts = [
            ((0, 0), "User"),
            ((0, 1), "2026-12-24 21:37:53"),
            ((0, 2), "第一行\nsecond line"),
            ((1, 0), "Codex"),
            ((1, 2), "a reply"),
        ];
        let one = picked(
            Area::Messages,
            ((0, 2), "第一行\nsecond".len()),
            ((0, 2), 3),
        );
        assert_eq!(one.text(parts), "一行\nsecond");
        let all = picked(Area::Messages, ((0, 0), 0), ((1, 2), 7));
        let expected = "User 2026-12-24 21:37:53\n第一行\nsecond line\n\nCodex\na reply";
        assert_eq!(all.text(parts), expected);
        // Ending before the first letter of the next message adds nothing.
        let end = picked(Area::Messages, ((0, 2), 0), ((1, 0), 0));
        assert_eq!(end.text(parts), "第一行\nsecond line");
        assert_eq!(end.items(), 0..=1);
        let facts = [((0, 0), "Title"), ((1, 0), "/work"), ((4, 0), "main")];
        let some = picked(Area::Session, ((0, 0), 2), ((4, 0), 4));
        assert_eq!(some.text(facts), "tle\n/work\nmain");
    }

    #[test]
    fn a_double_click_selects_the_word_below_it() {
        let text = "run cargo_build now";
        assert_eq!(&text[word(text, 6)], "cargo_build");
        assert_eq!(&text[word(text, 0)], "run");
        assert_eq!(&text[word(text, text.len())], "now");
        assert_eq!(word("", 0), 0..0);
    }
}
