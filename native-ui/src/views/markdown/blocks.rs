//! Draw one row of the document with the quotes and lists around it.
use super::{
    Block, Preview, animation,
    assets::{Key, State, thousandths},
    flow::{Flow, Look, Object, Paint, Position},
    parse::{Alert, Align, Atom, Code, Frame, FrameKind, Inline, Marker, Row, Table},
};
use crate::speech::Spoken;
use crate::{
    fonts::Face,
    i18n::tr,
    theme::{Color, Preferences, UiColors},
};
use gpui::{
    AnyElement, ClipboardItem, Context, Div, FontWeight, Hsla, Pixels, Rgba, ScrollHandle,
    SharedString, WeakEntity, Window, canvas, div, fill, point, prelude::*, px, rgb, size,
};
use std::{ops::Range, rc::Rc, sync::Arc};

/// The widest column of text, in units of its size.
const COLUMN: f32 = 54.;
const HEADINGS: [f32; 6] = [2., 1.5, 1.25, 1., 0.875, 0.85];
/// The bottom border belongs to the row, so rows meet without a gap.
const CELL: f32 = 0.8;

impl Block {
    pub(super) fn cell(&self, index: usize) -> Option<&Inline> {
        match self {
            Self::Heading(_, inline, _) | Self::Paragraph(inline, _) | Self::Summary(inline, _) => {
                (index == 0).then_some(inline)
            }
            Self::Table(table, row) => table.rows[*row].get(index),
            _ => None,
        }
    }

    pub(super) fn text(&self, index: usize) -> Option<&str> {
        match self {
            Self::Code(code, lines) => Some(code.part(lines)),
            _ => self.cell(index).map(|inline| inline.text.as_str()),
        }
    }

    pub(super) fn cells(&self) -> impl Iterator<Item = (usize, Range<usize>)> {
        (0..)
            .map_while(|index| Some((index, 0..self.text(index)?.len())))
            .take(match self {
                Self::Table(table, _) => table.align.len(),
                _ => 1,
            })
    }

    pub(super) fn copy(&self, index: usize, range: Range<usize>) -> String {
        match self.cell(index) {
            Some(inline) => inline.copy(range),
            None => self.text(index).map_or("", |text| &text[range]).to_owned(),
        }
    }

