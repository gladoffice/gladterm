//! Save a whole file or diff as one tall PNG. The window only hands over cheap
//! copies. Shaping, coloring and encoding run in the background, a few lines at
//! a time.
use super::{
    Kind, Load, Page, Preview, Views,
    data::{git::SplitLine, syntax},
    filename, git, mark_directions,
};
use crate::{
    capture::{Glyphs, Png, Scale, blend, color, fits},
    chat_view::{Draft, Snapshot, splits_operator},
    fonts::Face,
    i18n::tr,
    platform::{files::Place, text::Rasterizer},
    theme::{Color, Preferences, UiColors, library::Code as CodeColors, syntax::Ink},
};
use anyhow::{Result, anyhow, ensure};
use gpui::{
    App, AppContext, Bounds, Context, Font, FontId, Hsla, Pixels, PlatformTextSystem, Rgba,
    ShapedGlyph, SharedString, Task, TextRun, TextSystem, WindowTextSystem, WrappedLine, point, px,
    rgb, size,
};
use image::RgbImage;
use std::{fmt::Write as _, io::Write, ops::Range, path::PathBuf, sync::Arc};

const MAX_ROWS: usize = 10_000;
/// More text than this cannot fit, and coloring it would take too long.
const MAX_BYTES: usize = 4 * 1024 * 1024;
/// Longer lines wrap even if the view scrolls sideways.
const MAX_COLUMN: Pixels = px(2400.);
/// Colors depend on earlier lines, such as the start of a comment.
const CONTEXT: usize = 128 * 1024;
const PADDING: f32 = 12.;
const MARGIN: f32 = 8.;

