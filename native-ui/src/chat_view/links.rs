//! Links of messages. They are ranges of one flowing text. An area without
//! content above each of them takes the pointer and has the name for a screen
//! reader.
use super::{ChatView, Client, Layout, buttons::Control, buttons::Cursor};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ClickEvent, Context, Div, Edges, Element, ElementId,
    Entity, GlobalElementId, InspectorElementId, LayoutId, MouseButton, Pixels, Role, SharedString,
    Stateful, StyledText, TextLayout, Window, WrappedLineLayout, accesskit::Action, div, point,
    prelude::*, px,
};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
    rc::Rc,
};

/// A text with its links.
pub(super) struct Linked {
    text: StyledText,
    links: Vec<Link>,
}

struct Link {
    /// Its place in this text.
    range: Range<usize>,
    address: SharedString,
    id: ElementId,
    row: usize,
    control: Control,
    /// Whether the keyboard is on it.
    current: bool,
    source: Rc<Layout>,
    client: Entity<Client>,
}

/// The links in a drawn part of a text.
pub(super) fn inside(links: &[Range<usize>], part: &Range<usize>) -> Vec<Range<usize>> {
    let inside = |link: &&Range<usize>| part.start <= link.start && link.end <= part.end;
    links.iter().filter(inside).cloned().collect()
}

/// A link is the same one only with the same address at the same place in the
/// whole text of its row. Its tooltip and a press on it end with it.
fn id(row: usize, start: usize, address: &str) -> ElementId {
    let mut hash = DefaultHasher::new();
    (row, start, address).hash(&mut hash);
    ("link", hash.finish()).into()
}

/// The rows of a line that a range covers, and where in them.
fn covered(line: &WrappedLineLayout, range: &Range<usize>) -> Vec<(usize, Range<Pixels>)> {
    if let Some(spans) = line.bidi_spans(range) {
        return spans;
    }
    let glyphs = &line.unwrapped_layout;
    // An address can wrap into thousands of rows. Look for a place only once.
    let (start, end) = (
        glyphs.x_for_index(range.start),
        glyphs.x_for_index(range.end),
    );
    let wraps = line.wrap_boundaries.iter().map(|at| {
        let glyph = &glyphs.runs[at.run_ix].glyphs[at.glyph_ix];
        (glyph.index, glyph.position.x)
    });
    let (mut from, mut left) = (0, px(0.));
    let mut found = vec![];
    for (row, (to, right)) in wraps.chain([(line.len(), glyphs.width)]).enumerate() {
        if range.start.max(from) < range.end.min(to) {
            let start = if range.start > from { start } else { left };
            let end = if range.end < to { end } else { right };
            found.push((row, start - left..end - left));
        }
        (from, left) = (to, right);
    }
    found
}

/// The parts of the rows that a range of a drawn text covers.
fn areas(text: &TextLayout, range: &Range<usize>) -> Vec<Bounds<Pixels>> {
    let (origin, height) = (text.bounds().origin, text.line_height());
    let (mut top, mut first) = (px(0.), 0);
    let mut found = vec![];
    for line in text.line_layouts() {
        let end = range.end.saturating_sub(first).min(line.len());
        let range = range.start.saturating_sub(first).min(end)..end;
        found.extend(covered(&line, &range).into_iter().map(|(row, span)| {
            let start = point(span.start, top + height * row);
            Bounds::new(origin + start, gpui::size(span.end - span.start, height))
        }));
        top += line.size(height).height;
        first += line.len() + 1;
    }
    found
}

impl ChatView {
    /// `start` is where the text begins in its row.
    pub(super) fn linked(
        &self,
        row: usize,
        start: usize,
        text: StyledText,
        links: &[Range<usize>],
        cx: &Context<Client>,
    ) -> Linked {
        let shown = &self.layout.visible(&self.blocks, row).unwrap().text;
        let links = links.iter().map(|range| {
            let control = Control::of_link(&shown[range.clone()], range.start);
            Link {
                range: range.start - start..range.end - start,
                address: shown[range.clone()].to_owned().into(),
                id: id(row, range.start, &shown[range.clone()]),
                row,
                control,
                current: self.cursor
                    == Some(Cursor {
                        row,
                        control: Some(control),
                    }),
                source: self.layout.clone(),
                client: cx.entity(),
            }
        });
        Linked {
            links: links.collect(),
            text,
        }
    }
}

