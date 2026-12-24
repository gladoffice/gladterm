//! Draw an SVG file only if the memory and time that it takes are bounded.
//! resvg allocates a layer for each isolated group, mask, clip path, pattern
//! and filter result and keeps the outer ones until the inner ones are drawn.
//! This follows its order and layer sizes (resvg 0.49) without drawing.
use resvg::{
    tiny_skia::{IntRect, Pixmap},
    usvg::{self, Group, ImageKind, Node, NonZeroRect, Paint, Rect, Transform, filter},
};
use std::collections::HashMap;

/// The bytes of all layers that may exist at the same time, and the output.
const MEMORY: u64 = 256 * 1024 * 1024;
/// Simple operations on one pixel. This is a rough estimate of the time and
/// ends drawings that would take minutes.
const WORK: u64 = 8 << 30;
/// Icons are checked while a list is drawn.
pub const ICON_WORK: u64 = WORK / 8;
/// What a node takes, whatever its size.
const NODE: u64 = 1024;

/// What an icon may contain. GPUI reads it again on a thread with a small stack.
pub const ICON: Extent = Extent {
    levels: 32,
    elements: 1 << 17,
    styled: false,
};

/// How deep and how large a document may get.
pub struct Extent {
    pub levels: usize,
    pub elements: u64,
    /// Whether style sheets may name more than gradients. This does not follow
    /// such names, so whoever allows them needs another limit.
    pub styled: bool,
}

/// The elements that a property like `fill` names.
fn named(value: &str) -> impl Iterator<Item = &str> {
    value.split("url(").skip(1).filter_map(|part| {
        let quotes = |c: char| c.is_whitespace() || matches!(c, '\'' | '"');
        let id = part.trim_start_matches(quotes).strip_prefix('#')?;
        id.split([')', '\'', '"']).next().map(str::trim)
    })
}

impl Extent {
    /// usvg calls itself for each level of a document and for each element that
    /// another one names, so a deep one overflows the stack of the thread.
    pub fn holds(&self, document: &roxmltree::Document) -> bool {
        // The number of a node is its place in this list.
        let nodes: Vec<_> = document.descendants().collect();
        // Several elements can have the same ID, and usvg uses the first or the
        // last one. Count with all of them.
        let mut ids = HashMap::new();
        let mut group = vec![None; nodes.len()];
        for (node, group) in nodes.iter().zip(&mut group) {
            if let Some(id) = node.attribute("id") {
                let next = ids.len();
                *group = Some(*ids.entry(id).or_insert(next));
            }
        }
        if !self.styled {
            let gradient = |name| matches!(name, "linearGradient" | "radialGradient");
            let mut plain = vec![true; ids.len()];
            for (node, group) in nodes.iter().zip(&group) {
                if let Some(group) = *group {
                    plain[group] &= gradient(node.tag_name().name());
                }
            }
            let sheets = nodes.iter().filter(|n| n.tag_name().name() == "style");
            let mut names = sheets
                .flat_map(|sheet| sheet.children())
                .flat_map(|text| named(text.text().unwrap_or_default()));
            if names.any(|id| ids.get(id).is_some_and(|group| !plain[*group])) {
                return false;
            }
        }
        // Each element with the group that it names, in the order of the document.
        let mut names: Vec<(usize, usize)> = Vec::new();
        for (from, node) in nodes.iter().enumerate() {
            for attribute in node.attributes() {
                let value = attribute.value();
                if attribute.name() != "href" {
                    names.extend(named(value).filter_map(|id| Some((from, *ids.get(id)?))));
                } else if let Some(id) = value.trim().strip_prefix('#')
                    // A link to a place in the document draws nothing there.
                    && node.tag_name().name() != "a"
                    && let Some(group) = ids.get(id)
                {
                    names.push((from, *group));
                }
            }
        }

        // Move every element below its parent and below all that name it.
        // Elements that name each other in a circle move down without end.
        let mut levels = vec![0; nodes.len()];
        let mut lowest = vec![0; ids.len()];
        let mut moved = true;
        while moved {
            moved = false;
            let mut names = names.iter().peekable();
            for (i, node) in nodes.iter().enumerate() {
                if let Some(parent) = node.parent() {
                    levels[i] = levels[i].max(levels[parent.id().get_usize()] + 1);
                }
                if let Some(group) = group[i] {
                    levels[i] = levels[i].max(lowest[group]);
                }
                if levels[i] > self.levels {
                    return false;
                }
                while let Some((_, to)) = names.next_if(|(from, _)| *from == i) {
                    if lowest[*to] <= levels[i] {
                        lowest[*to] = levels[i] + 1;
                        moved = true;
                    }
                }
            }
        }

        // Count an element again for each time that it is named, the deepest first.
        let mut order: Vec<_> = (0..nodes.len()).collect();
        order.sort_unstable_by_key(|i| std::cmp::Reverse(levels[*i]));
        let mut elements = vec![1u64; nodes.len()];
        let mut largest = vec![0; ids.len()];
        for i in order {
            let start = names.partition_point(|(from, _)| *from < i);
            let named = names[start..].iter().take_while(|(from, _)| *from == i);
            let inside = (nodes[i]
                .children()
                .map(|child| elements[child.id().get_usize()]))
            .chain(named.map(|(_, to)| largest[*to]));
            elements[i] = inside.fold(1, u64::saturating_add);
            if let Some(group) = group[i] {
                largest[group] = elements[i].max(largest[group]);
            }
        }
        elements[0] <= self.elements
    }
}

