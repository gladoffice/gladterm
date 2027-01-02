//! Lay out text of several sizes together with formulas and pictures.
//! GPUI's own text elements have one size and no inline objects.
use super::{
    super::mark_directions,
    parse::{ATOM, Align, Inline, Length, Style},
};
use gpui::{
    App, Bounds, Element, ElementId, Font, FontStyle, FontWeight, GlobalElementId, Hitbox,
    HitboxBehavior, Hsla, InspectorElementId, IntoElement, LayoutId, Pixels, Point, RenderImage,
    ShapedLine, SharedString, Size, StrikethroughStyle, TextAlign, TextRun, UnderlineStyle, Window,
    WindowTextSystem, WrappedLine, fill, has_rtl_letter, point, px, quad, size, starts_from_right,
};
use std::{cell::RefCell, ops::Range, rc::Rc, sync::Arc};
use unicode_bidi::{Level, ParagraphBidiInfo};
use unicode_linebreak::{BreakOpportunity, linebreaks};

/// Colors and typefaces for one kind of text.
#[derive(Clone)]
pub(super) struct Look {
    pub(super) font: Font,
    pub(super) mono: Font,
    pub(super) size: Pixels,
    pub(super) line: Pixels,
    pub(super) color: Hsla,
    pub(super) link: Hsla,
    pub(super) code: Hsla,
    pub(super) border: Hsla,
    pub(super) mark: Hsla,
    pub(super) selection: Hsla,
}

pub(super) struct Object {
    pub(super) size: Size<Pixels>,
    /// How far it reaches below the baseline.
    pub(super) descent: Pixels,
    pub(super) percent: Option<f32>,
    pub(super) paint: Paint,
}

#[derive(Clone)]
pub(super) enum Paint {
    Image(Arc<RenderImage>, usize),
    Icon(&'static str, &'static [u8], Hsla),
    Label(SharedString, Hsla),
}

/// A position in the text of the document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Position {
    pub(super) row: usize,
    pub(super) cell: usize,
    pub(super) offset: usize,
}

/// Where the last frame painted text, to resolve pointer positions.
#[derive(Default)]
pub(super) struct Geometry(Vec<Painted>);

struct Painted {
    start: Position,
    bounds: Bounds<Pixels>,
    clip: Bounds<Pixels>,
    laid: Rc<Laid>,
    links: Vec<(Range<usize>, u16)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Class {
    Text,
    Code,
    Key,
    Raised,
    Lowered,
    Object(usize),
}

struct Segment {
    range: Range<usize>,
    class: Class,
    size: Pixels,
    runs: Vec<TextRun>,
    marked: bool,
}

pub(super) struct Flow {
    start: Position,
    text: SharedString,
    segments: Vec<Segment>,
    objects: Vec<Object>,
    links: Vec<(Range<usize>, u16)>,
    look: Look,
    align: Align,
    wrap: bool,
    selection: Option<Range<Position>>,
    geometry: Rc<RefCell<Geometry>>,
    /// The text for screen readers if formulas or pictures stand in it.
    spoken: Option<String>,
    /// The level of a heading, for screen readers.
    heading: Option<u8>,
}

pub(super) struct Laid {
    size: Size<Pixels>,
    lines: Vec<Line>,
}

struct Line {
    range: Range<usize>,
    top: Pixels,
    height: Pixels,
    baseline: Pixels,
    /// In the order of the text.
    pieces: Vec<Piece>,
    /// Whether the row starts at the right, if any of it can go from right to left. Such
    /// a row ends with its last visible letter.
    rtl: Option<bool>,
}

struct Piece {
    range: Range<usize>,
    x: Pixels,
    width: Pixels,
    /// Space between the edge of inline code and its text.
    pad: Pixels,
    class: Class,
    marked: bool,
    ascent: Pixels,
    descent: Pixels,
    text: Option<Shape>,
}

// Nearly all pieces are of the larger kind and need no allocation of their own.
#[allow(clippy::large_enum_variant)]
enum Shape {
    Line(ShapedLine),
    /// Text with letters from right to left, in one row. It can have a mark of some
    /// bytes in front that gives it the direction of the paragraph.
    Mixed(WrappedLine, usize),
}

impl Shape {
    fn x(&self, at: usize) -> Pixels {
        match self {
            Self::Line(line) => line.x_for_index(at),
            Self::Mixed(line, mark) => {
                let at = (mark + at).min(line.len());
                line.position_for_index(at, px(1.)).unwrap_or_default().x
            }
        }
    }

    fn index(&self, x: Pixels) -> usize {
        match self {
            Self::Line(line) => line.closest_index_for_x(x),
            Self::Mixed(line, mark) => line
                .closest_index_for_position(point(x, px(0.)), px(1.))
                .unwrap_or_else(|end| end)
                .saturating_sub(*mark),
        }
    }
}

impl Style {
    fn class(self) -> Class {
        if self.key {
            Class::Key
        } else if self.code {
            Class::Code
        } else {
            match self.shift {
                1 => Class::Raised,
                -1 => Class::Lowered,
                _ => Class::Text,
            }
        }
    }
}

impl Class {
    fn scale(self) -> f32 {
        match self {
            Self::Code => 0.88,
            Self::Key => 0.8,
            Self::Raised | Self::Lowered => 0.75,
            _ => 1.,
        }
    }

