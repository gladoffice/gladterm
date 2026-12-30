//! The unsaved edits of a picture. Undo keeps versions of these small values
//! and never another copy of the pixels.
use crate::theme::Color;
use gpui::{Bounds, Point, RenderImage, SharedString, Size, point, size};
use image::{GenericImageView, ImageBuffer, Rgba, RgbaImage, imageops};
use std::{fmt::Write, sync::Arc};

pub(super) type Spot = Point<f32>;
pub(super) type Area = Bounds<f32>;

/// How far undo reaches back.
const VERSIONS: usize = 512;

/// A step that replaces every pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Change {
    Crop(Bounds<u32>),
    TurnLeft,
    TurnRight,
    Resize(Size<u32>),
}

impl Change {
    pub(super) fn size(self, old: Size<u32>) -> Size<u32> {
        match self {
            Self::Crop(area) => area.size,
            Self::TurnLeft | Self::TurnRight => size(old.height, old.width),
            Self::Resize(size) => size,
        }
    }

    fn pixels(self, image: &impl GenericImageView<Pixel = Rgba<u8>>) -> RgbaImage {
        match self {
            Self::Crop(area) => RgbaImage::from_fn(area.size.width, area.size.height, |x, y| {
                image.get_pixel(area.origin.x + x, area.origin.y + y)
            }),
            Self::TurnLeft => imageops::rotate270(image),
            Self::TurnRight => imageops::rotate90(image),
            Self::Resize(size) => resize(image, size),
        }
    }

    /// Keep an object at the same place of the picture.
    fn follow(self, old: Size<u32>, object: &Object) -> Object {
        let (width, height) = (old.width as f32, old.height as f32);
        match self {
            Self::Crop(area) => {
                let origin = area.origin.map(|v| v as f32);
                object.map(|p| p - origin, 1., 0)
            }
            Self::TurnLeft => object.map(|p| point(p.y, width - p.x), 1., 3),
            Self::TurnRight => object.map(|p| point(height - p.y, p.x), 1., 1),
            Self::Resize(new) => {
                let (x, y) = (new.width as f32 / width, new.height as f32 / height);
                object.map(|p| point(p.x * x, p.y * y), (x * y).sqrt(), 0)
            }
        }
    }
}

/// The first old pixel that each new one along a side is made of, and the
/// weights from there on. Catmull-Rom keeps edges sharp.
fn weights(old: u32, new: u32) -> Vec<(u32, Vec<f32>)> {
    let ratio = old as f32 / new as f32;
    let spread = ratio.max(1.);
    let curve = |x: f32| match x.abs() {
        x if x < 1. => (1.5 * x - 2.5) * x * x + 1.,
        x if x < 2. => ((2.5 - 0.5 * x) * x - 4.) * x + 2.,
        _ => 0.,
    };
    (0..new)
        .map(|i| {
            let center = (i as f32 + 0.5) * ratio;
            let first = ((center - 2. * spread).floor().max(0.) as u32).min(old - 1);
            let end = ((center + 2. * spread).ceil() as u32).clamp(first + 1, old);
            let mut weights: Vec<_> = (first..end)
                .map(|x| curve((x as f32 + 0.5 - center) / spread))
                .collect();
            let sum: f32 = weights.iter().sum();
            weights.iter_mut().for_each(|weight| *weight /= sum);
            (first, weights)
        })
        .collect()
}