enum Subject<'a> {
    Code(&'a Draft),
    Diff(&'a Preview),
}

impl Views {
    fn subject<'a>(&'a self, cx: &'a App) -> Option<Subject<'a>> {
        match (self.kind, self.page.as_ref()?) {
            (Kind::Editor, Load::Ready(Page::Editor(edit))) if self.editing_text() => {
                let draft = edit.whole_text()?.0.read(cx);
                (!draft.file().is_empty()).then_some(Subject::Code(draft))
            }
            (Kind::Git, Load::Ready(Page::Preview(page)))
                if page.doc.patch.is_some()
                    && !page.doc.rows.is_empty()
                    && !self.git_panel.files
                    && (!self.git_panel.source_open() || self.git_panel.patch_path().is_some()) =>
            {
                Some(Subject::Diff(page))
            }
            _ => None,
        }
    }

    /// What `capture` would save now, such as `main.rs:3-8` for selected lines.
    pub(crate) fn capture_title(&self, cx: &App) -> Option<SharedString> {
        let title = match self.subject(cx)? {
            Subject::Code(draft) => {
                filename(self.file.as_ref()?) + &line_suffix(&draft.selected_lines())
            }
            Subject::Diff(page) => {
                let mut title = String::from("Git · ");
                if let Some(path) = self.git_panel.patch_path() {
                    title.push_str(path);
                    return Some(title.into());
                }
                if let git::Mode::Commit(id) = &self.git {
                    title.push_str(&id[..8]);
                    // An empty line separates the fields from the message.
                    let message = &page.doc.patch.as_ref()?.message;
                    if let Some(subject) = message.iter().skip_while(|r| !r.text.is_empty()).nth(1)
                    {
                        title.push(' ');
                        title.push_str(&subject.text);
                    }
                } else if let git::Mode::Compare(from, to) = &self.git {
                    title.push_str(&format!("{}..{}", &from[..8], &to[..8]));
                } else {
                    title.push_str(tr("Worktree"));
                }
                if let Some(path) = self.file.as_ref().filter(|_| self.file_scope) {
                    title.push_str(" · ");
                    title.push_str(&filename(path));
                }
                title
            }
        };
        Some(title.into())
    }

    /// Save the open file or diff in the screenshot folder. Also returns the
    /// factor of the picture, `scale` or less.
    pub(crate) fn capture(
        &mut self,
        place: Place,
        scale: Scale,
        cx: &mut Context<Self>,
    ) -> Task<Result<(PathBuf, f32)>> {
        let prefs = cx.global::<Preferences>();
        let font = px(Face::Editor.size(prefs));
        let style = Style {
            text: cx.text_system().clone(),
            raster: cx.global::<Rasterizer>().0.clone(),
            face: Face::Editor.font(prefs),
            font,
            line: font + px(6.),
            ligatures: prefs.editor_ligatures,
        };
        match self.subject(cx) {
            Some(Subject::Code(draft)) => {
                let code = Code {
                    style,
                    file: draft.snapshot(cx),
                    selected: draft.selected_lines(),
                    wrap: prefs.editor_wrap,
                    colors: prefs.code(),
                };
                cx.background_spawn(async move { code.save(&place, scale) })
            }
            Some(Subject::Diff(page)) => {
                let diff = Diff::new(style, page, self.git_panel.split, prefs);
                cx.background_spawn(async move { diff.save(&place, scale) })
            }
            None => Task::ready(Err(anyhow!(tr("There is nothing to save here right now.")))),
        }
    }
}

fn line_suffix(lines: &[Range<usize>]) -> String {
    const SHOWN: usize = 3;
    let mut text = String::new();
    for (i, r) in lines.iter().take(SHOWN).enumerate() {
        text.push(if i == 0 { ':' } else { ',' });
        write!(text, "{}", r.start + 1).unwrap();
        if r.len() > 1 {
            write!(text, "-{}", r.end).unwrap();
        }
    }
    if lines.len() > SHOWN {
        text.push_str(",…");
    }
    text
}

fn ink(color: Hsla) -> u32 {
    let c = Rgba::from(color);
    [c.r, c.g, c.b]
        .iter()
        .fold(0, |rgb, v| rgb << 8 | (v * 255.).round() as u32)
}

fn fill(picture: &mut RgbImage, x: Range<u32>, y: Range<u32>, rgb: u32, alpha: u8) {
    for y in y.start..y.end.min(picture.height()) {
        for x in x.start..x.end.min(picture.width()) {
            blend(picture.get_pixel_mut(x, y), color(rgb), alpha);
        }
    }
}

/// Stream a picture. `paint` writes the rows between the top and bottom margins.
fn save(
    place: &Place,
    (width, height): (u32, u32),
    scale: Scale,
    background: u32,
    paint: impl FnOnce(&mut dyn Write) -> Result<()>,
) -> Result<(PathBuf, f32)> {
    let margin = scale.pixels(MARGIN);
    let mut file = Png::create(place)?;
    let mut writer = file.writer(width, height + 2 * margin)?;
    let mut stream = writer.stream_writer()?;
    let margin = RgbImage::from_pixel(width, margin, color(background));
    stream.write_all(margin.as_raw())?;
    paint(&mut stream)?;
    stream.write_all(margin.as_raw())?;
    stream.finish()?;
    writer.finish()?;
    Ok((file.save()?, scale.factor()))
}

#[derive(Clone, Debug, PartialEq)]
struct Span {
    range: Range<usize>,
    ink: u32,
    background: Option<u32>,
}

struct Style {
    text: Arc<TextSystem>,
    raster: Arc<dyn PlatformTextSystem>,
    face: Font,
    font: Pixels,
    line: Pixels,
    ligatures: bool,
}

/// One logical line, shaped like the view. Each part starts a new row and has
/// its byte offset in the line.
struct Line {
    parts: Vec<(usize, WrappedLine)>,
    spans: Vec<Span>,
    ink: u32,
}

impl Line {
    fn rows(&self) -> usize {
        self.parts
            .iter()
            .map(|(_, part)| part.wrap_boundaries().len() + 1)
            .sum()
    }

    fn width(&self) -> Pixels {
        self.parts
            .iter()
            .map(|(_, part)| part.width())
            .fold(px(0.), Pixels::max)
    }

    /// Byte index, row, the horizontal extent and baseline of every glyph.
    fn glyphs(
        &self,
        line: Pixels,
        mut visit: impl FnMut(usize, Range<f32>, Range<f32>, FontId, &ShapedGlyph, f32) -> Result<()>,
    ) -> Result<()> {
        let mut top = 0.;
        for (offset, part) in &self.parts {
            let layout = &part.unwrapped_layout;
            let baseline = f32::from((line + layout.ascent - layout.descent) / 2.);
            let mut wraps = part.wrap_boundaries().iter().peekable();
            let mut origin = px(0.);
            let mut glyphs = layout
                .runs
                .iter()
                .enumerate()
                .flat_map(|(r, run)| {
                    run.glyphs
                        .iter()
                        .enumerate()
                        .map(move |(g, glyph)| (r, g, run.font_id, glyph))
                })
                .peekable();
            while let Some((r, g, font, glyph)) = glyphs.next() {
                if wraps
                    .next_if(|w| (w.run_ix, w.glyph_ix) == (r, g))
                    .is_some()
                {
                    origin = glyph.position.x;
                    top += f32::from(line);
                }
                let end = glyphs.peek().map_or(layout.width, |next| next.3.position.x);
                visit(
                    offset + part.text_index(glyph.index),
                    f32::from(glyph.position.x - origin)..f32::from(end - origin),
                    top..top + f32::from(line),
                    font,
                    glyph,
                    top + baseline + f32::from(glyph.position.y),
                )?;
            }
            top += f32::from(line);
        }
        Ok(())
    }

    fn span(&self, index: usize) -> Option<&Span> {
        let i = self.spans.partition_point(|s| s.range.end <= index);
        self.spans.get(i).filter(|s| s.range.contains(&index))
    }

    /// Paint with the top left corner of the text at the pixels `x` and `y`.
    fn paint(
        &self,
        style: &Style,
        glyphs: &mut Glyphs,
        picture: &mut RgbImage,
        clip: Range<u32>,
        (x, y): (f32, f32),
    ) -> Result<()> {
        let factor = glyphs.scale.factor();
        let row = px(glyphs.scale.snap(f32::from(style.line)));
        if self.spans.iter().any(|s| s.background.is_some()) {
            self.glyphs(row, |index, xs, ys, _, _, _| {
                if let Some(rgb) = self.span(index).and_then(|s| s.background) {
                    let at = |v: f32| v.round().max(0.) as u32;
                    let xs = at(x + xs.start * factor)..at(x + xs.end * factor).min(clip.end);
                    let ys = at(y + ys.start * factor)..at(y + ys.end * factor);
                    fill(picture, xs, ys, rgb, 255);
                }
                Ok(())
            })?;
        }
        self.glyphs(row, |index, xs, _, font, glyph, baseline| {
            let rgb = self.span(index).map_or(self.ink, |s| s.ink);
            glyphs.paint(
                picture,
                clip.clone(),
                (x + xs.start * factor, y + baseline * factor),
                font,
                style.font,
                glyph,
                color(rgb),
            )
        })
    }
}

impl Style {
    // A color change ends a ligature in the view, so shape with the same runs.
    fn runs(&self, spans: &[Span], range: Range<usize>, ink: u32) -> Vec<TextRun> {
        let run = |len, ink, background: Option<u32>| TextRun {
            len,
            font: self.face.clone(),
            color: rgb(ink).into(),
            background_color: background.map(|c| rgb(c).into()),
            underline: None,
            strikethrough: None,
        };
        let mut runs = Vec::new();
        let mut at = range.start;
        let first = spans.partition_point(|s| s.range.end <= range.start);
        for span in spans[first..]
            .iter()
            .take_while(|s| s.range.start < range.end)
        {
            let start = span.range.start.max(at);
            let end = span.range.end.min(range.end);
            if at < start {
                runs.push(run(start - at, ink, None));
            }
            runs.push(run(end - start, span.ink, span.background));
            at = end;
        }
        if at < range.end {
            runs.push(run(range.end - at, ink, None));
        }
        runs
    }

    fn shape(
        &self,
        system: &WindowTextSystem,
        text: &str,
        spans: Vec<Span>,
        ink: u32,
        wrap: Pixels,
    ) -> Result<Line> {
        let shape = |range: Range<usize>, wrap| {
            let runs = self.runs(&spans, range.clone(), ink);
            let text = SharedString::new(&text[range]);
            let mut lines = system.shape_text(text, self.font, &runs, wrap, None)?;
            Ok::<_, anyhow::Error>(lines.remove(0))
        };
        let whole = shape(0..text.len(), Some(wrap))?;
        let breaks: Vec<usize> = whole
            .wrap_boundaries()
            .iter()
            .map(|w| whole.runs()[w.run_ix].glyphs[w.glyph_ix].index)
            .collect();
        let split = self.ligatures
            && !whole.has_rtl()
            && splits_operator(&breaks, |at| text.as_bytes().get(at).copied());
        let parts = if split {
            // Like the editor, shape each row again if a break divides an operator.
            let starts = [0].into_iter().chain(breaks.iter().copied());
            let ends = breaks.iter().copied().chain([text.len()]);
            starts
                .zip(ends)
                .map(|(start, end)| Ok((start, shape(start..end, None)?)))
                .collect::<Result<_>>()?
        } else {
            vec![(0, whole)]
        };
        Ok(Line { parts, spans, ink })
    }
}

struct Code {
    style: Style,
    file: Snapshot,
    /// Lines to save, or all of them if empty.
    selected: Vec<Range<usize>>,
    wrap: bool,
    colors: CodeColors,
}

struct CodeLine {
    line: Line,
    text: String,
    number: usize,
    /// The view splits very long lines. Only the first piece has a number.
    first: bool,
}

/// Syntax colors of the exported bytes, which start at `base` in the file.
struct Syntax {
    base: usize,
    spans: Vec<(Range<usize>, Ink)>,
}

impl Code {
    fn save(&self, place: &Place, scale: Scale) -> Result<(PathBuf, f32)> {
        let ranges = self.ranges();
        let too_large = || {
            anyhow!(tr(
                "This is too large for one picture. Select fewer lines, or wrap long lines."
            ))
        };
        let (first, last) = (ranges[0].start, ranges[ranges.len() - 1].end);
        let count: usize = if self.selected.is_empty() {
            self.file.text.line_of_byte(last) + 1
        } else {
            self.selected.iter().map(Range::len).sum()
        };
        ensure!(count <= MAX_ROWS && last - first <= MAX_BYTES, too_large());
        let syntax = self.syntax(first, last);
        let column = if self.wrap {
            self.file.column.unwrap_or(MAX_COLUMN).min(MAX_COLUMN)
        } else {
            MAX_COLUMN
        };
        // The PNG header needs the size, so shape everything once before painting.
        let (mut rows, mut width) = (0, px(0.));
        for block in ranges.iter().flat_map(|r| self.file.blocks(r.clone())) {
            for line in self.lines(block, &syntax, column)? {
                rows += line.line.rows();
                width = width.max(line.line.width());
            }
            ensure!(rows <= MAX_ROWS, too_large());
        }
        let left = PADDING + f32::from(self.file.gutter);
        let size = |scale: Scale| {
            let width = ((left + f32::from(width)) * scale.factor()).ceil() as u32;
            (
                width + scale.pixels(PADDING),
                rows as u32 * scale.pixels(f32::from(self.style.line)),
            )
        };
        let scale = scale.fit(size);
        let (width, height) = size(scale);
        ensure!(fits((width, height)), too_large());
        save(
            place,
            (width, height),
            scale,
            self.colors.background.0,
            |out| {
                let mut glyphs = Glyphs::new(self.style.raster.clone(), scale);
                for block in ranges.iter().flat_map(|r| self.file.blocks(r.clone())) {
                    let numbers = WindowTextSystem::new(self.style.text.clone());
                    for line in self.lines(block, &syntax, column)? {
                        let picture = self.paint(&line, &numbers, &mut glyphs, left, width)?;
                        out.write_all(picture.as_raw())?;
                    }
                }
                Ok(())
            },
        )
    }

    fn ranges(&self) -> Vec<Range<usize>> {
        let text = &self.file.text;
        if self.selected.is_empty() {
            return std::iter::once(0..text.byte_len()).collect();
        }
        let start = |line| {
            if line > text.line_of_byte(text.byte_len()) {
                text.byte_len()
            } else {
                text.byte_of_line(line)
            }
        };
        self.selected
            .iter()
            .map(|lines| start(lines.start)..start(lines.end))
            .collect()
    }

    fn syntax(&self, first: usize, last: usize) -> Syntax {
        let text = &self.file.text;
        let mut base = first.saturating_sub(CONTEXT);
        while !text.is_char_boundary(base) {
            base -= 1;
        }
        let base = text.byte_of_line(text.line_of_byte(base));
        // A huge line before the selection has no useful context.
        let base = if first - base > 2 * CONTEXT {
            first
        } else {
            base
        };
        let source = text.byte_slice(base..last).to_string();
        Syntax {
            base,
            spans: syntax::highlight(self.file.language, &source),
        }
    }

    fn lines(&self, block: Range<usize>, syntax: &Syntax, wrap: Pixels) -> Result<Vec<CodeLine>> {
        let rope = &self.file.text;
        let mut text = rope.byte_slice(block.clone()).to_string();
        // Only a whole file shows the empty line after its last line break.
        if (block.end < rope.byte_len() || !self.selected.is_empty()) && text.ends_with('\n') {
            text.pop();
        }
        let light = self.colors.background.is_light();
        let system = WindowTextSystem::new(self.style.text.clone());
        let number = rope.line_of_byte(block.start);
        let continued = block.start > 0 && rope.byte(block.start - 1) != b'\n';
        let mut at = block.start;
        text.split('\n')
            .enumerate()
            .map(|(i, line)| {
                let start = at - syntax.base;
                at += line.len() + 1;
                let line = line.strip_suffix('\r').unwrap_or(line);
                let end = start + line.len();
                let from = syntax.spans.partition_point(|(r, _)| r.end <= start);
                let spans = syntax.spans[from..]
                    .iter()
                    .take_while(|(r, _)| r.start < end)
                    .map(|(r, token)| Span {
                        range: r.start.max(start) - start..r.end.min(end) - start,
                        ink: ink(self.colors.syntax.paint(*token, light)),
                        background: None,
                    })
                    .collect();
                let foreground = self.colors.foreground.0;
                Ok(CodeLine {
                    line: self.style.shape(
                        &system,
                        &mark_directions(line),
                        spans,
                        foreground,
                        wrap,
                    )?,
                    text: line.to_owned(),
                    number: number + i,
                    first: i > 0 || !continued,
                })
            })
            .collect()
    }

    fn paint(
        &self,
        line: &CodeLine,
        system: &WindowTextSystem,
        glyphs: &mut Glyphs,
        left: f32,
        width: u32,
    ) -> Result<RgbImage> {
        let CodeLine {
            line,
            text,
            number,
            first,
        } = line;
        let scale = glyphs.scale;
        let factor = scale.factor();
        let stroke = scale.pixels(1.);
        let row = scale.pixels(f32::from(self.style.line));
        let height = line.rows() as u32 * row;
        let foreground = self.colors.foreground.0;
        let mut picture = RgbImage::from_pixel(width, height, color(self.colors.background.0));
        line.paint(
            &self.style,
            glyphs,
            &mut picture,
            scale.pixels(left)..width,
            (left * factor, 0.),
        )?;
        let divider = scale.pixels(left - 8.);
        fill(
            &mut picture,
            divider..divider + stroke,
            0..height,
            foreground,
            41,
        );
        if *first {
            // Only the first row of a wrapped line shows its indentation.
            let layout = &line.parts[0].1;
            let stop = layout.wrap_boundaries().first().map_or(layout.len(), |w| {
                layout.runs()[w.run_ix].glyphs[w.glyph_ix].index
            });
            for index in self.file.guides(text).take_while(|&i| i < stop) {
                let x = layout.unwrapped_layout.x_for_index(index);
                let x = ((left + f32::from(x)) * factor).ceil() as u32;
                fill(&mut picture, x..x + stroke, 0..row, foreground, 36);
            }
            let label = (number + 1).to_string();
            let ink = self.colors.line_number.0;
            let label = self.style.shape(system, &label, vec![], ink, Pixels::MAX)?;
            let x = (left - 30. - f32::from(label.width())) * factor;
            label.paint(&self.style, glyphs, &mut picture, 0..divider, (x, 0.))?;
        }
        let strip = Bounds::new(
            point(px(left - 9.), px(0.)),
            size(px(3.), px(height as f32 / factor)),
        );
        let light = self.colors.background.is_light();
        if let Some((mark, rgb)) = self.file.change_mark(*number, strip, light) {
            let at = |v: Pixels| scale.pixels(f32::from(v));
            let xs = at(mark.left())..at(mark.right());
            fill(
                &mut picture,
                xs,
                at(mark.top())..at(mark.bottom()),
                rgb,
                255,
            );
        }
        Ok(picture)
    }
}

struct DiffRow {
    text: String,
    spans: Vec<Span>,
    background: Option<u32>,
}

struct Diff {
    style: Style,
    rows: Vec<DiffRow>,
    split: Option<Vec<SplitLine>>,
    /// Shown last if the view has only the start of the diff.
    note: Option<DiffRow>,
    ui: UiColors,
}

impl Diff {
    fn new(style: Style, page: &Preview, split: bool, prefs: &Preferences) -> Self {
        let ui = prefs.colors().ui();
        let light = Color(ui.field).is_light();
        let palette = prefs.code().syntax;
        let patch = page.doc.patch.as_ref().expect("Git patch");
        let rows = page
            .doc
            .rows
            .iter()
            .zip(&patch.highlights)
            .map(|(row, changed)| {
                let mut spans: Vec<Span> = row
                    .spans
                    .iter()
                    .map(|(range, token)| Span {
                        range: range.clone(),
                        ink: ink(palette.paint(*token, light)),
                        background: None,
                    })
                    .collect();
                if let Some(changed) = changed {
                    // A changed line has one color.
                    let ink = spans[0].ink;
                    let background = Some(git::changed_background(&row.text, Color(ui.field)));
                    spans = [
                        (0..changed.start, None),
                        (changed.clone(), background),
                        (changed.end..row.text.len(), None),
                    ]
                    .into_iter()
                    .filter(|(range, _)| !range.is_empty())
                    .map(|(range, background)| Span {
                        range,
                        ink,
                        background,
                    })
                    .collect();
                }
                DiffRow {
                    text: row.text.clone(),
                    spans,
                    background: git::line_background(&row.text, Color(ui.field)),
                }
            })
            .collect();
        let note = page.doc.truncated.then(|| {
            let text = tr("The rest of this diff is too long to show.").to_owned();
            DiffRow {
                spans: vec![Span {
                    range: 0..text.len(),
                    ink: ui.warning,
                    background: None,
                }],
                text,
                background: None,
            }
        });
        Self {
            style,
            rows,
            split: split.then(|| patch.split.clone()),
            note,
            ui,
        }
    }

    fn items(&self) -> impl Iterator<Item = Item<'_>> {
        let count = self.split.as_ref().map_or(self.rows.len(), Vec::len);
        (0..count)
            .map(|i| match &self.split {
                None => Item::Full(&self.rows[i]),
                Some(split) => match split[i] {
                    SplitLine::Header(row) => Item::Full(&self.rows[row]),
                    SplitLine::Sides(pair) => Item::Sides(pair.map(|row| Some(&self.rows[row?]))),
                },
            })
            .chain(self.note.as_ref().map(Item::Full))
    }

    fn save(&self, place: &Place, scale: Scale) -> Result<(PathBuf, f32)> {
        // A diff is at most 256 KiB, so keep its layouts between both passes.
        let system = WindowTextSystem::new(self.style.text.clone());
        let shape = |row: &DiffRow, wrap| {
            let (spans, text) = (row.spans.clone(), &row.text);
            self.style.shape(&system, text, spans, self.ui.text, wrap)
        };
        // One row is as high as in the view. Its text is in the middle.
        let heights = |scale: Scale| {
            let line = scale.pixels(f32::from(self.style.line));
            let row = scale.pixels(git::row_height(f32::from(self.style.font)));
            (line, row - line)
        };
        let half_column = MAX_COLUMN / 2.;
        let (mut full, mut side) = (px(0.), px(0.));
        let (mut rows, mut items) = (0, 0);
        for item in self.items() {
            let count = match item {
                Item::Full(row) => {
                    let line = shape(row, MAX_COLUMN)?;
                    full = full.max(line.width());
                    line.rows()
                }
                Item::Sides(pair) => {
                    let mut count = 1;
                    for row in pair.into_iter().flatten() {
                        let line = shape(row, half_column)?;
                        side = side.max(line.width());
                        count = count.max(line.rows());
                    }
                    count
                }
            };
            rows += count;
            items += 1;
        }
        let size = |scale: Scale| {
            let text = |width: Pixels| {
                (f32::from(width) * scale.factor()).ceil() as u32 + 2 * scale.pixels(MARGIN)
            };
            // The left side ends with a border.
            let half = (text(side) + scale.pixels(1.)).max(text(full).div_ceil(2));
            let width = if self.split.is_some() {
                2 * half
            } else {
                text(full)
            };
            let (line, pad) = heights(scale);
            (width, rows as u32 * line + items * pad)
        };
        let scale = scale.fit(size);
        let (width, total) = size(scale);
        let half = width / 2;
        let (line, pad) = heights(scale);
        let (margin, border) = (scale.pixels(MARGIN), scale.pixels(1.));
        ensure!(
            rows <= MAX_ROWS && fits((width, total)),
            tr("This diff is too large for one picture. Open a single file instead.")
        );
        let field = self.ui.field;
        save(place, (width, total), scale, field, |out| {
            let mut glyphs = Glyphs::new(self.style.raster.clone(), scale);
            let y = pad as f32 / 2.;
            for item in self.items() {
                let cells = match item {
                    Item::Full(row) => vec![(0..width, row, shape(row, MAX_COLUMN)?)],
                    Item::Sides(pair) => [0..half - border, half..width]
                        .into_iter()
                        .zip(pair)
                        .filter_map(|(cell, row)| Some((cell, row?)))
                        .map(|(cell, row)| Ok((cell, row, shape(row, half_column)?)))
                        .collect::<Result<_>>()?,
                };
                let count = cells.iter().map(|c| c.2.rows()).max().unwrap_or(1);
                let mut picture =
                    RgbImage::from_pixel(width, count as u32 * line + pad, color(field));
                let bottom = picture.height();
                for (cell, row, line) in cells {
                    if let Some(rgb) = row.background {
                        fill(&mut picture, cell.clone(), 0..bottom, rgb, 255);
                    }
                    let at = ((cell.start + margin) as f32, y);
                    line.paint(&self.style, &mut glyphs, &mut picture, cell, at)?;
                }
                if let Item::Sides(_) = item {
                    let edge = half - border..half;
                    fill(&mut picture, edge, 0..bottom, self.ui.border, 255);
                }
                out.write_all(picture.as_raw())?;
            }
            Ok(())
        })
    }
}