    /// How far the baseline moves up, in units of the surrounding text.
    fn raise(self) -> f32 {
        match self {
            Self::Raised => 0.36,
            Self::Lowered => -0.16,
            Self::Key => 0.05,
            _ => 0.,
        }
    }
}

impl Flow {
    pub(super) fn inline(
        inline: &Inline,
        objects: Vec<Object>,
        look: Look,
        geometry: &Rc<RefCell<Geometry>>,
    ) -> Self {
        let mut flow = Self::empty(inline.text.clone().into(), look, geometry);
        flow.objects = objects;
        if !inline.atoms.is_empty() {
            flow.spoken = Some(inline.copy(0..inline.text.len()));
        }
        let mut object = 0;
        let mut at = 0;
        for (length, style) in &inline.spans {
            let range = at..at + length;
            at = range.end;
            if let Some(link) = style.link {
                match flow.links.last_mut() {
                    Some((last, id)) if last.end == range.start && *id == link => {
                        last.end = range.end;
                    }
                    _ => flow.links.push((range.clone(), link)),
                }
            }
            let mut start = range.start;
            for (offset, c) in inline.text[range.clone()].char_indices() {
                if c != ATOM && c != '\n' {
                    continue;
                }
                let here = range.start + offset;
                flow.push(start..here, *style);
                start = here + c.len_utf8();
                if c == ATOM {
                    flow.segments.push(Segment {
                        range: here..start,
                        class: Class::Object(object),
                        size: flow.look.size,
                        runs: Vec::new(),
                        marked: false,
                    });
                    object += 1;
                }
            }
            flow.push(start..range.end, *style);
        }
        flow
    }

    pub(super) fn code(
        text: &str,
        colors: impl Iterator<Item = (Range<usize>, Hsla)>,
        look: Look,
        geometry: &Rc<RefCell<Geometry>>,
    ) -> Self {
        let mut flow = Self::empty(text.to_owned().into(), look, geometry);
        flow.wrap = false;
        let mut colors = colors.peekable();
        let mut start = 0;
        for line in text.split('\n') {
            let range = start..start + line.len();
            start = range.end + 1;
            let mut runs = Vec::new();
            let mut at = range.start;
            let run = |length, color| TextRun {
                len: length,
                font: flow.look.font.clone(),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            while let Some((colored, color)) = colors.peek() {
                let begin = colored.start.max(at);
                let end = colored.end.min(range.end);
                if begin < end {
                    if begin > at {
                        runs.push(run(begin - at, flow.look.color));
                    }
                    runs.push(run(end - begin, *color));
                    at = end;
                }
                if colored.end > range.end {
                    break;
                }
                colors.next();
            }
            if at < range.end {
                runs.push(run(range.end - at, flow.look.color));
            }
            if !range.is_empty() {
                flow.segments.push(Segment {
                    range,
                    class: Class::Text,
                    size: flow.look.size,
                    runs,
                    marked: false,
                });
            }
        }
        flow
    }

    fn empty(text: SharedString, look: Look, geometry: &Rc<RefCell<Geometry>>) -> Self {
        Self {
            start: Position::default(),
            text,
            segments: Vec::new(),
            objects: Vec::new(),
            links: Vec::new(),
            look,
            align: Align::Start,
            wrap: true,
            selection: None,
            geometry: geometry.clone(),
            spoken: None,
            heading: None,
        }
    }

    pub(super) fn at(mut self, start: Position, selection: Option<Range<Position>>) -> Self {
        self.start = start;
        self.selection = selection;
        self
    }

    pub(super) fn heading(mut self, level: u8) -> Self {
        self.heading = Some(level);
        self
    }

    pub(super) fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    fn push(&mut self, range: Range<usize>, style: Style) {
        if range.is_empty() {
            return;
        }
        let class = style.class();
        let look = &self.look;
        let mut font = if matches!(class, Class::Code | Class::Key) {
            look.mono.clone()
        } else {
            look.font.clone()
        };
        if style.bold {
            font.weight = FontWeight(font.weight.0.max(FontWeight::SEMIBOLD.0));
        }
        if style.italic {
            font.style = FontStyle::Italic;
        }
        let color = if style.link.is_some() {
            look.link
        } else {
            look.color
        };
        let line = |alpha| UnderlineStyle {
            thickness: px(1.),
            color: Some(color.opacity(alpha)),
            wavy: false,
        };
        let underline = if style.underline {
            Some(line(1.))
        } else {
            (style.link.is_some() && class != Class::Raised).then(|| line(0.4))
        };
        let run = TextRun {
            len: range.len(),
            font,
            color,
            background_color: None,
            underline,
            strikethrough: style.strike.then_some(StrikethroughStyle {
                thickness: px(1.),
                color: Some(color),
            }),
        };
        if let Some(last) = self.segments.last_mut()
            && last.range.end == range.start
            && last.class == class
            && last.marked == style.mark
        {
            last.range.end = range.end;
            last.runs.push(run);
        } else {
            self.segments.push(Segment {
                range,
                class,
                size: look.size * class.scale(),
                runs: vec![run],
                marked: style.mark,
            });
        }
    }

    /// The widths without wrapping and with a break at every opportunity.
    pub(super) fn natural(&self, window: &Window) -> (Pixels, Pixels) {
        let shaped = self.shape(None, window.text_system());
        let mut widest = px(0.);
        let mut word = px(0.);
        let (mut line, mut start) = (0, 0);
        for (end, kind) in self.breaks() {
            let visible = self.visible_end(start, end);
            word = word.max(shaped.x(visible) - shaped.x(start));
            if kind == BreakOpportunity::Mandatory {
                widest = widest.max(shaped.x(visible.max(line)) - shaped.x(line));
                line = end;
            }
            start = end;
        }
        (word.ceil(), widest.ceil())
    }

    fn breaks(&self) -> Vec<(usize, BreakOpportunity)> {
        if !self.wrap {
            let ends = self.text.match_indices('\n').map(|(at, _)| at + 1);
            return ends
                .chain([self.text.len()])
                .map(|at| (at, BreakOpportunity::Mandatory))
                .collect();
        }
        if self.objects.is_empty() {
            return linebreaks(&self.text).collect();
        }
        // A formula is a word. Pictures can wrap even without a space.
        let mut objects = self.objects.iter();
        let text: String = self
            .text
            .chars()
            .map(|c| match c {
                ATOM if objects
                    .next()
                    .is_some_and(|o| !matches!(o.paint, Paint::Image(..))) =>
                {
                    'Ḁ'
                }
                c => c,
            })
            .collect();
        linebreaks(&text).collect()
    }

    fn visible_end(&self, start: usize, end: usize) -> usize {
        start + self.text[start..end].trim_end_matches([' ', '\n']).len()
    }

    fn right_to_left(&self) -> bool {
        self.text
            .chars()
            .find(|c| c.is_alphabetic())
            .is_some_and(|c| {
                matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}')
            })
    }

