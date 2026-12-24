//! Formulas, diagrams and pictures. They are drawn in the background when they
//! come close to the visible part and are released with the preview.
use super::super::image;
use crate::i18n::{msg, tr};
use ::image::{Frame, imageops};
use gpui::{App, RenderImage};
use resvg::usvg;
use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::Read,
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
pub(super) enum Key {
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

struct Entry {
    state: State,
    used: u64,
    since: Instant,
}

#[derive(Default)]
pub(super) struct Assets {
    entries: HashMap<Key, Entry>,
    queue: VecDeque<Key>,
    running: usize,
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
                used: 0,
                since: Instant::now(),
            }
        });
        entry.used = self.frame;
        entry.state.clone()
    }

    /// The current frame of an animation and the time until the next one.
    pub(super) fn animate(&self, key: &Key, image: &RenderImage) -> (usize, Option<Duration>) {
        let count = image.frame_count();
        let Some(entry) = self.entries.get(key).filter(|_| count > 1) else {
            return (0, None);
        };
        let delay = |i| Duration::from(image.delay(i)).max(Duration::from_millis(20));
        let total: Duration = (0..count).map(delay).sum();
        let elapsed = entry.since.elapsed().as_nanos() % total.as_nanos();
        let mut left = Duration::from_nanos(elapsed as u64);
        for index in 0..count {
            let delay = delay(index);
            if left < delay {
                return (index, Some(delay - left));
            }
            left -= delay;
        }
        (0, None)
    }

    /// The next job, unless enough of them are running.
    pub(super) fn start(&mut self) -> Option<Key> {
        while self.running < WORKERS {
            let key = self.queue.pop_front()?;
            // Skip what scrolled past before its turn.
            if self
                .entries
                .get(&key)
                .is_some_and(|e| e.used + 2 < self.frame)
            {
                self.entries.remove(&key);
                continue;
            }
            self.running += 1;
            return Some(key);
        }
        None
    }

    pub(super) fn finish(&mut self, key: Key, result: Result<Drawing, String>, cx: &mut App) {
        self.running -= 1;
        let Some(entry) = self.entries.get_mut(&key) else {
            return;
        };
        entry.since = Instant::now();
        entry.state = match result {
            Ok(drawing) => {
                self.bytes += drawing.bytes;
                State::Ready(Arc::new(drawing))
            }
            Err(error) => State::Failed(error),
        };
        while self.bytes > LIMIT {
            let oldest = self
                .entries
                .iter()
                .filter(|(_, e)| matches!(e.state, State::Ready(_)) && e.used + 1 < self.frame)
                .min_by_key(|(_, e)| e.used)
                .map(|(key, _)| key.clone());
            let Some(entry) = oldest.and_then(|key| self.entries.remove(&key)) else {
                break;
            };
            self.release(entry, cx);
        }
    }

    /// An edited formula or diagram leaves the errors of its earlier versions.
    pub(super) fn forget_errors(&mut self) {
        self.entries
            .retain(|_, e| !matches!(e.state, State::Failed(_)) || e.used == self.frame);
    }

    fn release(&mut self, entry: Entry, cx: &mut App) {
        if let State::Ready(drawing) = entry.state {
            self.bytes -= drawing.bytes;
            cx.drop_image(drawing.image.clone(), None);
        }
    }

    pub(super) fn clear(&mut self, cx: &mut App) {
        self.queue.clear();
        for entry in std::mem::take(&mut self.entries).into_values() {
            self.release(entry, cx);
        }
    }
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
    let Some(frames) = image::frames(&bytes) else {
        let text = std::str::from_utf8(&bytes)
            .ok()
            .filter(|text| bytes.len() <= image::SVG_LIMIT && image::is_svg(text))
            .ok_or_else(|| image::Failure::Invalid.message().to_owned())?;
        image::check(text, true).map_err(|e| e.message().to_owned())?;
        return vector(text, image::fonts_for(text), width, scale, 0.);
    };
    let mut frames = frames.map_err(|e| e.message().to_owned())?;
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
    Drawing::new(frames, width as f32, height as f32, 0.)
}
