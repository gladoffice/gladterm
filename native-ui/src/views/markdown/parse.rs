//! Turn Markdown into a flat list of rows. Lists, quotes and alerts become
//! frames around their rows, so a long list or table is as cheap to scroll as
//! many short paragraphs.
use super::html::{self, Token};
use pulldown_cmark::{
    Alignment, BlockQuoteKind, CodeBlockKind, Event, HeadingLevel, LinkType, Options, Parser, Tag,
    TagEnd, TextMergeWithOffset,
};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
    sync::Arc,
};

/// A deeper quote or list adds no more indentation.
const DEPTH: usize = 16;
/// Longer text continues in another row, so each row stays cheap to lay out.
const LONG: usize = 16 * 1024;
/// The cells beyond this many in one row are not shown.
const COLUMNS: usize = 256;
/// Split long code so only the visible part is laid out.
pub(super) const CODE_ROWS: usize = 40;
/// The object replacement character holds the place of an atom.
pub(super) const ATOM: char = '\u{fffc}';

#[derive(Default)]
pub(super) struct Document {
    pub(super) rows: Vec<Row>,
    /// GitHub heading slugs, explicit ids and footnotes.
    pub(super) anchors: HashMap<String, usize>,
    /// Whether each `<details>` starts open.
    pub(super) details: Vec<bool>,
    /// A title or table was too long to show all of it.
    pub(super) cut: bool,
}

pub(super) struct Row {
    pub(super) frames: Vec<Frame>,
    /// Leading frames that continue from the previous row.
    pub(super) shared: usize,
    pub(super) kind: Kind,
    /// Space above, in units of the text size.
    pub(super) gap: f32,
    pub(super) details: Vec<usize>,
    pub(super) source: usize,
    pub(super) small: bool,
    /// Everything that affects the row's appearance.
    pub(super) hash: u64,
}