    fn object_size(&self, index: usize, width: Option<Pixels>) -> Size<Pixels> {
        let object = &self.objects[index];
        let Some(width) = width else {
            return object.size;
        };
        let wanted = match object.percent {
            Some(percent) => width * percent,
            None => object.size.width.min(width),
        };
        if matches!(object.paint, Paint::Label(..)) || object.size.width <= px(0.) {
            return size(wanted, object.size.height);
        }
        size(wanted, object.size.height * (wanted / object.size.width))
    }

    fn shape(&self, width: Option<Pixels>, system: &WindowTextSystem) -> Shaped {
        let mut stops = vec![(0, px(0.))];
        let mut x = px(0.);
        let mut lines = Vec::with_capacity(self.segments.len());
        for segment in &self.segments {
            stops.push((segment.range.start, x));
            if let Class::Object(index) = segment.class {
                x += self.object_size(index, width).width;
                lines.push(None);
                continue;
            }
            let pad = self.pad(segment.class);
            let line = system.shape_line(
                SharedString::new(&*mark_directions(&self.text[segment.range.clone()])),
                segment.size,
                &segment.runs,
                None,
            );
            let mut clusters: Vec<_> = line
                .runs
                .iter()
                .flat_map(|run| run.glyphs.iter())
                .map(|glyph| (glyph.index, glyph.position.x))
                .collect();
            let ordered = clusters.is_sorted_by_key(|c| c.0);
            if ordered {
                clusters.dedup_by_key(|c| c.0);
                // The first cluster starts at the edge, before the padding.
                stops.extend(
                    clusters
                        .iter()
                        .filter(|c| c.0 > 0)
                        .map(|(at, glyph)| (segment.range.start + at, x + pad + *glyph)),
                );
            } else {
                // Accumulate advances of right-to-left text in reading order.
                let ends = clusters.iter().skip(1).map(|c| c.1).chain([line.width()]);
                let mut advances: Vec<_> = clusters
                    .iter()
                    .zip(ends)
                    .map(|((at, start), end)| (*at, end - *start))
                    .collect();
                advances.sort_by_key(|a| a.0);
                let mut sum = x + pad;
                for (at, advance) in advances {
                    if at > 0 && stops.last().is_none_or(|s| s.0 != segment.range.start + at) {
                        stops.push((segment.range.start + at, sum));
                    }
                    sum += advance;
                }
            }
            x += pad * 2. + line.width();
            let ordered = ordered && !has_rtl_letter(&line.text);
            lines.push(Some((line, ordered)));
        }
        stops.push((self.text.len(), x));
        Shaped { stops, lines }
    }

    fn pad(&self, class: Class) -> Pixels {
        match class {
            Class::Code | Class::Key => self.look.size * 0.3,
            _ => px(0.),
        }
    }

    fn lay_out(&self, width: Pixels, system: &WindowTextSystem) -> Laid {
        let shaped = self.shape(Some(width), system);
        let limit = if self.wrap {
            width + px(0.5)
        } else {
            Pixels::MAX
        };
        let mut ranges: Vec<Range<usize>> = Vec::new();
        let mut start = 0;
        let mut fits = 0;
        for (end, kind) in self.breaks() {
            loop {
                let visible = self.visible_end(start, end);
                if shaped.x(visible) - shaped.x(start) <= limit {
                    fits = end;
                    break;
                }
                if fits > start {
                    ranges.push(start..fits);
                    start = fits;
                    continue;
                }
                // Break inside a word that is wider than the whole line.
                let cut = shaped.cut(start, limit).min(end);
                if cut >= visible {
                    fits = end;
                    break;
                }
                ranges.push(start..cut);
                start = cut;
            }
            if kind == BreakOpportunity::Mandatory {
                ranges.push(start..end);
                start = end;
                fits = end;
            }
        }
        self.place(width, &shaped, ranges, system)
    }

