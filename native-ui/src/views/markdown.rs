//! Show a Markdown file as a document next to its source. Everything here
//! exists only while the preview is visible.
mod assets;
mod blocks;
mod flow;
mod html;
mod parse;

use super::{Kind, Views, animation, data::Source};
use crate::{
    chat_view::{Draft, TextEdit},
    i18n::{msg, tr},
    theme::syntax::Ink,
};
use assets::Assets;
use flow::{Geometry, Position};
use gpui::{
    App, Bounds, ClipboardItem, Context, DispatchPhase, Entity, EventEmitter, FocusHandle,
    KeyDownEvent, ListAlignment, ListOffset, ListState, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollHandle, SharedString, Task, Window, canvas,
    div, list, prelude::*, px, rgb,
};
use parse::{Document, Kind as Block};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    ops::Range,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

/// Larger documents stay in the editor, which loads them in parts.
const LIMIT: usize = 16 * 1024 * 1024;
/// Wait for a pause in typing before parsing again.
const PAUSE: Duration = Duration::from_millis(150);
/// An unmeasured row is about as tall as a short paragraph.
const ROW: Pixels = px(48.);

/// Highlighted ranges of one code block.
type Colors = Rc<Vec<(Range<usize>, Ink)>>;

pub(crate) struct Preview {
    focus: FocusHandle,
    folder: PathBuf,
    root: PathBuf,
    text: crop::Rope,
    /// What was on disk and the revision of the edits to it.
    source: (Arc<Source>, u64),
    document: Option<Document>,
    /// The document has no rows because its parser stopped.
    failed: bool,
    parsing: Option<Task<()>>,
    /// Rows outside of closed details.
    visible: Vec<usize>,
    open: Vec<bool>,
    list: ListState,
    width: Pixels,
    /// The height of the whole document, while all of it is on screen.
    height: Option<Pixels>,
    rendered: Range<usize>,
    /// The place to return to, as an offset in the source.
    start: usize,
    geometry: Rc<RefCell<Geometry>>,
    selection: Option<(Position, Position)>,
    everything: bool,
    pressed: Option<Press>,
    hovered: Option<SharedString>,
    assets: Assets,
    checking: Option<Task<()>>,
    /// A picture may have changed since the last comparison began.
    unchecked: bool,
    wake: Rc<Cell<Option<Duration>>>,
    alarm: Option<Task<()>>,
    colors: HashMap<u64, Colors>,
    coloring: Vec<Task<()>>,
    columns: HashMap<u64, Rc<Vec<Pixels>>>,
    sideways: HashMap<u64, ScrollHandle>,
    copied: Option<u64>,
    /// Whether a click on a task changes the source.
    editable: bool,
    /// The document is only the source as code.
    literal: bool,
}

struct Press {
    at: Point<Pixels>,
    link: Option<String>,
    dragged: bool,
}

pub(crate) enum Event {
    Open(PathBuf, Option<usize>),
    Folder(PathBuf),
    Failed(String),
    /// The task to change, by its row and its place in the source.
    Task(usize, parse::Place),
}

impl EventEmitter<Event> for Preview {}

pub(super) fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|extension| {
            ["md", "markdown", "mdown", "mkd"]
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
}

