//! Formulas, diagrams and pictures. They are drawn in the background when they
//! come close to the visible part and are released with the preview.
use super::super::{animation::Playback, image};
use crate::{
    i18n::{msg, tr},
    platform::files::{Inspect, MetadataExt},
};
use ::image::{Frame, imageops};
use gpui::{App, RenderImage};
use resvg::usvg;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    io::Read,
    num::NonZeroU32,
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};

/// Release what has not been visible for the longest time above this size.
const LIMIT: usize = 64 * 1024 * 1024;
const MAX_FILE: u64 = 32 * 1024 * 1024;
/// No side of a drawing exceeds what every graphics driver accepts.
const MAX_SIDE: f32 = 4096.;
const MAX_FORMULA: usize = 16 * 1024;
const MAX_DIAGRAM: usize = 64 * 1024;
const DIAGRAM_TIME: Duration = Duration::from_secs(3);
const WORKERS: usize = 2;

/// Everything that affects the pixels. Sizes are in thousandths.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(in crate::views) enum Key {
    Formula {
        source: Arc<str>,
        display: bool,
        color: u32,
        size: u32,
        scale: u32,
    },
    Diagram {
        source: Arc<str>,
        dark: bool,
        scale: u32,
    },
    Picture {
        path: PathBuf,
        /// The requested width of a scalable picture.
        width: Option<u32>,
        limit: u32,
        scale: u32,
    },
}

pub(super) struct Drawing {
    pub(super) image: Arc<RenderImage>,
    /// How often an animation plays, unless it never ends.
    rounds: Option<NonZeroU32>,
    /// Logical pixels.
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) descent: f32,
    bytes: usize,
}

#[derive(Clone)]
pub(super) enum State {
    Pending,
    Ready(Arc<Drawing>),
    Failed(String),
}

/// The number of a picture file, its length, and when its content and anything
/// about it changed last. Nothing for a missing one.
pub(super) type Stamp = Option<(u64, u64, (i64, i64), (i64, i64))>;

struct Entry {
    state: State,
    /// The file that `state` shows.
    stamp: Stamp,
    used: u64,
    playback: Playback,
}

#[derive(Default)]
pub(super) struct Assets {
    entries: HashMap<Key, Entry>,
    queue: VecDeque<Key>,
    /// A key runs once at a time, so an older drawing never comes last.
    running: HashSet<Key>,
    bytes: usize,
    frame: u64,
}

impl Assets {
    pub(super) fn next_frame(&mut self) {
        self.frame += 1;
    }

    pub(super) fn get(&mut self, key: Key) -> State {
        let queue = &mut self.queue;
        let entry = self.entries.entry(key).or_insert_with_key(|key| {
            queue.push_back(key.clone());
            Entry {
                state: State::Pending,
                stamp: None,
                used: 0,
                playback: Playback::default(),
            }
        });
        entry.used = self.frame;
        entry.state.clone()
    }

    /// The current frame of an animation and the time until the next one.
    pub(super) fn animate(
        &mut self,
        key: &Key,
        drawing: &Drawing,
        plays: bool,
    ) -> (usize, Option<Duration>) {
        let Some(entry) = self.entries.get_mut(key) else {
            return (0, None);
        };
        (entry.playback).frame(&drawing.image, drawing.rounds, Instant::now(), plays)
    }

    /// The next job, unless enough of them are running.
    pub(super) fn start(&mut self, cx: &mut App) -> Option<Key> {
        while self.running.len() < WORKERS {
            let idle = |key: &Key| !self.running.contains(key);
            let next = self.queue.iter().position(idle)?;
            let key = self.queue.remove(next)?;
            // Skip what scrolled past before its turn.
            if self
                .entries
                .get(&key)
                .is_some_and(|e| e.used + 2 < self.frame)
            {
                self.forget(&key, cx);
                continue;
            }
            self.running.insert(key.clone());
            return Some(key);
        }
        None
    }

    /// The pictures that a change on disk can concern.
    pub(super) fn pictures(&self) -> Vec<(Key, Stamp)> {
        let pictures = self.entries.iter();
        let pictures = pictures.filter(|(key, _)| matches!(key, Key::Picture { .. }));
        pictures.map(|(key, e)| (key.clone(), e.stamp)).collect()
    }