impl Link {
    /// The area above one row of the link. Only the first one has a name.
    fn area(&self, part: usize, bounds: Bounds<Pixels>, cx: &App) -> Stateful<Div> {
        let (row, control) = (self.row, self.control);
        let id = self.id.clone();
        let area = match part {
            0 => div().id(id),
            _ => div().id((id, part.to_string())),
        };
        let (client, source) = (self.client.clone(), self.source.clone());
        let area = area
            .w(bounds.size.width)
            .h(bounds.size.height)
            .on_mouse_down(MouseButton::Right, move |e, w, cx| {
                client.update(cx, |client, cx| {
                    client.link_menu(&source, row, control, e.position, w, cx);
                });
            });
        let opens = matches!(control, Control::Open(_));
        let (client, source) = (self.client.clone(), self.source.clone());
        let area = area.when(opens, |s| {
            s.cursor_pointer()
                .tooltip(crate::tabs::tip(self.address.clone()))
                .on_click(move |event, w, cx| {
                    let dragged = matches!(event, ClickEvent::Mouse(e) if
                        (e.down.position.x - e.up.position.x).abs() > px(3.) ||
                        (e.down.position.y - e.up.position.y).abs() > px(3.));
                    // Shift+click extends the selection.
                    if !dragged && !event.modifiers().shift && event.click_count() == 1 {
                        client.update(cx, |client, cx| {
                            client.press_control(&source, row, control, w, cx);
                        });
                    }
                })
        });
        let area = match part {
            0 if opens => area.role(Role::Link).aria_label(self.address.clone()),
            0 => {
                let (client, source) = (self.client.clone(), self.source.clone());
                let area = area.role(Role::Button);
                let area = area.aria_label(crate::i18n::tr("Copy link"));
                area.on_a11y_action(Action::Click, move |_, w, cx| {
                    client.update(cx, |client, cx| {
                        client.press_control(&source, row, control, w, cx);
                    });
                })
            }
            _ => area,
        };
        if !self.current {
            return area;
        }
        let area = crate::button::ring(area, cx);
        if part > 0 {
            return area;
        }
        let spot = self.client.read(cx).conversation.spot.clone();
        area.aria_active_descendant()
            .child(super::buttons::probe(spot))
    }
}

impl Element for Linked {
    type RequestLayoutState = ();
    type PrepaintState = Vec<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        w: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        self.text.request_layout(id, inspector, w, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        self.text.prepaint(id, inspector, bounds, state, w, cx);
        let mut drawn = vec![];
        for link in &self.links {
            let parts = areas(self.text.layout(), &link.range);
            for (part, bounds) in parts.into_iter().enumerate() {
                // The ring leaves the first and the last letter free.
                let room = if link.current { px(3.) } else { px(0.) };
                let bounds = bounds.extend(Edges {
                    left: room,
                    right: room,
                    ..Edges::default()
                });
                let mut area = link.area(part, bounds, cx).into_any();
                let size = bounds.size.map(AvailableSpace::Definite);
                area.prepaint_as_root(bounds.origin, size, w, cx);
                drawn.push(area);
            }
        }
        drawn
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut (),
        drawn: &mut Vec<AnyElement>,
        w: &mut Window,
        cx: &mut App,
    ) {
        // The ring is below the letters.
        for area in drawn {
            area.paint(w, cx);
        }
        self.text
            .paint(id, inspector, bounds, state, &mut (), w, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::text::tests::system;
    use gpui::TextRun;

    fn lay_out(text: &str, width: f32) -> gpui::WrappedLine {
        let run = TextRun {
            len: text.len(),
            font: crate::fonts::Face::Interface.font(&Default::default()),
            ..Default::default()
        };
        let text = text.to_owned().into();
        let lines = system().shape_text(text, px(14.), &[run], Some(px(width)), None);
        lines.unwrap().remove(0)
    }

    #[test]
    fn a_link_covers_its_letters_in_each_row() {
        let line = lay_out(&"some words of a text ".repeat(6), 150.);
        let glyphs = &line.unwrapped_layout;
        let whole = covered(&line, &(0..line.len()));
        assert_eq!(whole.len(), line.wrap_boundaries.len() + 1);
        for range in [0..3, 5..90, 40..line.len()] {
            let parts = covered(&line, &range);
            assert!(parts.windows(2).all(|pair| pair[0].0 + 1 == pair[1].0));
            let width: f32 = parts.iter().map(|(_, x)| f32::from(x.end - x.start)).sum();
            let wanted = glyphs.x_for_index(range.end) - glyphs.x_for_index(range.start);
            assert!((width - f32::from(wanted)).abs() < 0.1, "{range:?}");
        }
    }

    #[test]
    fn a_very_long_address_is_placed_in_one_pass() {
        let line = lay_out(
            &format!("https://example.test/{}", "a".repeat(60_000)),
            100.,
        );
        assert!(line.wrap_boundaries.len() > 1000);
        let start = std::time::Instant::now();
        assert!(covered(&line, &(0..line.len())).len() > 1000);
        assert!(start.elapsed().as_millis() < 500, "{:?}", start.elapsed());
    }

    #[test]
    fn a_link_is_its_place_and_its_address() {
        let address = "https://example.com";
        assert_eq!(id(3, 4, address), id(3, 4, address));
        for other in [
            id(3, 24, address),
            id(4, 4, address),
            id(3, 4, "https://example.com.other.test"),
        ] {
            assert_ne!(other, id(3, 4, address));
        }
    }

    #[test]
    fn a_part_has_only_its_own_links() {
        let links = [2..9, 12..20];
        assert!(inside(&links, &(0..2)).is_empty());
        assert_eq!(inside(&links, &(2..11)), links[..1]);
        assert_eq!(inside(&links, &(2..20)), links);
    }
}