type Canvas = (u32, u32);
/// Nothing if the drawing goes over the budget.
type Fits = Option<()>;

/// Draw onto a new canvas, or return nothing if this takes too much.
pub fn draw(tree: &usvg::Tree, transform: Transform, canvas: Canvas) -> Option<Pixmap> {
    if !fits(tree, transform, canvas, WORK) {
        return None;
    }
    let mut pixmap = Pixmap::new(canvas.0, canvas.1)?;
    resvg::render(tree, transform, &mut pixmap.as_mut());
    Some(pixmap)
}

pub fn fits(tree: &usvg::Tree, transform: Transform, canvas: Canvas, work: u64) -> bool {
    let mut left = Budget {
        memory: MEMORY,
        work,
    };
    left.tree(tree, transform, canvas).is_some()
}

/// What is left of the limits.
struct Budget {
    memory: u64,
    work: u64,
}

impl Budget {
    fn spend(&mut self, work: u64) -> Fits {
        self.work = self.work.checked_sub(work)?;
        Some(())
    }

    /// Keep a layer until everything inside it is drawn.
    fn hold(&mut self, canvas: Canvas, bytes: u64, inside: impl FnOnce(&mut Self) -> Fits) -> Fits {
        let size = pixels(canvas).saturating_mul(bytes);
        self.memory = self.memory.checked_sub(size)?;
        self.spend(size)?;
        inside(self)?;
        self.memory += size;
        Some(())
    }

    fn tree(&mut self, tree: &usvg::Tree, transform: Transform, canvas: Canvas) -> Fits {
        self.hold(canvas, 4, |left| {
            // The memory limit keeps these numbers small.
            let (width, height) = (canvas.0 as i32, canvas.1 as i32);
            // Layers can reach this far past the picture.
            let area = IntRect::from_ltrb(-2 * width, -2 * height, 3 * width, 3 * height);
            area.map_or(Some(()), |area| {
                left.nodes(tree.root(), area, transform, canvas)
            })
        })
    }

    fn nodes(&mut self, parent: &Group, area: IntRect, at: Transform, canvas: Canvas) -> Fits {
        for node in parent.children() {
            self.spend(NODE)?;
            match node {
                Node::Group(group) => self.group(group, area, at, canvas)?,
                Node::Text(text) => self.group(text.flattened(), area, at, canvas)?,
                Node::Path(path) => self.path(path, area, at, canvas)?,
                Node::Image(image) if image.is_visible() => match image.kind() {
                    ImageKind::SVG(tree) => self.tree(tree, at, canvas)?,
                    _ => {
                        let size = image.size();
                        let size = (size.width().ceil() as u32, size.height().ceil() as u32);
                        // The decoded picture and its copy with premultiplied colors.
                        self.hold(size, 8, |_| Some(()))?;
                        self.spend(16 * covered(image.bounding_box(), at, canvas, f32::MAX))?;
                    }
                },
                Node::Image(_) => {}
            }
        }
        Some(())
    }

    fn group(&mut self, group: &Group, area: IntRect, at: Transform, canvas: Canvas) -> Fits {
        let at = at.pre_concat(group.transform());
        if !group.should_isolate() {
            return self.nodes(group, area, at, canvas);
        }
        let Some((area, at, canvas)) = layer(group, area, at) else {
            // resvg draws nothing.
            return Some(());
        };
        self.hold(canvas, 4, |left| {
            left.nodes(group, area, at, canvas)?;
            for filter in group.filters() {
                left.filter(filter, at, canvas)?;
            }
            if let Some(clip) = group.clip_path() {
                left.clip(clip, at, canvas)?;
            }
            group
                .mask()
                .map_or(Some(()), |mask| left.mask(mask, area, at, canvas))
        })
    }