impl Preview {
    fn new(
        focus: FocusHandle,
        path: &Path,
        root: PathBuf,
        (text, revision): (crop::Rope, u64),
        source: Arc<Source>,
        start: usize,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.on_release(|this, cx| this.assets.clear(cx)).detach();
        let mut preview = Self {
            focus,
            folder: path.parent().unwrap_or(&root).to_owned(),
            root,
            text,
            source: (source, revision),
            document: None,
            failed: false,
            parsing: None,
            visible: Vec::new(),
            open: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(400.)),
            width: px(0.),
            height: None,
            rendered: 0..0,
            start,
            geometry: Rc::default(),
            selection: None,
            everything: false,
            pressed: None,
            hovered: None,
            assets: Assets::default(),
            checking: None,
            unchecked: false,
            wake: Rc::default(),
            alarm: None,
            colors: HashMap::new(),
            coloring: Vec::new(),
            columns: HashMap::new(),
            sideways: HashMap::new(),
            copied: None,
            editable: true,
            literal: false,
        };
        preview.parse(Duration::ZERO, cx);
        preview
    }

    /// Show text that nobody edits here, such as the plan of an agent. The
    /// source itself appears if the preview would leave out a part of it.
    pub(crate) fn document(path: &Path, text: &str, cx: &mut Context<Self>) -> Self {
        let source = parse::conceals(text).then(|| parse::literal(text));
        let literal = source.is_some();
        let text = source.as_deref().unwrap_or(text);
        let root = path.parent().unwrap_or(path).to_owned();
        let source = Arc::new(Source::blank());
        let text = (crop::Rope::from(text), 0);
        let mut preview = Self::new(cx.focus_handle(), path, root, text, source, 0, cx);
        preview.editable = false;
        preview.literal = literal;
        preview
    }

    /// Whether the document is there and shows all of its source.
    pub(crate) fn complete(&self) -> bool {
        self.parsing.is_none()
            && !self.failed
            && self
                .document
                .as_ref()
                .is_some_and(|d| self.literal || !d.cut)
    }

    /// The state of a task, unless the document is about to change. A click
    /// could then mean another task.
    fn task(&mut self, row: usize, place: parse::Place) -> Option<&mut bool> {
        if self.parsing.is_some() {
            return None;
        }
        let row = self.document.as_mut()?.rows.get_mut(row)?;
        row.frames
            .iter_mut()
            .find_map(|frame| match &mut frame.kind {
                parse::FrameKind::Item(Some(parse::Marker::Task(done, at))) if *at == place => {
                    Some(done)
                }
                _ => None,
            })
    }

    fn sync(&mut self, code: &Entity<Draft>, source: Arc<Source>, cx: &mut Context<Self>) {
        let draft = code.read(cx);
        if self.source.1 != draft.revision() || !Arc::ptr_eq(&self.source.0, &source) {
            // Saving replaces only the source, not the text.
            let same = self.source.1 == draft.revision() && self.text == *draft.file();
            self.source = (source, draft.revision());
            if !same {
                self.text = draft.file().clone();
                self.parse(PAUSE, cx);
            }
        }
    }

    fn parse(&mut self, pause: Duration, cx: &mut Context<Self>) {
        let text = self.text.clone();
        let executor = cx.background_executor().clone();
        // Replacing the task drops a parse that is no longer needed.
        self.parsing = Some(cx.spawn(async move |this, cx| {
            if !pause.is_zero() {
                executor.timer(pause).await;
            }
            // Dropping this task also ends a parse that is already running.
            let owner = Arc::new(());
            let wanted = Arc::downgrade(&owner);
            let document = executor
                .spawn(async move {
                    catch_unwind(AssertUnwindSafe(|| {
                        parse::parse(&text.to_string(), &|| wanted.strong_count() > 0)
                    }))
                })
                .await;
            drop(owner);
            let _ = this.update(cx, |this, cx| {
                this.parsing = None;
                this.failed = document.is_err();
                let document = document.ok().flatten();
                // Nobody may approve a plan by a part of it.
                if !this.editable && !this.literal && document.as_ref().is_none_or(|d| d.cut) {
                    this.literal = true;
                    this.text = parse::literal(&this.text.to_string()).into();
                    return this.parse(Duration::ZERO, cx);
                }
                this.show(document.unwrap_or_default(), cx);
            });
        }));
    }

    /// Replace only the rows that changed, so the others keep their heights
    /// and the reader keeps their place.
    fn show(&mut self, document: Document, cx: &mut Context<Self>) {
        if self.open.len() != document.details.len() {
            self.open.clone_from(&document.details);
        }
        let visible = shown(&document, &self.open);
        let old = self.document.take();
        let hash = |document: &Document, row: &usize| document.rows[*row].hash;
        let (mut prefix, mut suffix) = (0, 0);
        if let Some(old) = &old {
            let pairs = || self.visible.iter().zip(&visible);
            let same = |(a, b): &(&usize, &usize)| hash(old, a) == hash(&document, b);
            prefix = pairs().take_while(same).count();
            let shorter = self.visible.len().min(visible.len()) - prefix;
            suffix = self
                .visible
                .iter()
                .rev()
                .zip(visible.iter().rev())
                .take(shorter)
                .take_while(same)
                .count();
        }
        self.list.splice(
            prefix..self.visible.len() - suffix,
            visible.len() - suffix - prefix,
        );
        self.visible = visible;
        if old.is_none() {
            self.list = self.list.clone().with_uniform_item_height(ROW);
            let row = document
                .rows
                .partition_point(|row| row.source <= self.start)
                .saturating_sub(1);
            if self.start > 0 {
                self.scroll_to_row(row);
            }
        } else if prefix + suffix < self.visible.len()
            || old.is_some_and(|o| o.rows.len() != document.rows.len())
        {
            self.selection = None;
            self.everything = false;
        }
        self.columns.clear();
        let used: HashSet<u64> = document
            .rows
            .iter()
            .filter_map(|row| match &row.kind {
                Block::Code(code, _) => Some(code.key()),
                Block::Table(table, _) => Some(table.key()),
                _ => None,
            })
            .collect();
        self.colors.retain(|key, _| used.contains(key));
        self.sideways.retain(|key, _| used.contains(key));
        self.assets.forget_errors();
        self.document = Some(document);
        cx.notify();
    }

    fn scroll_to_row(&self, row: usize) {
        let item = self.visible.partition_point(|shown| *shown < row);
        self.list.scroll_to(ListOffset {
            item_ix: item,
            offset_in_item: px(0.),
        });
    }

    /// The source offset of the first visible row.
    fn place(&self) -> usize {
        let top = self.list.logical_scroll_top().item_ix;
        match (&self.document, self.visible.get(top)) {
            (Some(document), Some(row)) => document.rows[*row].source,
            _ => self.start,
        }
    }

    fn toggle(&mut self, id: usize, cx: &mut Context<Self>) {
        // The document can have changed since the click.
        let Some(open) = self.open.get_mut(id) else {
            return;
        };
        *open ^= true;
        self.rebuild();
        cx.notify();
    }

    fn rebuild(&mut self) {
        let Some(document) = &self.document else {
            return;
        };
        let visible = shown(document, &self.open);
        let prefix = self
            .visible
            .iter()
            .zip(&visible)
            .take_while(|(a, b)| a == b)
            .count();
        let suffix = self.visible[prefix..]
            .iter()
            .rev()
            .zip(visible[prefix..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        self.list.splice(
            prefix..self.visible.len() - suffix,
            visible.len() - suffix - prefix,
        );
        self.visible = visible;
    }

    /// Draw the pictures again that differ from their files. A network folder that
    /// does not answer holds up only this, and only one thread.
    pub(super) fn check_pictures(&mut self, cx: &mut Context<Self>) {
        self.unchecked = true;
        if self.checking.as_ref().is_some_and(|task| !task.is_ready()) {
            return;
        }
        self.checking = Some(cx.spawn(async move |this, cx| {
            let next = |this: &mut Self, _: &mut Context<Self>| {
                std::mem::take(&mut this.unchecked).then(|| this.assets.pictures())
            };
            while let Ok(Some(pictures)) = this.update(cx, next) {
                let changed = cx.background_spawn(async move {
                    let pictures = pictures.into_iter();
                    let changed = pictures.filter(|(key, stamp)| assets::stamp(key) != *stamp);
                    changed.map(|(key, _)| key).collect::<Vec<_>>()
                });
                let changed = changed.await;
                let _ = this.update(cx, |this, cx| {
                    this.assets.renew(changed, cx);
                    this.draw(cx);
                });
            }
        }));
    }

    /// Start the drawings that the last frame asked for.
    fn draw(&mut self, cx: &mut Context<Self>) {
        while let Some(key) = self.assets.start(cx) {
            let job = key.clone();
            let drawing = cx.background_spawn(async move {
                // A change during the drawing leaves an older stamp.
                (assets::stamp(&job), assets::draw(&job))
            });
            cx.spawn(async move |this, cx| {
                let (stamp, result) = drawing.await;
                let _ = this.update(cx, |this, cx| {
                    this.assets.finish(key, stamp, result, cx);
                    this.columns.clear();
                    this.list.remeasure_items(this.rendered.clone());
                    cx.notify();
                });
            })
            .detach();
        }
    }

    fn color(&mut self, code: &Arc<parse::Code>, cx: &mut Context<Self>) {
        let key = code.key();
        if self.colors.contains_key(&key) {
            return;
        }
        self.colors.insert(key, Rc::default());
        let code = code.clone();
        let job = cx.background_spawn(async move {
            use super::data::syntax;
            if code.text.len() > super::data::BYTES {
                return Vec::new();
            }
            syntax::highlight(syntax::fence(&code.language), &code.text)
        });
        self.coloring.retain(|task| !task.is_ready());
        self.coloring.push(cx.spawn(async move |this, cx| {
            let colors = job.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(shown) = this.colors.get_mut(&key) {
                    *shown = Rc::new(colors);
                    cx.notify();
                }
            });
        }));
    }

    fn follow(&mut self, target: &str, cx: &mut Context<Self>) {
        if let Some(anchor) = target.strip_prefix('#') {
            self.go_to(anchor, cx);
            return;
        }
        if let Some(url) = crate::grid::web_url(target) {
            cx.open_url(url.as_str());
            return;
        }
        let same_computer = crate::platform::files::same_computer;
        if let Some((path, line)) = addressed(target, &self.folder, same_computer) {
            return self.open_local(path, line, cx);
        }
        let (address, anchor) = target.split_once('#').unwrap_or((target, ""));
        let address = address.split('?').next().unwrap_or("");
        // Only web addresses leave the program. Ignore every other scheme, and
        // files of other computers.
        if address.is_empty() || url::Url::parse(address).is_ok() || address.starts_with("//") {
            cx.emit(Event::Failed(msg("Cannot open {}.", &[&target])));
            return;
        }
        let path = self.resolve(address);
        let line = anchor
            .strip_prefix('L')
            .and_then(|l| l.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok());
        self.open_local(path, line, cx);
    }

    fn open_local(&self, path: PathBuf, line: Option<usize>, cx: &mut Context<Self>) {
        let file = path.clone();
        let job = cx.background_spawn(async move { local(file, line) });
        cx.spawn(async move |this, cx| {
            let event = job.await.unwrap_or_else(|e| {
                Event::Failed(msg("Cannot open {}. {}", &[&path.display(), &e]))
            });
            let _ = this.update(cx, |_, cx| cx.emit(event));
        })
        .detach();
    }

    /// Like GitHub, a leading slash starts at the project folder.
    fn resolve(&self, address: &str) -> PathBuf {
        let address = decode(address);
        let mut path = match address.strip_prefix('/') {
            Some(_) => self.root.clone(),
            None => self.folder.clone(),
        };
        for part in Path::new(&address).components() {
            match part {
                std::path::Component::ParentDir => {
                    path.pop();
                }
                std::path::Component::Normal(name) => path.push(name),
                _ => {}
            }
        }
        path
    }

    fn go_to(&mut self, anchor: &str, cx: &mut Context<Self>) {
        let anchor = decode(anchor);
        let Some(document) = &self.document else {
            return;
        };
        let lower = anchor.to_lowercase();
        let prefixed = format!("user-content-{lower}");
        let row = [&anchor, &lower, &prefixed]
            .into_iter()
            .find_map(|name| document.anchors.get(name))
            .copied();
        let Some(row) = row.or((anchor.is_empty() || lower == "top").then_some(0)) else {
            return;
        };
        for id in document.rows.get(row).map_or(&[][..], |row| &row.details) {
            self.open[*id] = true;
        }
        self.rebuild();
        self.scroll_to_row(row);
        cx.notify();
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        self.everything = true;
        self.selection = Some((
            Position::default(),
            Position {
                row: usize::MAX,
                ..Position::default()
            },
        ));
        cx.notify();
    }

    fn selected(&self) -> Option<Range<Position>> {
        let (a, b) = self.selection?;
        (a != b).then(|| a.min(b)..a.max(b))
    }

    fn copy(&self, cx: &mut App) {
        let Some(selection) = self.selected() else {
            return;
        };
        let text = if self.everything {
            self.text.to_string()
        } else if let Some(document) = &self.document {
            selected_text(document, &self.visible, &selection)
        } else {
            return;
        };
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let page = self.list.viewport_bounds().size.height * 0.9;
        let modifiers = key.modifiers;
        if modifiers.alt || modifiers.platform && !modifiers.secondary(cx) {
            return;
        }
        match (modifiers.secondary(cx), key.key.as_str()) {
            (false, "up") => self.list.scroll_by(-ROW),
            (false, "down") => self.list.scroll_by(ROW),
            (false, "pageup") => self.list.scroll_by(-page),
            (false, "pagedown") => self.list.scroll_by(page),
            (false, "space") => self
                .list
                .scroll_by(if modifiers.shift { -page } else { page }),
            (_, "home") => self.list.scroll_to(ListOffset::default()),
            (_, "end") => self.list.scroll_to_end(),
            (true, "a") => self.select_all(cx),
            (true, "c") => self.copy(cx),
            (false, "escape") if self.selection.is_some() => {
                self.selection = None;
                self.everything = false;
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn link_at(&self, at: Point<Pixels>) -> Option<String> {
        let (position, link) = self.geometry.borrow().link(at)?;
        let document = self.document.as_ref()?;
        let inline = document.rows.get(position.row)?.kind.cell(position.cell)?;
        let link = inline.links.get(usize::from(link))?;
        Some(link.to_string())
    }

    fn press(&mut self, event: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        w.prevent_default();
        let Some(position) = self.geometry.borrow().position(event.position) else {
            return;
        };
        self.everything = false;
        self.selection = match event.click_count {
            1 => match self.selection {
                Some((anchor, _)) if event.modifiers.shift => Some((anchor, position)),
                _ => Some((position, position)),
            },
            count => self.around(position, count == 2),
        };
        self.pressed = Some(Press {
            at: event.position,
            link: self.link_at(event.position),
            dragged: event.click_count > 1,
        });
        cx.notify();
    }

    /// Select the word at a position, or everything in its block.
    fn around(&self, at: Position, word: bool) -> Option<(Position, Position)> {
        use unicode_segmentation::UnicodeSegmentation;
        let kind = &self.document.as_ref()?.rows.get(at.row)?.kind;
        let text = kind.text(at.cell)?;
        let range = if word {
            text.split_word_bound_indices()
                .map(|(start, word)| start..start + word.len())
                .find(|range| at.offset < range.end)?
        } else {
            0..text.len()
        };
        let position = |offset| Position { offset, ..at };
        Some((position(range.start), position(range.end)))
    }

    fn drag(&mut self, event: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(press) = self.pressed.as_mut().filter(|_| event.dragging()) else {
            return;
        };
        let distance = event.position - press.at;
        press.dragged |= distance.x.abs() > px(3.) || distance.y.abs() > px(3.);
        if press.dragged {
            self.extend(event.position, w, cx);
        }
    }

    fn motion(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.pressed.is_some() {
            return;
        }
        let hovered = self.link_at(event.position).map(|mut address| {
            // Only its beginning fits anyway.
            address.truncate(address.floor_char_boundary(1024));
            SharedString::from(address)
        });
        if self.hovered != hovered {
            self.hovered = hovered;
            cx.notify();
        }
    }

    fn extend(&mut self, at: Point<Pixels>, w: &mut Window, cx: &mut Context<Self>) {
        let bounds = self.list.viewport_bounds();
        let beyond = if at.y < bounds.top() {
            at.y - bounds.top()
        } else {
            (at.y - bounds.bottom()).max(px(0.))
        };
        if let Some((_, head)) = &mut self.selection
            && let Some(position) = self.geometry.borrow().position(at)
        {
            *head = position;
        }
        // Keep scrolling while the pointer rests outside of the list.
        if beyond != px(0.) {
            self.list.scroll_by(beyond * 0.2);
            cx.on_next_frame(w, move |this, w, cx| {
                if this.pressed.is_some() && w.mouse_position() == at {
                    this.extend(at, w, cx);
                }
            });
        }
        cx.notify();
    }

    fn release(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(press) = self.pressed.take() else {
            return;
        };
        if !press.dragged
            && let Some(link) = press.link
        {
            self.follow(&link, cx);
        }
        cx.notify();
    }

    fn resized(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        if self.width != bounds.size.width {
            self.width = bounds.size.width;
            self.columns.clear();
            cx.notify();
        }
    }

    pub(crate) fn height(&self) -> Option<Pixels> {
        self.height
    }

    pub(crate) fn turn(&mut self, back: bool, cx: &mut Context<Self>) {
        let page = self.list.viewport_bounds().size.height * 0.9;
        self.list.scroll_by(if back { -page } else { page });
        cx.notify();
    }

    /// Report a new height after this frame. While drawing, a notice is lost.
    fn measure(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let last = self.visible.len().checked_sub(1);
        let height = last.and_then(|last| {
            let end = self.list.bounds_for_item(last)?.bottom();
            Some(end - self.list.bounds_for_item(0)?.top())
        });
        if self.height != height {
            self.height = height;
            cx.on_next_frame(w, |_, _, cx| cx.notify());
        }
    }

    /// Repaint when the next picture of a visible animation is due.
    fn animate(&mut self, cx: &Context<Self>) {
        self.alarm = (self.wake.take()).map(|delay| animation::wake(delay, cx));
    }
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = cx.global::<crate::theme::Preferences>().colors().ui();
        self.geometry.borrow_mut().clear();
        self.assets.next_frame();
        self.rendered = 0..0;
        let entity = cx.entity();
        let measured = entity.clone();
        let dragged = self.pressed.is_some().then(|| entity.clone());
        let width = self.width;
        div()
            .id("markdown")
            .role(gpui::Role::Group)
            .aria_label(tr("Preview"))
            .relative()
            .size_full()
            .overflow_hidden()
            .track_focus(&self.focus)
            .font(crate::fonts::Face::Interface.current(cx))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_move(cx.listener(Self::motion))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
            .child(
                canvas(
                    move |bounds, w, _| {
                        if bounds.size.width != width {
                            w.on_next_frame(move |_, cx| {
                                measured.update(cx, |this, cx| this.resized(bounds, cx));
                            });
                        }
                    },
                    // A selection follows the pointer outside of the pane.
                    move |_, (), w, _| {
                        if let Some(entity) = dragged {
                            w.on_mouse_event(move |event: &MouseMoveEvent, phase, w, cx| {
                                if phase == DispatchPhase::Capture {
                                    entity.update(cx, |this, cx| this.drag(event, w, cx));
                                }
                            });
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .when(self.document.is_none(), |d| {
                d.child(super::note(ui, tr("Loading…")))
            })
            .when(
                self.document.as_ref().is_some_and(|d| d.rows.is_empty()),
                |d| {
                    d.child(super::note(
                        ui,
                        if self.failed {
                            tr("The renderer stopped unexpectedly.")
                        } else {
                            tr("This file is empty.")
                        },
                    ))
                },
            )
            .when(width > px(0.) && !self.visible.is_empty(), |d| {
                d.child(list(self.list.clone(), cx.processor(Self::row)).size_full())
                    .children(crate::scrollbar::vertical(&self.list, cx))
            })
            // After the list has asked for what it shows.
            .child(
                canvas(
                    move |_, w, cx| {
                        entity.update(cx, |this, cx| {
                            this.draw(cx);
                            this.animate(cx);
                            this.measure(w, cx);
                        });
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .size_0(),
            )
            .children(self.hovered.clone().map(|address| {
                div()
                    .absolute()
                    .left_0()
                    .bottom_0()
                    .max_w_full()
                    .px_2()
                    .py(px(2.))
                    .rounded_tr_md()
                    .border_t_1()
                    .border_r_1()
                    .border_color(rgb(ui.border))
                    .bg(rgb(ui.popup))
                    .text_color(rgb(ui.muted))
                    .truncate()
                    .child(address)
            }))
    }
}

impl Views {
    /// Decide from the name alone, so the choice survives loading the file.
    pub(super) fn markdown_file(&self) -> bool {
        self.kind == Kind::Editor && self.file.as_deref().is_some_and(is_markdown)
    }

    pub(super) fn markdown_text(&self, cx: &App) -> Option<(&Entity<Draft>, Arc<Source>)> {
        let Some(super::Load::Ready(super::Page::Editor(edit))) = self.page.as_ref() else {
            return None;
        };
        let text = edit.whole_text()?;
        let small = text.0.read(cx).file().byte_len() <= LIMIT;
        (small && (self.markdown_file() || self.plain_readme(text.0, cx))).then_some(text)
    }

    /// A README without an extension, once its language is Markdown.
    fn plain_readme(&self, code: &Entity<Draft>, cx: &App) -> bool {
        self.file
            .as_deref()
            .and_then(Path::to_str)
            .is_some_and(|path| {
                Path::new(path)
                    .file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case("readme"))
            })
            && code.read(cx).code_language().1 == "Markdown"
    }

    /// Create the preview when it is about to show and drop it otherwise.
    pub(super) fn sync_markdown(&mut self, cx: &mut Context<Self>) {
        let code = self
            .markdown_text(cx)
            .filter(|_| self.show_preview)
            .map(|(code, source)| (code.clone(), source));
        let Some((code, source)) = code else {
            return self.close_markdown(cx);
        };
        if let Some(preview) = &self.markdown {
            return preview.update(cx, |preview, cx| preview.sync(&code, source, cx));
        }
        let Some(path) = self.file.clone() else {
            return;
        };
        let focus = self.editor_focus.clone();
        let root = self.documents.root.clone();
        let start = self.viewport.markdown;
        let draft = code.read(cx);
        let text = (draft.file().clone(), draft.revision());
        let preview = cx.new(|cx| Preview::new(focus, &path, root, text, source, start, cx));
        cx.subscribe(&preview, Self::markdown_event).detach();
        self.markdown = Some(preview);
    }

    /// Whether the visible preview has pictures, which can change on their own.
    pub(super) fn previews_pictures(&self, cx: &App) -> bool {
        let preview = self.markdown.as_ref();
        preview.is_some_and(|preview| !preview.read(cx).assets.pictures().is_empty())
    }

    /// Release all drawings, but remember the place.
    pub(super) fn close_markdown(&mut self, cx: &App) {
        if let Some(preview) = self.markdown.take() {
            self.viewport.markdown = preview.read(cx).place();
        }
    }

    pub(super) fn markdown_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.modifiers != gpui::Modifiers::secondary_key(cx) {
            return;
        }
        match event.keystroke.key.as_str() {
            "s" => self.save(w, cx),
            "f" => self.find_in_code(w, cx),
            "z" => {
                let Some((code, _)) = self.markdown_text(cx) else {
                    return;
                };
                let code = code.clone();
                code.update(cx, |code, cx| code.edit(TextEdit::Undo, w, cx));
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Change the source like an edit in the code, with its own step to undo.
    fn check_task(
        &self,
        preview: &Entity<Preview>,
        row: usize,
        place: parse::Place,
        cx: &mut Context<Self>,
    ) {
        let Some((code, source)) = self.markdown_text(cx) else {
            return;
        };
        let code = code.clone();
        preview.update(cx, |preview, cx| {
            // The file can have changed after this page was drawn.
            preview.sync(&code, source, cx);
            let Some(done) = preview.task(row, place) else {
                return;
            };
            if code.update(cx, |code, cx| code.check_task(place.0, cx)) {
                *done ^= true;
                let code = code.read(cx);
                preview.source.1 = code.revision();
                preview.text = code.file().clone();
            }
        });
    }

    fn markdown_event(&mut self, preview: Entity<Preview>, event: &Event, cx: &mut Context<Self>) {
        self.nav.file_error = None;
        match event {
            Event::Open(path, line) => {
                let root = Some(self.documents.root.clone())
                    .filter(|root| path.starts_with(root))
                    .or_else(|| path.parent().map(Path::to_owned));
                if let Some(root) = root {
                    self.open_location(root, path.clone(), *line, 0, cx);
                }
            }
            Event::Folder(path) => cx.emit(super::ShowInFiles(path.clone())),
            Event::Failed(error) => self.nav.file_error = Some(error.clone()),
            Event::Task(row, place) => self.check_task(&preview, *row, *place, cx),
        }
        cx.notify();
    }
}

fn shown(document: &Document, open: &[bool]) -> Vec<usize> {
    (0..document.rows.len())
        .filter(|row| document.rows[*row].details.iter().all(|id| open[*id]))
        .collect()
}

fn selected_text(document: &Document, visible: &[usize], selection: &Range<Position>) -> String {
    let mut result = String::new();
    let mut previous: Option<&parse::Row> = None;
    for index in visible {
        let row = &document.rows[*index];
        if *index < selection.start.row || *index > selection.end.row {
            continue;
        }
        let mut parts = Vec::new();
        for (cell, range) in row.kind.cells() {
            let at = |offset| Position {
                row: *index,
                cell,
                offset,
            };
            let start = if selection.start > at(range.start) {
                if selection.start.cell != cell || selection.start.row != *index {
                    continue;
                }
                selection.start.offset
            } else {
                range.start
            };
            let end = if selection.end < at(range.end) {
                if selection.end.cell != cell || selection.end.row != *index {
                    continue;
                }
                selection.end.offset
            } else {
                range.end
            };
            if start <= end {
                parts.push(row.kind.copy(cell, start..end));
            }
        }
        let text = if parts.is_empty() {
            match &row.kind {
                Block::Math(source) if selection.start.row < *index => format!("$$\n{source}\n$$"),
                Block::Diagram(source) if selection.start.row < *index => {
                    format!("```mermaid\n{}\n```", source.trim_end())
                }
                _ => continue,
            }
        } else {
            parts.join("\t")
        };
        if let Some(previous) = previous {
            // Rows of one table or code block and tight items stay together.
            result.push_str(if row.gap < 0.5 || previous.kind.same_block(&row.kind) {
                "\n"
            } else {
                "\n\n"
            });
        }
        previous = Some(row);
        result.push_str(&text);
    }
    result
}

/// The file that a `file://` address names. Nothing may contact the computer of
/// a network drive, unless the document is on that drive, too.
fn addressed(
    target: &str,
    folder: &Path,
    same_computer: impl Fn(&Path, &Path) -> bool,
) -> Option<(PathBuf, Option<usize>)> {
    use crate::worker::{Side, file_address};
    let (path, line, column) = file_address(target, Side::Local)?;
    let path = PathBuf::from(path.into_owned());
    let line = ((line, column) != (1, 0)).then_some(line);
    same_computer(&path, folder).then_some((path, line))
}

/// What a link to a file or folder opens. Everything stays inside GladTerm.
fn local(file: PathBuf, line: Option<usize>) -> std::io::Result<Event> {
    let path = std::fs::canonicalize(&file)?;
    Ok(if !path.is_dir() {
        // Keep the name that the document uses for a linked file.
        Event::Open(file, line)
    } else if path.join("README.md").is_file() {
        Event::Open(file.join("README.md"), None)
    } else {
        Event::Folder(file)
    })
}

/// Percent-encoded addresses may contain any UTF-8 name.
fn decode(address: &str) -> String {
    let mut bytes = Vec::with_capacity(address.len());
    let source = address.as_bytes();
    let mut at = 0;
    while at < source.len() {
        let pair = source.get(at + 1..at + 3);
        let value = pair
            .filter(|_| source[at] == b'%')
            .and_then(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
            .filter(|value| *value != 0);
        bytes.push(value.unwrap_or(source[at]));
        at += if value.is_some() { 3 } else { 1 };
    }
    String::from_utf8(bytes).unwrap_or_else(|_| address.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_with_pictures_of_the_web_makes_no_request() {
        use assets::{Key, draw};
        use parse::Atom;

        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        let site = format!("http://{}", server.local_addr().unwrap());
        let dir = tempfile::tempdir().unwrap();
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"
            width="9" height="9"><style>@import url({site}/a.css); @font-face {{ font-family: W;
            src: url({site}/a.ttf) }}</style><rect width="9" height="9" fill="red"/>
            <image href="{site}/a.png" width="9" height="9"/><use xlink:href="{site}/a.svg#a"/>
            <text y="8" font-family="W">a</text></svg>"##
        );
        std::fs::write(dir.path().join("local.svg"), svg).unwrap();
        let text = format!(
            r#"![a]({site}/1.png) ![local](local.svg) ![b][b] [![c]({site}/3.png)](local.svg)

<img src="{site}/4.png" width="40">
<picture><source media="(prefers-color-scheme: dark)" srcset="{site}/5.png">
<img src="local.svg"></picture>

| ![d]({site}/6.png) |
|---|
| <img src="{site}/7.png"> |

```mermaid
flowchart LR
    A@{{ img: "{site}/8.png", label: "a" }} --> B["<img src='{site}/9.png'>"]
```

[b]: {site}/2.png "B"
"#
        );
        let document = parse::parse(&text, &|| true).unwrap();
        let (mut local, mut remote, mut diagrams) = (0, 0, 0);
        let mut look = |inline: &parse::Inline| {
            for atom in &inline.atoms {
                let Atom::Picture(picture) = atom else {
                    remote += usize::from(*atom == Atom::Remote);
                    continue;
                };
                assert_eq!((&*picture.path, &picture.dark), ("local.svg", &None));
                let key = Key::Picture {
                    path: dir.path().join(&picture.path),
                    width: None,
                    limit: 100_000,
                    scale: 1000,
                };
                assert!(draw(&key).is_ok());
                local += 1;
            }
        };
        for row in &document.rows {
            match &row.kind {
                Block::Paragraph(inline, _) => look(inline),
                Block::Table(table, row) => table.rows[*row].iter().for_each(&mut look),
                Block::Diagram(source) => {
                    // An error is fine, a request is not.
                    let _ = draw(&Key::Diagram {
                        source: source.clone(),
                        dark: false,
                        scale: 1000,
                    });
                    diagrams += 1;
                }
                _ => {}
            }
        }
        assert_eq!((local, remote, diagrams), (1, 7, 1));
        let silent = server.accept().unwrap_err();
        assert_eq!(silent.kind(), std::io::ErrorKind::WouldBlock);
    }

    #[test]
    fn a_file_address_contacts_no_network_drive() {
        let (drive, folder) = match cfg!(windows) {
            true => ("Z:", Path::new("C:/docs")),
            false => ("", Path::new("/docs")),
        };
        let address = format!("file:///{drive}/a%20b.md:3").replace("////", "///");
        let opened = |same| addressed(&address, folder, |_, _| same);
        let path = PathBuf::from(format!("{drive}/a b.md"));
        assert_eq!(opened(true), Some((path, Some(3))));
        assert_eq!(opened(false), None);
    }

    #[test]
    fn a_link_opens_files_and_folders_inside_gladterm() {
        let dir = tempfile::tempdir().unwrap();
        let folder = |name: &str| {
            let path = dir.path().join(name);
            std::fs::create_dir(&path).unwrap();
            path
        };
        let (docs, tool) = (folder("docs"), folder("Tool.app"));
        let readme = docs.join("README.md");
        std::fs::write(&readme, "# Docs").unwrap();
        let opened = |path: &Path| local(path.to_owned(), Some(3)).unwrap();
        assert!(matches!(opened(&readme), Event::Open(path, Some(3)) if path == readme));
        assert!(matches!(opened(&docs), Event::Open(path, None) if path == readme));
        // On macOS a program is a folder.
        assert!(matches!(opened(&tool), Event::Folder(path) if path == tool));
        assert!(local(dir.path().join("missing"), None).is_err());
    }
}
