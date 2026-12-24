//! Draw an SVG file only if the memory and time that it takes are bounded.
//! resvg allocates a layer for each isolated group, mask, clip path, pattern
//! and filter result and keeps the outer ones until the inner ones are drawn.
//! This follows its order and layer sizes (resvg 0.49) without drawing.
use resvg::{
    tiny_skia::{IntRect, Pixmap},
    usvg::{self, Group, ImageKind, Node, NonZeroRect, Paint, Rect, Transform, filter},
};
use simplecss::{AttributeOperator, DeclarationTokenizer, PseudoClass, StyleSheet};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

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
    strict: true,
};

/// How deep and how large a document may get.
pub struct Extent {
    pub levels: usize,
    pub elements: u64,
    /// Whether to follow style sheets and inherited properties as well. Without
    /// this, a drawing needs another limit.
    pub strict: bool,
}

/// Longer IDs would make the search for names slow.
const ID: usize = 1024;

/// svgtypes skips no other spaces.
const SPACES: [char; 4] = [' ', '\t', '\n', '\r'];

/// The IDs in a property like `fill`, read like svgtypes 0.16 does. Text that it
/// refuses can count as well. No ID is longer than `longest`.
fn named(value: &str, longest: usize) -> impl Iterator<Item = &str> {
    value.match_indices("url(").filter_map(move |(at, start)| {
        let rest = value[at + start.len()..].trim_start_matches(SPACES);
        let quote = rest.chars().next().filter(|c| matches!(c, '\'' | '"'));
        let rest = match quote {
            Some(quote) => rest[quote.len_utf8()..].trim_start_matches(SPACES),
            None => rest,
        };
        let rest = rest.strip_prefix('#')?;
        let ends = |c: char| quote.map_or(matches!(c, ' ' | ')'), |quote| c == quote);
        let end = rest
            .char_indices()
            .find(|(i, c)| *i > longest || ends(*c))
            .map_or(rest.len(), |(i, _)| i);
        let name = &rest[..end];
        Some(quote.map_or(name, |_| name.trim_end()))
    })
}

/// The ID in an `href`.
fn linked(value: &str) -> Option<&str> {
    let id = value.trim_start_matches(SPACES).strip_prefix('#')?;
    id.split(' ').next()
}

/// Match selectors like usvg does.
struct Styled<'a, 'input>(roxmltree::Node<'a, 'input>);

impl simplecss::Element for Styled<'_, '_> {
    fn parent_element(&self) -> Option<Self> {
        self.0.parent_element().map(Styled)
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        self.0.prev_sibling_element().map(Styled)
    }

    fn has_local_name(&self, name: &str) -> bool {
        self.0.tag_name().name() == name
    }

    fn attribute_matches(&self, name: &str, operator: AttributeOperator<'_>) -> bool {
        (self.0.attribute(name)).is_some_and(|value| operator.matches(value))
    }

    fn pseudo_class_matches(&self, class: PseudoClass<'_>) -> bool {
        matches!(class, PseudoClass::FirstChild) && self.prev_sibling_element().is_none()
    }
}

/// The style sheets of a document, unless they take much memory to read or much
/// time to match. usvg reads and matches them in the same way.
pub fn styles<'a>(document: &'a roxmltree::Document) -> Option<StyleSheet<'a>> {
    let texts: Vec<_> = (document.descendants())
        .filter(|node| node.tag_name().name() == "style")
        .flat_map(|node| node.children())
        .filter_map(|child| child.text())
        .collect();
    // Each selector of a list gets a copy of all declarations. This takes every
    // selector with every declaration, so it is never too low.
    let count =
        |signs: &[char]| -> usize { (texts.iter()).map(|text| text.matches(signs).count()).sum() };
    if count(&[',', '{']).saturating_mul(count(&[':'])) > 1 << 20 {
        return None;
    }
    let mut sheet = StyleSheet::new();
    for text in texts {
        sheet.parse_more(text);
    }
    let elements = document.descendants().filter(|n| n.is_element()).count();
    let selectors: Vec<_> = (sheet.rules.iter())
        .map(|rule| rule.selector.to_string())
        .collect();
    // A selector for a class or another attribute reads its whole value.
    let names: HashSet<_> = (selectors.iter())
        .flat_map(|selector| selector.split('[').skip(1))
        .filter_map(|rest| rest.split(['~', '|', '=', ']']).next())
        .collect();
    let longest = (document.descendants())
        .flat_map(|node| node.attributes())
        .filter(|attribute| names.contains(attribute.name()))
        .map(|attribute| attribute.value().len())
        .fold(1, usize::max);
    let matches = selectors.len().saturating_mul(elements);
    let short = |selector: &String| {
        // Each space that is left tries all elements around the last one.
        let inside = selector.replace(" > ", ">").replace(" + ", "+");
        selector.len() <= 256 && inside.matches(' ').count() <= 2
    };
    let bounded = matches <= 1 << 18 && matches.saturating_mul(longest) <= 1 << 24;
    (bounded && selectors.iter().all(short)).then_some(sheet)
}