    /// Draw changed pictures again. Until then, those in view stay as they are.
    pub(super) fn renew(&mut self, changed: Vec<Key>, cx: &mut App) {
        for key in changed {
            if !(self.entries.get(&key)).is_some_and(|e| e.used == self.frame) {
                self.forget(&key, cx);
            } else if !self.queue.contains(&key) {
                self.queue.push_back(key);
            }
        }
    }

    pub(super) fn finish(
        &mut self,
        key: Key,
        stamp: Stamp,
        result: Result<Drawing, String>,
        cx: &mut App,
    ) {
        self.running.remove(&key);
        let Some(entry) = self.entries.get_mut(&key) else {
            return;
        };
        let state = match result {
            Ok(drawing) => {
                self.bytes += drawing.bytes;
                State::Ready(Arc::new(drawing))
            }
            Err(error) => State::Failed(error),
        };
        let old = std::mem::replace(&mut entry.state, state);
        entry.stamp = stamp;
        entry.playback = Playback::default();
        self.release(old, cx);
        while self.bytes > LIMIT {
            let oldest = self
                .entries
                .iter()
                .filter(|(_, e)| matches!(e.state, State::Ready(_)) && e.used + 1 < self.frame)
                .min_by_key(|(_, e)| e.used)
                .map(|(key, _)| key.clone());
            let Some(key) = oldest else {
                break;
            };
            self.forget(&key, cx);
        }
    }

    /// An edited formula or diagram leaves the errors of its earlier versions.
    pub(super) fn forget_errors(&mut self) {
        self.entries
            .retain(|_, e| !matches!(e.state, State::Failed(_)) || e.used == self.frame);
    }

    fn forget(&mut self, key: &Key, cx: &mut App) {
        if let Some(entry) = self.entries.remove(key) {
            self.release(entry.state, cx);
        }
    }

    fn release(&mut self, state: State, cx: &mut App) {
        if let State::Ready(drawing) = state {
            self.bytes -= drawing.bytes;
            cx.drop_image(drawing.image.clone(), None);
        }
    }

    pub(super) fn clear(&mut self, cx: &mut App) {
        self.queue.clear();
        for entry in std::mem::take(&mut self.entries).into_values() {
            self.release(entry.state, cx);
        }
    }
}

/// Read the disk, so call this in the background.
pub(super) fn stamp(key: &Key) -> Stamp {
    let Key::Picture { path, .. } = key else {
        return None;
    };
    let file = path.info().ok()?;
    Some((
        file.ino(),
        file.len(),
        (file.mtime(), file.mtime_nsec()),
        (file.ctime(), file.ctime_nsec()),
    ))
}

/// One bad formula or picture must not end the program.
pub(super) fn draw(key: &Key) -> Result<Drawing, String> {
    catch_unwind(AssertUnwindSafe(|| match key {
        Key::Formula {
            source,
            display,
            color,
            size,
            scale,
        } => formula(source, *display, *color, real(*size), real(*scale)),
        Key::Diagram {
            source,
            dark,
            scale,
        } => diagram(source, *dark, real(*scale)),
        Key::Picture {
            path,
            width,
            limit,
            scale,
        } => picture(path, width.map(real), real(*limit), real(*scale)),
    }))
    .unwrap_or_else(|_| Err(tr("The renderer stopped unexpectedly.").to_owned()))
}

pub(super) fn thousandths(value: f32) -> u32 {
    (value * 1000.).round() as u32
}

fn real(value: u32) -> f32 {
    value as f32 / 1000.
}

impl Drawing {
    fn new(mut frames: Vec<Frame>, width: f32, height: f32, descent: f32) -> Result<Self, String> {
        let bytes = frames.iter().map(|f| f.buffer().len()).sum();
        if bytes == 0 || width <= 0. || height <= 0. {
            return Err(image::Failure::Invalid.message().to_owned());
        }
        image::swap_channels(&mut frames);
        Ok(Self {
            image: Arc::new(RenderImage::new(frames)),
            rounds: None,
            width,
            height,
            descent,
            bytes,
        })
    }
}

