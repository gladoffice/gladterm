//! Draw what a font file can write. Fonts are untrusted and can be large, so a
//! helper process reads them. It ends with the preview, or when it takes too much
//! time or memory. The samples never use another font.
mod systems;

use crate::{
    i18n::{Language, set_language, tr},
    platform::preview,
};
use anyhow::{Context, Result, ensure};
use image::RgbaImage;
use resvg::{
    tiny_skia::{Color, Pixmap, Rect, Transform},
    usvg::{
        self, Node,
        fontdb::{Database, FaceInfo, ID, Source, Stretch, Style, Weight},
    },
};
use serde::{Deserialize, Serialize};
use skrifa::{
    FontRef, MetadataProvider, Tag,
    instance::{LocationRef, Size},
    raw::FileRef,
    string::StringId,
};
use std::{
    collections::{BTreeSet, HashSet},
    fs::File,
    io::{self, BufRead, Read, Seek, Write},
    sync::Arc,
};
use systems::{SYSTEMS, System};
use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_segmentation::UnicodeSegmentation;

/// Make the desktop only read a font from its standard input.
pub const DRAW_FONT: &str = "--draw-font";

/// Collections for Chinese, Japanese and Korean have up to 120 MB.
const MAX_FILE: u64 = 256 * 1024 * 1024;
/// Compressed fonts are for web pages, and few have more than 10 MB.
const MAX_PACKED: usize = 32 * 1024 * 1024;

const WIDTH: f32 = 1536.;
const MAX_HEIGHT: f32 = 8192.;
const MARGIN: f32 = 64.;
/// Where the samples start that have a label.
const COLUMN: f32 = 300.;
const ACCENTS: &str = "ÀÉÎÕÜ çñøß ăąčďęğłőşžż";
/// Symbols in a row, and rows of them.
const GRID: (usize, usize) = (20, 10);
/// The colors of thumbnails, which other file managers show as well.
const PAPER: [u8; 3] = [0xf6, 0xf7, 0xfb];
const INK: &str = "#1d293b";

/// What a font says about itself.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Facts {
    /// More than one in a collection. The rest is about one of them.
    pub faces: usize,
    pub family: String,
    pub style: String,
    pub version: String,
    pub designer: String,
    pub copyright: String,
    pub license: String,
    pub glyphs: usize,
    pub characters: usize,
    /// The writing systems that it has nearly all basic letters for. Translate
    /// these names.
    pub systems: Vec<String>,
    pub axes: Vec<Axis>,
    /// From 1 to 1000. Regular is 400 and Bold is 700.
    pub weight: u16,
    pub monospace: bool,
    pub color: bool,
}

/// A property that a variable font can change.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Axis {
    /// Four letters, such as `wght`.
    pub tag: String,
    /// It can be empty.
    pub name: String,
    pub least: f32,
    pub default: f32,
    pub most: f32,
}

/// Comes before the pixels in the output of the helper.
#[derive(Serialize, Deserialize)]
struct Header {
    facts: Facts,
    width: u32,
    height: u32,
}

pub fn facts(file: &File) -> io::Result<Facts> {
    Ok(run(file, &["facts"])?.0)
}

/// Samples of a face, counted from 1. The text is black on a clear ground, and
/// nothing else is quite black.
pub fn sheet(file: &File, face: usize) -> io::Result<(Facts, RgbaImage)> {
    let language = serde_json::to_value(Language::current())?;
    let language = language.as_str().unwrap_or_default();
    run(file, &["sheet", &face.to_string(), language])
}

/// A square with a few letters.
pub fn thumbnail(file: &File, side: u32) -> io::Result<RgbaImage> {
    Ok(run(file, &["thumbnail", &side.to_string()])?.1)
}

fn run(file: &File, args: &[&str]) -> io::Result<(Facts, RgbaImage)> {
    let output = if cfg!(test) {
        // The program of the tests has other arguments.
        let mut output = Vec::new();
        (&*file).rewind()?;
        draw(&mut &*file, args, &mut output).map_err(io::Error::other)?;
        output
    } else {
        let args = [&[DRAW_FONT], args].concat();
        let limit = (WIDTH * MAX_HEIGHT * 4.) as usize + 64 * 1024;
        preview::run(file, preview::itself()?, &args, limit)?
    };
    let mut rest = &*output;
    let mut header = Vec::new();
    rest.read_until(b'\n', &mut header)?;
    let Header {
        facts,
        width,
        height,
    } = serde_json::from_slice(&header)?;
    let image = RgbaImage::from_raw(width, height, rest.to_vec());
    Ok((facts, image.ok_or(io::ErrorKind::InvalidData)?))
}