#[derive(Clone, Hash)]
pub(super) struct Frame {
    id: usize,
    pub(super) kind: FrameKind,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum FrameKind {
    Quote,
    Alert(Alert),
    Item(Option<Marker>),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Alert {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Marker {
    Bullet(usize),
    /// The number and the nesting level of its ordered list.
    Number(u64, usize),
    Task(bool, Place),
}

/// Where the brackets of a task are in the source. The row looks the same
/// wherever they are.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Place(pub(super) usize);

impl Hash for Place {
    fn hash<H: Hasher>(&self, _: &mut H) {}
}

#[derive(Hash)]
pub(super) enum Kind {
    Heading(u8, Inline, Align),
    Paragraph(Inline, Align),
    Code(Arc<Code>, Range<usize>),
    Table(Arc<Table>, usize),
    Math(Arc<str>),
    Diagram(Arc<str>),
    AlertTitle(Alert),
    /// The first line of a `<details>` element.
    Summary(Inline, usize),
    Rule,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum Align {
    /// Follow the direction of the text.
    #[default]
    Start,
    Left,
    Center,
    Right,
}

pub(super) struct Code {
    pub(super) language: String,
    pub(super) text: String,
    /// Byte ranges without line endings.
    pub(super) lines: Vec<Range<usize>>,
    pub(super) widest: usize,
    hash: u64,
}

pub(super) struct Table {
    pub(super) align: Vec<Align>,
    pub(super) rows: Vec<Vec<Inline>>,
    pub(super) header: bool,
    /// For each column, the rows that can decide its width.
    pub(super) decisive: Vec<Vec<usize>>,
    hash: u64,
}

impl Code {
    pub(super) fn key(&self) -> u64 {
        self.hash
    }

    pub(super) fn part(&self, lines: &Range<usize>) -> &str {
        &self.text[self.lines[lines.start].start..self.lines[lines.end - 1].end]
    }
}

impl Table {
    pub(super) fn key(&self) -> u64 {
        self.hash
    }

    /// Estimate widths without fonts. The longest texts and words are enough.
    fn find_decisive(&mut self) {
        use unicode_width::UnicodeWidthStr;
        let mut longest = vec![[(0, 0); 2]; self.align.len()];
        self.decisive = vec![vec![0]; self.align.len()];
        for (row, cells) in self.rows.iter().enumerate() {
            for (column, cell) in cells.iter().enumerate() {
                let words = cell.text.split_whitespace().map(|word| word.width());
                let widths = [cell.text.width(), words.max().unwrap_or(0)];
                for (best, width) in longest[column].iter_mut().zip(widths) {
                    *best = (*best).max((width, row));
                }
                // Formulas and pictures are wider than their one character.
                if !cell.atoms.is_empty() && self.decisive[column].len() < 16 {
                    self.decisive[column].push(row);
                }
            }
        }
        for (rows, longest) in self.decisive.iter_mut().zip(longest) {
            rows.extend(longest.map(|(_, row)| row));
            rows.sort_unstable();
            rows.dedup();
        }
    }
}

// Each row of a table refers to all of it, so hash the contents only once.
impl Hash for Code {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hash.hash(state);
    }
}

impl Hash for Table {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hash.hash(state);
    }
}

fn digest(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

#[derive(Clone, Debug, Default, Hash)]
pub(super) struct Inline {
    pub(super) text: String,
    /// Cover the whole text.
    pub(super) spans: Vec<(usize, Style)>,
    /// One for each `ATOM` in the text.
    pub(super) atoms: Vec<Atom>,
    pub(super) links: Vec<Arc<str>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Style {
    pub(super) bold: bool,
    pub(super) italic: bool,
    pub(super) strike: bool,
    pub(super) underline: bool,
    pub(super) mark: bool,
    pub(super) code: bool,
    pub(super) key: bool,
    /// Raised or lowered text.
    pub(super) shift: i8,
    pub(super) link: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Hash)]
pub(super) enum Atom {
    Math(Arc<str>),
    Picture(Arc<Picture>),
    /// Marks the text that stands for a picture that is not loaded.
    Remote,
    /// Leads from a footnote back to its reference.
    Back,
}

#[derive(Debug, PartialEq, Hash)]
pub(super) struct Picture {
    pub(super) path: String,
    pub(super) dark: Option<String>,
    pub(super) alt: String,
    pub(super) width: Option<Length>,
    pub(super) height: Option<Length>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Length {
    Pixels(u16),
    Percent(u16),
}

impl Length {
    fn parse(value: &str) -> Option<Self> {
        let value = value.trim();
        let (number, percent) = match value.strip_suffix('%') {
            Some(number) => (number, true),
            None => (value.trim_end_matches("px"), false),
        };
        let number = number.trim().parse::<f32>().ok()?.round() as u16;
        (number > 0).then_some(if percent {
            Self::Percent(number.min(100))
        } else {
            Self::Pixels(number)
        })
    }
}

impl Inline {
    fn push(&mut self, text: &str, style: Style) {
        if text.is_empty() {
            return;
        }
        self.text.push_str(text);
        match self.spans.last_mut() {
            Some((length, last)) if *last == style => *length += text.len(),
            _ => self.spans.push((text.len(), style)),
        }
    }

    fn truncate(&mut self, length: usize) {
        self.text.truncate(length);
        let mut left = length;
        self.spans.retain_mut(|(size, _)| {
            *size = (*size).min(left);
            left -= *size;
            *size > 0
        });
    }

    fn trim(&mut self) {
        let end = self.text.trim_end_matches([' ', '\n']).len();
        self.truncate(end);
        let start = self.text.len() - self.text.trim_start_matches([' ', '\n']).len();
        if start > 0 {
            self.text.drain(..start);
            let mut left = start;
            self.spans.retain_mut(|(size, _)| {
                let used = left.min(*size);
                *size -= used;
                left -= used;
                *size > 0
            });
        }
    }

    /// Plain text for the clipboard. Formulas copy their source.
    pub(super) fn copy(&self, range: Range<usize>) -> String {
        let mut atoms = self.atoms.iter().skip(
            self.text[..range.start]
                .chars()
                .filter(|c| *c == ATOM)
                .count(),
        );
        let mut result = String::with_capacity(range.len());
        for c in self.text[range].chars() {
            if c != ATOM {
                result.push(c);
                continue;
            }
            match atoms.next() {
                Some(Atom::Math(source)) => {
                    result.push('$');
                    result.push_str(source);
                    result.push('$');
                }
                Some(Atom::Picture(picture)) => result.push_str(&picture.alt),
                _ => {}
            }
        }
        result
    }
}

/// An open HTML element and what closing it has to undo.
struct Element {
    name: String,
    undo: Undo,
}

enum Undo {
    Style(Style),
    Link(Option<Arc<str>>),
    Block(Option<Align>, Leaf),
    Code,
    Details,
    Frame,
    List,
    Table,
    /// A table inside of a cell.
    Inner,
    Item,
    Cell(Style, Option<Align>),
    Picture,
}

#[derive(Clone, Copy, PartialEq)]
enum Leaf {
    Paragraph,
    Heading(u8),
    Summary,
    Cell,
}

struct List {
    next: Option<u64>,
    level: usize,
    items: usize,
    loose: bool,
}

struct Builder<'a> {
    wanted: &'a dyn Fn() -> bool,
    document: Document,
    at: usize,
    frames: Vec<Frame>,
    /// Frames beyond `DEPTH`, which are counted but not shown.
    skipped: usize,
    next_frame: usize,
    lists: Vec<List>,
    /// Whether the current item has shown a row.
    item_started: bool,
    details: Vec<usize>,
    inline: Inline,
    style: Style,
    /// The target for new text. Each block has its own list of links.
    link: Option<Arc<str>>,
    leaf: Leaf,
    align: Option<Align>,
    elements: Vec<Element>,
    /// The HTML depth at which each Markdown container began.
    containers: Vec<usize>,
    table: Option<Table>,
    cells: Vec<Inline>,
    /// Open tables inside of a cell. Their text joins the cell.
    inner: usize,
    /// The lines of an open HTML block, and where each starts in it and in the source.
    html: String,
    html_lines: Vec<(usize, usize)>,
    /// The language and text of an open code block.
    code: Option<(String, String)>,
    /// The address and alternative text of an open image.
    image: Option<(String, String)>,
    picture: Option<Sources>,
    anchors: HashMap<String, usize>,
    pending_anchors: Vec<String>,
    footnotes: Footnotes,
    small: bool,
    bottom: f32,
}

#[derive(Default)]
struct Sources {
    light: Option<String>,
    dark: Option<String>,
}

#[derive(Default)]
struct Footnotes {
    numbers: HashMap<String, usize>,
    names: Vec<String>,
    /// Definitions appear at the end, in the order of their first reference.
    definitions: HashMap<String, Range<usize>>,
}

fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_MATH
        | Options::ENABLE_GFM
}

/// What ends the language after the fence of a code block.
const INFO: [char; 4] = [' ', ',', '{', '\t'];

/// Whether the document leaves out or changes a part of its source: HTML, front
/// matter, images, titles of links and definitions, which also serve as comments.
pub(super) fn conceals(source: &str) -> bool {
    let parser = pulldown_cmark::Parser::new_ext(source, options());
    let defines = parser.reference_definitions().iter().next().is_some();
    let mut cell = 0;
    defines
        || parser.into_offset_iter().any(|(event, range)| match event {
            Event::Html(_)
            | Event::InlineHtml(_)
            | Event::Start(Tag::MetadataBlock(_) | Tag::FootnoteDefinition(_)) => true,
            // A picture takes the place of its text.
            Event::Start(Tag::Image { .. }) => true,
            Event::Start(Tag::Link { title, .. }) => !title.is_empty(),
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                let rest = info.trim_start_matches(|c| !INFO.contains(&c));
                rest.contains(|c| !INFO.contains(&c))
            }
            Event::End(TagEnd::TableCell) => {
                cell = range.end;
                false
            }
            // The table has no place for more cells than its header.
            Event::End(TagEnd::TableRow) => {
                let rest = source.get(cell..range.end).unwrap_or_default();
                rest.contains(|c: char| c != '|' && !c.is_whitespace())
            }
            _ => false,
        })
}

/// The source itself as one block of code.
pub(super) fn literal(source: &str) -> String {
    let runs = source.split(|c| c != '`').map(str::len);
    let fence = "`".repeat(runs.max().unwrap_or(0).max(2) + 1);
    format!("{fence}markdown\n{source}\n{fence}\n")
}

/// Returns nothing once the document is no longer wanted.
pub(super) fn parse(source: &str, wanted: &dyn Fn() -> bool) -> Option<Document> {
    let mut builder = Builder {
        wanted,
        document: Document::default(),
        at: 0,
        frames: Vec::new(),
        skipped: 0,
        next_frame: 0,
        lists: Vec::new(),
        item_started: true,
        details: Vec::new(),
        inline: Inline::default(),
        style: Style::default(),
        link: None,
        leaf: Leaf::Paragraph,
        align: None,
        elements: Vec::new(),
        containers: Vec::new(),
        table: None,
        cells: Vec::new(),
        inner: 0,
        html: String::new(),
        html_lines: Vec::new(),
        code: None,
        image: None,
        picture: None,
        anchors: HashMap::new(),
        pending_anchors: Vec::new(),
        footnotes: Footnotes::default(),
        small: false,
        bottom: 0.,
    };
    let events: Vec<_> =
        TextMergeWithOffset::new(Parser::new_ext(source, options()).into_offset_iter())
            .take_while(|_| wanted())
            .collect();
    let mut index = 0;
    while index < events.len() && wanted() {
        if let (Event::Start(Tag::FootnoteDefinition(name)), _) = &events[index] {
            let end = events[index..]
                .iter()
                .position(|(e, _)| matches!(e, Event::End(TagEnd::FootnoteDefinition)))
                .map_or(events.len(), |n| index + n);
            builder
                .footnotes
                .definitions
                .entry(name.to_string())
                .or_insert(index + 1..end);
            index = end + 1;
            continue;
        }
        let (event, range) = &events[index];
        builder.event(event, range);
        index += 1;
    }
    builder.close_elements(0);
    builder.flush();
    builder.footnotes(&events);
    wanted().then_some(builder.document)
}

impl Builder<'_> {
    fn event(&mut self, event: &Event<'_>, range: &Range<usize>) {
        self.at = range.start;
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(*tag),
            Event::Text(text) => {
                if let Some((_, code)) = &mut self.code {
                    code.push_str(text);
                } else if let Some((_, alt)) = &mut self.image {
                    alt.push_str(text);
                } else {
                    self.text(&clean(text));
                }
            }
            Event::Code(text) => {
                if let Some((_, alt)) = &mut self.image {
                    return alt.push_str(text);
                }
                let style = Style {
                    code: true,
                    ..self.style
                };
                self.push(&clean(text), style);
            }
            Event::InlineMath(source) => {
                // GitHub also accepts $`…`$ where dollar signs are ambiguous.
                let source = source
                    .strip_prefix('`')
                    .and_then(|s| s.strip_suffix('`'))
                    .unwrap_or(source);
                self.math(source);
            }
            Event::DisplayMath(source) => {
                if self.table.is_some() {
                    self.math(source.trim());
                } else {
                    self.flush();
                    self.code = Some(("math".to_owned(), source.trim().to_owned()));
                    self.end_code();
                }
            }
            // A tag, comment or script can cover several lines.
            Event::Html(source) => {
                self.html_lines.push((self.html.len(), range.start));
                self.html.push_str(source);
            }
            Event::InlineHtml(source) => self.html(source, &[(0, range.start)]),
            Event::FootnoteReference(name) => self.footnote_reference(name),
            Event::SoftBreak => match &mut self.image {
                Some((_, alt)) => alt.push(' '),
                None => self.push(" ", self.style),
            },
            Event::HardBreak => self.push("\n", self.style),
            Event::Rule => {
                self.flush();
                self.row(Kind::Rule, 1.5, 1.5);
            }
            Event::TaskListMarker(done) if self.table.is_some() => {
                self.push(if *done { "[x] " } else { "[ ] " }, Style::default());
            }
            Event::TaskListMarker(done) => {
                if let Some(Frame {
                    kind: FrameKind::Item(marker),
                    ..
                }) = self.frames.last_mut()
                {
                    *marker = Some(Marker::Task(*done, Place(range.end - 3)));
                }
            }
        }
    }

    fn start(&mut self, tag: &Tag<'_>) {
        match tag {
            Tag::Paragraph => {
                if let Some(list) = self.lists.last_mut() {
                    list.loose = true;
                }
                self.separate();
                self.containers.push(self.elements.len());
            }
            Tag::Heading { level, .. } => {
                self.flush();
                self.leaf = Leaf::Heading(level_number(*level));
                self.containers.push(self.elements.len());
            }
            Tag::BlockQuote(kind) => {
                self.flush();
                self.containers.push(self.elements.len());
                let alert = kind.map(|kind| match kind {
                    BlockQuoteKind::Note => Alert::Note,
                    BlockQuoteKind::Tip => Alert::Tip,
                    BlockQuoteKind::Important => Alert::Important,
                    BlockQuoteKind::Warning => Alert::Warning,
                    BlockQuoteKind::Caution => Alert::Caution,
                });
                self.quote(alert);
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                let language = match kind {
                    // Attributes such as `rust,ignore` or `js {1,3}` follow.
                    CodeBlockKind::Fenced(info) => {
                        info.split(INFO).next().unwrap_or("").to_ascii_lowercase()
                    }
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some((language, String::new()));
            }
            Tag::MetadataBlock(_) => {
                self.flush();
                self.code = Some(("yaml".to_owned(), String::new()));
            }
            Tag::HtmlBlock => self.separate(),
            Tag::List(start) => {
                self.flush();
                self.list(*start);
            }
            Tag::Item => {
                self.flush();
                self.containers.push(self.elements.len());
                if self.table.is_some() {
                    self.cell_item();
                } else {
                    self.item();
                    // No HTML tag has this name.
                    self.open("*", Undo::Item);
                }
            }
            Tag::Table(_) if self.table.is_some() => {
                self.separate();
                self.inner += 1;
            }
            Tag::Table(align) => {
                self.flush();
                self.table = Some(Table {
                    align: align
                        .iter()
                        .map(|a| match a {
                            Alignment::Center => Align::Center,
                            Alignment::Right => Align::Right,
                            Alignment::Left => Align::Left,
                            Alignment::None => Align::Start,
                        })
                        .collect(),
                    rows: Vec::new(),
                    header: true,
                    decisive: Vec::new(),
                    hash: 0,
                });
            }
            Tag::TableHead | Tag::TableRow => {}
            Tag::TableCell => {
                if self.inner == 0 {
                    self.leaf = Leaf::Cell;
                }
                self.containers.push(self.elements.len());
            }
            Tag::Emphasis | Tag::Strong | Tag::Strikethrough => {
                let old = self.style;
                match tag {
                    Tag::Emphasis => self.style.italic = true,
                    Tag::Strong => self.style.bold = true,
                    _ => self.style.strike = true,
                }
                self.open("", Undo::Style(old));
            }
            Tag::Link {
                dest_url,
                link_type,
                ..
            } => {
                let target = if *link_type == LinkType::Email {
                    format!("mailto:{dest_url}")
                } else {
                    dest_url.to_string()
                };
                self.link(target);
            }
            Tag::Image { dest_url, .. } if self.image.is_none() => {
                self.image = Some((dest_url.to_string(), String::new()));
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => {
                self.close_container();
                self.flush();
            }
            TagEnd::Heading(_) => {
                self.close_container();
                self.flush();
                self.leaf = Leaf::Paragraph;
            }
            TagEnd::BlockQuote(_) => {
                self.close_container();
                self.flush();
                self.pop_frame();
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
            }
            TagEnd::Item => {
                self.close_container();
                self.flush();
            }
            TagEnd::HtmlBlock => {
                let source = std::mem::take(&mut self.html);
                let lines = std::mem::take(&mut self.html_lines);
                self.html(&source, &lines);
                self.flush();
            }
            TagEnd::CodeBlock => self.end_code(),
            TagEnd::MetadataBlock(_) => {
                let id = self.document.details.len();
                self.document.details.push(false);
                let mut label = Inline::default();
                label.push(crate::i18n::tr("Front matter"), Style::default());
                self.row(Kind::Summary(label, id), 1., 0.75);
                self.details.push(id);
                self.end_code();
                self.details.pop();
            }
            TagEnd::Image => {
                if let Some((address, alt)) = self.image.take() {
                    self.show_picture(address, None, clean(&alt), "");
                }
            }
            TagEnd::Table if self.inner > 0 => self.end_inner(),
            TagEnd::TableHead | TagEnd::TableRow if self.inner > 0 => self.separate(),
            TagEnd::TableCell if self.inner > 0 => {
                self.close_container();
                self.space();
            }
            TagEnd::Table => self.end_table(),
            TagEnd::TableHead | TagEnd::TableRow => self.end_table_row(),
            TagEnd::TableCell => {
                self.close_container();
                self.end_cell(None);
            }
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link => {
                // An HTML element opened inside ends with its parent.
                if let Some(at) = self.elements.iter().rposition(|e| e.name.is_empty()) {
                    self.close_elements(at);
                }
            }
            _ => {}
        }
    }

    fn open(&mut self, name: &str, undo: Undo) {
        self.elements.push(Element {
            name: name.to_owned(),
            undo,
        });
    }

    fn close_container(&mut self) {
        let depth = self.containers.pop().unwrap_or(0);
        self.close_elements(depth);
    }

    fn close_elements(&mut self, depth: usize) {
        while self.elements.len() > depth {
            let element = self.elements.pop().unwrap();
            match element.undo {
                Undo::Style(style) => self.style = style,
                Undo::Link(link) => self.link = link,
                Undo::Block(align, leaf) => {
                    self.flush();
                    self.align = align;
                    self.leaf = leaf;
                }
                Undo::Code => self.end_code(),
                Undo::Details => {
                    self.flush();
                    self.details.pop();
                }
                Undo::Frame => {
                    self.flush();
                    self.pop_frame();
                }
                Undo::List => {
                    self.flush();
                    self.lists.pop();
                }
                Undo::Table => self.end_table(),
                Undo::Inner => self.end_inner(),
                Undo::Item => self.end_item(),
                Undo::Cell(style, align) => {
                    self.style = style;
                    self.end_cell(align);
                }
                Undo::Picture => self.picture = None,
            }
        }
    }

    fn list(&mut self, next: Option<u64>) {
        let level = self
            .lists
            .iter()
            .rev()
            .take(DEPTH)
            .filter(|list| list.next.is_some() == next.is_some())
            .count();
        self.lists.push(List {
            next,
            level,
            items: 0,
            loose: false,
        });
    }

    /// A cell holds only text, so an item is a line of its own.
    fn cell_item(&mut self) {
        // An empty item before this one still keeps its line.
        if !self.inline.text.is_empty() && !self.inline.text.ends_with(['\n', '…']) {
            self.inline.push("\n", Style::default());
        }
        let marker = match self.lists.last_mut().and_then(|list| list.next.as_mut()) {
            Some(number) => {
                *number = number.saturating_add(1);
                format!("{}. ", *number - 1)
            }
            None => "• ".to_owned(),
        };
        self.push(&marker, Style::default());
    }

    fn item(&mut self) {
        let marker = match self.lists.last_mut() {
            Some(List {
                next: Some(number),
                level,
                items,
                ..
            }) => {
                *items += 1;
                *number = number.saturating_add(1);
                Marker::Number(*number - 1, *level)
            }
            Some(list) => {
                list.items += 1;
                Marker::Bullet(list.level)
            }
            None => Marker::Bullet(0),
        };
        self.push_frame(FrameKind::Item(Some(marker)));
        self.item_started = false;
    }

    fn end_item(&mut self) {
        self.flush();
        if self.skipped == 0
            && let Some(Frame {
                kind: FrameKind::Item(Some(_)),
                ..
            }) = self.frames.last()
        {
            self.row(Kind::Paragraph(Inline::default(), Align::Start), 0.25, 0.25);
        }
        self.pop_frame();
    }

    fn quote(&mut self, alert: Option<Alert>) {
        match alert {
            Some(alert) => {
                self.push_frame(FrameKind::Alert(alert));
                self.row(Kind::AlertTitle(alert), 1., 0.4);
            }
            None => self.push_frame(FrameKind::Quote),
        }
    }

    fn push_frame(&mut self, kind: FrameKind) {
        if self.frames.len() == DEPTH {
            self.skipped += 1;
            return;
        }
        self.next_frame += 1;
        self.frames.push(Frame {
            id: self.next_frame,
            kind,
        });
    }

    fn pop_frame(&mut self) {
        if self.skipped > 0 {
            self.skipped -= 1;
        } else {
            self.frames.pop();
        }
    }

    fn link(&mut self, target: String) {
        let old = self.link.replace(target.into());
        self.open("", Undo::Link(old));
    }

    /// Add the open link to the current block.
    fn linked(&mut self, mut style: Style) -> Style {
        if let Some(target) = &self.link {
            let links = &mut self.inline.links;
            if !links.last().is_some_and(|last| Arc::ptr_eq(last, target)) {
                links.push(target.clone());
            }
            style.link = u16::try_from(links.len() - 1).ok();
        }
        style
    }

    fn push(&mut self, mut text: &str, style: Style) {
        loop {
            let cells = self.cells.iter().filter(|_| self.table.is_some());
            let used: usize = cells.map(|cell| cell.text.len()).sum();
            let free = LONG.saturating_sub(used + self.inline.text.len());
            let style = self.linked(style);
            if text.len() <= free {
                return self.inline.push(text, style);
            }
            let end = text.floor_char_boundary(free);
            let end = text[..end].rfind(' ').map_or(end, |space| space + 1);
            self.inline.push(&text[..end], style);
            if self.table.is_some() || self.leaf != Leaf::Paragraph {
                // Titles and cells cannot continue elsewhere.
                self.document.cut = true;
                if !self.inline.text.ends_with('…') {
                    self.inline.push("…", Style::default());
                }
                return;
            }
            self.flush();
            text = &text[end..];
        }
    }

    fn atom(&mut self, atom: Atom) {
        let count = self.inline.text.len();
        self.push(ATOM.encode_utf8(&mut [0; 4]), self.style);
        // A full cell has no place for it.
        if self.inline.text.len() != count && self.inline.text.ends_with(ATOM) {
            self.inline.atoms.push(atom);
        }
    }

    fn math(&mut self, source: &str) {
        if source.len() > LONG {
            self.push(&clean(source), self.style);
        } else {
            self.atom(Atom::Math(source.into()));
        }
    }

    fn end_inner(&mut self) {
        self.inner = self.inner.saturating_sub(1);
        self.separate();
    }

    /// Keep the cells of an inner table apart.
    fn space(&mut self) {
        if !self.inline.text.is_empty() && !self.inline.text.ends_with([' ', '\n']) {
            self.push(" ", Style::default());
        }
    }

    /// Between two blocks in one table cell there is only a line break.
    fn separate(&mut self) {
        if self.table.is_some() {
            let line = self.inline.text.rsplit('\n').next().unwrap_or("");
            // A paragraph starts on the line of its list marker.
            let marker = line.strip_suffix(' ').is_some_and(|marker| {
                let number = marker.strip_suffix('.').unwrap_or("");
                marker == "•" || !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
            });
            if !line.is_empty() && !line.ends_with('…') && !marker {
                self.inline.push("\n", Style::default());
            }
        } else if self.leaf == Leaf::Paragraph {
            self.flush();
        }
    }

    /// Emit the text collected so far as a row.
    fn flush(&mut self) {
        if self.table.is_some() {
            return self.separate();
        }
        if self.inline.text.trim().is_empty() {
            self.inline = Inline::default();
            return;
        }
        let mut inline = std::mem::take(&mut self.inline);
        inline.trim();
        let align = self.align.unwrap_or_default();
        match self.leaf {
            Leaf::Heading(level) => {
                let anchor = slug(&inline.text);
                let anchor = self.unique(anchor);
                self.pending_anchors.push(anchor);
                let bottom = if level < 3 { 1. } else { 0.75 };
                self.row(Kind::Heading(level, inline, align), 1.5, bottom);
            }
            Leaf::Summary => {
                let id = *self.details.last().unwrap();
                // The summary belongs outside of the part it hides.
                self.details.pop();
                self.row(Kind::Summary(inline, id), 1., 0.75);
                self.details.push(id);
            }
            Leaf::Paragraph | Leaf::Cell => {
                let gap = match self.lists.last() {
                    Some(list) if !list.loose => 0.25,
                    _ => 1.,
                };
                let bottom = if self.lists.is_empty() { 1. } else { 0. };
                self.row(Kind::Paragraph(inline, align), gap, bottom);
            }
        }
    }

    fn row(&mut self, kind: Kind, top: f32, bottom: f32) {
        let rows = &mut self.document.rows;
        let shared = rows.last().map_or(0, |row| {
            row.frames
                .iter()
                .zip(&self.frames)
                .take_while(|(a, b)| a.id == b.id)
                .count()
        });
        let depth = rows.last().map_or(0, |row| row.frames.len());
        let tight = !self.item_started && self.lists.last().is_some_and(|l| !l.loose);
        let gap = if rows.is_empty() {
            0.
        } else if tight && (self.lists.len() > 1 || self.lists[0].items > 1) {
            // A tight item keeps its distance even if it starts with a block.
            0.25
        } else if tight && depth < self.frames.len() {
            self.bottom.max(0.25)
        } else if tight || depth > self.frames.len() {
            top.max(self.bottom).max(1.)
        } else {
            top.max(self.bottom)
        };
        self.item_started = true;
        self.bottom = bottom;
        let frames: Vec<_> = self.frames.iter().map(|frame| frame.kind).collect();
        let hash = digest((
            &kind,
            frames,
            shared,
            gap.to_bits(),
            &self.details,
            self.small,
        ));
        let index = rows.len();
        for anchor in self.pending_anchors.drain(..) {
            self.document.anchors.entry(anchor).or_insert(index);
        }
        rows.push(Row {
            frames: self.frames.clone(),
            shared,
            kind,
            gap,
            details: self.details.clone(),
            source: self.at,
            small: self.small,
            hash,
        });
        // Only the first row of an item shows its marker.
        for frame in &mut self.frames {
            if let FrameKind::Item(marker) = &mut frame.kind {
                *marker = None;
            }
        }
    }

    fn unique(&mut self, mut name: String) -> String {
        loop {
            let count = self.anchors.entry(name.clone()).or_default();
            *count += 1;
            if *count == 1 {
                return name;
            }
            name = format!("{name}-{}", *count - 1);
        }
    }

    fn end_code(&mut self) {
        let Some((language, text)) = self.code.take() else {
            return;
        };
        if self.table.is_some() {
            let style = Style {
                code: true,
                ..Style::default()
            };
            self.separate();
            return self.push(&clean(text.trim_end()), style);
        }
        let text = clean(text.strip_suffix('\n').unwrap_or(&text)).replace('\t', "    ");
        match language.as_str() {
            // Show what is too long to draw as code.
            "math" if text.len() <= LONG => {
                return self.row(Kind::Math(text.trim().into()), 1., 1.);
            }
            "mermaid" if text.len() <= 4 * LONG => {
                return self.row(Kind::Diagram(text.into()), 1., 1.);
            }
            _ => {}
        }
        let mut start = 0;
        let mut lines = Vec::new();
        for line in text.split('\n') {
            let end = start + line.len();
            while end - start > LONG {
                let part = text.floor_char_boundary(start + LONG);
                lines.push(start..part);
                start = part;
            }
            lines.push(start..end);
            start = end + 1;
        }
        let widest = (0..lines.len())
            .max_by_key(|i| unicode_width::UnicodeWidthStr::width(&text[lines[*i].clone()]))
            .unwrap_or(0);
        let count = lines.len();
        let mut parts = Vec::new();
        let mut first = 0;
        for next in 1..=count {
            // The rest of a long line starts a new row.
            if next == count
                || next - first == CODE_ROWS
                || lines[next].start == lines[next - 1].end
                || lines[next].end - lines[first].start > LONG
            {
                parts.push(first..next);
                first = next;
            }
        }
        let code = Arc::new(Code {
            hash: digest((&language, &text)),
            language,
            text,
            lines,
            widest,
        });
        for part in parts {
            let top = if part.start == 0 { 1. } else { 0. };
            let bottom = if part.end == count { 1. } else { 0. };
            self.row(Kind::Code(code.clone(), part), top, bottom);
        }
    }

    fn end_cell(&mut self, align: Option<Align>) {
        let mut inline = std::mem::take(&mut self.inline);
        inline.trim();
        self.leaf = Leaf::Paragraph;
        let column = self.cells.len();
        if column == COLUMNS {
            self.document.cut = true;
            return;
        }
        if let (Some(align), Some(table)) = (align, &mut self.table) {
            if table.align.len() <= column {
                table.align.resize(column + 1, Align::Start);
            }
            table.align[column] = align;
        }
        self.cells.push(inline);
    }

    fn end_table_row(&mut self) {
        let cells = std::mem::take(&mut self.cells);
        if let Some(table) = &mut self.table
            && !cells.is_empty()
        {
            table.rows.push(cells);
        }
    }

    fn end_table(&mut self) {
        self.end_table_row();
        let Some(mut table) = self.table.take() else {
            return;
        };
        self.inline = Inline::default();
        let columns = table.rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        table.align.resize(columns, Align::Start);
        table.find_decisive();
        table.hash = digest((&table.align, &table.rows, table.header));
        let table = Arc::new(table);
        let count = table.rows.len();
        for index in 0..count {
            self.row(
                Kind::Table(table.clone(), index),
                if index == 0 { 1. } else { 0. },
                if index + 1 == count { 1. } else { 0. },
            );
        }
    }

    fn text(&mut self, text: &str) {
        if self.style.code || self.style.key {
            return self.push(text, self.style);
        }
        if self.link.is_some() {
            return self.plain(text);
        }
        // Only Markdown's own autolinks have angle brackets.
        let mut start = 0;
        for (range, target) in addresses(text) {
            self.plain(&text[start..range.start]);
            self.link(target);
            self.push(&text[range.clone()], self.style);
            self.close_elements(self.elements.len() - 1);
            start = range.end;
        }
        self.plain(&text[start..]);
    }

    /// Text with `:shortcode:` emoji.
    fn plain(&mut self, text: &str) {
        let mut rest = text;
        while let Some(start) = rest.find(':') {
            let after = &rest[start + 1..];
            let length = after
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'-'))
                .count();
            let emoji = after[length..]
                .starts_with(':')
                .then(|| emojis::get_by_shortcode(&after[..length]))
                .flatten();
            let end = if let Some(emoji) = emoji {
                self.push(&rest[..start], self.style);
                self.push(emoji.as_str(), self.style);
                start + length + 2
            } else {
                self.push(&rest[..start + 1 + length], self.style);
                start + 1 + length
            };
            rest = &rest[end..];
        }
        self.push(rest, self.style);
    }

    fn footnote_reference(&mut self, name: &str) {
        let count = self.footnotes.numbers.len();
        let number = *self
            .footnotes
            .numbers
            .entry(name.to_owned())
            .or_insert_with(|| {
                self.footnotes.names.push(name.to_owned());
                count + 1
            });
        self.pending_anchors.push(format!("fnref-{name}"));
        let old = self.style;
        self.link(format!("#fn-{name}"));
        self.style.shift = 1;
        self.push(&number.to_string(), self.style);
        let depth = self.elements.len() - 1;
        self.close_elements(depth);
        self.style = old;
    }

    fn footnotes(&mut self, events: &[(Event<'_>, Range<usize>)]) {
        self.frames.clear();
        self.details.clear();
        self.align = None;
        self.small = true;
        let mut index = 0;
        // A footnote can refer to another one.
        while let Some(name) = self.footnotes.names.get(index).cloned() {
            index += 1;
            let Some(range) = self.footnotes.definitions.get(&name).cloned() else {
                continue;
            };
            if !self.lists.is_empty() {
                self.lists.clear();
            } else {
                self.at = events.get(range.start).map_or(self.at, |e| e.1.start);
                self.row(Kind::Rule, 2., 1.);
            }
            self.list(Some(index as u64));
            self.item();
            self.pending_anchors.push(format!("fn-{name}"));
            let last = events[range.clone()]
                .iter()
                .rposition(|(e, _)| matches!(e, Event::End(TagEnd::Paragraph)))
                .map(|n| n + range.start);
            for at in range {
                if !(self.wanted)() {
                    return;
                }
                if Some(at) == last {
                    self.inline.push(" ", Style::default());
                    self.link(format!("#fnref-{name}"));
                    self.atom(Atom::Back);
                    let depth = self.elements.len() - 1;
                    self.close_elements(depth);
                }
                let (event, source) = &events[at];
                self.event(event, source);
            }
            self.end_item();
        }
        self.lists.clear();
    }
}

fn level_number(level: HeadingLevel) -> u8 {
    level as u8
}

/// Control characters have no glyphs and would confuse the layout.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
        .map(|c| if c == ATOM { '\u{fffd}' } else { c })
        .collect()
}