    /// The blanks at the ends of Latin text can belong to what is beside it. They become
    /// parts of their own if they `split`.
    fn parts(&self, range: Range<usize>, split: bool) -> impl Iterator<Item = Range<usize>> {
        let text = &self.text[range.clone()];
        let (first, last) = if split {
            let blanks = text.len() - text.trim_start_matches(' ').len();
            (blanks, text.trim_end_matches(' ').len().max(blanks))
        } else {
            (0, text.len())
        };
        [0..first, first..last, last..text.len()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .map(move |part| range.start + part.start..range.start + part.end)
    }

    /// Shape a part of a row that has letters from right to left.
    fn mixed(
        &self,
        segment: &Segment,
        range: Range<usize>,
        rtl: bool,
        system: &WindowTextSystem,
    ) -> Option<Shape> {
        let local = range.start - segment.range.start..range.end - segment.range.start;
        let mut runs = slice(&segment.runs, local);
        let text = mark_directions(&self.text[range]);
        // Code without wrapping has lines with a direction of their own.
        let mark = if !self.wrap || !has_rtl_letter(&text) || starts_from_right(&text) == rtl {
            ""
        } else if rtl {
            "\u{200f}"
        } else {
            "\u{200e}"
        };
        runs.first_mut()?.len += mark.len();
        let text = SharedString::new(format!("{mark}{text}"));
        let lines = system.shape_text(text, segment.size, &runs, None, None);
        Some(Shape::Mixed(lines.ok()?.pop()?, mark.len()))
    }

    fn place(
        &self,
        width: Pixels,
        shaped: &Shaped,
        ranges: Vec<Range<usize>>,
        system: &WindowTextSystem,
    ) -> Laid {
        let font = system.resolve_font(&self.look.font);
        let metrics = |size| (system.ascent(font, size), system.descent(font, size).abs());
        let (ascent, descent) = metrics(self.look.size);
        let above = (self.look.line - ascent - descent) / 2. + ascent;
        let rtl = self.wrap && self.right_to_left();
        let align = match self.align {
            Align::Start if rtl => Align::Right,
            align => align,
        };
        let bidi = rtl.then(|| ParagraphBidiInfo::new(&self.text, Some(Level::rtl())));
        let mut cursors: Vec<_> = shaped
            .lines
            .iter()
            .map(|line| {
                line.as_ref()
                    .map(|(line, ordered)| (line.cursor(), *ordered))
            })
            .collect();
        // Arabic numbers and marks are not in order either, but have no such letter.
        let mixed = (cursors.iter().flatten()).any(|(_, ordered)| !ordered);
        let mut first = 0;
        let mut top = px(0.);
        let mut used = px(0.);
        let mut lines = Vec::with_capacity(ranges.len());
        for range in ranges {
            let mut x = px(0.);
            let (mut up, mut down) = (above, self.look.line - above);
            let mut pieces = Vec::new();
            let visible = self.visible_end(range.start, range.end);
            let sorted = rtl || mixed && has_rtl_letter(&self.text[range.clone()]);
            let end = if sorted { visible } else { range.end };
            while let Some(segment) = self.segments.get(first) {
                if segment.range.start >= range.end {
                    break;
                }
                let part = segment.range.start.max(range.start)..segment.range.end.min(range.end);
                let last = part.end == segment.range.end;
                if part.is_empty() {
                    first += 1;
                    continue;
                }
                if let Class::Object(index) = segment.class {
                    let size = self.object_size(index, Some(width));
                    let scale = size.height / self.objects[index].size.height.max(px(1.));
                    let descent = self.objects[index].descent * scale;
                    up = up.max(size.height - descent + px(1.));
                    down = down.max(descent + px(1.));
                    pieces.push(Piece {
                        range: part,
                        x,
                        width: size.width,
                        pad: px(0.),
                        class: segment.class,
                        marked: false,
                        ascent: size.height - descent,
                        descent,
                        text: None,
                    });
                    x += size.width;
                } else {
                    let (cursor, ordered) = cursors[first].as_mut().unwrap();
                    let pad = self.pad(segment.class);
                    let shown = part.start..part.end.min(end).max(part.start);
                    for range in self.parts(shown, rtl && *ordered && pad == px(0.)) {
                        let local =
                            range.start - segment.range.start..range.end - segment.range.start;
                        let mixed = (!*ordered)
                            .then(|| self.mixed(segment, range.clone(), rtl, system))
                            .flatten();
                        let text =
                            mixed.unwrap_or_else(|| Shape::Line(cursor.take_until(local.end)));
                        let (wide, ascent, descent) = match &text {
                            Shape::Mixed(line, _) => (line.width(), line.ascent(), line.descent()),
                            Shape::Line(line) => (line.width(), line.ascent, line.descent),
                        };
                        let piece = Piece {
                            range,
                            x,
                            width: wide + pad * 2.,
                            pad,
                            class: segment.class,
                            marked: segment.marked,
                            ascent,
                            descent: descent.abs(),
                            text: Some(text),
                        };
                        x += piece.width;
                        pieces.push(piece);
                    }
                    if end < part.end && *ordered {
                        cursor.take_until(part.end - segment.range.start);
                    }
                }
                if !last {
                    break;
                }
                first += 1;
            }
            if let Some(bidi) = &bidi {
                sort(&mut pieces, bidi);
            }
            // Spaces at the end of a line do not count for the alignment.
            let shown = (x - (shaped.x(end) - shaped.x(visible))).max(px(0.));
            let shift = match align {
                Align::Center => ((width - shown) / 2.).max(px(0.)),
                Align::Right => (width - shown).max(px(0.)),
                _ => px(0.),
            };
            for piece in &mut pieces {
                piece.x += shift;
            }
            used = used.max(shown + shift);
            let height = (up + down).round();
            lines.push(Line {
                range,
                top,
                height,
                baseline: up,
                pieces,
                rtl: sorted.then_some(rtl),
            });
            top += height;
        }
        Laid {
            size: size(used.ceil(), top),
            lines,
        }
    }
}

/// Put the pieces of a row that starts at the right in their places (rule L2). Latin ones
/// beside each other keep their order.
fn sort(pieces: &mut [Piece], bidi: &ParagraphBidiInfo) {
    let levels: Vec<_> = (pieces.iter())
        .map(|piece| match piece.text {
            Some(Shape::Mixed(..)) => bidi.paragraph_level,
            _ => *bidi.levels[piece.range.clone()].iter().max().unwrap(),
        })
        .collect();
    let mut x = px(0.);
    for index in ParagraphBidiInfo::reorder_visual(&levels) {
        pieces[index].x = x;
        x += pieces[index].width;
    }
}

struct Shaped {
    /// Horizontal positions, as if the whole text were on one line.
    stops: Vec<(usize, Pixels)>,
    lines: Vec<Option<(ShapedLine, bool)>>,
}

impl Shaped {
    fn x(&self, at: usize) -> Pixels {
        let next = self.stops.partition_point(|stop| stop.0 < at);
        self.stops.get(next).or(self.stops.last()).unwrap().1
    }

