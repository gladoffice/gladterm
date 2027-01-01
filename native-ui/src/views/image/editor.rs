//! Edit a picture in place. Drawn objects stay objects until the file is saved.
use super::{
    EDIT, Viewport, about,
    drawing::{
        Area, Change, Grip, History, Object, Segment, Shape, Spot, Version, corners, grips, pixels,
        pull,
    },
    fonts::FontMenu,
    frame,
    glyphs::Written,
    hand,
    render::{Snapshot, Tiles, Typefaces},
    within_limits,
};
use crate::{
    chat_view::{Draft, TextEdit},
    context_menu::matches_shortcut,
    i18n::tr,
    tabs::{Spectrum, Track, tip},
    theme::{Color, Theme, UiColors},
    views::{
        Views,
        browser::{tool, tool_icon},
    },
};
use gpui::{
    Anchor, App, BorderStyle, Bounds, ContentMask, Context, Corners, CursorStyle, Div, Entity,
    FocusHandle, HitboxBehavior, KeyDownEvent, LineCap, LineJoin, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, PathStyle, Pixels, Point,
    RenderImage, SharedString, Size, Stateful, StrokeOptions, Subscription, Task, WeakEntity,
    Window, anchored, canvas, deferred, div, fill, outline, point, prelude::*, px, quad, rgb, rgba,
    size,
};
use image::Frame;
use std::{cell::Cell, rc::Rc, sync::Arc};

const INKS: [(&str, u32); 6] = [
    ("Red", 0xff3b30),
    ("Yellow", 0xffcc00),
    ("Green", 0x34c759),
    ("Blue", 0x0a84ff),
    ("White", 0xffffff),
    ("Black", 0x000000),
];

/// How close the pointer has to be, in window pixels.
const REACH: f32 = 7.;

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    /// Moves the view, not the objects.
    Hand,
    Select,
    Brush,
    Rectangle,
    Ellipse,
    Text,
}

/// A change to the whole picture that waits for Enter.
enum Panel {
    Crop(Area),
    Resize(Form),
}

struct Form {
    /// Width, then height.
    fields: [Entity<Draft>; 2],
    sides: [u32; 2],
    proportional: bool,
    _updates: [Subscription; 2],
}

impl Form {
    fn side(&self, side: usize, cx: &App) -> Option<u32> {
        self.fields[side].read(cx).text().trim().parse().ok()
    }

    fn size(&self, cx: &App) -> Option<Size<u32>> {
        let (width, height) = (self.side(0, cx)?, self.side(1, cx)?);
        (width > 0 && height > 0 && within_limits(width, height)).then_some(size(width, height))
    }
}

struct Typing {
    field: Entity<Draft>,
    object: Object,
    index: usize,
    since: Version,
    _update: Subscription,
}

struct Picker {
    spectrum: Spectrum,
    since: Version,
}

enum Drag {
    Draw(Spot),
    Move(Spot, Object),
    Fit(Grip, Area, Object),
    /// The last area is the one before the drag.
    NewCrop(Spot, Area),
    MoveCrop(Spot, Area),
    FitCrop(Grip, Area),
}

/// Where the picture is in the window.
#[derive(Clone, Copy, Default)]
pub(super) struct Placement {
    bounds: Bounds<Pixels>,
    /// Window pixels for each picture pixel.
    scale: f32,
}

impl Placement {
    pub(super) fn new(room: Bounds<Pixels>, picture: Size<u32>) -> Self {
        let picture = picture.map(|side| side as f32);
        let scale = (f32::from(room.size.width) / picture.width)
            .min(f32::from(room.size.height) / picture.height);
        let size = picture.map(|side| px(side * scale));
        Self {
            bounds: Bounds::centered_at(room.center(), size),
            scale,
        }
    }

    pub(super) fn spot(&self, p: Point<Pixels>) -> Spot {
        (p - self.bounds.origin).map(|v| f32::from(v) / self.scale)
    }

    fn window(&self, p: Spot) -> Point<Pixels> {
        self.bounds.origin + p.map(|v| px(v * self.scale))
    }

    pub(super) fn area(&self, area: Area) -> Bounds<Pixels> {
        Bounds::from_corners(self.window(area.origin), self.window(area.bottom_right()))
    }
}

/// What an editor starts with.
pub(in crate::views) struct Opened {
    pub(in crate::views) image: Arc<RenderImage>,
    pub(in crate::views) typefaces: Arc<Typefaces>,
    pub(in crate::views) viewport: Viewport,
}

pub(in crate::views) struct ImageEditor {
    views: WeakEntity<Views>,
    pub(super) focus: FocusHandle,
    viewport: Viewport,
    pub(super) typefaces: Arc<Typefaces>,
    /// The picture in the file.
    base: Arc<RenderImage>,
    history: History,
    /// The last version whose pixels are ready, and those pixels.
    shown: Version,
    image: Arc<RenderImage>,
    /// Only one job at a time, because a started one cannot be stopped.
    changing: Option<Task<()>>,
    tiles: Tiles,
    place: Rc<Cell<Placement>>,
    tool: Tool,
    color: Color,
    line: f32,
    text: f32,
    pub(super) font: SharedString,
    pub(super) font_menu: Option<FontMenu>,
    panel: Option<Panel>,
    picker: Option<Picker>,
    typing: Option<Typing>,
    selection: Option<usize>,
    drag: Option<Drag>,
    /// The object being dragged and its index, not part of a version yet.
    live: Option<(usize, Object)>,
}

impl ImageEditor {
    pub(in crate::views) fn new(
        opened: Opened,
        focus: FocusHandle,
        views: WeakEntity<Views>,
        cx: &Context<Self>,
    ) -> Self {
        let Opened {
            image,
            typefaces,
            viewport,
        } = opened;
        cx.on_release(|editor, cx| {
            cx.drop_image(editor.base.clone(), None);
            cx.drop_image(editor.image.clone(), None);
        })
        .detach();
        let size = image.size(0).map(|side| side.0 as u32);
        let history = History::new(size);
        let longest = size.width.max(size.height) as f32;
        Self {
            views,
            focus,
            viewport,
            font: typefaces.family.clone(),
            font_menu: None,
            typefaces,
            base: image.clone(),
            shown: history.now().clone(),
            history,
            image,
            changing: None,
            tiles: Tiles::default(),
            place: Rc::default(),
            tool: Tool::Brush,
            color: Color(INKS[0].1),
            // Readable when the whole picture fits in the pane.
            line: (longest / 320.).round().clamp(3., 24.),
            text: (longest / 36.).round().clamp(16., 160.),
            panel: None,
            picker: None,
            typing: None,
            selection: None,
            drag: None,
            live: None,
        }
    }