impl Extent {
    /// usvg calls itself for each level of a document and for each element that
    /// another one names, so a deep one overflows the stack of the thread.
    pub fn holds(&self, document: &roxmltree::Document) -> bool {
        // The number of a node is its place in this list.
        let nodes: Vec<_> = document.descendants().collect();
        if nodes.len() as u64 > self.elements {
            return false;
        }
        let parents: Vec<_> = (nodes.iter())
            .map(|node| node.parent().map(|parent| parent.id().get_usize()))
            .collect();
        // Matching a style sheet needs the depth to be limited already.
        let mut levels = vec![0; nodes.len()];
        for (i, parent) in parents.iter().enumerate() {
            levels[i] = parent.map_or(0, |parent| levels[parent] + 1);
            if levels[i] > self.levels {
                return false;
            }
        }

        // Several elements can have the same ID, and usvg uses the first or the
        // last one. Count with all of them, and with `xml:id`.
        let mut ids = HashMap::new();
        let mut groups: Vec<(usize, usize)> = Vec::new();
        // A gradient contains nothing that names another element.
        let mut gradients = Vec::new();
        let mut longest = 0;
        for (i, node) in nodes.iter().enumerate() {
            for id in node.attributes().filter(|a| a.name() == "id") {
                let next = ids.len();
                let group = *ids.entry(id.value()).or_insert(next);
                if group == next {
                    gradients.push(true);
                }
                gradients[group] &=
                    matches!(node.tag_name().name(), "linearGradient" | "radialGradient");
                groups.push((i, group));
                longest = longest.max(id.value().len());
            }
        }
        if longest > ID {
            return false;
        }

        let sheet = if self.strict {
            styles(document)
        } else {
            Some(StyleSheet::new())
        };
        let Some(sheet) = sheet else {
            return false;
        };

        // Each element with a group that it names, in the order of the document.
        let mut names: Vec<(usize, usize)> = Vec::new();
        // The groups that an element and those inside it name by inheritance.
        let mut inherited: Vec<Rc<[usize]>> = Vec::new();
        for (from, node) in nodes.iter().enumerate() {
            let tag = node.tag_name().name();
            let mut own = Vec::new();
            let mut read = |property: &str, value: &str| {
                let alone = matches!(property, "clip-path" | "mask" | "filter");
                for group in named(value, longest).filter_map(|id| ids.get(id)) {
                    if alone || !self.strict || gradients[*group] {
                        names.push((from, *group));
                    } else {
                        own.push(*group);
                    }
                }
                // This copies the name from the parent.
                !(alone && self.strict && value.trim() == "inherit")
            };
            let mut known = true;
            let mut links = Vec::new();
            for attribute in node.attributes() {
                let value = attribute.value();
                match attribute.name() {
                    // These draw nothing of the element that they name.
                    "href"
                        if matches!(
                            tag,
                            "a" | "animate"
                                | "animateMotion"
                                | "animateTransform"
                                | "mpath"
                                | "set"
                        ) => {}
                    "href" => links.extend(linked(value).and_then(|id| ids.get(id))),
                    "style" => {
                        for part in DeclarationTokenizer::from(value) {
                            known &= read(part.name, part.value);
                        }
                    }
                    name => known &= read(name, value),
                }
            }
            for rule in &sheet.rules {
                if node.is_element() && rule.selector.matches(&Styled(*node)) {
                    for part in &rule.declarations {
                        known &= read(part.name, part.value);
                    }
                }
            }
            names.extend(links.into_iter().map(|group: &usize| (from, *group)));
            let outer = parents[from].map(|parent| inherited[parent].clone());
            let outer = outer.unwrap_or_default();
            let all = if own.is_empty() {
                outer
            } else {
                own.extend_from_slice(&outer);
                own.sort_unstable();
                own.dedup();
                own.into()
            };
            // What `use` draws would inherit these too.
            if !known || (tag == "use" && !all.is_empty()) {
                return false;
            }
            if node.is_element() {
                names.extend(all.iter().map(|group| (from, *group)));
            }
            if names.len() as u64 > self.elements {
                return false;
            }
            inherited.push(all);
        }

        // Move every element below its parent and below all that name it.
        // Elements that name each other in a circle move down without end.
        let mut lowest = vec![0; ids.len()];
        let mut moved = true;
        while moved {
            moved = false;
            let mut names = names.iter().peekable();
            let mut groups = groups.iter().peekable();
            for (i, parent) in parents.iter().enumerate() {
                if let Some(parent) = *parent {
                    levels[i] = levels[i].max(levels[parent] + 1);
                }
                while let Some((_, group)) = groups.next_if(|(node, _)| *node == i) {
                    levels[i] = levels[i].max(lowest[*group]);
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
            let start = groups.partition_point(|(node, _)| *node < i);
            for (_, group) in groups[start..].iter().take_while(|(node, _)| *node == i) {
                largest[*group] = elements[i].max(largest[*group]);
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
        assert!(!holds("<g xml:id='a'><use href='#a'/></g>"));
        // Animations and links draw nothing of what they name.
        for tag in [
            "a",
            "animate",
            "animateMotion",
            "animateTransform",
            "mpath",
            "set",
        ] {
            assert!(holds(&format!("<g id='a'><{tag} href='#a'/></g>")), "{tag}");
        }
        assert!(!holds("<g id='a'><use href='#a'/></g>"));
    }

    #[test]
    fn names_are_read_like_the_parser_reads_them() {
        // Three clip paths in a circle, so usvg would never end.
        let circle = |ids: [&str; 3], quote: &str| {
            let clip = |i: usize| {
                let to = ids[(i + 1) % 3];
                format!(
                    "<clipPath id=\"{}\" clip-path=\"url({quote}#{to}{quote})\"/>",
                    ids[i]
                )
            };
            let body: String = (0..3).map(clip).collect();
            let document = format!("<svg xmlns='http://www.w3.org/2000/svg'>{body}</svg>");
            ICON.holds(&roxmltree::Document::parse(&document).unwrap())
        };
        for ids in [
            ["a", "b", "c"],
            ["\u{a0}a", "b\u{2003}", "c"],
            ["a&#9;", "b", "c"],
        ] {
            assert!(!circle(ids, ""), "{ids:?}");
        }
        assert!(!circle(["a)b", "c d", "url(e"], "'"));
        let read = |value: &'static str| named(value, 9).collect::<Vec<_>>();
        assert_eq!(read("url('#a)b')"), ["a)b"]);
        assert_eq!(read("url( \" #a\u{a0}\" ) url(#b)"), ["a", "b"]);
        assert_eq!(read("url(#a\u{a0})"), ["a\u{a0}"]);
        assert_eq!(read("url('#url(#b)"), ["url(#b)", "b"]);
        assert!(read("url (#a) URL(#a) url(a) url(\u{a0}#a)").is_empty());
        assert_eq!(linked(" \t#a\u{a0} b"), Some("a\u{a0}"));
        assert_eq!(linked("\u{a0}#a"), None);
    }

    #[test]
    fn icons_follow_style_sheets_and_inherited_names() {
        let holds = |body: &str| {
            let document = format!("<svg xmlns='http://www.w3.org/2000/svg'>{body}</svg>");
            ICON.holds(&roxmltree::Document::parse(&document).unwrap())
        };
        // Illustrator writes this.
        assert!(holds(
            "<defs><style>.cls-1{fill:none;}.cls-2{clip-path:url(#clip-path);}</style>\
             <clipPath id='clip-path'><rect class='cls-1' width='9' height='9'/></clipPath></defs>\
             <g class='cls-2'><path d='M0 0h9v9z'/></g>"
        ));
        let circle = "<style>.a{clip-path:url(#a)}g>.b{clip-path:url('#b')}#b{clip-path:url(#c)}</style>\
                      <g><clipPath id='a' class='b'/><clipPath id='b'/><clipPath id='c' class='a'/></g>";
        assert!(!holds(circle));
        assert!(holds(&circle.replace("id='c' class='a'", "id='c'")));
        // The content of a pattern inherits what the elements around it name.
        let around = |fills: [&str; 3]| {
            let pattern = |(i, fill): (usize, &str)| {
                format!("<g style='fill:url(#{fill})'><pattern id='p{i}'><rect/></pattern></g>")
            };
            let patterns = fills.into_iter().enumerate().map(pattern);
            holds(&patterns.collect::<String>())
        };
        assert!(around(["p1", "p2", "none"]));
        assert!(!around(["p1", "p2", "p0"]));
        assert!(!holds(
            "<clipPath id='a'/><g clip-path='url(#a)'><g clip-path='inherit'/></g>"
        ));
        let gradient = "<linearGradient id='a'/><g id='b' fill='url(#a)'/>";
        assert!(holds(&format!(
            "{gradient}<g fill='url(#a)'><use href='#b'/></g>"
        )));
        let selector = "g ".repeat(20);
        assert!(!holds(&format!("<style>{selector}{{fill:red}}</style>")));
    }

    #[test]
    fn style_sheets_that_grow_are_refused_before_they_are_read() {
        let light = |sheet: &str, elements: usize| {
            let body = "<path class='cls-1'/>".repeat(elements);
            let document = format!("<svg><defs><style>{sheet}</style></defs>{body}</svg>");
            styles(&roxmltree::Document::parse(&document).unwrap()).is_some()
        };
        // A logo of Illustrator with many colors.
        let logo: String = (0..60)
            .map(|i| format!(".cls-{i},.cls-{}{{fill:#123456;stroke-width:0;}}", i + 60))
            .collect();
        assert!(light(&logo, 1000));
        assert!(!light(&logo, 5000));
        let list = "a,".repeat(10_000) + "a{" + &"b:c;".repeat(10_000) + "}";
        let start = std::time::Instant::now();
        assert!(!light(&list, 1));
        assert!(!light(
            &list.replace("a,", "a&#44;").replace("b:", "b&#58;"),
            1
        ));
        assert!(!light("x * * * * * *{a:b}", 1));
        assert!(!light(&format!("{}{{a:b}}", ["a"; 200].join("+")), 1));
        assert!(start.elapsed().as_secs() < 5);
        assert!(light("svg g>.a path+path{a:b}", 1));
        // Each rule reads the long class again for each child.
        let long = |class: &str, name: &str| {
            let sheet = format!("{class}>a{{b:c}}").repeat(300);
            let body = format!(
                "<g {name}='{}'>{}</g>",
                "y ".repeat(15_000),
                "<a/>".repeat(870)
            );
            let document = format!("<svg><style>{sheet}</style>{body}</svg>");
            styles(&roxmltree::Document::parse(&document).unwrap()).is_some()
        };
        assert!(!long(".z.z.z", "class"));
        assert!(!long("[e='z']", "e"));
        assert!(long(".z.z.z", "d"));
        // A space in a value cannot hide the others.
        assert!(!light("a[b=' > '] c d e{a:b}", 1));
        assert!(!light("a[b=' > + > + '] c d e{a:b}", 1));
    }

    /// The largest number of parts that an icon can have.
    fn deepest(kind: &str) -> String {
        let make = |count: usize| {
            let shape = "<rect width='8' height='8'/>";
            let body = match kind {
                "group" => "<g opacity='.9'>".repeat(count) + shape + &"</g>".repeat(count),
                "tspan" => {
                    let (open, close) = ("<tspan>".repeat(count), "</tspan>".repeat(count));
                    format!("<text y='8'>{open}a{close}</text>")
                }
                _ => {
                    let part = |i: usize| {
                        let to = i + 1;
                        match kind {
                            "use" => format!("<g id='a{i}'><use href='#a{to}'/></g>"),
                            "clip" => format!(
                                "<clipPath id='a{i}'><rect width='8' height='8' \
                                 clip-path='url(#a{to})'/></clipPath>"
                            ),
                            "mask" => format!(
                                "<mask id='a{i}'><rect width='8' height='8' fill='white' \
                                 mask='url(#a{to})'/></mask>"
                            ),
                            "pattern" => format!(
                                "<pattern id='a{i}' width='1' height='1'>\
                                 <rect width='8' height='8' fill='url(#a{to})'/></pattern>"
                            ),
                            "marker" => format!(
                                "<marker id='a{i}' markerWidth='8' markerHeight='8'>\
                                 <path d='M0 0h8v8' marker-start='url(#a{to})'/></marker>"
                            ),
                            "text" => format!(
                                "<pattern id='a{i}' width='1' height='1'>\
                                 <text y='8' fill='url(#a{to})'>a</text></pattern>"
                            ),
                            _ => unreachable!(),
                        }
                    };
                    let parts: String = (0..count).map(part).collect();
                    let last = match kind {
                        "use" => format!("<rect id='a{count}' width='8' height='8'/>"),
                        "clip" => format!("<clipPath id='a{count}'>{shape}</clipPath>"),
                        "mask" => format!("<mask id='a{count}'>{shape}</mask>"),
                        "marker" => format!("<marker id='a{count}'>{shape}</marker>"),
                        _ => format!("<linearGradient id='a{count}'><stop/></linearGradient>"),
                    };
                    let first = match kind {
                        "use" => "<use href='#a0'/>",
                        "clip" => "<rect width='8' height='8' clip-path='url(#a0)'/>",
                        "mask" => "<rect width='8' height='8' mask='url(#a0)'/>",
                        "marker" => "<path d='M0 0h8v8' marker-start='url(#a0)'/>",
                        "text" => "<text y='8' fill='url(#a0)'>a</text>",
                        _ => "<rect width='8' height='8' fill='url(#a0)'/>",
                    };
                    format!("<defs>{parts}{last}</defs>{first}")
                }
            };
            format!("<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'>{body}</svg>")
        };
        let holds = |text: &String| ICON.holds(&roxmltree::Document::parse(text).unwrap());
        let count = (1..100).take_while(|count| holds(&make(*count))).count();
        assert!((5..99).contains(&count), "{kind}: {count}");
        make(count)
    }

    /// An overflow ends the process, so `the_deepest_icons_fit_a_small_stack`
    /// runs this in one of its own.
    #[test]
    #[ignore = "needs the kind of an icon"]
    fn draw_the_deepest_icon() {
        let text = deepest(&std::env::var("GLADTERM_TEST_ICON").unwrap());
        let options = usvg::Options {
            fontdb: crate::views::system_fonts(),
            ..Default::default()
        };
        let work = move || {
            let tree = usvg::Tree::from_str(&text, &options).unwrap();
            draw(&tree, Transform::from_scale(4., 4.), (32, 32));
        };
        // Threads on macOS have this much. Code without optimization needs more.
        let stack = if cfg!(debug_assertions) { 2048 } else { 512 };
        let thread = std::thread::Builder::new().stack_size(stack * 1024);
        thread.spawn(work).unwrap().join().unwrap();
    }

    #[test]
    fn the_deepest_icons_fit_a_small_stack() {
        let failed: Vec<_> = [
            "group", "use", "clip", "mask", "pattern", "marker", "tspan", "text",
        ]
        .into_iter()
        .filter(|kind| {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["svg::tests::draw_the_deepest_icon", "--exact", "--ignored"])
                .env("GLADTERM_TEST_ICON", kind)
                .output()
                .unwrap();
            let ran = String::from_utf8_lossy(&output.stdout).contains("1 passed");
            !(output.status.success() && ran)
        })
        .collect();
        assert!(failed.is_empty(), "{failed:?}");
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