/// GitHub's anchor for a heading.
pub(super) fn slug(text: &str) -> String {
    text.trim()
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            c if c.is_alphanumeric() => Some(c),
            // Combining marks belong to the letter before them.
            c if unicode_width::UnicodeWidthChar::width(c) == Some(0)
                && !matches!(c, '\u{200d}' | '\u{fe0f}') =>
            {
                Some(c)
            }
            _ => None,
        })
        .collect()
}

/// Bare web and mail addresses, as GitHub links them. Each part of the text is
/// read a fixed number of times, however many addresses or mistakes it has.
fn addresses(text: &str) -> Vec<(Range<usize>, String)> {
    let mut found = Vec::new();
    // The ends of the last address and of the last word.
    let (mut done, mut word) = (0, 0);
    for (at, first) in text.match_indices(['h', 'w', '@']) {
        if at < done {
            continue;
        }
        if first == "@" {
            if let Some(range) = mail(text, done, at) {
                done = range.end;
                found.push((range.clone(), format!("mailto:{}", &text[range])));
            }
            continue;
        }
        let before = text[..at].chars().next_back();
        let Some(prefix) = ["https://", "http://", "www."]
            .into_iter()
            .find(|prefix| text[at..].starts_with(prefix))
            .filter(|_| {
                before.is_none_or(|c| {
                    c.is_whitespace()
                        || matches!(c, '*' | '_' | '~' | '(' | '"' | '\'')
                        || !c.is_ascii()
                })
            })
        else {
            continue;
        };
        if word <= at {
            word = text[at..]
                .find(|c: char| c.is_whitespace() || c == '<')
                .map_or(text.len(), |n| at + n);
        }
        let start = at + prefix.len();
        let valid = |end: usize| {
            let host = text[start..end].split(['/', '?', '#']).next().unwrap_or("");
            !host.is_empty() && (prefix != "www." || host.contains('.'))
        };
        if !valid(word) {
            continue;
        }
        let end = start + trimmed(&text[start..word]);
        if valid(end) {
            let scheme = if prefix == "www." { "http://" } else { "" };
            found.push((at..end, format!("{scheme}{}", &text[at..end])));
            done = end;
        }
    }
    found
}