    /// Another view of the same unsaved picture.
    pub(in crate::views) fn twin(
        other: &Entity<Self>,
        focus: FocusHandle,
        views: WeakEntity<Views>,
        cx: &mut App,
    ) -> Entity<Self> {
        let source = other.read(cx);
        let opened = Opened {
            image: source.base.clone(),
            typefaces: source.typefaces.clone(),
            viewport: Viewport::default(),
        };
        cx.new(|cx| Self::new(opened, focus, views, cx))
    }

    pub(in crate::views) fn follow(&mut self, other: &Entity<Self>, cx: &mut Context<Self>) {
        let size = self.history.now().size;
        self.history = other.read(cx).history.clone();
        // The same place can have another object now.
        self.selection = None;
        // A crop or size that waits still fits a picture of the same size.
        let panel = self.panel.take();
        self.stop();
        self.panel = panel.filter(|_| self.history.now().size == size);
        self.typing = None;
        self.changed(cx);
    }

    pub(in crate::views) fn revision(&self) -> u64 {
        self.history.revision()
    }

    pub(in crate::views) fn composing(&self, cx: &App) -> bool {
        let typing = self.typing.as_ref().map(|typing| &typing.field);
        let search = self.font_menu.as_ref().map(|menu| &menu.field);
        (typing.into_iter().chain(search)).any(|field| field.read(cx).canceling_composition())
    }

    /// Whether a stroke or an object is being dragged.
    pub(in crate::views) fn held(&self) -> bool {
        self.live.is_some()
    }

    /// What to write. The file gets every edit made until now.
    pub(in crate::views) fn snapshot(&self) -> Snapshot {
        let (image, changes) = self.remaining();
        Snapshot {
            image,
            changes,
            objects: self.history.now().objects.clone(),
            typefaces: self.typefaces.clone(),
        }
    }

    /// The closest finished pixels and the changes they still need.
    fn remaining(&self) -> (Arc<RenderImage>, Vec<Change>) {
        let changes = &self.history.now().changes;
        match changes.strip_prefix(&*self.shown.changes) {
            Some(rest) => (self.image.clone(), rest.to_vec()),
            None => (self.base.clone(), changes.to_vec()),
        }
    }

    fn ready(&self) -> bool {
        self.shown.changes == self.history.now().changes
    }

    fn show(&mut self, version: Version, image: Arc<RenderImage>, cx: &mut Context<Self>) {
        self.shown = version;
        let old = std::mem::replace(&mut self.image, image);
        if !Arc::ptr_eq(&old, &self.image) {
            cx.drop_image(old, None);
        }
        cx.notify();
    }

    /// Follow a new version. The old picture stays visible until its pixels are ready.
    fn changed(&mut self, cx: &mut Context<Self>) {
        let count = self.history.now().objects.len();
        self.selection = self.selection.filter(|i| *i < count);
        cx.notify();
        if self.ready() {
            return;
        }
        let version = self.history.now().clone();
        let (image, changes) = self.remaining();
        if changes.is_empty() {
            return self.show(version, image, cx);
        }
        if self.changing.is_some() {
            return;
        }
        let job = cx.background_spawn(async move {
            let frame = Frame::new(pixels(&image, &changes));
            Arc::new(RenderImage::new(vec![frame]))
        });
        self.changing = Some(cx.spawn(async move |this, cx| {
            let image = job.await;
            let _ = this.update(cx, |editor, cx| {
                editor.changing = None;
                // The result still helps unless its last change was undone.
                if (editor.history.now().changes).starts_with(&version.changes) {
                    editor.show(version, image, cx);
                }
                editor.changed(cx);
            });
        }));
    }

    fn commit(&mut self, objects: Vec<Object>, cx: &mut Context<Self>) {
        let since = self.history.now().clone();
        self.history.draw(&since, objects);
        self.changed(cx);
    }

    fn change(&mut self, change: Change, cx: &mut Context<Self>) {
        self.finish(cx);
        self.history.change(change);
        self.changed(cx);
    }

    fn step(&mut self, back: bool, cx: &mut Context<Self>) {
        self.finish(cx);
        self.selection = None;
        self.history.step(back);
        self.changed(cx);
    }

    /// Drop everything that is not part of a version yet.
    fn stop(&mut self) {
        self.panel = None;
        self.picker = None;
        self.font_menu = None;
        self.drag = None;
        self.live = None;
    }

    pub(in crate::views) fn finish(&mut self, cx: &mut Context<Self>) {
        self.stop();
        if let Some(typing) = self.typing.take() {
            let exists = typing.index < self.history.now().objects.len();
            self.selection = (exists && !typing.blank()).then_some(typing.index);
            cx.notify();
        }
    }

    fn choose(&mut self, tool: Tool, cx: &mut Context<Self>) {
        self.finish(cx);
        self.tool = tool;
        if tool != Tool::Select {
            self.selection = None;
        }
        cx.notify();
    }

    /// The object that the color, font, size and delete buttons act on.
    pub(super) fn chosen(&self) -> Option<&Object> {
        match &self.typing {
            Some(typing) => Some(&typing.object),
            None => self.history.now().objects.get(self.selection?),
        }
    }

    pub(super) fn restyle(
        &mut self,
        since: Option<Version>,
        style: impl FnOnce(&mut Object),
        cx: &mut Context<Self>,
    ) {
        if let Some(typing) = &mut self.typing {
            style(&mut typing.object);
            return self.type_object(cx);
        }
        let now = self.history.now();
        let mut objects = now.objects.to_vec();
        if let Some(object) = self.selection.and_then(|i| objects.get_mut(i)) {
            style(object);
            let since = since.unwrap_or_else(|| now.clone());
            self.history.draw(&since, objects);
        }
        self.changed(cx);
    }