#[derive(Clone, Copy)]
enum Item<'a> {
    Full(&'a DiffRow),
    Sides([Option<&'a DiffRow>; 2]),
}

#[cfg(test)]
// These are lists of line ranges.
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;

    const MARGIN: u32 = super::MARGIN as u32;

    fn style(prefs: &Preferences) -> Style {
        let raster = crate::platform::text::rasterizer();
        let text = Arc::new(TextSystem::new(raster.clone()));
        crate::fonts::register(&text).unwrap();
        let font = px(Face::Editor.size(prefs));
        Style {
            text,
            raster,
            face: Face::Editor.font(prefs),
            font,
            line: font + px(6.),
            ligatures: prefs.editor_ligatures,
        }
    }

    fn code(prefs: &Preferences, text: &str, wrap: Option<f32>, selected: &[Range<usize>]) -> Code {
        Code {
            style: style(prefs),
            file: Snapshot::sample(text, "Rust", px(50.), wrap.map(px)),
            selected: selected.to_vec(),
            wrap: wrap.is_some(),
            colors: prefs.code(),
        }
    }

    fn open((path, _): (PathBuf, f32)) -> RgbImage {
        assert_eq!(path.extension().unwrap(), "png");
        image::open(path).unwrap().into_rgb8()
    }

    fn crop(picture: &RgbImage, y: u32, height: u32) -> RgbImage {
        image::imageops::crop_imm(picture, 0, y, picture.width(), height).to_image()
    }

    #[test]
    fn a_title_shows_the_selected_lines() {
        assert_eq!(line_suffix(&[]), "");
        assert_eq!(line_suffix(&[4..5]), ":5");
        assert_eq!(line_suffix(&[2..8, 11..12]), ":3-8,12");
        assert_eq!(line_suffix(&[0..1, 2..3, 4..5, 6..7]), ":1,3,5,…");
    }

    #[test]
    fn selected_lines_match_the_same_rows_of_the_whole_file() {
        let prefs = Preferences::default();
        let dir = tempfile::tempdir().unwrap();
        let place = Place::Folder(dir.path().to_str().unwrap().into());
        let text = "/* 你好\n   comment 😀 */\nfn main() {\n\tlet x = 1; // é\n}\n";
        let whole = open(
            code(&prefs, text, None, &[])
                .save(&place, Scale::new(1.))
                .unwrap(),
        );
        let part = open(
            code(&prefs, text, None, &[1..2, 3..5])
                .save(&place, Scale::new(1.))
                .unwrap(),
        );
        // The whole file also shows the empty line after its last line break.
        let row = u32::from(prefs.editor_size) + 6;
        assert_eq!(whole.height(), 6 * row + 2 * MARGIN);
        assert_eq!(part.height(), 3 * row + 2 * MARGIN);
        let same = |line, at| {
            let mut a = crop(&whole, MARGIN + line * row, row);
            let mut b = crop(&part, MARGIN + at * row, row);
            let width = a.width().min(b.width());
            for picture in [&mut a, &mut b] {
                *picture = image::imageops::crop_imm(picture, 0, 0, width, row).to_image();
            }
            assert!(a == b, "line {line}");
        };
        // The second line stays a comment although its start is not selected.
        same(1, 0);
        same(3, 1);
        same(4, 2);
        assert_eq!(dir.path().read_dir().unwrap().count(), 2);
    }

    /// On Linux its rows start at the left end, so their breaks run backward through
    /// the text.
    #[test]
    fn marks_after_a_hebrew_letter_wrap_without_a_shape_for_each_row() {
        let style = style(&Preferences::default());
        let system = WindowTextSystem::new(style.text.clone());
        let text = format!("א{}", "!".repeat(60));
        let line = style.shape(&system, &text, vec![], 0, px(120.)).unwrap();
        if cfg!(target_os = "linux") {
            assert_eq!(line.parts.len(), 1);
        }
        assert!(line.rows() > 3);
    }

    #[test]
    fn a_sharper_picture_has_the_same_layout() {
        let prefs = Preferences::default();
        let dir = tempfile::tempdir().unwrap();
        let place = Place::Folder(dir.path().to_str().unwrap().into());
        let code = code(&prefs, "fn main() {\n    let x = 1;\n}\n", None, &[]);
        let one = open(code.save(&place, Scale::new(1.)).unwrap());
        let (path, factor) = code.save(&place, Scale::new(2.)).unwrap();
        assert_eq!(factor, 2.);
        let two = open((path, factor));
        assert_eq!(two.height(), 2 * one.height());
        assert!(two.width().abs_diff(2 * one.width()) <= 1);
        // The line between the numbers and the text keeps its place.
        let divider = PADDING as u32 + 50 - 8;
        let at = |picture: &RgbImage, x| *picture.get_pixel(x, picture.height() / 2);
        let ink = at(&one, divider);
        assert_ne!(ink, at(&one, divider - 1));
        assert_eq!([0, 1].map(|x| at(&two, 2 * divider + x)), [ink; 2]);
        // At 1.25 every row still has the same whole number of pixels.
        let row = Scale::new(1.25).pixels(f32::from(code.style.line));
        let quarter = open(code.save(&place, Scale::new(1.25)).unwrap());
        assert_eq!(quarter.height(), 4 * row + 2 * 10);
    }

    #[test]
    fn long_lines_wrap_or_widen_without_losing_text() {
        let mut prefs = Preferences::default();
        for family in ["JetBrains Mono", "Inter"] {
            prefs.editor_family = family.into();
            let text = "中文 word => ".repeat(120);
            let system = |code: &Code| WindowTextSystem::new(code.style.text.clone());
            for wrap in [Some(300.), None] {
                let code = code(&prefs, &text, wrap, &[]);
                let column = wrap.map_or(MAX_COLUMN, px);
                let line = code
                    .style
                    .shape(&system(&code), &text, vec![], 0, column)
                    .unwrap();
                assert!(line.rows() > 1);
                let (mut last, mut right) = (0, 0_f32);
                line.glyphs(code.style.line, |index, xs, _, _, _, _| {
                    last = last.max(index);
                    if text.as_bytes()[index] != b' ' {
                        right = right.max(xs.end);
                    }
                    Ok(())
                })
                .unwrap();
                assert_eq!(last, text.len() - 1);
                assert!(right <= f32::from(column) + 1., "{family} {right}");
            }
        }
    }

    #[test]
    fn a_picture_that_is_too_large_leaves_no_file() {
        let prefs = Preferences::default();
        let dir = tempfile::tempdir().unwrap();
        let place = Place::Folder(dir.path().to_str().unwrap().into());
        let text = "x\n".repeat(MAX_ROWS);
        let error = code(&prefs, &text, None, &[])
            .save(&place, Scale::new(1.))
            .unwrap_err();
        assert!(error.to_string().contains("Select fewer lines"));
        code(&prefs, &text, None, &[9_000..9_010])
            .save(&place, Scale::new(1.))
            .unwrap();
        // One long line makes every row wide.
        let wide = "y".repeat(400) + "\n" + &"x\n".repeat(9_000);
        assert!(
            code(&prefs, &wide, None, &[])
                .save(&place, Scale::new(1.))
                .is_err()
        );
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }

    #[test]
    #[ignore = "benchmark: run with --release -- --ignored --nocapture"]
    fn save_five_thousand_lines_of_rust() {
        let prefs = Preferences::default();
        let source = include_str!("../views.rs").repeat(9);
        let text: String = source.split_inclusive('\n').take(5000).collect();
        let dir = tempfile::tempdir().unwrap();
        for wrap in [Some(300.), Some(900.), None] {
            let code = code(&prefs, &text, wrap, &[]);
            let start = std::time::Instant::now();
            let syntax = code.syntax(0, text.len());
            let colored = start.elapsed();
            let column = wrap.map_or(MAX_COLUMN, px);
            for block in code.file.blocks(0..text.len()) {
                code.lines(block, &syntax, column).unwrap();
            }
            let shaped = start.elapsed() - colored;
            let start = std::time::Instant::now();
            let (path, _) = code
                .save(
                    &Place::Folder(dir.path().to_str().unwrap().into()),
                    Scale::new(1.),
                )
                .unwrap();
            let total = start.elapsed();
            let size = image::image_dimensions(&path).unwrap();
            let bytes = path.metadata().unwrap().len();
            println!(
                "{wrap:?}: color {colored:?}, shape {shaped:?}, all {total:?}, {size:?}, {bytes} bytes"
            );
        }
    }

    #[test]
    fn a_split_diff_puts_both_sides_in_one_row() {
        let prefs = Preferences::default();
        let dir = tempfile::tempdir().unwrap();
        let place = Place::Folder(dir.path().to_str().unwrap().into());
        let base = Color(prefs.colors().ui().field);
        let row = |text: &str| DiffRow {
            text: text.into(),
            spans: vec![],
            background: git::line_background(text, base),
        };
        let diff = |split| Diff {
            style: style(&prefs),
            rows: vec![row("@@ -1 +1 @@"), row("-旧"), row("+新 value")],
            split,
            note: None,
            ui: prefs.colors().ui(),
        };
        let unified = open(diff(None).save(&place, Scale::new(1.)).unwrap());
        let sides = vec![SplitLine::Header(0), SplitLine::Sides([Some(1), Some(2)])];
        let split = open(diff(Some(sides)).save(&place, Scale::new(1.)).unwrap());
        let height = git::row_height(prefs.editor_size.into()) as u32;
        assert_eq!(unified.height(), 3 * height + 2 * MARGIN);
        assert_eq!(split.height(), 2 * height + 2 * MARGIN);
        let background = |text| color(git::line_background(text, base).unwrap());
        let y = MARGIN + height;
        assert_eq!(*unified.get_pixel(1, y), background("-"));
        assert_eq!(*unified.get_pixel(1, y + height), background("+"));
        assert_eq!(*split.get_pixel(1, y), background("-"));
        assert_eq!(*split.get_pixel(split.width() - 1, y), background("+"));
    }
}