    fn path(&mut self, path: &usvg::Path, area: IntRect, at: Transform, canvas: Canvas) -> Fits {
        if !path.is_visible() {
            return Some(());
        }
        let points = path.data().points();
        self.spend(points.len() as u64 * 64)?;
        if let Some(fill) = path.fill() {
            // Triangles from the first point cover the shape. Many shapes are
            // much smaller than their box.
            let triangles: f32 = points
                .windows(2)
                .map(|p| (p[0] - points[0]).cross(p[1] - points[0]).abs() / 2.)
                .sum();
            let area_drawn = triangles * (at.sx * at.sy - at.kx * at.ky).abs();
            let pixels = covered(path.bounding_box(), at, canvas, area_drawn);
            self.paint(fill.paint(), pixels, area, at)?;
        }
        if let Some(stroke) = path.stroke() {
            let length: f32 = points.windows(2).map(|p| p[0].distance(p[1])).sum();
            if let Some(dashes) = stroke.dasharray() {
                let count = length / dashes.iter().sum::<f32>() * dashes.len() as f32;
                self.spend((count as u64).saturating_mul(NODE))?;
            }
            let (x, y) = at.get_scale();
            let scale = x.max(y);
            let line = (length * scale) * (stroke.width().get() * scale + 2.);
            let pixels = covered(path.stroke_bounding_box(), at, canvas, line);
            self.paint(stroke.paint(), pixels, area, at)?;
        }
        Some(())
    }

    fn paint(&mut self, paint: &Paint, pixels: u64, area: IntRect, at: Transform) -> Fits {
        match paint {
            Paint::Color(_) => self.spend(pixels),
            Paint::LinearGradient(_) | Paint::RadialGradient(_) => self.spend(pixels * 8),
            Paint::Pattern(pattern) => {
                // One tile can be larger than the picture.
                let (x, y) = at.pre_concat(pattern.transform()).get_scale();
                let rect = pattern.rect();
                let tile = (
                    (rect.width() * x).round() as u32,
                    (rect.height() * y).round() as u32,
                );
                if tile.0 == 0 || tile.1 == 0 {
                    return Some(());
                }
                self.hold(tile, 4, |left| {
                    left.nodes(pattern.root(), area, Transform::from_scale(x, y), tile)?;
                    left.spend(pixels * 32)
                })
            }
        }
    }

    fn clip(&mut self, clip: &usvg::ClipPath, at: Transform, canvas: Canvas) -> Fits {
        // The shape, then its alpha channel alone.
        self.hold(canvas, 5, |left| {
            left.clip_shape(clip.root(), at.pre_concat(clip.transform()), canvas)?;
            clip.clip_path()
                .map_or(Some(()), |clip| left.clip(clip, at, canvas))
        })
    }

    fn clip_shape(&mut self, parent: &Group, at: Transform, canvas: Canvas) -> Fits {
        for node in parent.children() {
            self.spend(NODE)?;
            match node {
                Node::Path(path) => {
                    let area = IntRect::from_xywh(0, 0, 1, 1)?;
                    self.path(path, area, at, canvas)?;
                }
                Node::Text(text) => self.clip_shape(text.flattened(), at, canvas)?,
                Node::Group(group) => {
                    let at = at.pre_concat(group.transform());
                    if let Some(clip) = group.clip_path() {
                        self.hold(canvas, 4, |left| {
                            left.clip_shape(group, at, canvas)?;
                            left.clip(clip, at, canvas)
                        })?;
                    } else {
                        self.clip_shape(group, at, canvas)?;
                    }
                }
                Node::Image(_) => {}
            }
        }
        Some(())
    }

    fn mask(&mut self, mask: &usvg::Mask, area: IntRect, at: Transform, canvas: Canvas) -> Fits {
        if mask.root().children().is_empty() {
            return Some(());
        }
        // The content and the region of the mask.
        self.hold(canvas, 5, |left| {
            left.nodes(mask.root(), area, at, canvas)?;
            mask.mask()
                .map_or(Some(()), |mask| left.mask(mask, area, at, canvas))
        })
    }