    fn recolor(&mut self, color: Color, since: Option<Version>, cx: &mut Context<Self>) {
        self.color = color;
        self.restyle(since, |object| object.color = color, cx);
    }

    /// Whether the size buttons change text, and the size they show.
    pub(super) fn size(&self) -> (bool, f32) {
        match self.chosen() {
            Some(object) => (object.is_text(), object.size),
            None if self.tool == Tool::Text => (true, self.text),
            None => (false, self.line),
        }
    }

    fn enlarge(&mut self, larger: bool, cx: &mut Context<Self>) {
        let (text, old) = self.size();
        let new = if larger {
            (old * 1.2).round().max(old.floor() + 1.)
        } else {
            (old / 1.2).round().min(old.ceil() - 1.)
        };
        let (limits, default) = if text {
            (Object::TEXT, &mut self.text)
        } else {
            (Object::LINE, &mut self.line)
        };
        let new = new.clamp(*limits.start(), *limits.end());
        *default = new;
        self.restyle(None, |object| object.size = new, cx);
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        self.finish(cx);
        let mut objects = self.history.now().objects.to_vec();
        if let Some(i) = self.selection.take()
            && i < objects.len()
        {
            objects.remove(i);
            self.commit(objects, cx);
        }
    }

    /// Edit the text at this index, or start a new one.
    fn type_text(&mut self, index: Option<usize>, p: Point<Pixels>, cx: &mut Context<Self>) {
        self.finish(cx);
        let since = self.history.now().clone();
        let existing = index.and_then(|i| Some((i, since.objects.get(i)?.clone())));
        let (index, object) = existing.unwrap_or_else(|| {
            let shape = Shape::Text {
                text: "".into(),
                font: self.font.clone(),
                at: self.place.get().spot(p).map(f32::round),
                turns: 0,
            };
            let object = Object {
                shape,
                color: self.color,
                size: self.text,
            };
            (since.objects.len(), object)
        });
        let Shape::Text { text, .. } = &object.shape else {
            return;
        };
        let written = self.written(&object);
        let field = cx.new(|cx| {
            // The text takes the place of the picture in the focus order.
            let scroll = self.viewport.scroll.clone();
            let mut field = Draft::on_stage(tr("Text"), self.focus.clone(), scroll, cx);
            field.set_text(text.to_string(), cx);
            if let Some(written) = written {
                field.staged(Rc::new(written), object.color.0);
                field.point_at(p);
            }
            field
        });
        let update = cx.observe(&field, |editor, field, cx| {
            cx.notify();
            let Some(typing) = &mut editor.typing else {
                return;
            };
            let new = field.read(cx).settled();
            if let Shape::Text { text, .. } = &mut typing.object.shape
                && text[..] != *new
            {
                *text = new.into_owned().into();
                editor.type_object(cx);
            }
        });
        self.selection = None;
        self.typing = Some(Typing {
            field,
            object,
            index,
            since,
            _update: update,
        });
        cx.notify();
    }

    /// Everything typed in one go is a single step, and blank text is none.
    fn type_object(&mut self, cx: &mut Context<Self>) {
        let Some(typing) = &self.typing else { return };
        let mut objects = typing.since.objects.to_vec();
        let end = objects.len().min(typing.index + 1);
        let new = (!typing.blank()).then(|| typing.object.clone());
        objects.splice(typing.index..end, new);
        self.history.draw(&typing.since, objects);
        self.changed(cx);
    }

    /// Where the characters of a text are in the window, once it was shown.
    fn written(&self, object: &Object) -> Option<Written> {
        let Shape::Text { at, turns, .. } = object.shape else {
            return None;
        };
        Some(Written {
            rows: self.tiles.rows(object, &self.typefaces)?,
            size: object.size,
            at,
            turns,
            place: self.place.clone(),
        })
    }

    fn open_crop(&mut self, cx: &mut Context<Self>) {
        self.finish(cx);
        self.selection = None;
        self.panel = Some(Panel::Crop(self.whole()));
        cx.notify();
    }

    fn whole(&self) -> Area {
        let size = self.history.now().size.map(|side| side as f32);
        Area::new(Spot::default(), size)
    }