/// The helper. Paint servers of color fonts can be nested, so use a large stack.
pub fn helper(args: Vec<String>) -> ! {
    let job = move || {
        let args: Vec<_> = args.iter().map(String::as_str).collect();
        draw(&mut io::stdin().lock(), &args, &mut io::stdout().lock())
    };
    let thread = std::thread::Builder::new().stack_size(64 * 1024 * 1024);
    let done = (thread.spawn(job)).is_ok_and(|thread| matches!(thread.join(), Ok(Ok(()))));
    std::process::exit(i32::from(!done));
}

fn draw(input: &mut dyn Read, args: &[&str], output: &mut dyn Write) -> Result<()> {
    let mut data = Vec::new();
    input.take(MAX_FILE + 1).read_to_end(&mut data)?;
    ensure!(data.len() as u64 <= MAX_FILE);
    let (face, image) = match *args {
        ["facts"] => (Face::new(data, 0)?, None),
        ["sheet", face, language] => {
            set_language(Language::from_locale(language));
            let face = Face::new(data, face.parse::<usize>()?.saturating_sub(1))?;
            let image = face.sheet("#000")?;
            let size = (image.width(), image.height());
            let mut pixels = image.take_demultiplied();
            if face.facts.color {
                // Text is what takes another color.
                let other = face.sheet("#fff")?.take_demultiplied();
                let others = other.as_chunks::<4>().0;
                for (pixel, other) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(others) {
                    if pixel[3] > 0 && pixel[..3] == [0; 3] && pixel == other {
                        pixel[..3].fill(1);
                    }
                }
            }
            (face, Some((size, pixels)))
        }
        ["thumbnail", side] => {
            let face = Face::new(data, 0)?;
            let side = side.parse::<u32>()?.clamp(16, 512);
            let image = face.thumbnail(side)?;
            (face, Some(((side, side), image.take_demultiplied())))
        }
        _ => anyhow::bail!("unknown arguments"),
    };
    let ((width, height), pixels) = image.unwrap_or_default();
    let header = Header {
        facts: face.facts,
        width,
        height,
    };
    serde_json::to_writer(&mut *output, &header)?;
    output.write_all(b"\n")?;
    output.write_all(&pixels)?;
    Ok(output.flush()?)
}

/// Unpack the formats for web pages.
fn unpack(data: Vec<u8>) -> Result<Vec<u8>> {
    let packed = match data.get(..4) {
        Some(b"wOFF") => wuff::decompress_woff1,
        Some(b"wOF2") => wuff::decompress_woff2,
        _ => return Ok(data),
    };
    ensure!(data.len() <= MAX_PACKED);
    packed(&data).ok().context("cannot unpack")
}

/// Rename the table of SVG glyphs. They could name other files.
fn hide_svg(data: &mut [u8], face: usize) -> Option<()> {
    let number = |data: &[u8], at: usize| {
        let bytes = data.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes) as usize)
    };
    let start = if data.starts_with(b"ttcf") {
        number(data, 12 + 4 * face)?
    } else {
        0
    };
    let count = number(data, start + 4)? >> 16;
    for table in 0..count {
        let tag = data.get_mut(start + 12 + 16 * table..)?.get_mut(..4)?;
        if tag == b"SVG " {
            // The names stay sorted.
            tag[3] = b'!';
        }
    }
    Some(())
}

struct Face {
    facts: Facts,
    /// Only this face, under any name.
    db: Arc<Database>,
    /// Characters with a glyph. Symbol fonts keep theirs in the private area.
    characters: BTreeSet<char>,
    systems: Vec<&'static System>,
}