    /// Every result is as large as the layer at most and stays until the end.
    fn filter(&mut self, filter: &filter::Filter, at: Transform, canvas: Canvas) -> Fits {
        let whole = pixels(canvas);
        let memory = self.memory;
        // The part of the layer that the filter reads.
        self.memory = self.memory.checked_sub(whole.saturating_mul(4))?;
        for primitive in filter.primitives() {
            // Two inputs, a buffer and the result.
            self.memory.checked_sub(whole.saturating_mul(16))?;
            self.memory -= whole * 4;
            let (x, y) = at.get_scale();
            let each = match primitive.kind() {
                filter::Kind::Image(image) => {
                    self.filter_image(image, filter, primitive, at, canvas)?;
                    16
                }
                filter::Kind::Morphology(fe) => {
                    let side = |radius: f32, side: u32| {
                        (2 * (radius.round() as u64)).min(u64::from(side)) + 1
                    };
                    side(fe.radius_x().get() * x, canvas.0)
                        * side(fe.radius_y().get() * y, canvas.1)
                }
                filter::Kind::ConvolveMatrix(fe) => {
                    16 + 8 * u64::from(fe.matrix().columns()) * u64::from(fe.matrix().rows())
                }
                filter::Kind::Turbulence(fe) => 256 * (1 + u64::from(fe.num_octaves())),
                filter::Kind::Merge(fe) => 16 * (1 + fe.inputs().len() as u64),
                _ => 64,
            };
            self.spend(whole.saturating_mul(each.saturating_add(16)))?;
        }
        self.memory = memory;
        Some(())
    }

    fn filter_image(
        &mut self,
        image: &filter::Image,
        filter: &filter::Filter,
        primitive: &filter::Primitive,
        at: Transform,
        canvas: Canvas,
    ) -> Fits {
        let corner = |rect: NonZeroRect| {
            let rect = rect.transform(at)?;
            Some((rect.x().floor(), rect.y().floor()))
        };
        let (Some(region), Some(part)) = (corner(filter.rect()), corner(primitive.rect())) else {
            return Some(());
        };
        let (x, y) = at.get_scale();
        let (left, top) = (part.0 - region.0.max(0.), part.1 - region.1.max(0.));
        let at = Transform::from_row(x, 0., 0., y, left, top);
        let area = IntRect::from_xywh(0, 0, canvas.0, canvas.1)?;
        self.nodes(image.root(), area, at, canvas)
    }
}

fn pixels(canvas: Canvas) -> u64 {
    u64::from(canvas.0) * u64::from(canvas.1)
}

/// The pixels to paint for a shape in this box, and some work for each row.
fn covered(rect: Rect, at: Transform, canvas: Canvas, shape: f32) -> u64 {
    let whole = Rect::from_xywh(0., 0., canvas.0 as f32, canvas.1 as f32);
    let part = rect
        .transform(at)
        .zip(whole)
        .and_then(|(rect, whole)| rect.intersect(&whole));
    part.map_or(0, |part| {
        let rows = part.height().ceil() as u64;
        (part.width().ceil() as u64 * rows).min(shape as u64) + 64 * rows
    })
}