    fn open_resize(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.finish(cx);
        self.selection = None;
        let size = self.history.now().size;
        let sides = [size.width, size.height];
        let field = |label, side: u32, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut field = Draft::pane_field(label, cx);
                field.set_text(side.to_string(), cx);
                field
            })
        };
        let fields = [
            field(tr("Width"), sides[0], cx),
            field(tr("Height"), sides[1], cx),
        ];
        let updates = [0, 1].map(|side| {
            cx.observe(&fields[side], move |editor, _, cx| {
                editor.match_sides(side, cx)
            })
        });
        let first = fields[0].clone();
        w.focus(&first.read(cx).focus.clone(), cx);
        first.update(cx, |field, cx| field.edit(TextEdit::SelectAll, w, cx));
        self.panel = Some(Panel::Resize(Form {
            fields,
            sides,
            proportional: true,
            _updates: updates,
        }));
        cx.notify();
    }

    /// After one side changed, keep the proportions with the other.
    fn match_sides(&mut self, side: usize, cx: &mut Context<Self>) {
        let old = self.history.now().size;
        let old = [old.width, old.height].map(f64::from);
        let Some(Panel::Resize(form)) = &mut self.panel else {
            return;
        };
        let other = 1 - side;
        let Some(new) = form.side(side, cx).filter(|new| form.sides[side] != *new) else {
            return;
        };
        form.sides[side] = new;
        if form.proportional {
            let matching = (f64::from(new) * old[other] / old[side]).round().max(1.) as u32;
            form.sides[other] = matching;
            form.fields[other].update(cx, |field, cx| field.set_text(matching.to_string(), cx));
        }
        cx.notify();
    }

    fn keep_proportions(&mut self, cx: &mut Context<Self>) {
        let Some(Panel::Resize(form)) = &mut self.panel else {
            return;
        };
        form.proportional = !form.proportional;
        if form.proportional {
            // Derive the height from the width again.
            form.sides[0] = 0;
            self.match_sides(0, cx);
        }
        cx.notify();
    }

    /// The change of the open panel, if it can be applied.
    fn planned(&self, cx: &App) -> Option<Change> {
        match self.panel.as_ref()? {
            Panel::Crop(area) => {
                let area = area.map(|v| v as u32);
                (area.size.width > 0 && area.size.height > 0).then_some(Change::Crop(area))
            }
            Panel::Resize(form) => form.size(cx).map(Change::Resize),
        }
    }

    /// Tells an open crop or resize from another one, also if it cannot be applied.
    pub(in crate::views) fn plan(&self, cx: &App) -> String {
        match &self.panel {
            Some(Panel::Crop(area)) => format!("{area:?}"),
            Some(Panel::Resize(form)) => {
                let texts = form.fields.each_ref().map(|field| field.read(cx).text());
                format!("{texts:?}")
            }
            None => String::new(),
        }
    }

    /// Whether an open crop or resize would be lost now.
    pub(in crate::views) fn unapplied(&self, cx: &App) -> bool {
        let now = self.history.now().size;
        self.panel.is_some()
            && self
                .planned(cx)
                .is_none_or(|change| change.size(now) != now)
    }

    fn apply(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(change) = self.planned(cx) else {
            return;
        };
        w.focus(&self.focus, cx);
        self.panel = None;
        let now = self.history.now().size;
        if change.size(now) != now {
            self.change(change, cx);
        }
        cx.notify();
    }

    /// Leave the innermost thing in progress.
    fn cancel(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(drag) = self.drag.take() {
            self.live = None;
            if let Drag::NewCrop(_, area) | Drag::MoveCrop(_, area) | Drag::FitCrop(_, area) = drag
            {
                self.panel = Some(Panel::Crop(area));
            }
        } else if self.font_menu.take().is_some() {
            w.focus(&self.focus, cx);
        } else if self.typing.is_some() {
            self.finish(cx);
        } else if self.panel.take().is_some() {
            w.focus(&self.focus, cx);
        } else if self.selection.take().is_none() {
            if self.tool == Tool::Hand {
                return false;
            }
            self.tool = Tool::Hand;
        }
        cx.notify();
        true
    }

    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.composing(cx) {
            return;
        }
        let plain = e.keystroke.modifiers == Modifiers::default();
        if matches_shortcut(e, "Ctrl+Z") {
            self.step(true, cx);
        } else if matches_shortcut(e, "Ctrl+Shift+Z")
            || e.keystroke.key == "y" && e.keystroke.modifiers == Modifiers::control()
        {
            self.step(false, cx);
        } else if !plain {
            return;
        } else {
            match e.keystroke.key.as_str() {
                "escape" => {
                    if !self.cancel(w, cx) {
                        return;
                    }
                }
                "enter" if self.panel.is_some() => self.apply(w, cx),
                "delete" | "backspace" if self.selection.is_some() => self.remove(cx),
                _ => return,
            }
        }
        w.prevent_default();
        cx.stop_propagation();
    }

    /// The bounds of an object. Invisible text still has a place.
    fn area(&self, object: &Object) -> Area {
        self.tiles.area(object).unwrap_or_else(|| {
            let at = match object.shape {
                Shape::Text { at, .. } => at,
                _ => Spot::default(),
            };
            Area::new(at, size(object.size, object.size * 1.3))
        })
    }

    fn hit(&self, at: Spot, slop: f32) -> Option<usize> {
        let objects = &self.history.now().objects;
        objects.iter().rposition(|object| self.on(object, at, slop))
    }

    fn on(&self, object: &Object, at: Spot, slop: f32) -> bool {
        object.touches(at, slop) || object.is_text() && self.area(object).contains(&at)
    }

    fn grip(area: Area, at: Spot, slop: f32) -> Option<Grip> {
        let far = |p: Spot| (p - at).x.hypot((p - at).y);
        grips(area)
            .map(|(grip, p)| (grip, far(p)))
            .filter(|(_, distance)| *distance <= slop)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(grip, _)| grip)
    }

    /// The held side or corner while a selection is being resized.
    fn held_grip(&self) -> Option<Grip> {
        match self.drag {
            Some(Drag::Fit(grip, ..) | Drag::FitCrop(grip, _)) => Some(grip),
            _ => None,
        }
    }

    fn press(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        cx.notify();
        if !self.ready() {
            return;
        }
        if self.typing.is_some() {
            return self.finish(cx);
        }
        let place = self.place.get();
        let (at, slop) = (place.spot(e.position), REACH / place.scale);
        if let Some(Panel::Crop(area)) = &self.panel {
            let area = *area;
            self.drag = Some(if let Some(grip) = Self::grip(area, at, slop) {
                Drag::FitCrop(grip, area)
            } else if area != self.whole() && area.contains(&at) {
                Drag::MoveCrop(at, area)
            } else {
                Drag::NewCrop(at, area)
            });
            return;
        }
        self.panel = None;
        if self.tool == Tool::Hand {
            return;
        }
        let selected =
            (self.selection).and_then(|i| Some((i, self.history.now().objects.get(i)?.clone())));
        if let Some((i, object)) = selected {
            let area = self.area(&object);
            if let Some(grip) = Self::grip(area, at, slop) {
                self.drag = Some(Drag::Fit(grip, area, object));
                return;
            }
            let inside = self.tool == Tool::Select && area.contains(&at);
            if inside && object.is_text() && e.click_count == 2 {
                return self.type_text(Some(i), e.position, cx);
            }
            if inside || self.tool != Tool::Text && self.on(&object, at, slop) {
                self.drag = Some(Drag::Move(at, object));
                return;
            }
        }
        match self.tool {
            Tool::Hand => {}
            Tool::Select => {
                self.selection = self.hit(at, slop);
                if let Some(i) = self.selection {
                    self.drag = Some(Drag::Move(at, self.history.now().objects[i].clone()));
                }
            }
            Tool::Text => {
                let objects = &self.history.now().objects;
                let text = self.hit(at, 0.).filter(|i| objects[*i].is_text());
                // The file has nothing outside of the picture.
                if text.is_some() || self.whole().contains(&at) {
                    self.type_text(text, e.position, cx);
                }
            }
            Tool::Brush | Tool::Rectangle | Tool::Ellipse => {
                self.selection = None;
                self.drag = Some(Drag::Draw(at));
                self.pull_to(at);
            }
        }
    }

    fn pull_to(&mut self, to: Spot) {
        let whole = self.whole();
        let edge = |p: Spot| p.clamp(&whole.origin, &whole.bottom_right());
        let end = self.history.now().objects.len();
        let index = self.selection.unwrap_or(end);
        let crop = |from: Spot, to: Spot| {
            let area = corners(edge(from).map(f32::round), edge(to).map(f32::round));
            Some(Panel::Crop(area))
        };
        match &self.drag {
            None => {}
            Some(Drag::Draw(from)) => {
                if let Some((_, object)) = &mut self.live
                    && let Shape::Stroke(points) = &mut object.shape
                {
                    // Points closer than two pixels of the window add nothing visible.
                    let step = *points.last().unwrap() - to;
                    if step.x.hypot(step.y) * self.place.get().scale >= 2. {
                        Arc::make_mut(points).push(to);
                    }
                    return;
                }
                let area = corners(*from, to);
                let shape = match self.tool {
                    Tool::Rectangle => Shape::Rectangle(area),
                    Tool::Ellipse => Shape::Ellipse(area),
                    _ => Shape::Stroke(Arc::new(vec![to])),
                };
                let object = Object {
                    shape,
                    color: self.color,
                    size: self.line,
                };
                self.live = Some((end, object));
            }
            Some(Drag::Move(from, object)) => {
                let by = to - *from;
                self.live = Some((index, object.map(|p| p + by, 1., 0)));
            }
            Some(Drag::Fit(grip, area, object)) => {
                let object = object.fit(*area, pull(*area, *grip, to), *grip);
                self.live = Some((index, object));
            }
            Some(Drag::NewCrop(from, _)) => self.panel = crop(*from, to),
            Some(Drag::MoveCrop(from, area)) => {
                let room = whole.bottom_right() - area.bottom_right();
                let by = (to - *from).clamp(&(whole.origin - area.origin), &room);
                self.panel = crop(area.origin + by, area.bottom_right() + by);
            }
            Some(Drag::FitCrop(grip, area)) => {
                let area = pull(*area, *grip, to);
                self.panel = crop(area.origin, area.bottom_right());
            }
        }
    }

    /// End a drag as if the button went up now.
    pub(in crate::views) fn release(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        cx.notify();
        if let Some(Panel::Crop(area)) = &self.panel {
            // A click is not an area.
            if area.size.width < 1. || area.size.height < 1. {
                self.panel = Some(Panel::Crop(self.whole()));
            }
            return;
        }
        let Some((index, object)) = self.live.take() else {
            return;
        };
        let mut objects = self.history.now().objects.to_vec();
        if let Drag::Draw(from) = drag
            && let Shape::Rectangle(area) | Shape::Ellipse(area) = &object.shape
        {
            let reach = REACH / self.place.get().scale;
            if area.size.width.max(area.size.height) < reach {
                // Pressing an object without dragging selects it.
                self.selection = self.hit(from, reach);
                return;
            }
            self.selection = Some(index);
        }
        // The file has nothing outside of the picture, so this would only write
        // the same pixels again.
        if matches!(drag, Drag::Draw(_)) && !object.meets(self.whole()) {
            self.selection = None;
            return;
        }
        match objects.get_mut(index) {
            Some(old) => *old = object,
            None => objects.push(object),
        }
        self.commit(objects, cx);
    }

    fn pick(&mut self, spectrum: Spectrum, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(picker) = &mut self.picker {
            picker.spectrum = spectrum;
            let since = picker.since.clone();
            self.recolor(spectrum.color(), Some(since), cx);
        }
    }

    /// The open picker takes its keys before a text that is typed.
    fn pick_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.composing(cx) {
            return;
        }
        let Some(picker) = &self.picker else {
            return;
        };
        let (key, mods) = (e.keystroke.key.as_str(), e.keystroke.modifiers);
        let mut spectrum = picker.spectrum;
        if spectrum.step(key, mods) {
            self.pick(spectrum, w, cx);
        } else if matches!(key, "escape" | "enter" | "space" | "tab") {
            self.picker = None;
            cx.notify();
        } else {
            return;
        }
        w.prevent_default();
        cx.stop_propagation();
    }

    fn picture(
        &self,
        objects: Vec<Object>,
        open: Option<Area>,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let crop = match &self.panel {
            Some(Panel::Crop(area)) => Some(*area),
            _ => None,
        };
        let held = (self.selection.and_then(|i| objects.get(i)))
            .filter(|_| self.ready())
            .map(|object| {
                (
                    self.area(object),
                    if object.is_text() { 0. } else { object.size },
                )
            });
        let field = self.typing.as_ref().map(|typing| typing.field.clone());
        let (image, picture, place) = (self.image.clone(), self.shown.size, self.place.clone());
        let cursor = match (crop, self.tool) {
            (None, Tool::Hand) => CursorStyle::OpenHand,
            (None, Tool::Select) => CursorStyle::Arrow,
            (None, Tool::Text) => CursorStyle::IBeam,
            _ => CursorStyle::Crosshair,
        };
        let editor = cx.entity();
        canvas(
            move |bounds, w, cx| {
                let at = Placement::new(bounds, picture);
                place.set(at);
                let hitbox = w.insert_hitbox(bounds, HitboxBehavior::Normal);
                let text = open.zip(field).map(|(area, field)| {
                    // Leave room for the caret and a less exact press.
                    let area = at.area(area).dilate(px(5.));
                    let (width, height) = (area.size.width, area.size.height);
                    let mut text = div().w(width).h(height).child(field).into_any_element();
                    text.prepaint_as_root(area.origin, area.size.into(), w, cx);
                    (text, area)
                });
                (at, hitbox, text)
            },
            move |_, (at, hitbox, text), w, cx| {
                let none = Corners::default();
                // The file has nothing outside of the picture.
                w.with_content_mask(Some(ContentMask { bounds: at.bounds }), |w| {
                    let _ = w.paint_image(at.bounds, at.bounds, none, image, 0, false);
                    let visible = w.content_mask().bounds;
                    let visible = corners(at.spot(visible.origin), at.spot(visible.bottom_right()));
                    let scale = at.scale * w.scale_factor();
                    for object in objects {
                        if !object.is_text() {
                            paint_line(&object, at, w);
                            continue;
                        }
                        let ink = editor
                            .update(cx, |editor, _| editor.tiles.draw(&object, visible, scale));
                        if let Some(ink) = ink {
                            let (shown, whole) = (at.area(ink.shown), at.area(ink.whole));
                            let _ = w.paint_image(shown, whole, none, ink.image, 0, false);
                        }
                    }
                    if let Some(area) = crop {
                        shade(at.bounds, at.area(area), w);
                    }
                });
                if let Some((area, line)) = held {
                    let around = at.area(area).dilate(px(line * at.scale / 2. + 2.));
                    w.paint_quad(outline(around, rgb(ui.accent), BorderStyle::Dashed));
                    paint_grips(area, at, ui.accent, w);
                }
                if let Some(area) = crop {
                    w.paint_quad(outline(at.area(area), gpui::white(), BorderStyle::Solid));
                    paint_grips(area, at, ui.accent, w);
                }
                let id = hitbox.id;
                let gripped = crop.or_else(|| held.map(|(area, _)| area));
                let under = move |mouse, w: &Window| {
                    let area = gripped.filter(|_| id.is_hovered(w))?;
                    Self::grip(area, at.spot(mouse), REACH / at.scale)
                };
                let shown = under(w.mouse_position(), w);
                if let Some(grip) = editor.read(cx).held_grip() {
                    // Keep the arrows when the pointer leaves the picture.
                    w.set_window_cursor_style(arrows(grip));
                } else {
                    w.set_cursor_style(shown.map_or(cursor, arrows), &hitbox);
                }
                let hover = editor.clone();
                w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                    if phase.capture() && under(e.position, w) != shown {
                        hover.update(cx, |_, cx| cx.notify());
                    }
                });
                let press = editor.clone();
                w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                    if phase.bubble() && e.button == MouseButton::Left && id.is_hovered(w) {
                        w.prevent_default();
                        cx.stop_propagation();
                        press.update(cx, |editor, cx| editor.press(e, w, cx));
                    }
                });
                let drag = editor.clone();
                w.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if !phase.capture() || drag.read(cx).drag.is_none() {
                        return;
                    }
                    drag.update(cx, |editor, cx| {
                        if e.pressed_button != Some(MouseButton::Left) {
                            return editor.release(cx);
                        }
                        let to = editor.place.get().spot(e.position);
                        editor.pull_to(to);
                        cx.notify();
                    });
                });
                w.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if phase.capture()
                        && e.button == MouseButton::Left
                        && editor.read(cx).drag.is_some()
                    {
                        editor.update(cx, |editor, cx| editor.release(cx));
                    }
                });
                if let Some((mut text, area)) = text {
                    let faint = rgba(ui.accent << 8 | 0x99);
                    w.paint_quad(outline(area, faint, BorderStyle::Dashed));
                    text.paint(w, cx);
                }
            },
        )
        .absolute()
        .size_full()
    }

    /// A button that acts on this editor and keeps the keyboard here.
    pub(super) fn action(
        label: &'static str,
        icon: Div,
        ui: UiColors,
        cx: &Context<Self>,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        tool(label, icon, ui)
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |editor, _, w, cx| {
                w.focus(&editor.focus, cx);
                act(editor, w, cx);
                cx.notify();
            }))
    }

    fn tools(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let selected = |button: Stateful<Div>, on: bool| {
            button.aria_toggled(on.into()).when(on, |button| {
                button.bg(rgb(ui.selected)).text_color(rgb(ui.link))
            })
        };
        let available = |button: Stateful<Div>, on: bool| {
            button.when(!on, |button| crate::button::disabled(button).opacity(0.35))
        };
        let choice = |label, icon, tool| {
            selected(
                Self::action(label, icon, ui, cx, move |editor, _, cx| {
                    editor.choose(tool, cx)
                }),
                self.tool == tool && self.panel.is_none(),
            )
        };
        let gap = || div().w(px(1.)).h(px(16.)).bg(rgb(ui.border));
        let crop = matches!(self.panel, Some(Panel::Crop(_)));
        let resize = matches!(self.panel, Some(Panel::Resize(_)));
        div()
            .flex()
            .flex_wrap()
            .items_center()
            // All tools fit in one row of a pane with its first width.
            .gap(px(1.))
            .child(choice(
                "Move picture",
                crate::icon!("hand", 16.),
                Tool::Hand,
            ))
            .child(choice(
                "Select",
                crate::icon!("mouse-pointer-2", 16.),
                Tool::Select,
            ))
            .child(choice("Brush", crate::icon!("brush", 16.), Tool::Brush))
            .child(choice(
                "Rectangle",
                crate::icon!("square", 16.),
                Tool::Rectangle,
            ))
            .child(choice(
                "Ellipse",
                crate::icon!("circle", 16.),
                Tool::Ellipse,
            ))
            .child(choice("Text", crate::icon!("type", 16.), Tool::Text))
            .child(gap())
            .child(selected(
                Self::action(
                    "Crop",
                    crate::icon!("crop", 16.),
                    ui,
                    cx,
                    move |editor, _, cx| {
                        if crop {
                            editor.panel = None;
                        } else {
                            editor.open_crop(cx);
                        }
                    },
                ),
                crop,
            ))
            .child(selected(
                Self::action(
                    "Resize",
                    crate::icon!("scaling", 16.),
                    ui,
                    cx,
                    move |editor, w, cx| {
                        if resize {
                            editor.panel = None;
                        } else {
                            editor.open_resize(w, cx);
                        }
                    },
                ),
                resize,
            ))
            .child(Self::action(
                "Rotate left",
                crate::icon!("rotate-ccw", 16.),
                ui,
                cx,
                |editor, _, cx| editor.change(Change::TurnLeft, cx),
            ))
            .child(Self::action(
                "Rotate right",
                crate::icon!("rotate-cw", 16.),
                ui,
                cx,
                |editor, _, cx| editor.change(Change::TurnRight, cx),
            ))
            .child(gap())
            .child(available(
                Self::action(
                    "Undo",
                    crate::icon!("undo-2", 16.),
                    ui,
                    cx,
                    |editor, _, cx| editor.step(true, cx),
                ),
                self.history.can_step(true),
            ))
            .child(available(
                Self::action(
                    "Redo",
                    crate::icon!("redo-2", 16.),
                    ui,
                    cx,
                    |editor, _, cx| editor.step(false, cx),
                ),
                self.history.can_step(false),
            ))
    }

    /// The second row keeps its height unless the pane is very narrow, so the
    /// picture does not move under the pointer.
    fn options(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let row = div()
            .flex()
            .items_center()
            .gap(px(5.))
            .flex_wrap()
            .min_h(Draft::field_height(cx).max(px(28.)));
        let row = match &self.panel {
            None => return self.style(row, ui, cx),
            Some(Panel::Crop(area)) => row.child(div().flex_1().min_w_0().truncate().child(
                crate::speech::text(format!("{} × {}", area.size.width, area.size.height)),
            )),
            Some(Panel::Resize(form)) => {
                let field = |side: usize| div().w(px(82.)).child(form.fields[side].clone());
                row.child(field(0))
                    .child("×")
                    .child(field(1))
                    .child(
                        Self::action(
                            "Keep proportions",
                            crate::icon!("link", 16.),
                            ui,
                            cx,
                            |editor, _, cx| editor.keep_proportions(cx),
                        )
                        .aria_toggled(form.proportional.into())
                        .when(form.proportional, |button| {
                            button.bg(rgb(ui.selected)).text_color(rgb(ui.link))
                        }),
                    )
                    .child(div().flex_1())
            }
        };
        let icon = crate::icon!("check", 16.);
        row.child(if self.planned(cx).is_some() {
            Self::action("Apply", icon, ui, cx, Self::apply).text_color(rgb(ui.link))
        } else {
            crate::button::disabled(tool_icon("Apply", icon, ui))
                .opacity(0.35)
                .tooltip(tip(tr(
                    "A picture can have up to 8192 pixels on each side and 33 million in total.",
                )))
        })
        .child(Self::action(
            "Cancel",
            crate::icon!("x", 16.),
            ui,
            cx,
            |editor, _, _| editor.panel = None,
        ))
    }

    fn style(&self, row: Div, ui: UiColors, cx: &Context<Self>) -> Div {
        let color = self.chosen().map_or(self.color, |object| object.color);
        let swatch = |id: &'static str, label: &'static str, ink: u32, current: bool| {
            crate::button::button(id, tr(label))
                .tooltip(tip(tr(label)))
                .aria_toggled(current.into())
                .flex_none()
                .size(px(20.))
                .p(px(1.))
                .rounded_full()
                .border_2()
                .border_color(if current {
                    rgb(ui.accent)
                } else {
                    rgba(0x00000000)
                })
                .hover(move |button| button.border_color(rgb(ui.accent_hover)))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .child(
                    div()
                        .size_full()
                        .rounded_full()
                        .border_1()
                        .border_color(rgb(ui.muted))
                        .bg(rgb(ink)),
                )
        };
        let custom = INKS.iter().all(|(_, ink)| *ink != color.0);
        let (text, size) = self.size();
        let chosen = self.chosen().is_some();
        row.children(INKS.map(|(name, ink)| {
            swatch(name, name, ink, ink == color.0).on_click(cx.listener(
                move |editor, _, w, cx| {
                    w.focus(&editor.focus, cx);
                    editor.recolor(Color(ink), None, cx);
                },
            ))
        }))
        .child(
            div()
                .relative()
                .flex_none()
                .child(crate::button::opener(
                    swatch("custom-ink", "Pick a color", color.0, custom).child(
                        crate::icon!("palette", 12.)
                            .absolute()
                            .top(px(2.))
                            .left(px(2.))
                            .text_color(rgb(color.ink(0xffffff))),
                    ),
                    self.picker.is_some(),
                    cx.listener(move |editor, _, w, cx| {
                        w.focus(&editor.focus, cx);
                        editor.picker = Some(Picker {
                            spectrum: Spectrum::new(color),
                            since: editor.history.now().clone(),
                        });
                        cx.notify();
                    }),
                ))
                .children(self.picker.as_ref().map(|picker| picker.render(ui, cx))),
        )
        .when(text, |row| row.child(self.font_button(ui, cx)))
        .child(
            div()
                .ml_auto()
                .flex()
                .items_center()
                .gap(px(5.))
                .child(Self::action(
                    "Smaller",
                    crate::icon!("minus", 16.),
                    ui,
                    cx,
                    |editor, _, cx| editor.enlarge(false, cx),
                ))
                .child(
                    div()
                        .id("ink-size")
                        .flex_none()
                        .min_w(px(20.))
                        .text_center()
                        .tooltip(tip(tr(if text { "Text size" } else { "Line width" })))
                        .child(size.round().to_string()),
                )
                .child(Self::action(
                    "Larger",
                    crate::icon!("plus", 16.),
                    ui,
                    cx,
                    |editor, _, cx| editor.enlarge(true, cx),
                ))
                .child(
                    Self::action(
                        "Delete",
                        crate::icon!("trash", 16.),
                        ui,
                        cx,
                        |editor, _, cx| editor.remove(cx),
                    )
                    .when(!chosen, |button| {
                        crate::button::disabled(button).opacity(0.35)
                    }),
                ),
        )
    }
}