    /// The last position that fits, but always after `start`.
    fn cut(&self, start: usize, limit: Pixels) -> usize {
        let first = self.stops.partition_point(|stop| stop.0 <= start);
        let limit = self.x(start) + limit;
        let count = self.stops[first..].partition_point(|stop| stop.1 <= limit);
        self.stops
            .get(first + count.max(1) - 1)
            .or(self.stops.last())
            .unwrap()
            .0
    }
}

fn slice(runs: &[TextRun], range: Range<usize>) -> Vec<TextRun> {
    let mut at = 0;
    let mut result = Vec::new();
    for run in runs {
        let start = range.start.max(at);
        at += run.len;
        if start < range.end.min(at) {
            result.push(TextRun {
                len: range.end.min(at) - start,
                ..run.clone()
            });
        }
    }
    result
}

impl Line {
    fn x(&self, at: usize) -> Pixels {
        for piece in &self.pieces {
            if at <= piece.range.start {
                return piece.x;
            }
            if at < piece.range.end {
                let inside = piece
                    .text
                    .as_ref()
                    .map_or(px(0.), |text| text.x(at - piece.range.start));
                return piece.x + piece.pad + inside;
            }
        }
        self.pieces.last().map_or(px(0.), |p| p.x + p.width)
    }

    /// What a range of a line with text from right to left covers.
    fn mixed(&self, range: &Range<usize>) -> Option<Vec<Range<Pixels>>> {
        self.rtl?;
        let mut spans = Vec::new();
        for piece in &self.pieces {
            let start = range.start.max(piece.range.start);
            let end = range.end.min(piece.range.end);
            if start >= end {
                continue;
            }
            match &piece.text {
                Some(Shape::Mixed(line, mark)) if line.has_rtl() => {
                    let at = |at: usize| mark + at - piece.range.start;
                    let left = piece.x + piece.pad;
                    let found = line.bidi_spans(&(at(start)..at(end)));
                    let found = found.into_iter().flatten();
                    spans.extend(found.map(|(_, span)| left + span.start..left + span.end));
                }
                _ if end == piece.range.end => spans.push(self.x(start)..piece.x + piece.width),
                _ => spans.push(self.x(start)..self.x(end)),
            }
        }
        Some(spans)
    }

    fn index(&self, x: Pixels) -> usize {
        let rtl = self.rtl == Some(true);
        for piece in &self.pieces {
            // Only the pieces of a sorted row can lie at the right of the next ones.
            if x < piece.x + piece.width && (self.rtl.is_none() || x >= piece.x) {
                return match &piece.text {
                    Some(text) => piece.range.start + text.index(x - piece.x - piece.pad),
                    None if (x < piece.x + piece.width / 2.) != rtl => piece.range.start,
                    None => piece.range.end,
                };
            }
        }
        let left = self.pieces.iter().all(|piece| x < piece.x);
        if self.rtl.is_some() && left != rtl {
            return self.range.start;
        }
        self.pieces.last().map_or(self.range.start, |p| p.range.end)
    }
}

impl Geometry {
    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    /// The closest text position to a point.
    pub(super) fn position(&self, at: Point<Pixels>) -> Option<Position> {
        let distance = |low: Pixels, high: Pixels, value: Pixels| {
            f32::from((low - value).max(value - high).max(px(0.)))
        };
        let painted = self.0.iter().min_by(|a, b| {
            let far = |p: &Painted| {
                let bounds = p.bounds;
                // Prefer the row at this height, then the closest cell in it.
                (
                    distance(bounds.top(), bounds.bottom(), at.y),
                    distance(bounds.left(), bounds.right(), at.x),
                )
            };
            far(a).partial_cmp(&far(b)).unwrap()
        })?;
        let local = at - painted.bounds.origin;
        let lines = &painted.laid.lines;
        let line = lines
            .iter()
            .find(|line| local.y < line.top + line.height)
            .or(lines.last())?;
        let offset = if local.y < px(0.) {
            line.range.start
        } else if local.y > painted.laid.size.height {
            line.range.end
        } else {
            line.index(local.x)
        };
        Some(Position {
            offset: painted.start.offset + offset,
            ..painted.start
        })
    }

    pub(super) fn link(&self, at: Point<Pixels>) -> Option<(Position, u16)> {
        self.0.iter().find_map(|painted| {
            if !painted.bounds.contains(&at) || !painted.clip.contains(&at) {
                return None;
            }
            painted.link_areas().find_map(|(bounds, start, link)| {
                bounds.contains(&at).then_some((
                    Position {
                        offset: start,
                        ..painted.start
                    },
                    link,
                ))
            })
        })
    }
}

impl Painted {
    fn link_areas(&self) -> impl Iterator<Item = (Bounds<Pixels>, usize, u16)> {
        self.links.iter().flat_map(move |(range, link)| {
            self.laid.lines.iter().flat_map(move |line| {
                let start = range.start.max(line.range.start);
                let end = range.end.min(line.range.end);
                let spans = if start >= end {
                    Vec::new()
                } else {
                    (line.mixed(&(start..end))).unwrap_or_else(|| vec![line.x(start)..line.x(end)])
                };
                spans.into_iter().map(move |span| {
                    let area = Bounds::new(
                        self.bounds.origin + point(span.start, line.top),
                        size(span.end - span.start, line.height),
                    );
                    (area, range.start, *link)
                })
            })
        })
    }
}

/// The measuring closure shares the text with the element.
pub(super) struct FlowElement(Rc<Flow>);

impl IntoElement for Flow {
    type Element = FlowElement;