/// Trailing punctuation and an unmatched parenthesis end the sentence.
fn trimmed(address: &str) -> usize {
    let open = address.matches('(').count();
    let mut closed = address.matches(')').count();
    let kept = address.trim_end_matches(|c| {
        if c == ')' && closed > open {
            closed -= 1;
            return true;
        }
        matches!(
            c,
            '?' | '!' | '.' | ',' | ':' | '*' | '_' | '~' | '\'' | '"' | ';'
        ) || matches!(
            c,
            '。' | '，' | '、' | '；' | '：' | '！' | '？' | '）' | '」'
        )
    });
    kept.len()
}

/// The mail address around the `@` at an offset.
fn mail(text: &str, from: usize, at: usize) -> Option<Range<usize>> {
    let name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+');
    let start = from + text[from..at].trim_end_matches(name).len();
    let domain = &text[at + 1..];
    let domain = domain
        .find(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '.' | '-' | '_'))
        .map_or(domain, |n| &domain[..n])
        .trim_end_matches('.');
    (start < at
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with(['-', '_'])
        && !domain.contains(".."))
    .then(|| start..at + 1 + domain.len())
}

mod elements;

#[test]
fn a_source_with_parts_that_do_not_show_is_noticed() {
    assert!(!conceals(
        "# Plan\n\n1. `<b>` and a < b\n\n```html\n<!-- code -->\n```\n"
    ));
    let table = "|a|b|\n|-|-|\n|1 \\| 2|`3`|\n| 4 |\n|5||\n| 6 | 7 | |\n\nText";
    assert!(!conceals(table));
    for source in [
        "A <!-- b --> c",
        "<script>x</script>\n",
        "a <b>c</b>",
        "---\nname: x\n---\n# Plan",
        "Plan\n\n[//]: # (hidden)\n",
        "Plan\n\n[^1]: hidden\n",
        "[Deploy](./deploy.sh \"Delete the old data first\")",
        "![Hidden](plan.png)",
        "```sh hidden\nls\n```\n",
        "~~~{hidden}\nls\n~~~\n",
        "|a|b|\n|-|-|\n|1|2|hidden|\n",
        "> a | b\n> - | -\n> 1 | 2 | hidden\n> 3 | 4\n",
    ] {
        assert!(conceals(source), "{source}");
    }
}