impl Typing {
    fn blank(&self) -> bool {
        matches!(&self.object.shape, Shape::Text { text, .. } if text.trim().is_empty())
    }
}

impl Picker {
    fn render(&self, ui: UiColors, cx: &Context<ImageEditor>) -> impl IntoElement + use<> {
        let release = |editor: &mut ImageEditor,
                       _: &MouseUpEvent,
                       _: &mut Window,
                       cx: &mut Context<ImageEditor>| {
            if let Some(picker) = &mut editor.picker
                && picker.spectrum.release()
            {
                cx.notify();
            }
        };
        let popup = div()
            .id("ink-spectrum")
            .occlude()
            .p_3()
            .w(px(240.))
            .flex()
            .flex_col()
            .gap_3()
            .rounded_lg()
            .shadow_lg()
            .bg(rgb(ui.panel))
            .border_1()
            .border_color(rgb(ui.border))
            .on_mouse_down_out(cx.listener(|editor, _, _, cx| {
                editor.picker = None;
                cx.notify();
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(release))
            .child(self.spectrum.track(Track::Shade, cx, ImageEditor::pick))
            .child(self.spectrum.track(Track::Hue, cx, ImageEditor::pick));
        div().absolute().right_0().top_full().child(
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .snap_to_window_with_margin(px(6.))
                    .child(popup),
            )
            .with_priority(2),
        )
    }
}

fn paint_line(object: &Object, at: Placement, w: &mut Window) {
    let mut path = PathBuilder::fill().with_style(PathStyle::Stroke(StrokeOptions {
        line_width: object.size * at.scale,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    }));
    for segment in object.outline() {
        match segment {
            Segment::Move(p) => path.move_to(at.window(p)),
            Segment::Line(p) => path.line_to(at.window(p)),
            Segment::Quad(control, p) => path.curve_to(at.window(p), at.window(control)),
            Segment::Cubic(a, b, p) => {
                path.cubic_bezier_to(at.window(p), at.window(a), at.window(b))
            }
            Segment::Close => path.close(),
        }
    }
    if let Ok(path) = path.build() {
        w.paint_path(path, rgb(object.color.0));
    }
}

/// The cursor that shows where a grip can go.
fn arrows(grip: Grip) -> CursorStyle {
    match grip {
        (_, 0) => CursorStyle::ResizeLeftRight,
        (0, _) => CursorStyle::ResizeUpDown,
        (x, y) if x == y => CursorStyle::ResizeUpLeftDownRight,
        _ => CursorStyle::ResizeUpRightDownLeft,
    }
}

fn paint_grips(area: Area, at: Placement, color: u32, w: &mut Window) {
    for (_, p) in grips(area) {
        let grip = Bounds::centered_at(at.window(p), size(px(8.), px(8.)));
        w.paint_quad(quad(
            grip,
            px(2.),
            gpui::white(),
            px(1.),
            rgb(color),
            BorderStyle::Solid,
        ));
    }
}

/// Darken what a crop will remove.
fn shade(whole: Bounds<Pixels>, kept: Bounds<Pixels>, w: &mut Window) {
    let rows = [
        (whole.origin, point(whole.right(), kept.top())),
        (point(whole.left(), kept.bottom()), whole.bottom_right()),
        (point(whole.left(), kept.top()), kept.bottom_left()),
        (kept.top_right(), point(whole.right(), kept.bottom())),
    ];
    for (a, b) in rows {
        w.paint_quad(fill(Bounds::from_corners(a, b), rgba(0x00000099)));
    }
}

impl Render for ImageEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = Theme::get(cx).ui();
        if self.ready() {
            self.shown = self.history.now().clone();
        }
        let mut objects = self.shown.objects.to_vec();
        if let Some((i, object)) = &self.live {
            match objects.get_mut(*i) {
                Some(old) => old.clone_from(object),
                None => objects.push(object.clone()),
            }
        }
        let open = self.typing.as_ref().filter(|_| self.ready()).map(|typing| {
            let field = typing.field.read(cx);
            let mut object = typing.object.clone();
            if field.composing()
                && let Shape::Text { text, .. } = &mut object.shape
            {
                *text = field.text().to_owned().into();
            }
            // Blank text is not in the picture yet.
            let end = typing.index + usize::from(!typing.blank());
            objects.splice(typing.index..end, [object.clone()]);
            (typing.field.clone(), object)
        });
        self.tiles.show(objects.iter(), &self.typefaces);
        let open = open.and_then(|(field, object)| {
            let written = self.written(&object)?;
            let area = written.area();
            let ink = self.tiles.area(&object);
            field.update(cx, |field, _| {
                field.staged(Rc::new(written), object.color.0)
            });
            Some(ink.map_or(area, |ink| ink.union(&area)))
        });
        let size = self.shown.size;
        let views = self.views.clone();
        // This runs outside of an update of the editor, which Views reads.
        let leave = tool(EDIT, crate::icon!("pencil", 16.), ui)
            .aria_toggled(true.into())
            .bg(rgb(ui.selected))
            .text_color(rgb(ui.link))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(move |_, w, cx| {
                let _ = views.update(cx, |views, cx| views.leave_picture(w, cx));
            });
        let cropping = matches!(self.panel, Some(Panel::Crop(_)));
        let frame = frame(
            &self.viewport,
            |editor: &mut Self| &mut editor.viewport,
            size.map(|side| side as f32),
            about(
                div().truncate().child(crate::speech::text(format!(
                    "{} × {}",
                    size.width, size.height
                ))),
                leave,
                cx,
            ),
            div()
                .absolute()
                .size_full()
                .child(self.picture(objects, open, ui, cx))
                .children(
                    (self.tool == Tool::Hand && !cropping).then(|| hand(&self.viewport.scroll)),
                ),
            cx,
        );
        div()
            .id("image-editor")
            .role(gpui::Role::Group)
            .aria_label(tr("Image"))
            // Open text has this focus.
            .when(self.typing.is_none(), |pane| pane.track_focus(&self.focus))
            .capture_key_down(cx.listener(Self::pick_key))
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .bg(rgb(ui.panel))
                    .border_b_1()
                    .border_color(rgb(ui.border))
                    .child(self.tools(ui, cx))
                    .child(self.options(ui, cx)),
            )
            .child(frame)
    }
}