impl Face {
    fn new(data: Vec<u8>, index: usize) -> Result<Self> {
        let mut data = unpack(data)?;
        let faces = match FileRef::new(&data)? {
            FileRef::Font(_) => 1,
            FileRef::Collection(all) => all.len() as usize,
        };
        ensure!(index < faces);
        let font = FontRef::from_index(&data, index as u32)?;
        // Several characters can share a glyph, but not whole alphabets.
        let glyphs: Vec<_> = (font.charmap().mappings())
            .filter_map(|(code, glyph)| Some((char::from_u32(code)?, glyph.to_u32())))
            .filter(|(ch, glyph)| *glyph != 0 && !ch.is_control())
            .collect();
        let characters: BTreeSet<_> = glyphs.iter().map(|(ch, _)| *ch).collect();
        let private = characters.iter().filter(|ch| private(**ch)).count();
        let supported = |system: &&System| {
            let has = |letters: &str| {
                let found: HashSet<_> = (glyphs.iter())
                    .filter(|(ch, _)| letters.contains(*ch))
                    .collect();
                let shapes: HashSet<_> = found.iter().map(|(_, glyph)| glyph).collect();
                let all = letters.chars().count();
                found.len() * 20 >= all * 19 && shapes.len() * 2 >= all
            };
            if system.name == SYSTEMS[0].name && private * 2 < characters.len() {
                // Some fonts only have capitals.
                let (large, small) = system.letters.split_at(26);
                return has(large) || has(small);
            }
            has(system.letters)
                && (system.sample.chars()).all(|ch| !ch.is_alphabetic() || characters.contains(&ch))
        };
        let systems: Vec<_> = SYSTEMS.iter().filter(supported).collect();

        let start = |ids: &[StringId], length: usize| {
            let mut found = ids.iter().filter_map(|id| {
                let text = font.localized_strings(*id).english_or_first()?;
                let text = text.chars().filter(|ch| !ch.is_control()).take(length);
                Some(text.collect::<String>()).filter(|text| !text.trim().is_empty())
            });
            found.next().unwrap_or_default()
        };
        let text = |ids: &[StringId]| start(ids, 200);
        let metrics = font.metrics(Size::unscaled(), LocationRef::default());
        let has = |tag: &[u8; 4]| font.table_data(Tag::new(tag)).is_some();
        let facts = Facts {
            faces,
            family: text(&[
                StringId::TYPOGRAPHIC_FAMILY_NAME,
                StringId::FAMILY_NAME,
                StringId::FULL_NAME,
            ]),
            style: text(&[
                StringId::TYPOGRAPHIC_SUBFAMILY_NAME,
                StringId::SUBFAMILY_NAME,
            ]),
            version: text(&[StringId::VERSION_STRING]),
            designer: text(&[StringId::DESIGNER]),
            copyright: start(&[StringId::COPYRIGHT_NOTICE], 512),
            license: start(&[StringId::LICENSE_DESCRIPTION], 512),
            glyphs: metrics.glyph_count.into(),
            characters: characters.len(),
            systems: systems.iter().map(|s| s.name.to_owned()).collect(),
            axes: (font.axes().iter())
                .map(|axis| Axis {
                    tag: axis.tag().to_string(),
                    name: text(&[axis.name_id()]),
                    least: axis.min_value(),
                    default: axis.default_value(),
                    most: axis.max_value(),
                })
                .collect(),
            weight: font.attributes().weight.value() as u16,
            monospace: metrics.is_monospace,
            color: [b"COLR", b"CBDT", b"sbix", b"SVG "].into_iter().any(has),
        };
        let _ = hide_svg(&mut data, index);
        let mut db = Database::new();
        // Some fonts have no name.
        db.set_serif_family("");
        db.push_face_info(FaceInfo {
            id: ID::dummy(),
            source: Source::Binary(Arc::new(data)),
            index: index as u32,
            families: vec![(String::new(), usvg::fontdb::Language::English_UnitedStates)],
            post_script_name: String::new(),
            style: Style::Normal,
            weight: Weight::NORMAL,
            stretch: Stretch::Normal,
            monospaced: false,
        });
        Ok(Self {
            facts,
            db: Arc::new(db),
            characters,
            systems,
        })
    }