fn formula(
    source: &str,
    display: bool,
    color: u32,
    size: f32,
    scale: f32,
) -> Result<Drawing, String> {
    use ratex_types::{color::Color, math_style::MathStyle};
    static FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
        let mut fonts = usvg::fontdb::Database::new();
        for name in [
            "AMS-Regular",
            "Caligraphic-Bold",
            "Caligraphic-Regular",
            "Fraktur-Bold",
            "Fraktur-Regular",
            "Main-Bold",
            "Main-BoldItalic",
            "Main-Italic",
            "Main-Regular",
            "Math-BoldItalic",
            "Math-Italic",
            "SansSerif-Bold",
            "SansSerif-Italic",
            "SansSerif-Regular",
            "Script-Regular",
            "Size1-Regular",
            "Size2-Regular",
            "Size3-Regular",
            "Size4-Regular",
            "Typewriter-Regular",
        ] {
            if let Some(font) = ratex_katex_fonts::ttf_bytes(&format!("KaTeX_{name}.ttf")) {
                fonts.load_font_source(usvg::fontdb::Source::Binary(Arc::new(font)));
            }
        }
        // The files do not flag their slanted faces, so take that from the name.
        let slanted: Vec<_> = fonts
            .faces()
            .filter(|face| face.post_script_name.ends_with("Italic"))
            .cloned()
            .collect();
        for mut face in slanted {
            fonts.remove_face(face.id);
            face.style = usvg::fontdb::Style::Italic;
            fonts.push_face_info(face);
        }
        fonts.load_font_source(usvg::fontdb::Source::Binary(Arc::new(
            crate::fonts::DRAWING[2],
        )));
        Arc::new(fonts)
    });
    if source.len() > MAX_FORMULA {
        return Err(tr("The formula is too long.").to_owned());
    }
    let parsed = ratex_parser::parse(source).map_err(|e| e.to_string())?;
    let channel = |shift: u32| ((color >> shift) & 0xff) as f32 / 255.;
    let options = ratex_layout::LayoutOptions {
        style: if display {
            MathStyle::Display
        } else {
            MathStyle::Text
        },
        color: Color::rgb(channel(16), channel(8), channel(0)),
        ..Default::default()
    };
    let laid = ratex_layout::layout(&parsed, &options);
    ratex_layout::validate_layout(&laid).map_err(|e| e.to_string())?;
    let list = ratex_layout::to_display_list(&laid);
    // Accents and italics can reach slightly past their boxes.
    let padding = 1.;
    let svg = ratex_svg::render_to_svg(
        &list,
        &ratex_svg::SvgOptions {
            font_size: f64::from(size),
            padding,
            stroke_width: f64::from(size) * 0.04,
            ..Default::default()
        },
    );
    vector(
        &svg,
        Some(FONTS.clone()),
        None,
        scale,
        list.depth as f32 * size + padding as f32,
    )
}

fn diagram(source: &str, dark: bool, scale: f32) -> Result<Drawing, String> {
    use merman::{
        MermaidConfig, OperationControl, RenderError, RenderOutput, RenderRequest, Renderer,
        SvgRequest, svg::SvgPipeline,
    };
    static FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
        let mut fonts = usvg::fontdb::Database::new();
        for font in crate::fonts::DRAWING {
            fonts.load_font_source(usvg::fontdb::Source::Binary(Arc::new(font)));
        }
        fonts.load_system_fonts();
        fonts.set_sans_serif_family("Inter");
        Arc::new(fonts)
    });
    if source.len() > MAX_DIAGRAM {
        return Err(tr("The diagram is too large.").to_owned());
    }
    let request = SvgRequest {
        pipeline: Some(SvgPipeline::resvg_safe()),
        ..Default::default()
    };
    let theme = if dark { "dark" } else { "default" };
    let config = MermaidConfig::from_value(serde_json::json!({ "theme": theme }));
    let renderer = Renderer::builder()
        .with_site_config(config)
        .build()
        .map_err(|e| e.to_string())?;
    let control = OperationControl::new().with_deadline(DIAGRAM_TIME);
    let output = renderer.render(RenderRequest::svg(source, control, request));
    let svg = match output {
        Ok(RenderOutput::Svg(Some(svg))) => svg,
        Ok(_) | Err(RenderError::NoDiagram) => {
            return Err(tr("This type of diagram is not supported.").to_owned());
        }
        Err(RenderError::Cancelled(_)) => {
            return Err(tr("The diagram takes too long to draw.").to_owned());
        }
        Err(error) => return Err(error.to_string()),
    };
    vector(svg.svg(), Some(FONTS.clone()), None, scale, 0.)
}

fn vector(
    text: &str,
    fonts: Option<Arc<usvg::fontdb::Database>>,
    width: Option<f32>,
    scale: f32,
    descent: f32,
) -> Result<Drawing, String> {
    let mut zoom = 1.;
    let (frame, size) = image::draw(text, fonts, |size| {
        zoom = width.map_or(1., |width| width / size.width());
        let longest = size.width().max(size.height());
        (zoom * scale).min(MAX_SIDE / longest)
    })
    .map_err(|e| e.message().to_owned())?;
    Drawing::new(
        vec![frame],
        size.width() * zoom,
        size.height() * zoom,
        descent * zoom,
    )
}