/// The image crate would keep a whole intermediate picture of floats, up to
/// 1 GiB. This makes one row at a time.
fn resize(image: &impl GenericImageView<Pixel = Rgba<u8>>, size: Size<u32>) -> RgbaImage {
    let (width, height) = image.dimensions();
    let columns = weights(width, size.width);
    let mut line = vec![[0f32; 4]; width as usize];
    let mut out = RgbaImage::new(size.width, size.height);
    for ((top, rows), out) in weights(height, size.height).iter().zip(out.rows_mut()) {
        line.fill([0.; 4]);
        for (y, weight) in (*top..).zip(rows) {
            for (x, sum) in (0..).zip(&mut line) {
                let Rgba([r, g, b, a]) = image.get_pixel(x, y);
                // The hidden color of transparent pixels must not tint their neighbors.
                let alpha = weight * f32::from(a);
                let share = alpha / 255.;
                sum[0] += share * f32::from(r);
                sum[1] += share * f32::from(g);
                sum[2] += share * f32::from(b);
                sum[3] += alpha;
            }
        }
        for ((left, weights), pixel) in columns.iter().zip(out) {
            let mut sum = [0f32; 4];
            for (old, weight) in line[*left as usize..].iter().zip(weights) {
                for (sum, old) in sum.iter_mut().zip(old) {
                    *sum += weight * old;
                }
            }
            let [r, g, b, a] = sum;
            if a >= 0.5 {
                let color = |v: f32| (v * 255. / a).round() as u8;
                *pixel = Rgba([color(r), color(g), color(b), a.round() as u8]);
            }
        }
    }
    out
}