    /// The text without characters that the font lacks.
    fn line(&self, text: &str, size: f32, ink: &str) -> Option<Line> {
        let known = |ch: &char| self.characters.contains(ch);
        let text: String = text.chars().filter(known).collect();
        Line::new(&self.db, text.trim(), size, ink, 1.)
    }

    /// The first word of its first writing system.
    fn word(&self) -> Option<&'static str> {
        let system = self.systems.first()?;
        system.sample.split([' ', '，']).next()
    }

    fn sheet(&self, ink: &str) -> Result<Pixmap> {
        let labels = labels(&self.systems);
        let mut page = Page::default();
        let wide = WIDTH - 2. * MARGIN;
        if let Some(first) = self.systems.first() {
            let latin = first.name == SYSTEMS[0].name;
            if !latin {
                let label = Line::new(&labels, tr(first.name), 22., ink, 0.6);
                page.add(label, MARGIN, wide);
            }
            let large = if latin {
                "Aa Bb Cc 0123"
            } else {
                self.word().unwrap_or_default()
            };
            page.add(self.line(large, 140., ink), MARGIN, wide);
            page.y += 12.;
            let mut alphabet: Vec<String> = if latin {
                let (large, small) = first.letters.split_at(26);
                let others = "0123456789  !? @# $ & * ( )";
                [large, small, others].map(str::to_owned).to_vec()
            } else {
                let letters: Vec<_> = first.letters.graphemes(true).collect();
                // About as long as the Latin one. Spaces keep letters apart.
                letters.chunks(24).map(|part| part.join(" ")).collect()
            };
            if latin && ACCENTS.chars().all(|ch| self.characters.contains(&ch)) {
                alphabet.push(ACCENTS.to_owned());
            }
            for line in alphabet {
                page.add(self.line(&line, 46., ink), MARGIN, wide);
            }
            page.y += 24.;
            for size in [20., 28., 38., 52.] {
                page.add(self.line(first.sample, size, ink), MARGIN, wide);
            }
            page.y += 24.;
        }
        for system in self.systems.iter().skip(1) {
            let label = Line::new(&labels, tr(system.name), 22., ink, 0.6);
            let sample = self.line(system.sample, 42., ink);
            page.labeled(label, sample);
        }
        self.symbols(&mut page, ink);
        page.draw()
    }

    /// Glyphs that no writing system explains.
    fn symbols(&self, page: &mut Page, ink: &str) {
        let icons = self.characters.iter().filter(|ch| private(**ch)).count();
        if !self.systems.is_empty() && icons * 2 < self.characters.len() {
            return;
        }
        let side = (WIDTH - 2. * MARGIN) / GRID.0 as f32;
        // Some have no shape.
        let lines = (self.shown().take(4 * GRID.0 * GRID.1))
            .filter_map(|ch| self.line(ch.encode_utf8(&mut [0; 4]), side * 0.7, ink))
            .take(GRID.0 * GRID.1);
        let top = page.y;
        for (i, line) in lines.enumerate() {
            let (x, y) = ((i % GRID.0) as f32, (i / GRID.0) as f32);
            page.y = top + (y + 1.) * side;
            let (x, y) = (MARGIN + x * side, top + y * side);
            // Punctuation stays small.
            page.center(line, x, y, side, 0.7, 1.);
        }
    }

    /// The characters of a symbol font.
    fn shown(&self) -> impl Iterator<Item = char> {
        use GeneralCategory::*;
        let icons = !self.systems.is_empty();
        self.characters.iter().copied().filter(move |ch| {
            let hidden = matches!(
                get_general_category(*ch),
                SpaceSeparator
                    | LineSeparator
                    | ParagraphSeparator
                    | Format
                    | NonspacingMark
                    | SpacingMark
                    | EnclosingMark
            );
            !hidden && (!icons || private(*ch))
        })
    }

    fn thumbnail(&self, side: u32) -> Result<Pixmap> {
        let text = match self.word() {
            Some(_) if self.systems[0].name == SYSTEMS[0].name => "Aa".to_owned(),
            Some(word) if word.graphemes(true).count() < 4 => word.to_owned(),
            Some(word) => word.graphemes(true).take(1).collect(),
            None => String::new(),
        };
        // Some fonts have only one of the two or lack a letter.
        let letters = self.systems.first().map_or("", |system| system.letters);
        let letters = letters.chars().filter(|ch| self.characters.contains(ch));
        let symbols = || {
            let face = self.characters.get(&'😀').copied();
            let icon = self.shown().find(|ch| private(*ch));
            let others = face.into_iter().chain(icon).chain(self.shown().take(100));
            others.map(String::from)
        };
        let line = (std::iter::once(text).chain(letters.map(String::from)))
            .chain(symbols())
            .find_map(|text| self.line(&text, 100., INK))
            .context("nothing to draw")?;
        let mut page = Page::default();
        page.center(line, 0., 0., side as f32, 0.66, f32::MAX);
        let mut map = Pixmap::new(side, side).context("size")?;
        let [r, g, b] = PAPER;
        map.fill(Color::from_rgba8(r, g, b, 255));
        page.paint(&mut map);
        Ok(map)
    }
}