    fn into_element(self) -> FlowElement {
        FlowElement(Rc::new(self))
    }
}

impl Element for FlowElement {
    type RequestLayoutState = Rc<RefCell<Option<(Pixels, Rc<Laid>)>>>;
    type PrepaintState = Vec<Hitbox>;

    fn id(&self) -> Option<ElementId> {
        let Position { row, cell, offset } = self.0.start;
        let mut id = [0; 20];
        id[..8].copy_from_slice(&(row as u64).to_le_bytes());
        id[8..12].copy_from_slice(&(cell as u32).to_le_bytes());
        id[12..].copy_from_slice(&(offset as u64).to_le_bytes());
        Some(ElementId::OpaqueId(id))
    }

    fn a11y_role(&self) -> Option<gpui::Role> {
        (!self.0.text.is_empty()).then_some(match self.0.heading {
            Some(_) => gpui::Role::Heading,
            None => gpui::Role::Label,
        })
    }

    fn write_a11y_info(&self, node: &mut gpui::accesskit::Node) {
        let text = match &self.0.spoken {
            Some(text) => text.clone(),
            None => self.0.text.to_string(),
        };
        match self.0.heading {
            Some(level) => {
                node.set_label(text);
                node.set_level(usize::from(level).saturating_sub(1));
            }
            None => node.set_value(text),
        }
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let state: Self::RequestLayoutState = Rc::default();
        let result = state.clone();
        let flow = self.0.clone();
        let id = window.request_measured_layout(
            gpui::Style::default(),
            move |known, available, window, _| {
                let width = known.width.unwrap_or_else(|| match available.width {
                    gpui::AvailableSpace::Definite(width) => width,
                    gpui::AvailableSpace::MinContent => flow.natural(window).0,
                    gpui::AvailableSpace::MaxContent => flow.natural(window).1,
                });
                let mut state = state.borrow_mut();
                let laid = match &*state {
                    Some((last, laid)) if *last == width => laid.clone(),
                    _ => {
                        let laid = Rc::new(flow.lay_out(width, window.text_system()));
                        *state = Some((width, laid.clone()));
                        laid
                    }
                };
                size(known.width.unwrap_or(laid.size.width), laid.size.height)
            },
        );
        (id, result)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        _: &mut App,
    ) -> Self::PrepaintState {
        let Some((_, laid)) = state.borrow().clone() else {
            return Vec::new();
        };
        let painted = Painted {
            start: self.0.start,
            bounds,
            clip: window.content_mask().bounds,
            laid,
            links: self.0.links.clone(),
        };
        let mut areas = vec![window.insert_hitbox(bounds, HitboxBehavior::Normal)];
        areas.extend(
            painted
                .link_areas()
                .map(|(area, ..)| window.insert_hitbox(area, HitboxBehavior::Normal)),
        );
        self.0.geometry.borrow_mut().0.push(painted);
        areas
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        areas: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some((_, laid)) = state.borrow().clone() else {
            return;
        };
        for (index, area) in areas.iter().enumerate() {
            window.set_cursor_style(
                if index == 0 {
                    gpui::CursorStyle::IBeam
                } else {
                    gpui::CursorStyle::PointingHand
                },
                area,
            );
        }
        let clip = window.content_mask().bounds;
        for line in &laid.lines {
            let top = bounds.top() + line.top;
            if top + line.height < clip.top() || top > clip.bottom() {
                continue;
            }
            self.0
                .paint_line(line, point(bounds.left(), top), window, cx);
        }
    }
}

impl Flow {
    fn paint_line(&self, line: &Line, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let baseline = origin.y + line.baseline;
        for piece in &line.pieces {
            let area = Bounds::from_corners(
                point(origin.x + piece.x, baseline - piece.ascent - px(1.)),
                point(
                    origin.x + piece.x + piece.width,
                    baseline + piece.descent + px(1.),
                ),
            );
            match piece.class {
                Class::Code => {
                    window.paint_quad(fill(area, self.look.code).corner_radii(px(4.)));
                }
                Class::Key => window.paint_quad(quad(
                    area,
                    px(4.),
                    self.look.code,
                    gpui::Edges {
                        bottom: px(2.),
                        ..gpui::Edges::all(px(1.))
                    },
                    self.look.border,
                    gpui::BorderStyle::Solid,
                )),
                _ if piece.marked => {
                    window.paint_quad(fill(area, self.look.mark).corner_radii(px(2.)));
                }
                _ => {}
            }
        }
        if let Some(selection) = &self.selection {
            let absolute = |offset| Position {
                offset: self.start.offset + offset,
                ..self.start
            };
            let (start, end) = (absolute(line.range.start), absolute(line.range.end));
            if selection.start < end && selection.end > start
                || line.range.is_empty() && selection.start <= start && selection.end > start
            {
                let local = |position: Position| position.offset - self.start.offset;
                let left = if selection.start > start {
                    line.x(local(selection.start))
                } else {
                    line.pieces.first().map_or(px(0.), |p| p.x)
                };
                let right = if selection.end <= end {
                    line.x(local(selection.end))
                } else {
                    line.x(line.range.end) + self.look.size * 0.3
                };
                let range = selection.start.max(start)..selection.end.min(end);
                let spans = line.mixed(&(local(range.start)..local(range.end)));
                for span in spans.unwrap_or_else(|| vec![left..right]) {
                    window.paint_quad(fill(
                        Bounds::new(
                            origin + point(span.start, px(0.)),
                            size(span.end - span.start, line.height),
                        ),
                        self.look.selection,
                    ));
                }
            }
        }
        for piece in &line.pieces {
            let x = origin.x + piece.x + piece.pad;
            let y = baseline - self.look.size * piece.class.raise() - piece.ascent;
            if let Some(text) = &piece.text {
                let height = piece.ascent + piece.descent;
                let (at, align) = (point(x, y), TextAlign::Left);
                let _ = match text {
                    Shape::Line(line) => line.paint(at, height, align, None, window, cx),
                    Shape::Mixed(line, _) => line.paint(at, height, align, None, window, cx),
                };
            } else if let Class::Object(index) = piece.class {
                let area =
                    Bounds::new(point(x, y), size(piece.width, piece.ascent + piece.descent));
                self.paint_object(&self.objects[index].paint, area, window, cx);
            }
        }
    }