    pub(super) fn same_block(&self, next: &Self) -> bool {
        match (self, next) {
            (Self::Code(a, _), Self::Code(b, _)) => Arc::ptr_eq(a, b),
            (Self::Table(a, _), Self::Table(b, _)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Alert {
    fn color(self, light: bool) -> u32 {
        match (self, light) {
            (Self::Note, true) => 0x0969da,
            (Self::Note, false) => 0x4493f8,
            (Self::Tip, true) => 0x1a7f37,
            (Self::Tip, false) => 0x3fb950,
            (Self::Important, true) => 0x8250df,
            (Self::Important, false) => 0xab7df8,
            (Self::Warning, true) => 0x9a6700,
            (Self::Warning, false) => 0xd29922,
            (Self::Caution, true) => 0xcf222e,
            (Self::Caution, false) => 0xf85149,
        }
    }

    fn icon(self) -> Div {
        match self {
            Self::Note => crate::icon!("info", 16.),
            Self::Tip => crate::icon!("lightbulb", 16.),
            Self::Important => crate::icon!("message-square-exclamation-point", 16.),
            Self::Warning => crate::icon!("triangle-exclamation-point", 16.),
            Self::Caution => crate::icon!("octagon-exclamation-point", 16.),
        }
    }

    fn title(self) -> &'static str {
        tr(match self {
            Self::Note => "Note",
            Self::Tip => "Tip",
            Self::Important => "Important",
            Self::Warning => "Warning",
            Self::Caution => "Caution",
        })
    }
}

/// Colors and sizes that all rows share.
struct Page {
    ui: UiColors,
    light: bool,
    size: Pixels,
    look: Look,
    /// The space for the content of this row.
    width: Pixels,
    /// The task that a click can check.
    task: Option<Task>,
}

#[derive(Clone)]
struct Task {
    row: usize,
    text: SharedString,
    focus: gpui::FocusHandle,
    preview: WeakEntity<Preview>,
}

fn mix(a: u32, b: u32, amount: f32) -> Rgba {
    let (a, b) = (rgb(a), rgb(b));
    let blend = |a: f32, b: f32| a + (b - a) * amount;
    Rgba {
        r: blend(a.r, b.r),
        g: blend(a.g, b.g),
        b: blend(a.b, b.b),
        a: 1.,
    }
}

impl Preview {
    fn page(&self, index: usize, row: &Row, cx: &Context<Self>) -> Page {
        let prefs = cx.global::<Preferences>();
        let ui = prefs.colors().ui();
        let light = Color(ui.field).is_light();
        let size = crate::theme::pane_text(cx) + px(1.);
        let size = if row.small { size * 0.9 } else { size };
        let muted = row
            .frames
            .iter()
            .any(|frame| frame.kind == FrameKind::Quote);
        let color = if muted || row.small {
            ui.muted
        } else {
            ui.text
        };
        let look = Look {
            font: Face::Interface.font(prefs),
            mono: Face::Editor.font(prefs),
            size,
            line: (size * 1.55).round(),
            color: rgb(color).into(),
            link: rgb(ui.link).into(),
            code: mix(ui.field, ui.text, 0.1).into(),
            border: mix(ui.field, ui.text, 0.25).into(),
            mark: Hsla::from(rgb(0xd4a72c)).opacity(0.4),
            selection: Hsla::from(rgb(ui.accent)).opacity(0.3),
        };
        let indent: Pixels = row.frames.iter().map(|frame| indent(frame, size)).sum();
        let column = (self.width - self.margin(size) * 2.).min(size * COLUMN);
        let is_task = |frame: &Frame| matches!(frame.kind, FrameKind::Item(Some(Marker::Task(..))));
        let task = row.frames.iter().any(is_task);
        Page {
            task: (task && self.editable).then(|| {
                let length = row.kind.text(0).map_or(0, str::len);
                let mut text = row.kind.copy(0, 0..length);
                if text.trim().is_empty() {
                    text = tr("Tasks").to_owned();
                }
                Task {
                    row: index,
                    text: text.into(),
                    focus: self.focus.clone(),
                    preview: cx.weak_entity(),
                }
            }),
            ui,
            light,
            size,
            look,
            width: (column - indent).max(size * 6.),
        }
    }

    fn margin(&self, size: Pixels) -> Pixels {
        if self.width < size * 36. {
            size
        } else {
            size * 2.
        }
    }

    pub(super) fn row(
        &mut self,
        item: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Drawing needs both the document and the caches beside it.
        let Some(document) = self.document.take() else {
            return div().into_any_element();
        };
        self.rendered = if self.rendered.is_empty() {
            item..item + 1
        } else {
            self.rendered.start.min(item)..self.rendered.end.max(item + 1)
        };
        let index = self.visible[item];
        let row = &document.rows[index];
        let page = self.page(index, row, cx);
        let content = self.block(index, row, &page, w, cx);
        let content = div().w_full().min_w_0().child(content);
        let (shared, own) = row.frames.split_at(row.shared.min(row.frames.len()));
        let content = own
            .iter()
            .rev()
            .fold(content, |inner, frame| page.frame(frame, inner));
        // Bars of quotes that continue also cross the gap between the rows.
        let base = page.size / if row.small { 0.9 } else { 1. };
        let content = shared.iter().rev().fold(
            div().w_full().min_w_0().pt(base * row.gap).child(content),
            |inner, frame| page.frame(frame, inner),
        );
        let margin = self.margin(page.size);
        let last = item + 1 == self.visible.len();
        self.document = Some(document);
        div()
            .w_full()
            .flex()
            .justify_center()
            .px(margin)
            .when(item == 0, |d| d.pt(base * 1.6))
            .when(last, |d| d.pb(base * 4.))
            .child(content.max_w(base * COLUMN))
            .into_any_element()
    }

    fn block(
        &mut self,
        index: usize,
        row: &Row,
        page: &Page,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match &row.kind {
            Block::Heading(level, inline, align) => {
                let scale = HEADINGS[usize::from(*level).clamp(1, 6) - 1];
                let mut look = page.look.clone();
                look.size = (page.size * scale).round();
                look.line = (look.size * 1.3).round();
                look.font.weight = FontWeight::SEMIBOLD;
                if *level == 6 {
                    look.color = rgb(page.ui.muted).into();
                }
                let text = self.inline(index, 0, inline, look, page.width, w, cx);
                div()
                    .when(*level < 3, |d| {
                        d.pb(page.size * 0.3)
                            .border_b_1()
                            .border_color(rgb(page.ui.border))
                    })
                    .child(text.align(*align).heading(*level))
                    .into_any_element()
            }
            Block::Paragraph(inline, align) => self
                .inline(index, 0, inline, page.look.clone(), page.width, w, cx)
                .align(*align)
                .into_any_element(),
            Block::Rule => div()
                .h(px(if row.small { 1. } else { 3. }))
                .rounded_sm()
                .bg(rgb(page.ui.border))
                .into_any_element(),
            Block::AlertTitle(alert) => div()
                .flex()
                .items_center()
                .gap(page.size * 0.5)
                .text_size(page.size)
                .line_height(page.look.line)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(alert.color(page.light)))
                .child(alert.icon())
                .child(alert.title())
                .into_any_element(),
            Block::Summary(inline, id) => {
                let id = *id;
                let open = self.open[id];
                let text = self.inline(
                    index,
                    0,
                    inline,
                    page.look.clone(),
                    page.width - px(22.),
                    w,
                    cx,
                );
                div()
                    .flex()
                    .gap(px(6.))
                    .child(
                        crate::button::out_of_reach(|| {
                            crate::button::button(("details", id), tr("Details"))
                        })
                        .aria_expanded(open)
                        .flex_none()
                        .size(px(16.))
                        .h(page.look.line)
                        .flex()
                        .items_center()
                        .child(super::super::chevron(open, page.ui.muted))
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle(id, cx))),
                    )
                    .child(
                        div()
                            .id(("summary", id))
                            .flex_1()
                            .min_w_0()
                            .child(text)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                // A click on a link or a selection is not for the arrow.
                                if this.selected().is_none() && this.hovered.is_none() {
                                    this.toggle(id, cx);
                                }
                            })),
                    )
                    .into_any_element()
            }
            Block::Code(code, lines) => self.code_block(index, code, lines, page, w, cx),
            Block::Table(table, line) => self.table_row(index, table, *line, page, w, cx),
            Block::Math(source) => {
                let key = Key::Formula {
                    source: source.clone(),
                    display: true,
                    color: color(page.look.color),
                    size: thousandths(f32::from(page.size) * 1.21),
                    scale: thousandths(w.scale_factor()),
                };
                div()
                    .id(("figure", index))
                    .w_full()
                    .spoken(source.to_string())
                    .child(self.drawing(key, source, tr("Cannot show this formula."), page))
                    .into_any_element()
            }
            Block::Diagram(source) => {
                let key = Key::Diagram {
                    source: source.clone(),
                    dark: !page.light,
                    scale: thousandths(w.scale_factor()),
                };
                div()
                    .id(("figure", index))
                    .w_full()
                    .spoken(source.to_string())
                    .child(self.drawing(key, source, tr("Cannot draw this diagram."), page))
                    .into_any_element()
            }
        }
    }

    fn drawing(&mut self, key: Key, source: &str, problem: &str, page: &Page) -> AnyElement {
        match self.assets.get(key) {
            State::Ready(drawing) => {
                let width = px(drawing.width).min(page.width);
                let height = px(drawing.height) * (width / px(drawing.width));
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(
                        gpui::img(drawing.image.clone())
                            .flex_none()
                            .w(width)
                            .h(height),
                    )
                    .into_any_element()
            }
            State::Pending => {
                // Close to the final height, so the text below moves little.
                let lines = source.lines().count().clamp(2, 12) as f32;
                div().h(page.look.line * lines).w_full().into_any_element()
            }
            State::Failed(error) => {
                let mut error = error.lines().next().unwrap_or("").to_owned();
                if let Some((end, _)) = error.char_indices().nth(300) {
                    error.truncate(end);
                }
                div()
                    .w_full()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(page.ui.border))
                    .overflow_hidden()
                    .child(
                        div()
                            .px(page.size)
                            .py(page.size * 0.6)
                            .font(page.look.mono.clone())
                            .text_size(page.size * 0.88)
                            .line_height(page.look.line)
                            .whitespace_normal()
                            .child(source.trim_end().to_owned()),
                    )
                    .child(
                        div()
                            .px(page.size)
                            .py(page.size * 0.4)
                            .border_t_1()
                            .border_color(rgb(page.ui.border))
                            .text_size(page.size * 0.88)
                            .line_height(page.look.line)
                            .text_color(rgb(page.ui.error))
                            .whitespace_normal()
                            .child(format!("{problem} {error}")),
                    )
                    .into_any_element()
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn inline(
        &mut self,
        row: usize,
        cell: usize,
        inline: &Inline,
        look: Look,
        width: Pixels,
        w: &Window,
        cx: &Context<Self>,
    ) -> Flow {
        let light = cx.global::<Preferences>().colors().ui().field;
        let light = Color(light).is_light();
        let objects = inline
            .atoms
            .iter()
            .map(|atom| self.object(atom, &look, width, light, w, cx))
            .collect();
        let start = Position {
            row,
            cell,
            offset: 0,
        };
        Flow::inline(inline, objects, look, &self.geometry).at(start, self.selected())
    }

    fn object(
        &mut self,
        atom: &Atom,
        look: &Look,
        width: Pixels,
        light: bool,
        w: &Window,
        cx: &Context<Self>,
    ) -> Object {
        let label = |text: String, color| {
            let shown = text.chars().count() as f32;
            Object {
                size: size(look.size * (shown * 0.56 + 0.2), look.line * 0.8),
                descent: look.size * 0.3,
                percent: None,
                paint: Paint::Label(text.into(), color),
            }
        };
        let faint = look.color.opacity(0.6);
        let icon = |name, data| Object {
            size: size(look.size, look.size),
            descent: look.size * 0.16,
            percent: None,
            paint: Paint::Icon(name, data, look.link),
        };
        match atom {
            Atom::Math(source) => {
                let key = Key::Formula {
                    source: source.clone(),
                    display: false,
                    color: color(look.color),
                    size: thousandths(f32::from(look.size) * 1.21),
                    scale: thousandths(w.scale_factor()),
                };
                match self.assets.get(key) {
                    State::Ready(drawing) => Object {
                        size: size(px(drawing.width), px(drawing.height)),
                        descent: px(drawing.descent),
                        percent: None,
                        paint: Paint::Image(drawing.image.clone(), 0),
                    },
                    State::Pending => label(source.to_string(), gpui::transparent_black()),
                    State::Failed(_) => label(format!("${source}$"), look.color),
                }
            }
            Atom::Picture(picture) => {
                let path = match &picture.dark {
                    Some(dark) if !light => dark,
                    _ => &picture.path,
                };
                let wanted = picture.width.and_then(|width| width.pixels());
                let high = picture.height.and_then(|height| height.pixels());
                let key = Key::Picture {
                    path: self.resolve(path.split(['?', '#']).next().unwrap_or("")),
                    width: wanted.map(|width| thousandths(width.into())),
                    limit: thousandths(f32::from(look.size) * COLUMN),
                    scale: thousandths(w.scale_factor()),
                };
                match self.assets.get(key.clone()) {
                    State::Ready(drawing) => {
                        let (frame, next) =
                            self.assets.animate(&key, &drawing, animation::plays(w, cx));
                        if let Some(next) = next {
                            let wake = self.wake.get().map_or(next, |wake| wake.min(next));
                            self.wake.set(Some(wake));
                        }
                        let ratio = drawing.height / drawing.width;
                        let natural = px(drawing.width);
                        let (wide, high) = match (wanted, high) {
                            (Some(wide), Some(high)) => (wide, high),
                            (Some(wide), None) => (wide, wide * ratio),
                            (None, Some(high)) => (high / ratio, high),
                            (None, None) => (natural, natural * ratio),
                        };
                        Object {
                            size: size(wide, high),
                            descent: px(0.),
                            percent: picture.width.and_then(|width| width.percent()),
                            paint: Paint::Image(drawing.image.clone(), frame),
                        }
                    }
                    State::Pending => {
                        let mut object = label(String::new(), faint);
                        // Reserve the final place if the document names its size.
                        object.size = size(
                            wanted.unwrap_or(look.size).min(width),
                            high.unwrap_or(look.line * 0.8),
                        );
                        object
                    }
                    State::Failed(_) => {
                        let name = path.rsplit('/').next().unwrap_or(path);
                        let alt = if picture.alt.trim().is_empty() {
                            name
                        } else {
                            &picture.alt
                        };
                        label(alt.to_owned(), faint)
                    }
                }
            }
            Atom::Remote => icon(
                "image",
                include_bytes!("../../../../assets/lucide/image.svg"),
            ),
            Atom::Back => icon(
                "corner-left-up",
                include_bytes!("../../../../assets/lucide/corner-left-up.svg"),
            ),
        }
    }

    fn sideways(&mut self, key: u64) -> ScrollHandle {
        self.sideways.entry(key).or_default().clone()
    }

    fn code_block(
        &mut self,
        index: usize,
        code: &Arc<Code>,
        lines: &Range<usize>,
        page: &Page,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.color(code, cx);
        let colors = self.colors.get(&code.key()).cloned().unwrap_or_default();
        let theme = cx.global::<Preferences>().code();
        let light = theme.background.is_light();
        let mut look = page.look.clone();
        look.font = look.mono.clone();
        look.size = (page.size * 0.9).round();
        look.line = (look.size * 1.5).round();
        look.color = rgb(theme.foreground.0).into();
        let part = code.part(lines);
        let start = code.lines[lines.start].start;
        let end = start + part.len();
        let first = colors.partition_point(|(range, _)| range.end <= start);
        let spans = colors[first..]
            .iter()
            .take_while(|(range, _)| range.start < end)
            .map(|(range, ink)| {
                (
                    range.start.max(start) - start..range.end.min(end) - start,
                    theme.syntax.paint(*ink, light),
                )
            });
        let position = Position {
            row: index,
            ..Position::default()
        };
        let text =
            Flow::code(part, spans, look.clone(), &self.geometry).at(position, self.selected());
        // All parts of a long block scroll sideways together.
        let widest = &code.text[code.lines[code.widest].clone()];
        let widest = Flow::code(widest, std::iter::empty(), look, &self.geometry)
            .natural(w)
            .1;
        let top = lines.start == 0;
        let bottom = lines.end == code.lines.len();
        let pad = page.size;
        let handle = self.sideways(code.key());
        let overflowing = widest + pad * 2. > page.width;
        let copied = self.copied == Some(code.key());
        let source = code.clone();
        div()
            .relative()
            .w_full()
            .overflow_hidden()
            .bg(rgb(theme.background.0))
            .border_x_1()
            .border_color(rgb(page.ui.border))
            .when(top, |d| d.rounded_t_md().border_t_1())
            .when(bottom, |d| d.rounded_b_md().border_b_1())
            .child(
                div()
                    .id(("code", index))
                    .w_full()
                    .when(overflowing, |d| {
                        d.overflow_x_scroll()
                            .restrict_scroll_to_axis()
                            .track_scroll(&handle)
                    })
                    .child(
                        div()
                            .min_w(widest + pad * 2.)
                            .px(pad)
                            .when(top, |d| d.pt(pad * 0.8))
                            .when(bottom, |d| d.pb(pad * 0.8))
                            .child(text),
                    ),
            )
            .when(bottom && overflowing, |d| d.child(thumb(handle, page.ui)))
            .when(top, |d| {
                d.child(
                    super::super::browser::tool(
                        if copied { "Copied" } else { "Copy" },
                        if copied {
                            crate::icon!("check", 14.)
                        } else {
                            crate::icon!("copy", 14.)
                        },
                        page.ui,
                    )
                    .absolute()
                    .top(px(5.))
                    .right(px(5.))
                    .bg(rgb(theme.background.0))
                    .text_color(rgb(page.ui.muted))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(source.text.clone()));
                        this.copied = Some(source.key());
                        cx.notify();
                    })),
                )
            })
            .into_any_element()
    }

    /// Measure only the cells that decide how wide each column is.
    fn columns(
        &mut self,
        table: &Table,
        page: &Page,
        w: &Window,
        cx: &Context<Self>,
    ) -> Rc<Vec<Pixels>> {
        // Tables inside of lists have less space.
        let key = table.key() ^ u64::from(f32::from(page.width).to_bits());
        if let Some(columns) = self.columns.get(&key) {
            return columns.clone();
        }
        let padding = page.size * CELL * 2. + px(1.);
        let mut sizes = Vec::with_capacity(table.align.len());
        for (column, rows) in table.decisive.iter().enumerate() {
            let mut least = px(0.);
            let mut most = px(0.);
            for row in rows {
                let Some(inline) = table.rows[*row].get(column) else {
                    continue;
                };
                let mut look = page.look.clone();
                if *row == 0 && table.header {
                    look.font.weight = FontWeight::SEMIBOLD;
                }
                let flow = self.inline(0, 0, inline, look, page.width, w, cx);
                let (word, line) = flow.natural(w);
                least = least.max(word);
                most = most.max(line);
            }
            sizes.push((least + padding, most + padding));
        }
        let least: Pixels = sizes.iter().map(|s| s.0).sum();
        let most: Pixels = sizes.iter().map(|s| s.1).sum();
        let spare = ((page.width - least - px(1.)) / (most - least).max(px(1.))).clamp(0., 1.);
        let columns: Vec<_> = sizes
            .iter()
            .map(|(least, most)| (*least + (*most - *least) * spare).floor().max(px(24.)))
            .collect();
        let columns = Rc::new(columns);
        self.columns.insert(key, columns.clone());
        columns
    }

    fn table_row(
        &mut self,
        index: usize,
        table: &Arc<Table>,
        line: usize,
        page: &Page,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let columns = self.columns(table, page, w, cx);
        let total = columns.iter().copied().sum::<Pixels>() + px(1.);
        let header = line == 0 && table.header;
        let border: Hsla = rgb(page.ui.border).into();
        let striped = line.is_multiple_of(2) != table.header && line > 0;
        let empty = Inline::default();
        let cells: Vec<_> = (0..columns.len())
            .map(|column| {
                // The last cells of an HTML row can be missing.
                let inline = table.rows[line].get(column).unwrap_or(&empty);
                let mut look = page.look.clone();
                if header {
                    look.font.weight = FontWeight::SEMIBOLD;
                }
                let align = match table.align[column] {
                    Align::Start if header => Align::Center,
                    align => align,
                };
                div()
                    .flex_none()
                    .w(columns[column])
                    .px(page.size * CELL)
                    .py(page.size * 0.4)
                    .border_r_1()
                    .border_color(border)
                    .child(
                        self.inline(index, column, inline, look, page.width, w, cx)
                            .align(align),
                    )
            })
            .collect();
        let overflowing = total > page.width;
        let handle = self.sideways(table.key());
        div()
            .w_full()
            .child(
                div()
                    .id(("table", index))
                    .w_full()
                    .when(overflowing, |d| {
                        d.overflow_x_scroll()
                            .restrict_scroll_to_axis()
                            .track_scroll(&handle)
                    })
                    .child(
                        div()
                            .flex()
                            .w(total)
                            .border_l_1()
                            .border_b_1()
                            .when(line == 0, |d| d.border_t_1())
                            .border_color(border)
                            .when(striped, |d| d.bg(mix(page.ui.field, page.ui.text, 0.035)))
                            .children(cells),
                    ),
            )
            .when(overflowing && line + 1 == table.rows.len(), |d| {
                d.child(div().h(px(6.)).relative().child(thumb(handle, page.ui)))
            })
            .into_any_element()
    }
}