fn private(ch: char) -> bool {
    get_general_category(ch) == GeneralCategory::PrivateUse
}

/// Fonts for the names of the writing systems, in any language.
fn labels(systems: &[&System]) -> Arc<Database> {
    let mut db = Database::new();
    for font in crate::fonts::DRAWING {
        db.load_font_source(Source::Binary(Arc::new(font)));
    }
    db.set_serif_family("Inter");
    let bundled = |ch: char| {
        crate::fonts::DRAWING.iter().any(|font| {
            FontRef::from_index(font, 0).is_ok_and(|font| font.charmap().map(ch).is_some())
        })
    };
    // Reading the fonts of the system takes a while.
    if !systems
        .iter()
        .flat_map(|system| tr(system.name).chars())
        .all(bundled)
    {
        db.load_system_fonts();
    }
    Arc::new(db)
}

/// A line that starts at the origin.
struct Line {
    tree: usvg::Tree,
    ink: Rect,
}

impl Line {
    /// Nothing if there is no shape, or if a glyph is missing.
    fn new(db: &Arc<Database>, text: &str, size: f32, ink: &str, opacity: f32) -> Option<Self> {
        let text = (text.replace('&', "&amp;").replace('<', "&lt;")).replace('>', "&gt;");
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><text xml:space="preserve" font-family="serif" font-size="{size}" fill="{ink}" fill-opacity="{opacity}">{text}</text></svg>"#
        );
        let options = usvg::Options {
            fontdb: db.clone(),
            ..Default::default()
        };
        let tree = usvg::Tree::from_str(&svg, &options).ok()?;
        let [Node::Text(text)] = tree.root().children() else {
            return None;
        };
        let mut glyphs = (text.layouted().iter()).flat_map(|span| &span.positioned_glyphs);
        if glyphs.any(|glyph| glyph.id.0 == 0) {
            return None;
        }
        let ink = tree.root().abs_stroke_bounding_box();
        (ink.width() > 0. && ink.height() > 0.).then_some(Self { ink, tree })
    }

    /// How much to shrink the line to fit.
    fn fit(&self, width: f32, height: f32) -> f32 {
        (width / self.ink.width())
            .min(height / self.ink.height())
            .min(1.)
    }
}

/// Lines from top to bottom.
struct Page {
    lines: Vec<(Line, Transform)>,
    y: f32,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            y: MARGIN * 0.75,
        }
    }
}

impl Page {
    fn add(&mut self, line: Option<Line>, x: f32, width: f32) {
        self.row(line.into_iter().map(|line| (line, x, width)).collect());
    }

    /// Lines without a sample get no label.
    fn labeled(&mut self, label: Option<Line>, sample: Option<Line>) {
        let Some(sample) = sample else {
            return;
        };
        let mut row = vec![(sample, COLUMN, WIDTH - MARGIN - COLUMN)];
        row.extend(label.map(|label| (label, MARGIN, COLUMN - MARGIN - 20.)));
        self.row(row);
    }