    fn paint_object(&self, paint: &Paint, area: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        match paint {
            Paint::Image(image, frame) => {
                let _ = window.paint_image(
                    area,
                    area,
                    Default::default(),
                    image.clone(),
                    *frame,
                    false,
                );
            }
            Paint::Icon(name, data, color) => {
                let _ = window.paint_svg(
                    area,
                    (*name).into(),
                    Some(data),
                    Default::default(),
                    *color,
                    cx,
                );
            }
            Paint::Label(label, color) => {
                let run = TextRun {
                    len: label.len(),
                    font: self.look.mono.clone(),
                    color: *color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = window.text_system().shape_line(
                    label.clone(),
                    self.look.size * 0.88,
                    &[run],
                    None,
                );
                let mask = gpui::ContentMask { bounds: area };
                window.with_content_mask(Some(mask), |window| {
                    let _ = line.paint(
                        area.origin,
                        area.size.height,
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    );
                });
            }
        }
    }
}

impl Length {
    pub(super) fn percent(self) -> Option<f32> {
        match self {
            Self::Percent(value) => Some(f32::from(value) / 100.),
            Self::Pixels(_) => None,
        }
    }

    pub(super) fn pixels(self) -> Option<Pixels> {
        match self {
            Self::Pixels(value) => Some(px(value.into())),
            Self::Percent(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fonts::Face, platform::text::tests::system};
    use core::prelude::v1::test;

    /// One row, shaped alone as in `place`.
    fn line(text: &str) -> Line {
        let run = TextRun {
            len: text.len(),
            font: Face::Chat.font(&Default::default()),
            ..Default::default()
        };
        let range = 0..text.len();
        let lines = system().shape_text(
            text.to_owned().into(),
            px(14.),
            std::slice::from_ref(&run),
            None,
            None,
        );
        let mixed = lines.unwrap().remove(0);
        let (width, ascent, descent) = (mixed.width(), mixed.ascent(), mixed.descent());
        let shape = if text.is_ascii() {
            Shape::Line(system().shape_line(text.to_owned().into(), px(14.), &[run], None))
        } else {
            Shape::Mixed(mixed, 0)
        };
        Line {
            range: range.clone(),
            top: px(0.),
            height: px(20.),
            baseline: px(15.),
            pieces: vec![Piece {
                range,
                x: px(0.),
                width,
                pad: px(0.),
                class: Class::Text,
                marked: false,
                ascent,
                descent,
                text: Some(shape),
            }],
            rtl: gpui::has_rtl_letter(text).then(|| starts_from_right(text)),
        }
    }

    #[test]
    fn a_selection_from_left_to_right_covers_its_letters() {
        let line = line("one two");
        let width = line.pieces[0].width;
        assert!(line.x(0) == px(0.) && line.x(7) == width);
        assert!(line.x(3) > px(0.) && line.x(4) > line.x(3) && line.x(4) < width);
        assert_eq!((line.index(px(-1.)), line.index(width + px(1.))), (0, 7));
    }

    /// The first word of a Hebrew row is at the right.
    #[test]
    fn a_selection_from_right_to_left_covers_its_letters() {
        let text = "שלום עולם";
        let line = line(text);
        let width = line.pieces[0].width;
        let first = line.mixed(&(0.."שלום".len())).unwrap();
        assert!(
            first[0].start > px(0.) && first[0].start < width,
            "{first:?}"
        );
        assert_eq!((first.len(), first[0].end), (1, width));
        assert_eq!(line.mixed(&(0..text.len())), Some(vec![px(0.)..width]));
        let sides = (line.index(px(-1.)), line.index(width + px(1.)));
        assert_eq!(sides, (text.len(), 0));
    }

    /// A paragraph of these parts. An empty one stands for a formula.
    fn flow(parts: &[(&str, Class, bool)]) -> Flow {
        let font = Face::Chat.font(&Default::default());
        let color = gpui::black();
        let mut text = String::new();
        let mut segments = Vec::new();
        for (part, class, marked) in parts {
            let start = text.len();
            match class {
                Class::Object(_) => text.push(ATOM),
                _ => text.push_str(part),
            }
            segments.push(Segment {
                range: start..text.len(),
                class: *class,
                size: px(14.),
                runs: vec![TextRun {
                    len: text.len() - start,
                    font: font.clone(),
                    ..Default::default()
                }],
                marked: *marked,
            });
        }
        Flow {
            start: Position::default(),
            text: text.into(),
            segments,
            objects: vec![Object {
                size: size(px(20.), px(10.)),
                percent: None,
                descent: px(2.),
                paint: Paint::Label("x".into(), color),
            }],
            links: Vec::new(),
            look: Look {
                font: font.clone(),
                mono: font,
                size: px(14.),
                line: px(20.),
                color,
                link: color,
                code: color,
                border: color,
                mark: color,
                selection: color,
            },
            align: Align::Start,
            wrap: true,
            selection: None,
            geometry: Default::default(),
            spoken: None,
            heading: None,
        }
    }

    /// The visible text of a row from left to right, each letter at its place.
    fn shown(flow: &Flow, line: &Line) -> String {
        let text = &flow.text[line.range.clone()];
        let mut letters: Vec<_> = (text.char_indices())
            .filter_map(|(at, c)| {
                let at = line.range.start + at;
                let spans = line.mixed(&(at..at + c.len_utf8())).unwrap();
                spans.first().map(|span| (span.start, c))
            })
            .collect();
        letters.sort_by_key(|letter| letter.0);
        letters.into_iter().map(|(_, c)| c).collect()
    }

    /// A wrapped Hebrew row ends at the right edge. Its last blank takes no room, also
    /// with a style of its own.
    #[test]
    fn wrapped_rows_from_right_to_left_stay_at_the_edge() {
        let text = |text| (text, Class::Text, false);
        for (parts, width) in [
            (vec![text("הפעלה תמשיך לפעול ברקע")], 90.),
            (
                vec![
                    text("שלום "),
                    (" ", Class::Text, true),
                    text("extraordinary"),
                ],
                90.,
            ),
            (
                vec![text("extraordinary "), text("שלום "), text("שלום")],
                90.,
            ),
        ] {
            let flow = flow(&parts);
            let laid = flow.lay_out(px(width), &system());
            assert!(laid.lines.len() > 1);
            let rtl = flow.right_to_left();
            for line in &laid.lines {
                let all = line.mixed(&line.range);
                let Some(all) = all else {
                    assert!(!rtl);
                    continue;
                };
                let left = all.iter().map(|span| span.start).min().unwrap();
                let right = all.iter().map(|span| span.end).max().unwrap();
                // A row can be wider by less than half a pixel, and then starts at zero.
                let edge = if rtl {
                    right - px(width).max(right - left)
                } else {
                    left
                };
                assert!(right - left <= px(width + 0.5), "{} {all:?}", flow.text);
                assert!(edge.abs() < px(0.01), "{} {all:?}", flow.text);
                let row = &flow.text[line.range.clone()];
                assert_eq!(shown(&flow, line).len(), row.trim_end().len(), "{row}");
            }
        }
    }

    /// Code, bold text and formulas follow the direction of the paragraph.
    #[test]
    fn pieces_of_a_hebrew_paragraph_go_from_right_to_left() {
        let text = |text| (text, Class::Text, false);
        let code = |text| (text, Class::Code, false);
        let formula = ("", Class::Object(0), false);
        for (parts, wanted) in [
            (vec![text("אב "), code("x y"), text(" גד")], "דג x y בא"),
            // Latin neighbors keep their order, and the blank between them.
            (
                vec![
                    text("אב "),
                    code("one"),
                    text(" and "),
                    code("two"),
                    text(" גד"),
                ],
                "דג one and two בא",
            ),
            // A blank belongs to the side of the Hebrew word.
            (vec![text("אב"), text(" see "), text("גד")], "דג see בא"),
            (
                vec![text("אב "), text("see"), text(" "), text("גד "), text("so")],
                "so דג see בא",
            ),
            (vec![text("אב "), formula, text(" גד")], "דג \u{fffc} בא"),
            // A piece can start with Latin letters or a number.
            (
                vec![text("אב "), code("x"), text(" 12 גד abc")],
                "abc דג 12 x בא",
            ),
            // In an English paragraph the pieces go from left to right.
            (
                vec![text("see "), text("אב 12"), text(" or "), text("גד so")],
                "see 12 בא or דג so",
            ),
        ] {
            let flow = flow(&parts);
            let laid = flow.lay_out(px(900.), &system());
            let line = &laid.lines[0];
            assert_eq!(shown(&flow, line), wanted);
            // A click finds the letters, and both ends.
            for (at, c) in flow.text.char_indices() {
                let span = &line.mixed(&(at..at + c.len_utf8())).unwrap()[0];
                let found = [span.start + px(0.5), span.end - px(0.5)].map(|x| line.index(x));
                // GPUI takes the end for all of the last Latin letter of a piece.
                let near = [at, at + c.len_utf8()];
                assert!(
                    near.iter().any(|at| found.contains(at)),
                    "{wanted}: {at} {found:?}"
                );
            }
            let (left, right) = (line.index(px(-5.)), line.index(px(905.)));
            let ends = if flow.right_to_left() {
                (right, left)
            } else {
                (left, right)
            };
            assert_eq!(ends, (0, flow.text.len()), "{wanted}");
        }
    }

    #[test]
    fn a_hebrew_row_that_starts_with_latin_letters_starts_at_the_right() {
        let flow = flow(&[("שלום עולם extra אבג", Class::Text, false)]);
        let laid = flow.lay_out(px(75.), &system());
        let rows: Vec<_> = laid.lines.iter().map(|line| shown(&flow, line)).collect();
        assert_eq!(rows, ["םלוע םולש", "גבא extra"]);
    }

    /// Arabic digits are no reason to cut the blanks at the end of a line of code.
    #[test]
    fn a_line_with_arabic_digits_keeps_its_last_blanks() {
        let mut flow = flow(&[("x ١٢ ٣٤  ", Class::Text, false)]);
        flow.wrap = false;
        let laid = flow.lay_out(px(900.), &system());
        let line = &laid.lines[0];
        assert!(line.rtl.is_none());
        assert_eq!(line.index(px(800.)), flow.text.len());
    }

    /// The marks in front of a piece must not show.
    #[test]
    fn marks_for_the_direction_take_no_room() {
        let shape = |text: &str| {
            let run = TextRun {
                len: text.len(),
                font: Face::Chat.font(&Default::default()),
                ..Default::default()
            };
            let lines = system().shape_text(text.to_owned().into(), px(14.), &[run], None, None);
            lines.unwrap().remove(0)
        };
        let plain = shape("אבג").width();
        for mark in ['\u{200e}', '\u{200f}'] {
            let line = shape(&format!("{mark}אבג"));
            assert!((line.width() - plain).abs() < px(0.01), "{mark:?}");
        }
    }
}