fn picture(path: &PathBuf, width: Option<f32>, limit: f32, scale: f32) -> Result<Drawing, String> {
    let missing = |e: std::io::Error| msg("Cannot open {}. {}", &[&path.display(), &e]);
    // A link inside a project may lead to a shared picture, but never to a pipe.
    let target = fs::canonicalize(path).map_err(missing)?;
    let file = crate::platform::files::open_no_follow(&target).map_err(missing)?;
    if !file.metadata().map_err(missing)?.is_file() {
        return Err(tr("Choose a regular file.").to_owned());
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(missing)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(image::Failure::TooLarge.message().to_owned());
    }
    let Some(frames) = image::frames(&bytes, image::MAX_DECODED) else {
        let text = std::str::from_utf8(&bytes)
            .ok()
            .filter(|text| bytes.len() <= image::SVG_LIMIT && image::is_svg(text))
            .ok_or_else(|| image::Failure::Invalid.message().to_owned())?;
        image::check(text, true).map_err(|e| e.message().to_owned())?;
        return vector(text, image::fonts_for(text), width, scale, 0.);
    };
    let (mut frames, rounds) = frames.map_err(|e| e.message().to_owned())?;
    let Some((width, height)) = frames.first().map(|f| f.buffer().dimensions()) else {
        return Err(image::Failure::Invalid.message().to_owned());
    };
    // A photo needs no more pixels than the widest column can show.
    let shown = limit * scale;
    if width as f32 > shown {
        let new_width = shown.ceil() as u32;
        let new_height = ((height as f32 * shown / width as f32).round() as u32).max(1);
        for frame in &mut frames {
            let small = imageops::thumbnail(frame.buffer(), new_width, new_height);
            *frame = Frame::from_parts(small, 0, 0, frame.delay());
        }
    }
    let drawing = Drawing::new(frames, width as f32, height as f32, 0.)?;
    Ok(Drawing { rounds, ..drawing })
}

#[test]
fn a_stamp_tells_new_and_replaced_pictures_apart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chart.png");
    let key = Key::Picture {
        path: path.clone(),
        width: None,
        limit: 0,
        scale: 0,
    };
    assert_eq!(stamp(&key), None);
    fs::write(&path, "old").unwrap();
    let old = stamp(&key);
    assert!(old.is_some());
    assert_eq!(stamp(&key), old);
    fs::write(&path, "longer").unwrap();
    assert_ne!(stamp(&key), old);
    let longer = stamp(&key);
    let set_back = |path: &PathBuf| {
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(std::time::SystemTime::UNIX_EPOCH)
            .unwrap();
    };
    set_back(&path);
    assert_ne!(stamp(&key), longer);
    // Another file with the same length and time takes its place.
    let old = stamp(&key);
    let other = dir.path().join("other.png");
    fs::write(&other, "larger").unwrap();
    set_back(&other);
    fs::rename(&other, &path).unwrap();
    assert_ne!(stamp(&key), old);
}

#[test]
#[ignore = "run by reader_mutations"]
fn mutate_reader_drawings() {
    let check = |drawing: Drawing| {
        assert!(drawing.width.is_finite() && drawing.height.is_finite());
        assert!(drawing.descent.is_finite() && drawing.bytes <= LIMIT);
    };
    let math = |s: &str| formula(s, false, 0, 14., 1.);
    let chart = |s: &str| diagram(s, false, 1.);
    for (seed, render) in [
        (
            r"\frac{a}{b}",
            &math as &dyn Fn(&str) -> Result<Drawing, String>,
        ),
        ("flowchart LR\nA-->B", &chart),
    ] {
        crate::platform::mutations::text(seed, |source| {
            // Each letter takes a millisecond without optimization.
            if source.len() > 512 {
                return;
            }
            let result = render(source);
            if source == seed {
                assert!(result.is_ok());
            }
            if let Ok(drawing) = result {
                check(drawing);
            }
        });
        assert!(render(&"x".repeat(MAX_DIAGRAM + 1)).is_err());
    }
    let nested = format!("{}x{}", "{".repeat(512), "}".repeat(512));
    if let Ok(drawing) = math(&nested) {
        check(drawing);
    }
}