    /// Lines on the same baseline. What a font says about its height can be
    /// wrong, so look at the shapes.
    fn row(&mut self, row: Vec<(Line, f32, f32)>) {
        let scaled = |(line, x, width): (Line, f32, f32)| {
            let scale = line.fit(width, 320.);
            (line, x, scale)
        };
        let row: Vec<_> = row.into_iter().map(scaled).collect();
        let above = (row.iter()).fold(0_f32, |most, (line, _, k)| most.max(-line.ink.top() * k));
        let below = (row.iter()).fold(0_f32, |most, (line, _, k)| most.max(line.ink.bottom() * k));
        if row.is_empty() || self.y + above + below > MAX_HEIGHT - MARGIN {
            return;
        }
        let baseline = self.y + above;
        for (line, x, scale) in row {
            let place = Transform::from_translate(x - line.ink.left() * scale, baseline);
            self.lines.push((line, place.pre_scale(scale, scale)));
        }
        self.y = baseline + below + 22.;
    }

    /// In the middle of a square, where it fills a part of the side. It grows to
    /// `most` of its size.
    fn center(&mut self, line: Line, x: f32, y: f32, side: f32, part: f32, most: f32) {
        let ink = line.ink;
        let scale = (side * part / ink.width())
            .min(side * part / ink.height())
            .min(most);
        let place = Transform::from_translate(
            x + side / 2. - (ink.left() + ink.right()) / 2. * scale,
            y + side / 2. - (ink.top() + ink.bottom()) / 2. * scale,
        );
        self.lines.push((line, place.pre_scale(scale, scale)));
    }

    fn paint(&self, map: &mut Pixmap) {
        for (line, place) in &self.lines {
            resvg::render(&line.tree, *place, &mut map.as_mut());
        }
    }