/// The largest area, the transform and the size of the layer of a group, as in
/// render_group and render_layer of resvg.
fn layer(group: &Group, area: IntRect, at: Transform) -> Option<(IntRect, Transform, Canvas)> {
    let filtered = !group.filters().is_empty();
    let rest = if filtered {
        let (x, y) = (at.sx.hypot(at.ky), at.kx.hypot(at.sy));
        Transform::from_row(at.sx / x, at.ky / x, at.kx / y, at.sy / y, 0., 0.)
    } else {
        Transform::identity()
    };
    let back = rest.invert()?;
    let area = area.to_rect().transform(back)?.round_out()?;
    let at = back.pre_concat(at);
    let bounds = group.layer_bounding_box().transform(at)?;
    let (x, y) = (bounds.x().floor() as i32, bounds.y().floor() as i32);
    let (width, height) = (bounds.width().ceil() as u32, bounds.height().ceil() as u32);
    let rect = if filtered {
        IntRect::from_xywh(x, y, width.max(1), height.max(1))?
    } else {
        IntRect::from_xywh(
            x.checked_sub(2)?,
            y.checked_sub(2)?,
            width.checked_add(4)?,
            height.checked_add(4)?,
        )?
    }
    .intersect(&area)?;
    let at = Transform::from_translate(-rect.x() as f32, -rect.y() as f32).pre_concat(at);
    Some((area, at, (rect.width(), rect.height())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fits(body: &str, side: u32) -> bool {
        let head = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'>";
        let tree = usvg::Tree::from_str(&format!("{head}{body}</svg>"), &Default::default());
        let scale = side as f32 / 100.;
        super::fits(
            &tree.unwrap(),
            Transform::from_scale(scale, scale),
            (side, side),
            WORK,
        )
    }

    #[test]
    fn deep_and_growing_documents_are_refused() {
        let holds = |body: &str| {
            let document = format!("<svg xmlns='http://www.w3.org/2000/svg'>{body}</svg>");
            ICON.holds(&roxmltree::Document::parse(&document).unwrap())
        };
        let nested = |count| "<g>".repeat(count) + &"</g>".repeat(count);
        assert!(holds(&nested(20)));
        assert!(!holds(&nested(40)));
        assert!(!holds(&nested(100_000)));
        // Each element names the next one, in both orders of the document.
        let chain = |count: usize, times: usize, back: bool| {
            let link = |i: usize| {
                let uses = format!("<use href='#a{}'/>", i + 1).repeat(times);
                format!("<g id='a{i}'>{uses}</g>")
            };
            let links = (0..count).map(link);
            if back {
                links.rev().collect::<String>()
            } else {
                links.collect()
            }
        };
        for back in [false, true] {
            assert!(holds(&chain(8, 1, back)));
            assert!(!holds(&chain(40, 1, back)));
            assert!(holds(&chain(8, 2, back)));
            assert!(!holds(&chain(8, 9, back)));
        }
        let clip = |to| format!("<clipPath id='a' clip-path=\"url( '#{to}' )\"/>");
        assert!(holds(&clip("b")));
        assert!(!holds(&clip("a")));
        // The definition can be inside the element that names it.
        assert!(holds("<g clip-path='url(#a)'><clipPath id='a'/></g>"));
        assert!(holds("<a id='a' href='#a'/>"));
        // One of two elements with the same ID leads back.
        let twice = |ids: [&str; 2]| {
            let [first, last] = ids.map(|to| format!("<g id='a'><use href='#{to}'/></g>"));
            holds(&format!("{first}{last}<g id='b'/>"))
        };
        assert!(twice(["b", "b"]));
        assert!(!twice(["a", "b"]) && !twice(["b", "a"]));
        let sheet = "<style>.x{fill:url(#a)}</style>";
        assert!(holds(&format!("{sheet}<linearGradient id='a'/>")));
        assert!(!holds(&format!("{sheet}<pattern id='a'/>")));
    }

    #[test]
    fn layers_that_exist_together_share_one_limit() {
        // One of these layers takes 4 MB, and a filter needs several.
        for (define, attribute, few, many) in [
            ("", "opacity='.5'", 20, 70),
            ("", "style='mix-blend-mode:multiply'", 20, 70),
            (
                "<clipPath id='a'><path d='M0 0h99v99'/></clipPath>",
                "clip-path='url(#a)'",
                20,
                70,
            ),
            (
                "<mask id='a'><path d='M0 0h99v99'/></mask>",
                "mask='url(#a)'",
                20,
                70,
            ),
            (
                "<filter id='a'><feGaussianBlur stdDeviation='1'/></filter>",
                "filter='url(#a)'",
                5,
                50,
            ),
        ] {
            let nested = |count: usize| {
                let (open, close) = (format!("<g {attribute}>"), "</g>");
                let shape = "<path d='M0 0h100v100H0'/>";
                let body = format!("{}{shape}{}", open.repeat(count), close.repeat(count));
                fits(&format!("{define}{body}"), 1000)
            };
            assert!(nested(few), "{attribute}");
            assert!(!nested(many), "{attribute}");
        }
        // Layers one after the other need the memory of one.
        assert!(fits(
            &"<path d='M0 0h100v100H0' opacity='.5'/>".repeat(70),
            1000
        ));
    }

    #[test]
    fn tiles_and_filter_results_count_as_well() {
        let tile = |side: u32| {
            let size = format!("width='{side}' height='{side}'");
            let pattern = format!(
                "<pattern id='a' patternUnits='userSpaceOnUse' {size}><path d='M0 0h9v9'/></pattern>"
            );
            fits(
                &format!("{pattern}<path d='M0 0h9v9' fill='url(#a)'/>"),
                1000,
            )
        };
        assert!(tile(100));
        assert!(!tile(2000));
        let results = |count: usize| {
            let steps = "<feOffset dx='1'/>".repeat(count);
            fits(
                &format!("<filter id='a'>{steps}</filter><path d='M0 0h99v99' filter='url(#a)'/>"),
                1000,
            )
        };
        assert!(results(5));
        assert!(!results(70));
    }

    #[test]
    fn the_painted_area_is_limited() {
        let shapes = |shape: &str, count: usize| fits(&shape.repeat(count), 1000);
        let full = "<path d='M0 0h100v100H0'/>";
        assert!(shapes(full, 1000));
        assert!(!shapes(full, 20000));
        // The same boxes with little inside.
        assert!(shapes("<path d='M0 0L100 100l-1 0'/>", 20000));
    }
}