/// The pixels of `image` after some changes. The channel order stays the same.
pub(super) fn pixels(image: &RenderImage, changes: &[Change]) -> RgbaImage {
    let (width, height) = (image.size(0).width.0 as u32, image.size(0).height.0 as u32);
    let bytes = image.as_bytes(0).expect("a decoded picture");
    let view = ImageBuffer::<Rgba<u8>, _>::from_raw(width, height, bytes).expect("four channels");
    match changes.split_first() {
        None => RgbaImage::from_raw(width, height, bytes.to_vec()).expect("four channels"),
        Some((first, rest)) => rest
            .iter()
            .fold(first.pixels(&view), |image, change| change.pixels(&image)),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Shape {
    Stroke(Arc<Vec<Spot>>),
    Rectangle(Area),
    Ellipse(Area),
    /// Text starts at a corner and can have clockwise quarter turns.
    Text {
        text: SharedString,
        /// The family. Other ones fill in for characters it does not have.
        font: SharedString,
        at: Spot,
        turns: u8,
    },
}

/// Something drawn on the picture, in picture pixels.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Object {
    pub(super) shape: Shape,
    pub(super) color: Color,
    /// The width of the line or the size of the text.
    pub(super) size: f32,
}

/// A side or corner of a selection. Each axis is -1, 0 or 1.
pub(super) type Grip = (i8, i8);

pub(super) fn grips(area: Area) -> impl Iterator<Item = (Grip, Spot)> {
    let sides = |x| [-1, 0, 1].map(|y| (x, y));
    let half = |v: i8| (f32::from(v) + 1.) / 2.;
    [-1, 0, 1]
        .into_iter()
        .flat_map(sides)
        .filter(|grip| *grip != (0, 0))
        .map(move |(x, y)| {
            let offset = point(area.size.width * half(x), area.size.height * half(y));
            ((x, y), area.origin + offset)
        })
}

pub(super) fn corners(a: Spot, b: Spot) -> Area {
    Area::from_corners(a.min(&b), a.max(&b))
}

/// Clockwise quarter turns around the origin. Exact, unlike sine and cosine.
pub(super) fn turned(p: Spot, turns: u8) -> Spot {
    match turns % 4 {
        0 => p,
        1 => point(-p.y, p.x),
        2 => point(-p.x, -p.y),
        _ => point(p.y, -p.x),
    }
}

/// Move the held side or corner of an area.
pub(super) fn pull(area: Area, (x, y): Grip, to: Spot) -> Area {
    let (mut a, mut b) = (area.origin, area.bottom_right());
    match x {
        -1 => a.x = to.x,
        1 => b.x = to.x,
        _ => {}
    }
    match y {
        -1 => a.y = to.y,
        1 => b.y = to.y,
        _ => {}
    }
    corners(a, b)
}

pub(super) enum Segment {
    Move(Spot),
    Line(Spot),
    /// A curve with its control point first.
    Quad(Spot, Spot),
    Cubic(Spot, Spot, Spot),
    Close,
}

impl Object {
    pub(super) const TEXT: std::ops::RangeInclusive<f32> = 6.0..=1000.0;
    pub(super) const LINE: std::ops::RangeInclusive<f32> = 1.0..=200.0;

    pub(super) fn is_text(&self) -> bool {
        matches!(self.shape, Shape::Text { .. })
    }

    pub(super) fn sizes(&self) -> std::ops::RangeInclusive<f32> {
        if self.is_text() {
            Self::TEXT
        } else {
            Self::LINE
        }
    }

    pub(super) fn map(&self, to: impl Fn(Spot) -> Spot, scale: f32, turns: u8) -> Self {
        let area = |area: &Area| corners(to(area.origin), to(area.bottom_right()));
        let shape = match &self.shape {
            Shape::Stroke(points) => {
                Shape::Stroke(Arc::new(points.iter().map(|p| to(*p)).collect()))
            }
            Shape::Rectangle(a) => Shape::Rectangle(area(a)),
            Shape::Ellipse(a) => Shape::Ellipse(area(a)),
            Shape::Text {
                text,
                font,
                at,
                turns: t,
            } => Shape::Text {
                text: text.clone(),
                font: font.clone(),
                // Whole pixels keep the glyphs identical on screen and in the file.
                at: to(*at).map(f32::round),
                turns: (t + turns) % 4,
            },
        };
        let sizes = self.sizes();
        Self {
            shape,
            color: self.color,
            size: (self.size * scale).clamp(*sizes.start(), *sizes.end()),
        }
    }

    /// Fit the object from its bounds into others, whose `grip` was moved.
    pub(super) fn fit(&self, from: Area, to: Area, grip: Grip) -> Self {
        let ratio = |new: f32, old: f32| if old > 0. { new / old } else { 1. };
        let x = ratio(to.size.width, from.size.width);
        let y = ratio(to.size.height, from.size.height);
        if !self.is_text() {
            return self.map(
                |p| {
                    let p = p - from.origin;
                    to.origin + point(p.x * x, p.y * y)
                },
                1.,
                0,
            );
        }
        // Letters keep their proportions. The opposite corner stays in place.
        let scale = match grip {
            (_, 0) => x,
            (0, _) => y,
            _ => x.max(y),
        };
        let size = (self.size * scale).clamp(*Self::TEXT.start(), *Self::TEXT.end());
        let scale = size / self.size;
        let side = |held: i8, low: f32, high: f32| if held < 0 { high } else { low };
        let fixed = point(
            side(grip.0, from.left(), from.right()),
            side(grip.1, from.top(), from.bottom()),
        );
        self.map(|p| fixed + (p - fixed) * scale, scale, 0)
    }

    /// The line of a shape, for both the screen and the saved file.
    pub(super) fn outline(&self) -> Vec<Segment> {
        use Segment::*;
        match &self.shape {
            Shape::Text { .. } => vec![],
            Shape::Rectangle(area) => vec![
                Move(area.origin),
                Line(area.top_right()),
                Line(area.bottom_right()),
                Line(area.bottom_left()),
                Close,
            ],
            Shape::Ellipse(area) => {
                // Four curves approximate an ellipse to within 0.03%.
                const CURVE: f32 = 0.552_284_8;
                let center = area.center();
                let (x, y) = (area.size.width / 2., area.size.height / 2.);
                let at = |dx: f32, dy: f32| center + point(dx * x, dy * y);
                vec![
                    Move(at(1., 0.)),
                    Cubic(at(1., CURVE), at(CURVE, 1.), at(0., 1.)),
                    Cubic(at(-CURVE, 1.), at(-1., CURVE), at(-1., 0.)),
                    Cubic(at(-1., -CURVE), at(-CURVE, -1.), at(0., -1.)),
                    Cubic(at(CURVE, -1.), at(1., -CURVE), at(1., 0.)),
                    Close,
                ]
            }
            Shape::Stroke(points) => {
                let mut path = vec![Move(points[0])];
                for pair in points[1..].windows(2) {
                    path.push(Quad(pair[0], (pair[0] + pair[1]) * 0.5));
                }
                // A single point needs some length to show its round ends.
                path.push(Line(match points.as_slice() {
                    [only] => *only + point(0.1, 0.),
                    [.., last] => *last,
                    [] => unreachable!("a stroke starts with a point"),
                }));
                path
            }
        }
    }

    /// The bounds of the shape itself, without the width of its line.
    /// Text has none before it is laid out.
    pub(super) fn area(&self) -> Option<Area> {
        match &self.shape {
            Shape::Text { .. } => None,
            Shape::Rectangle(area) | Shape::Ellipse(area) => Some(*area),
            Shape::Stroke(points) => {
                let first = corners(points[0], points[0]);
                Some(points.iter().fold(first, |area, p| {
                    Area::from_corners(area.origin.min(p), area.bottom_right().max(p))
                }))
            }
        }
    }

    /// Whether the line of a shape reaches into this area. The control points
    /// of a curve can be there without it.
    pub(super) fn meets(&self, area: Area) -> bool {
        let (mut start, mut end) = (Spot::default(), Spot::default());
        self.is_text()
            || self.outline().into_iter().any(|segment| {
                let mut curve = vec![end];
                match segment {
                    Segment::Move(p) => start = p,
                    Segment::Line(p) => curve.push(p),
                    Segment::Quad(a, p) => curve.extend([a, p]),
                    Segment::Cubic(a, b, p) => curve.extend([a, b, p]),
                    Segment::Close => curve.push(start),
                }
                if curve.len() == 1 {
                    end = start;
                    return false;
                }
                // Short pieces of a curve are nearly straight.
                (1..=16).any(|i| {
                    let mut points = curve.clone();
                    while points.len() > 1 {
                        let along = |p: &[Spot]| p[0] + (p[1] - p[0]) * (i as f32 / 16.);
                        points = points.windows(2).map(along).collect();
                    }
                    let piece = corners(end, points[0]);
                    end = points[0];
                    piece.dilate(self.size / 2.).intersects(&area)
                })
            })
    }

    /// Whether a point is on the line of a shape, give or take `slop`.
    pub(super) fn touches(&self, p: Spot, slop: f32) -> bool {
        let reach = self.size / 2. + slop;
        match &self.shape {
            Shape::Text { .. } => false,
            Shape::Rectangle(area) => {
                area.dilate(reach).contains(&p)
                    && !(area.size.width > 2. * reach
                        && area.size.height > 2. * reach
                        && area.inset(reach).contains(&p))
            }
            Shape::Ellipse(area) => {
                let (x, y) = (area.size.width / 2., area.size.height / 2.);
                let d = p - area.center();
                let ratio = |x: f32, y: f32| (d.x / x).hypot(d.y / y);
                ratio(x + reach, y + reach) <= 1.
                    && (x <= reach || y <= reach || ratio(x - reach, y - reach) >= 1.)
            }
            Shape::Stroke(points) => {
                let near = |a: Spot, b: Spot| {
                    let (line, to) = (b - a, p - a);
                    let length = line.x * line.x + line.y * line.y;
                    let t = if length > 0. {
                        ((to.x * line.x + to.y * line.y) / length).clamp(0., 1.)
                    } else {
                        0.
                    };
                    let d = to - line * t;
                    d.x.hypot(d.y) <= reach
                };
                near(points[0], points[0]) || points.windows(2).any(|l| near(l[0], l[1]))
            }
        }
    }
}

pub(super) const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1">"#;

/// An SVG with a shape at its place in the picture.
pub(super) fn svg(object: &Object) -> String {
    let mut out = format!(r#"{SVG}<path d=""#);
    for segment in object.outline() {
        match segment {
            Segment::Move(p) => write!(out, "M{} {}", p.x, p.y),
            Segment::Line(p) => write!(out, "L{} {}", p.x, p.y),
            Segment::Quad(a, p) => write!(out, "Q{} {} {} {}", a.x, a.y, p.x, p.y),
            Segment::Cubic(a, b, p) => {
                write!(out, "C{} {} {} {} {} {}", a.x, a.y, b.x, b.y, p.x, p.y)
            }
            Segment::Close => write!(out, "Z"),
        }
        .unwrap();
    }
    let (color, size) = (String::from(object.color), object.size);
    write!(
        out,
        r#"" fill="none" stroke="{color}" stroke-width="{size}" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
    )
    .unwrap();
    out
}

/// The selection after an edit in another view, if it is still the same object.
pub(super) fn kept(selection: usize, old: &[Object], new: &[Object]) -> Option<usize> {
    let object = old.get(selection)?;
    (new.get(selection) == Some(object)).then_some(selection)
}

/// The picture between two edits.
#[derive(Clone, Debug)]
pub(super) struct Version {
    id: u64,
    pub(super) size: Size<u32>,
    pub(super) changes: Arc<[Change]>,
    pub(super) objects: Arc<[Object]>,
}

#[derive(Clone)]
pub(super) struct History {
    versions: Vec<Version>,
    at: usize,
    last: u64,
}

impl History {
    pub(super) fn new(size: Size<u32>) -> Self {
        Self {
            versions: vec![Version {
                id: 0,
                size,
                changes: Arc::new([]),
                objects: Arc::new([]),
            }],
            at: 0,
            last: 0,
        }
    }

    pub(super) fn now(&self) -> &Version {
        &self.versions[self.at]
    }

    /// 0 is the picture in the file, also after undoing every edit.
    pub(super) fn revision(&self) -> u64 {
        self.now().id
    }

    pub(super) fn can_step(&self, back: bool) -> bool {
        if back {
            self.at > 0
        } else {
            self.at + 1 < self.versions.len()
        }
    }

    pub(super) fn step(&mut self, back: bool) {
        if self.can_step(back) {
            self.at = if back { self.at - 1 } else { self.at + 1 };
        }
    }

    pub(super) fn change(&mut self, change: Change) {
        let now = self.now();
        let next = Version {
            id: 0,
            size: change.size(now.size),
            changes: now.changes.iter().copied().chain([change]).collect(),
            objects: (now.objects.iter())
                .map(|object| change.follow(now.size, object))
                .collect(),
        };
        self.versions.truncate(self.at + 1);
        self.push(next);
    }

    /// Replace the objects. Everything after `since` becomes one step.
    pub(super) fn draw(&mut self, since: &Version, objects: Vec<Object>) {
        let Some(at) = self.versions.iter().rposition(|v| v.id == since.id) else {
            return;
        };
        let same = *since.objects == *objects;
        if same && self.at == at {
            return;
        }
        self.versions.truncate(at + 1);
        self.at = at;
        if !same {
            self.push(Version {
                objects: objects.into(),
                ..since.clone()
            });
        }
    }

    fn push(&mut self, mut version: Version) {
        self.last += 1;
        version.id = self.last;
        if self.versions.len() == VERSIONS {
            self.versions.remove(0);
        }
        self.versions.push(version);
        self.at = self.versions.len() - 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Frame;

    const RED: Color = Color(0xff0000);

    fn shape(shape: Shape) -> Object {
        Object {
            shape,
            color: RED,
            size: 2.,
        }
    }

    fn rectangle(x: f32, y: f32, width: f32, height: f32) -> Object {
        shape(Shape::Rectangle(Area::new(
            point(x, y),
            size(width, height),
        )))
    }

    fn draw(history: &mut History, objects: Vec<Object>) {
        let since = history.now().clone();
        history.draw(&since, objects);
    }

    #[test]
    fn undo_returns_to_the_file_and_a_new_edit_drops_the_undone_ones() {
        let mut history = History::new(size(100, 50));
        let (a, b) = (rectangle(1., 1., 5., 5.), rectangle(20., 20., 5., 5.));
        draw(&mut history, vec![a.clone()]);
        draw(&mut history, vec![a.clone(), b.clone()]);
        assert_ne!(history.revision(), 0);
        history.step(true);
        assert_eq!(*history.now().objects, *std::slice::from_ref(&a));
        history.step(true);
        history.step(true);
        assert_eq!(history.revision(), 0);
        history.step(false);
        history.step(false);
        assert_eq!(*history.now().objects, [a.clone(), b.clone()]);
        history.step(true);
        history.change(Change::TurnRight);
        assert!(!history.can_step(false));
        assert_eq!(history.now().size, size(50, 100));
        history.step(true);
        assert_eq!(*history.now().objects, [a]);
    }

    #[test]
    fn an_edit_in_another_view_never_selects_another_object() {
        let [a, b, c] = [1., 20., 40.].map(|x| rectangle(x, 1., 5., 5.));
        let old = [a.clone(), b.clone(), c.clone()];
        assert_eq!(kept(1, &old, &[b.clone(), c.clone()]), None);
        assert_eq!(kept(1, &old, &[a.clone(), b.clone()]), Some(1));
        assert_eq!(kept(2, &old, &[a, b]), None);
    }

    #[test]
    fn typing_is_one_step_and_leaves_none_if_nothing_changed() {
        let mut history = History::new(size(100, 50));
        let since = history.now().clone();
        history.draw(&since, vec![rectangle(1., 1., 5., 5.)]);
        history.draw(&since, vec![rectangle(1., 1., 9., 9.)]);
        assert_eq!(history.versions.len(), 2);
        history.draw(&since, vec![]);
        assert_eq!((history.versions.len(), history.revision()), (1, 0));
        // Looking at an object without changing it keeps the undone steps.
        history.draw(&since, vec![rectangle(1., 1., 5., 5.)]);
        history.step(true);
        history.draw(&since, vec![]);
        assert!(history.can_step(false));
    }

    #[test]
    fn long_histories_drop_the_oldest_steps() {
        let mut history = History::new(size(100, 50));
        for i in 0..VERSIONS + 5 {
            draw(&mut history, vec![rectangle(i as f32, 0., 5., 5.)]);
        }
        assert_eq!(history.versions.len(), VERSIONS);
        assert_eq!(
            *history.now().objects,
            [rectangle((VERSIONS + 4) as f32, 0., 5., 5.)]
        );
    }

    #[test]
    fn objects_stay_on_the_same_pixels_through_crop_turn_and_resize() {
        let mut history = History::new(size(100, 60));
        let text = |at, turns| {
            shape(Shape::Text {
                text: "A".into(),
                font: "Inter".into(),
                at,
                turns,
            })
        };
        let start = vec![
            Object {
                size: 20.,
                ..text(point(30., 20.), 0)
            },
            rectangle(30., 20., 40., 10.),
        ];
        draw(&mut history, start);
        history.change(Change::Crop(Bounds::new(point(10, 10), size(80, 40))));
        assert_eq!(history.now().size, size(80, 40));
        assert_eq!(history.now().objects[1], rectangle(20., 10., 40., 10.));
        history.change(Change::TurnRight);
        assert_eq!(history.now().size, size(40, 80));
        assert_eq!(history.now().objects[1], rectangle(20., 20., 10., 40.));
        let Shape::Text { at, turns, .. } = &history.now().objects[0].shape else {
            panic!("text stays text")
        };
        assert_eq!((*at, *turns), (point(30., 20.), 1));
        history.change(Change::TurnLeft);
        assert_eq!(history.now().objects[1], rectangle(20., 10., 40., 10.));
        history.change(Change::Resize(size(160, 80)));
        let half = &history.now().objects[1];
        assert_eq!(half.area(), rectangle(40., 20., 80., 20.).area());
        assert_eq!(half.size, 4.);
    }

    #[test]
    fn changed_pixels_match_their_new_places() {
        let mut image = RgbaImage::from_pixel(4, 2, Rgba([1, 2, 3, 255]));
        image.put_pixel(3, 0, Rgba([9, 9, 9, 255]));
        let image = RenderImage::new(vec![Frame::new(image)]);
        let right = pixels(&image, &[Change::TurnRight]);
        assert_eq!(right.dimensions(), (2, 4));
        assert_eq!(right.get_pixel(1, 3), &Rgba([9, 9, 9, 255]));
        let crop = Change::Crop(Bounds::new(point(1, 2), size(1, 2)));
        let both = pixels(&image, &[Change::TurnRight, crop]);
        assert_eq!(both.dimensions(), (1, 2));
        assert_eq!(both.get_pixel(0, 1), &Rgba([9, 9, 9, 255]));
        let back = pixels(&image, &[Change::TurnRight, Change::TurnLeft]);
        assert_eq!(back.as_raw(), image.as_bytes(0).unwrap());
    }

    #[test]
    fn resizing_matches_the_image_crate() {
        let image = RgbaImage::from_fn(97, 61, |x, y| {
            let line = if (x / 7 + y / 5) % 2 == 0 { 230 } else { 20 };
            Rgba([line, (x * 2) as u8, (y * 4) as u8, 255])
        });
        for (width, height) in [(40, 23), (200, 150), (30, 190), (97, 1), (1, 61)] {
            let ours = resize(&image, size(width, height));
            let filter = imageops::FilterType::CatmullRom;
            let theirs = imageops::resize(&image, width, height, filter);
            for (a, b) in ours.as_raw().iter().zip(theirs.as_raw()) {
                assert!(a.abs_diff(*b) <= 1, "{width} × {height}: {a} {b}");
            }
        }
    }

    #[test]
    fn hidden_colors_do_not_bleed_when_resizing() {
        let image = RgbaImage::from_fn(8, 8, |x, _| {
            if x < 4 {
                Rgba([0, 255, 0, 0])
            } else {
                Rgba([255, 0, 0, 255])
            }
        });
        let small = resize(&image, size(5, 5));
        assert_eq!(small.dimensions(), (5, 5));
        assert!(small.pixels().any(|p| p[3] > 0 && p[3] < 255));
        assert!(small.pixels().all(|p| p[3] < 8 || p[1] < 8), "{small:?}");
    }

    #[test]
    fn lines_are_picked_on_their_line_and_not_inside() {
        let rectangle = rectangle(10., 10., 40., 40.);
        assert!(rectangle.touches(point(11., 30.), 2.));
        assert!(!rectangle.touches(point(30., 30.), 2.));
        let ellipse = shape(Shape::Ellipse(rectangle.area().unwrap()));
        assert!(ellipse.touches(point(30., 11.), 2.));
        assert!(!ellipse.touches(point(11., 11.), 2.));
        assert!(!ellipse.touches(point(30., 30.), 2.));
        let stroke = shape(Shape::Stroke(Arc::new(vec![
            point(0., 0.),
            point(20., 20.),
        ])));
        assert!(stroke.touches(point(10., 11.), 1.));
        assert!(!stroke.touches(point(10., 16.), 1.));
    }

    #[test]
    fn shapes_beside_the_picture_do_not_meet_it() {
        let whole = Bounds::new(point(0., 0.), size(100., 50.));
        let stroke = |y| Shape::Stroke(Arc::new(vec![point(10., y), point(90., y)]));
        let meets = |y| shape(stroke(y)).meets(whole);
        assert!(!meets(-20.) && !meets(70.));
        // Half of this line is on the picture.
        assert!(meets(0.) && meets(25.));
        assert!(rectangle(-10., -10., 20., 20.).meets(whole));
        assert!(!rectangle(110., 0., 20., 20.).meets(whole));
        // Lines can go around the picture, or turn before they reach it.
        assert!(!rectangle(-20., -20., 140., 90.).meets(whole));
        let curve = |y| {
            let points = [(10., -30.), (50., y), (90., -30.)];
            let points = points.map(|(x, y)| point(x, y)).to_vec();
            shape(Shape::Stroke(Arc::new(points)))
        };
        assert!(!curve(1.).meets(whole));
        assert!(curve(40.).meets(whole));
    }

    #[test]
    fn pulling_a_corner_resizes_shapes_and_scales_text() {
        let object = rectangle(10., 10., 20., 20.);
        let from = object.area().unwrap();
        let to = pull(from, (1, 1), point(50., 20.));
        assert_eq!(object.fit(from, to, (1, 1)), rectangle(10., 10., 40., 10.));
        // Pulling a side past the other one flips the shape.
        let to = pull(from, (-1, 0), point(40., 0.));
        assert_eq!(object.fit(from, to, (-1, 0)), rectangle(30., 10., 10., 20.));
        let text = Object {
            size: 10.,
            ..shape(Shape::Text {
                text: "A".into(),
                font: "Inter".into(),
                at: point(10., 10.),
                turns: 0,
            })
        };
        let grown = text.fit(from, pull(from, (-1, -1), point(-10., -10.)), (-1, -1));
        assert_eq!(grown.size, 20.);
        let Shape::Text { at, .. } = grown.shape else {
            panic!("text stays text")
        };
        assert_eq!(at, point(-10., -10.));
    }
}