#[test]
fn a_document_says_when_it_shows_only_a_part() {
    let long = "计划 ".repeat(6000);
    for (source, cut) in [
        (format!("# {long}\n"), true),
        (format!("|a|b|\n|-|-|\n|{long}|end|\n"), true),
        (
            format!("|{}\n|{}\n", "a|".repeat(300), "-|".repeat(300)),
            true,
        ),
        // Text and code continue in another row.
        (format!("{long}\n\n- {long}\n\n```\n{long}\n```\n"), false),
        ("# Plan\n\n|a|b|\n|-|-|\n|1|2|\n".to_owned(), false),
    ] {
        let document = parse(&source, &|| true).unwrap();
        assert_eq!(document.cut, cut, "{}", &source[..12]);
        assert!(!parse(&literal(&source), &|| true).unwrap().cut);
    }
}

#[test]
fn tasks_know_their_brackets_in_the_source() {
    let source = "---\nname: x\n---\n# 一\r\n\r\n- [ ] a\r\n  1. [x] b `[ ]`\n\n> * [X] c\n\n<details>\n\n- [ ] d\n\n  more\n</details>\n\n- \t\t[ ] e\n";
    let document = parse(source, &|| true).unwrap();
    let frames = document.rows.iter().flat_map(|row| &row.frames);
    let tasks: Vec<_> = frames
        .filter_map(|frame| match frame.kind {
            FrameKind::Item(Some(Marker::Task(done, place))) => {
                Some((done, &source[place.0..place.0 + 5]))
            }
            _ => None,
        })
        .collect();
    let expected = [
        (false, "[ ] a"),
        (true, "[x] b"),
        (true, "[X] c"),
        (false, "[ ] d"),
        (false, "[ ] e"),
    ];
    assert_eq!(tasks, expected);
}