    fn draw(&self) -> Result<Pixmap> {
        ensure!(!self.lines.is_empty(), "nothing to draw");
        let height = (self.y + MARGIN * 0.75).min(MAX_HEIGHT);
        let mut map = Pixmap::new(WIDTH as u32, height as u32).context("size")?;
        self.paint(&mut map);
        Ok(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundled(name: &str) -> File {
        let fonts = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/fonts/");
        File::open(format!("{fonts}{name}")).unwrap()
    }

    #[test]
    fn a_font_supports_only_what_it_can_write() {
        for (name, systems) in [
            (
                "Geist-Regular.ttf",
                &["Latin", "Vietnamese", "Cyrillic"][..],
            ),
            ("SymbolsNerdFontMono-Regular.ttf", &[]),
            ("NotoColorEmoji.ttf", &[]),
        ] {
            let found = facts(&bundled(name)).unwrap();
            assert_eq!(found.systems, systems, "{name}");
            assert_eq!(found.color, name.contains("Color"));
        }
        let all = facts(&bundled("SourceHanSans-Regular.ttc")).unwrap();
        // It has Greek letters, but none with an accent.
        for (system, has) in [
            ("Greek", false),
            ("Arabic", false),
            ("Simplified Chinese", true),
            ("Traditional Chinese", true),
            ("Japanese", true),
            ("Korean", true),
        ] {
            assert_eq!(
                all.systems.iter().any(|name| name == system),
                has,
                "{system}"
            );
        }
        assert_eq!((all.family.as_str(), all.weight), ("Source Han Sans", 400));
        assert!(all.faces > 1 && all.characters > 40_000);
    }

    #[test]
    fn every_face_and_symbol_font_has_samples() {
        let file = |name| bundled(name);
        let faces = facts(&file("SourceHanSans-Regular.ttc")).unwrap().faces;
        assert!(sheet(&file("SourceHanSans-Regular.ttc"), faces).is_ok());
        assert!(sheet(&file("SourceHanSans-Regular.ttc"), faces + 1).is_err());
        let (_, icons) = sheet(&file("SymbolsNerdFontMono-Regular.ttf"), 1).unwrap();
        // The last cell of the grid is in use, and the ground is clear.
        let (width, height) = icons.dimensions();
        assert!(
            (width - 130..width - 64)
                .flat_map(|x| (height - 110..height - 40).map(move |y| (x, y)))
                .any(|(x, y)| icons.get_pixel(x, y)[3] == 255)
        );
        assert_eq!(icons.get_pixel(0, 0).0, [0; 4]);
    }

    #[test]
    fn each_system_lists_its_letters_once() {
        for system in SYSTEMS {
            let mut seen = HashSet::new();
            assert!(
                system.letters.chars().all(|ch| seen.insert(ch)),
                "{}",
                system.name
            );
        }
    }

    /// The first face of a font with no other characters than these.
    fn subset(name: &str, characters: &str) -> Vec<u8> {
        let mut data = Vec::new();
        bundled(name).read_to_end(&mut data).unwrap();
        let font = FontRef::from_index(&data, 0).unwrap();
        let known: BTreeSet<_> = characters.chars().collect();
        let groups: Vec<_> = known
            .iter()
            .map(|ch| {
                [
                    *ch as u32,
                    *ch as u32,
                    font.charmap().map(*ch).unwrap().to_u32(),
                ]
            })
            .collect();
        // One subtable of format 12 for Unicode.
        let count = groups.len() as u32;
        let head = [1, 0x0003_000a, 12, 12 << 16, 16 + 12 * count, 0, count];
        let table: Vec<u8> = (head.iter().chain(groups.iter().flatten()))
            .flat_map(|n| n.to_be_bytes())
            .collect();
        let number = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        let start = if data.starts_with(b"ttcf") {
            number(12)
        } else {
            0
        };
        let entry = (start + 12..)
            .step_by(16)
            .find(|at| &data[*at..at + 4] == b"cmap")
            .unwrap();
        data.resize(data.len().next_multiple_of(4), 0);
        let place = [data.len() as u32, table.len() as u32].map(u32::to_be_bytes);
        data[entry + 8..entry + 16].copy_from_slice(place.as_flattened());
        data.extend(table);
        data
    }

    #[test]
    fn a_font_with_only_digits_shows_them() {
        let data = subset("Geist-Regular.ttf", " 0123456789");
        assert!(Face::new(data.clone(), 0).unwrap().systems.is_empty());
        for args in [&["sheet", "1", "en"][..], &["thumbnail", "64"]] {
            draw(&mut &*data, args, &mut Vec::new()).unwrap();
        }
        // A space alone has no shape.
        let blank = subset("Geist-Regular.ttf", " ");
        assert!(draw(&mut &*blank, &["sheet", "1", "en"], &mut Vec::new()).is_err());
    }

    #[test]
    fn a_font_without_the_first_letter_has_a_thumbnail() {
        let data = subset("Geist-Regular.ttf", "BCDEFGHIJKLMNOPQRSTUVWXYZ");
        let face = Face::new(data, 0).unwrap();
        assert_eq!(face.facts.systems, ["Latin"]);
        assert!(face.thumbnail(64).is_ok());
    }

    #[test]
    fn kana_in_a_chinese_font_are_not_japanese() {
        let system = |name| SYSTEMS.iter().find(|system| system.name == name).unwrap();
        let (chinese, japanese) = (system("Simplified Chinese"), system("Japanese"));
        let kana = japanese
            .letters
            .chars()
            .filter(|ch| *ch < '\u{3100}')
            .collect::<String>();
        for (letters, expected) in [
            (
                [&kana, chinese.letters, chinese.sample].concat(),
                chinese.name,
            ),
            (
                [japanese.letters, japanese.sample]
                    .concat()
                    .replace(' ', ""),
                japanese.name,
            ),
        ] {
            let face = Face::new(subset("SourceHanSans-Regular.ttc", &letters), 0).unwrap();
            assert_eq!(face.facts.systems, [expected]);
        }
    }

    #[test]
    fn only_text_is_quite_black() {
        let black = |name| {
            let (_, image) = sheet(&bundled(name), 1).unwrap();
            image
                .pixels()
                .filter(|p| p[3] > 0 && p.0[..3] == [0; 3])
                .count()
        };
        assert_eq!(black("NotoColorEmoji.ttf"), 0);
        assert!(black("Geist-Regular.ttf") > 1000);
    }

    #[test]
    fn a_damaged_font_is_refused() {
        let mut data = Vec::new();
        bundled("Geist-Regular.ttf").read_to_end(&mut data).unwrap();
        for data in [
            &data[..200],
            b"wOF2 nothing",
            b"ttcf\0\x01\0\0\xff\xff\xff\xff",
        ] {
            let args = ["sheet", "1", "en"];
            assert!(draw(&mut &*data, &args, &mut Vec::new()).is_err());
        }
    }
}