/// Show how far wide content continues to the side.
fn thumb(handle: ScrollHandle, ui: UiColors) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), w, _| {
            let hidden = handle.max_offset().x;
            if hidden <= px(0.) {
                return;
            }
            let all = bounds.size.width + hidden;
            let width = bounds.size.width * (bounds.size.width / all);
            let left = bounds.size.width * (-handle.offset().x / all);
            let area = gpui::Bounds::new(
                bounds.origin + point(left, px(0.)),
                size(width, bounds.size.height),
            );
            w.paint_quad(fill(area, Hsla::from(rgb(ui.muted)).opacity(0.5)).corner_radii(px(2.)));
        },
    )
    .absolute()
    .bottom(px(1.))
    .left(px(2.))
    .right(px(2.))
    .h(px(4.))
}

fn indent(frame: &Frame, size: Pixels) -> Pixels {
    match frame.kind {
        FrameKind::Item(_) => size * 2.,
        _ => size + px(4.),
    }
}

fn color(color: Hsla) -> u32 {
    let color = Rgba::from(color);
    let channel = |value: f32| (value * 255.).round() as u32;
    channel(color.r) << 16 | channel(color.g) << 8 | channel(color.b)
}

impl Page {
    fn frame(&self, frame: &Frame, inner: Div) -> Div {
        let bar = |color: Rgba| {
            div()
                .w_full()
                .min_w_0()
                .border_l(px(4.))
                .border_color(color)
                .pl(self.size)
        };
        match frame.kind {
            FrameKind::Quote => bar(rgb(self.ui.border)).child(inner),
            FrameKind::Alert(alert) => bar(rgb(alert.color(self.light))).child(inner),
            FrameKind::Item(marker) => div()
                .relative()
                .w_full()
                .min_w_0()
                .pl(self.size * 2.)
                .when_some(marker, |d, marker| {
                    d.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .w(self.size * 1.6)
                            .h(self.look.line)
                            .flex()
                            .items_center()
                            .justify_end()
                            .text_size(self.size)
                            .line_height(self.look.line)
                            .text_color(self.look.color)
                            .child(self.marker(marker)),
                    )
                })
                .child(inner),
        }
    }

    fn marker(&self, marker: Marker) -> AnyElement {
        let dot = self.size * 0.34;
        match marker {
            Marker::Bullet(level) => div()
                .size(dot)
                .mr(self.size * 0.2)
                .map(|d| match level {
                    0 => d.rounded_full().bg(self.look.color),
                    1 => d.rounded_full().border_1().border_color(self.look.color),
                    _ => d.bg(self.look.color),
                })
                .into_any_element(),
            Marker::Number(number, level) => div()
                .flex_none()
                .whitespace_nowrap()
                .child(format!("{}.", numeral(number, level)))
                .into_any_element(),
            Marker::Task(done, place) => div()
                .id(("task", place.0))
                .when_some(self.task.clone(), |d, task| {
                    crate::button::reach(d)
                        .role(gpui::Role::CheckBox)
                        .aria_label(task.text)
                        .aria_toggled(done.into())
                        .cursor_pointer()
                        .on_mouse_down(gpui::MouseButton::Left, move |_, w, cx| {
                            // The text keeps its selection.
                            w.focus(&task.focus, cx);
                            w.prevent_default();
                            cx.stop_propagation();
                        })
                        .on_click(move |_, _, cx| {
                            let event = super::Event::Task(task.row, place);
                            let _ = task.preview.update(cx, |_, cx| cx.emit(event));
                        })
                })
                .size(px(15.))
                .rounded(px(3.))
                .border_1()
                .border_color(if done {
                    rgb(self.ui.accent)
                } else {
                    mix(self.ui.field, self.ui.text, 0.45)
                })
                .flex()
                .items_center()
                .justify_center()
                .when(done, |d| {
                    d.bg(rgb(self.ui.accent))
                        .text_color(rgb(self.ui.on_accent))
                        .child(crate::icon!("check", 12.))
                })
                .into_any_element(),
        }
    }
}

/// Decimal, then Roman numerals, then letters, like GitHub.
fn numeral(number: u64, level: usize) -> String {
    if level == 0 || number == 0 || number > 3999 {
        return number.to_string();
    }
    if level > 1 {
        let mut left = number;
        let mut letters = Vec::new();
        while left > 0 {
            left -= 1;
            letters.push(char::from(b'a' + (left % 26) as u8));
            left /= 26;
        }
        return letters.into_iter().rev().collect();
    }
    let mut left = number;
    let mut result = String::new();
    for (value, digits) in [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ] {
        while left >= value {
            result.push_str(digits);
            left -= value;
        }
    }
    result
}

#[test]
fn nested_ordered_lists_use_roman_numerals_and_letters() {
    assert_eq!(numeral(4, 0), "4");
    assert_eq!(numeral(1994, 1), "mcmxciv");
    assert_eq!(numeral(28, 2), "ab");
}