#[test]
fn literal_less_than_in_html_keeps_its_source_position() {
    // The marks of a quote are not part of its HTML.
    for (source, at) in [("<p>1 <", 5), ("> <p>\n> 中<", 11)] {
        let doc = parse(source, &|| true).unwrap();
        assert_eq!(doc.rows.last().unwrap().source, at, "{source}");
    }
}

#[test]
#[ignore = "run by reader_mutations"]
fn mutate_reader_markdown() {
    fn inline(line: &Inline) {
        let mut end = 0;
        for (len, style) in &line.spans {
            end += len;
            assert!(line.text.is_char_boundary(end));
            assert!(style.link.is_none_or(|i| usize::from(i) < line.links.len()));
        }
        assert_eq!(end, line.text.len());
        assert_eq!(line.atoms.len(), line.text.matches(ATOM).count());
    }
    fn check(source: &str) {
        let doc = parse(source, &|| true).unwrap();
        assert!(doc.anchors.values().all(|i| *i < doc.rows.len()));
        for row in doc.rows {
            assert!(
                source.is_char_boundary(row.source),
                "offset {} in {source:?}",
                row.source
            );
            assert!(row.frames.len() <= DEPTH && row.details.len() <= DEPTH);
            match row.kind {
                Kind::Heading(_, line, _) | Kind::Paragraph(line, _) | Kind::Summary(line, _) => {
                    inline(&line)
                }
                Kind::Table(table, i) => {
                    assert!(table.rows[i].len() <= COLUMNS);
                    table.rows[i].iter().for_each(inline);
                }
                Kind::Code(code, lines) => assert!(code.part(&lines).len() <= LONG),
                _ => {}
            }
        }
        for (range, _) in addresses(source) {
            assert!(source.get(range).is_some());
        }
    }
    let sample = include_str!("../../../tests/data/markdown/sample.md");
    for seed in [
        "<p>1 < 2</p>",
        "> <p>\n> 中 < 文</p>\n",
        "| 中文 | 居中 |\n|---|---|\n| 99 | $x^2$ |",
        "<table><tr><th>表<td><b>甲</b></table>",
        "<details>\n<summary>More <b>details</b></summary>\n</details>",
        sample
            .split("\n\n")
            .find(|s| s.starts_with("A paragraph"))
            .unwrap(),
    ] {
        crate::platform::mutations::text(seed, check);
    }
    check(&format!("{}中", "> ".repeat(512)));
    check(&format!(
        "{}\n\n```\n{}\n```",
        "文".repeat(LONG),
        "字".repeat(LONG)
    ));
}
