//! What a chosen file of the host shows. The text is in a widget that knows no
//! path. Only [`save`](super::save) can change the file.
use super::{
    HostView, open,
    save::{Edit, hash},
};
use crate::{
    chat_view::{Draft, Found, TextEdit},
    i18n::{shortcut, tr},
    platform::shortcuts::match_step,
    project_search::pattern,
    speech::Spoken,
    tabs::{Route, path_end},
    theme::UiColors,
    views::{
        browser::{tool, tool_icon},
        data::{self, Encoding},
        edit::encoding::choice,
        image::{self, Picture, Viewport},
        note, notice, strip,
    },
    wire::host::{HostPath, Root, Start},
};
use crop::Rope;
use futures_channel::mpsc::UnboundedSender;
use futures_util::{
    future::select,
    lock::{Mutex, MutexGuard},
};
use gladterm_control::files::{MOST, START, TEXT, Version};
use gpui::{
    Context, Div, Entity, FocusHandle, KeyDownEvent, Modifiers, ScrollHandle, Stateful,
    Subscription, Task, Window, div, prelude::*, px, relative, rgb,
};
use std::io;

/// The open list of encodings, and the row that Return takes.
pub(super) struct Encodings {
    cursor: usize,
    scroll: ScrollHandle,
}

/// The bytes say whether there is a byte order mark, so it is no choice.
fn encodings() -> impl Iterator<Item = Encoding> {
    let plain = |encoding: &Encoding| encoding.without_bom() == *encoding;
    Encoding::ALL.iter().copied().filter(plain)
}

/// The next row, from the last one to the first and back.
fn moved(cursor: usize, up: bool) -> usize {
    let count = encodings().count();
    (cursor + if up { count - 1 } else { 1 }) % count
}

/// What has arrived of a file.
pub(super) struct Got {
    pub start: Start,
    /// The choice of the user that `text` follows, if it can.
    chosen: Option<Encoding>,
    /// Missing if this is no text.
    pub text: Option<(Encoding, Rope)>,
    picture: Option<Picture>,
    /// Missing if this is not all of the file, or if the user cannot save it. It is
    /// about the bytes, whether they are a text or not.
    pub version: Option<Version>,
    /// Whether saving this text again gives the same bytes.
    exact: bool,
}

pub(super) enum Step {
    Percent(u64),
    /// The start, while the rest is on its way.
    Start(Got),
    Done(io::Result<Got>),
}

impl Step {
    pub fn follows(&self, chosen: Option<Encoding>) -> bool {
        match self {
            Self::Start(got) | Self::Done(Ok(got)) => got.chosen == chosen,
            _ => true,
        }
    }

    /// Decode a long text off the window thread.
    pub fn follow(self, chosen: Option<Encoding>) -> Self {
        match self {
            Self::Start(got) => Self::Start(got.follow(chosen)),
            Self::Done(done) => Self::Done(done.map(|got| got.follow(chosen))),
            step => step,
        }
    }
}

fn decode(bytes: &[u8], partial: bool, encoding: Option<Encoding>) -> Option<(Encoding, String)> {
    let chosen = encoding.and_then(|encoding| data::text_in(encoding, bytes, partial));
    chosen.or_else(|| Encoding::detect(bytes, partial))
}

fn text_of(start: &Start, chosen: Option<Encoding>) -> Option<(Encoding, Rope)> {
    let (encoding, text) = decode(&start.bytes, start.partial, chosen)?;
    Some((encoding, Rope::from(text)))
}

fn exact(text: Option<&(Encoding, Rope)>, bytes: &[u8]) -> bool {
    text.is_some_and(|(encoding, text)| {
        let again = encoding.encode(&text.to_string());
        again.is_some_and(|again| again == bytes)
    })
}

impl Got {
    fn new(start: Start, chosen: Option<Encoding>) -> Self {
        let text = text_of(&start, chosen);
        let drawing = text.as_ref().map(|(_, text)| text);
        let drawing = drawing.filter(|text| !start.partial && image::holds_svg(text));
        let picture = drawing.map(image::from_svg);
        let id = start.id.filter(|_| !start.partial);
        Self {
            version: id.map(|id| Version {
                id,
                sha256: hash(&start.bytes),
            }),
            exact: id.is_some() && exact(text.as_ref(), &start.bytes),
            start,
            chosen,
            text,
            picture,
        }
    }

    fn follow(mut self, chosen: Option<Encoding>) -> Self {
        // A picture of pixels comes without its bytes.
        if !self.start.bytes.is_empty() {
            return Self::new(self.start, chosen);
        }
        self.chosen = chosen;
        self
    }

    fn picture(size: u64, picture: Picture) -> Self {
        Self {
            start: Start {
                size,
                id: None,
                bytes: Vec::new(),
                partial: false,
                saves: true,
            },
            chosen: None,
            text: None,
            picture: Some(picture),
            version: None,
            exact: false,
        }
    }
}

/// Wait until fewer than two large files are on their way. A host that hangs
/// loses its place because every read has a time limit.
async fn turn() -> MutexGuard<'static, ()> {
    static PLACES: [Mutex<()>; 2] = [const { Mutex::new(()) }; 2];
    let [one, two] = &PLACES;
    select(one.lock(), two.lock()).await.factor_first().0
}

async fn in_turn<T>(work: impl Future<Output = io::Result<T>>) -> io::Result<T> {
    let _turn = turn().await;
    work.await
}

pub(super) async fn fetch(
    route: Route,
    root: Root,
    path: HostPath,
    check: bool,
    settled: bool,
    encoding: Option<Encoding>,
    steps: UnboundedSender<Step>,
) {
    let all = async {
        let is_text =
            |part: &[u8]| !image::is_raster(part) && decode(part, true, encoding).is_some();
        // No helper waits on the host while this waits for its turn.
        let mut files = open(&route, &root).await?;
        if check {
            // The bytes decide, also if their encoding cannot be seen any more.
            let all = files.read(&path, TEXT, settled, |_| true, |_| ());
            return Ok(Got::new(all.await?, encoding));
        }
        let start = files.read(&path, START, settled, is_text, |_| ()).await?;
        drop(files);
        let size = start.size;
        let progress = |percent| {
            let _ = steps.unbounded_send(Step::Percent(percent));
        };
        if image::is_raster(&start.bytes) {
            if size > MOST as u64 {
                return Ok(Got::picture(size, Picture::too_large()));
            }
            if !start.partial {
                return Ok(Got::picture(size, image::from_bytes(&start.bytes)));
            }
            let all = in_turn(async {
                let mut files = open(&route, &root).await?;
                files.read(&path, MOST, settled, |_| true, progress).await
            });
            let all = all.await?;
            return Ok(Got::picture(all.size, image::from_bytes(&all.bytes)));
        }
        let got = Got::new(start, encoding);
        if got.text.is_none() || !got.start.partial || got.start.size > TEXT as u64 {
            return Ok(got);
        }
        // A drawing is not shown as text first.
        let drawing = matches!(&got.text, Some((_, text)) if image::holds_svg(text));
        if !drawing {
            let _ = steps.unbounded_send(Step::Start(got));
        }
        let all = in_turn(async {
            let mut files = open(&route, &root).await?;
            // Again from its start, so that all of it is from one moment.
            files.read(&path, TEXT, settled, |_| true, progress).await
        });
        let all = all.await?;
        // Another file can have taken its place since the first look.
        if image::is_raster(&all.bytes) && !all.partial {
            return Ok(Got::picture(all.size, image::from_bytes(&all.bytes)));
        }
        Ok(Got::new(all, encoding))
    };
    let all = all.await;
    let _ = steps.unbounded_send(Step::Done(all));
}

pub(super) struct Shown {
    pub path: HostPath,
    pub size: u64,
    /// What the host has, as far as this window knows.
    pub bytes: Vec<u8>,
    partial: bool,
    pub text: Option<(Encoding, Entity<Draft>)>,
    pub version: Option<Version>,
    /// Missing if the text is only for reading.
    pub edit: Option<Edit>,
    /// The encoding that the user chose for this file, until F5.
    pub chosen: Option<Encoding>,
    /// Reads these bytes in another encoding. It ends with what it is about.
    pub choosing: Option<Task<()>>,
    /// Whether the host is new enough to save files.
    pub saves: bool,
    picture: Option<Picture>,
    /// Draws the picture again after another choice.
    drawing: Option<Task<()>>,
    /// Whether the picture is on screen and not its source.
    pictured: bool,
}

pub(super) struct Find {
    input: Entity<Draft>,
    failed: bool,
    /// Marks the matches while the user types.
    _typing: Subscription,
}

impl Shown {
    pub fn is_partial(&self) -> bool {
        self.partial && self.text.is_some()
    }

    /// Its picture leaves the graphics card.
    pub fn release(&self, cx: &mut gpui::App) {
        if let Some(image) = self.picture.as_ref().and_then(Picture::still) {
            cx.drop_image(image, None);
        }
    }

    /// Text on screen that has at least one character or can get some.
    pub fn code(&self) -> Option<&Entity<Draft>> {
        let (_, code) = self.text.as_ref()?;
        let empty = self.bytes.is_empty() && self.edit.is_none();
        (!empty && !self.pictured).then_some(code)
    }

    pub fn show_source(&mut self) {
        self.pictured = false;
    }

    /// Whether this looks like the same version.
    pub fn begins_with(&self, got: &Got) -> bool {
        self.size == got.start.size && self.bytes.starts_with(&got.start.bytes)
    }
}

impl HostView {
    pub(super) fn code(&self) -> Option<&Entity<Draft>> {
        self.file.as_ref()?.code()
    }

    /// What the user chose for a file. Only the one on screen can have a choice.
    pub(super) fn chosen(&self, path: &HostPath) -> Option<Encoding> {
        self.file.as_ref().filter(|file| file.path == *path)?.chosen
    }

    /// The same file stays where it was.
    pub(super) fn show(&mut self, path: HostPath, got: Got, cx: &mut Context<Self>) {
        let chosen = self.chosen(&path);
        let old = self.file.take();
        if let Some(old) = &old {
            old.release(cx);
        }
        let old = old.filter(|file| file.path == path);
        if old.is_none() {
            self.file_error = None; // It told about the file that leaves.
            self.viewport = Viewport::default();
            self.drop_find(cx);
            self.encodings = None;
        }
        let as_text = |file: &Shown| file.picture.is_some() && !file.pictured;
        let source = got.text.is_some() && old.as_ref().is_some_and(as_text);
        let pictured = got.picture.is_some() && !source;
        let old = old.and_then(|file| file.text);
        let text = got.text.map(|(encoding, text)| {
            let code = match old {
                Some((_, code)) => {
                    code.update(cx, |code, cx| code.show_version(text, cx));
                    code
                }
                None => {
                    let (name, focus) = (path.name().to_owned(), self.text_focus.clone());
                    cx.new(|cx| Draft::code(text, name, focus, cx).fixed())
                }
            };
            (encoding, code)
        });
        let code = text.as_ref().map(|(_, code)| code);
        let code = code.filter(|_| got.version.is_some() && got.exact && got.picture.is_none());
        let edit = code.map(|code| Edit::new(code, cx));
        if let (Some(chosen), Some((now, _))) = (chosen, &text)
            && now.without_bom() != chosen
        {
            self.file_error = Some(data::decode_error(chosen).to_string());
        }
        self.file = Some(Shown {
            path,
            size: got.start.size,
            bytes: got.start.bytes,
            partial: got.start.partial,
            text,
            version: got.version,
            edit,
            chosen,
            choosing: None,
            saves: got.start.saves,
            picture: got.picture,
            drawing: None,
            pictured,
        });
        self.mark_found(cx);
        cx.notify();
    }

    /// A drawing follows the encoding of its source.
    fn draw_again(&mut self, text: Rope, cx: &mut Context<Self>) {
        let Some(file) = self.file.as_mut().filter(|file| file.picture.is_some()) else {
            return;
        };
        let drawn = cx.background_spawn(async move { image::from_svg(&text) });
        file.drawing = Some(cx.spawn(async move |this, cx| {
            let picture = drawn.await;
            let _ = this.update(cx, |view, cx| {
                if let Some(file) = &mut view.file {
                    file.release(cx);
                    file.picture = Some(picture);
                    cx.notify();
                }
            });
        }));
    }

    fn open_encodings(&mut self, now: Encoding) {
        let cursor = encodings().position(|encoding| encoding == now.without_bom());
        let scroll = ScrollHandle::new();
        let cursor = cursor.unwrap_or(0);
        scroll.scroll_to_item(cursor);
        self.encodings = Some(Encodings { cursor, scroll });
    }

    /// The open list takes its keys before the text, the tree and the button.
    pub(super) fn encoding_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let find = self.find.as_ref();
        if self.code().is_none()
            || e.keystroke.modifiers != Modifiers::default()
            || e.prefer_character_input
            || find.is_some_and(|find| find.input.read(cx).canceling_composition())
        {
            return;
        }
        let Some(list) = &mut self.encodings else {
            return;
        };
        let key = e.keystroke.key.as_str();
        match key {
            "up" | "down" => {
                list.cursor = moved(list.cursor, key == "up");
                list.scroll.scroll_to_item(list.cursor);
            }
            // The key that opened the list can still be down.
            "enter" if e.is_held => {}
            "enter" => {
                if let Some(encoding) = encodings().nth(list.cursor) {
                    self.choose_encoding(encoding, cx);
                    w.focus(&self.text_focus, cx);
                }
            }
            "escape" => self.encodings = None,
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn choose_encoding(&mut self, encoding: Encoding, cx: &mut Context<Self>) {
        self.encodings = None;
        self.file_error = None;
        cx.notify();
        // The bytes give another text, without the edits.
        if self.protected(cx) {
            self.file_error = Some(super::save::first());
            return;
        }
        let Some(file) = &mut self.file else {
            return;
        };
        let (bytes, partial) = (file.bytes.clone(), file.partial);
        let work = cx.background_spawn(async move {
            let (encoding, text) = data::text_in(encoding, &bytes, partial)?;
            let text = (encoding, Rope::from(text));
            let exact = exact(Some(&text), &bytes);
            Some((text, exact))
        });
        // The rest of the file follows the choice if it comes first.
        let before = file.chosen.replace(encoding.without_bom());
        file.choosing = Some(cx.spawn(async move |this, cx| {
            let found = work.await;
            let _ = this.update(cx, |view, cx| view.chose(encoding, found, before, cx));
        }));
    }

    fn chose(
        &mut self,
        encoding: Encoding,
        found: Option<((Encoding, Rope), bool)>,
        before: Option<Encoding>,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        let protected = self.protected(cx);
        let Some(file) = &mut self.file else {
            return;
        };
        file.choosing = None;
        let Some((now, code)) = &mut file.text else {
            return;
        };
        match found {
            Some(_) if protected => {
                file.chosen = before;
                self.file_error = Some(super::save::first());
            }
            Some(((encoding, text), exact)) => {
                *now = encoding;
                code.update(cx, |code, cx| code.show_version(text.clone(), cx));
                let editable = exact && file.version.is_some() && file.picture.is_none();
                file.edit = editable.then(|| Edit::new(code, cx));
                self.draw_again(text, cx);
            }
            None => {
                file.chosen = before;
                self.file_error = Some(data::decode_error(encoding).to_string());
            }
        }
    }

    pub(super) fn mark_found(&self, cx: &mut Context<Self>) {
        let Some(code) = self.code() else {
            return;
        };
        let pattern = match (&self.find, &self.search) {
            (Some(find), _) => pattern(find.input.read(cx).text(), true, false, false).ok(),
            (None, Some(search)) => search.pattern.clone(),
            (None, None) => None,
        };
        let pattern = pattern.filter(|pattern| !pattern.as_str().is_empty());
        let found = pattern.map(|pattern| Found {
            pattern,
            scope: None,
            revision: 0,
        });
        code.clone()
            .update(cx, |code, cx| code.show_found(found, cx));
    }

    fn open_find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(code) = self.code() else {
            return;
        };
        let selected = code.read(cx).find_selection();
        let find = self.find.take().unwrap_or_else(|| {
            let input = cx.new(|cx| Draft::pane_field("Find", cx).localized());
            let typing = cx.observe(&input, |view, _, cx| {
                if let Some(find) = &mut view.find {
                    find.failed = false;
                }
                view.mark_found(cx);
                cx.notify();
            });
            Find {
                input,
                failed: false,
                _typing: typing,
            }
        });
        w.focus(&find.input.read(cx).focus.clone(), cx);
        find.input.update(cx, |field, cx| {
            if let Some(selected) = selected {
                field.set_text(selected, cx);
            }
            field.edit(TextEdit::SelectAll, w, cx);
        });
        self.find = Some(find);
        self.mark_found(cx);
        cx.notify();
    }

    pub(super) fn drop_find(&mut self, cx: &gpui::App) {
        self.old_field = self.query_focus(cx);
        self.find = None;
    }

    fn close_find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.find = None;
        self.mark_found(cx);
        w.focus(&self.text_focus, cx);
        cx.notify();
    }

    fn step_find(&mut self, back: bool, w: &mut Window, cx: &mut Context<Self>) {
        let (Some(code), Some(find)) = (self.code().cloned(), &mut self.find) else {
            return;
        };
        let query = find.input.read(cx).text().to_owned();
        let found = code.update(cx, |code, cx| code.find_text(&query, back, w, cx));
        find.failed = !found && !query.is_empty();
        cx.notify();
    }

    fn query_focus(&self, cx: &gpui::App) -> Option<FocusHandle> {
        Some(self.find.as_ref()?.input.read(cx).focus.clone())
    }

    /// Keys that work in the text and in its Find bar. Returns whether one of
    /// them has the keyboard, and whether this key was used.
    pub(super) fn text_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> (bool, bool) {
        if self.code().is_none() {
            return (false, false);
        }
        let query = self.query_focus(cx).is_some_and(|f| f.is_focused(w));
        let inside = query || self.text_focus.is_focused(w);
        if let Some(find) = &self.find
            && find.input.read(cx).canceling_composition()
        {
            return (inside, false);
        }
        let mods = e.keystroke.modifiers;
        match e.keystroke.key.as_str() {
            _ if crate::context_menu::matches_shortcut(e, "Ctrl+F") => self.open_find(w, cx),
            _ if let Some(back) = match_step(&e.keystroke) => {
                if self.find.is_none() {
                    self.open_find(w, cx);
                }
                self.step_find(back, w, cx);
            }
            "enter" if query && (mods == Modifiers::default() || mods == Modifiers::shift()) => {
                self.step_find(mods.shift, w, cx);
            }
            "escape"
                if inside
                    && self.find.is_some()
                    && self.reading.is_none()
                    && mods == Modifiers::default() =>
            {
                self.close_find(w, cx);
            }
            _ => return (inside, false),
        }
        (inside, true)
    }

    fn find_bar(&self, find: &Find, ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        let step = |label, icon, key: &'static str, back| {
            tool_icon(label, icon, ui)
                .tooltip(crate::views::tip(format!(
                    "{}    {}",
                    tr(label),
                    shortcut(key)
                )))
                .on_click(cx.listener(move |view, _, w, cx| view.step_find(back, w, cx)))
        };
        let up = crate::icon!("arrow-up", 15.);
        let down = crate::icon!("arrow-down", 15.);
        let close = tool("Close", crate::icon!("x", 15.), ui);
        let bar = strip(ui, cx)
            .min_h(px(40.))
            .py_1()
            .child(div().min_w(px(70.)).flex_1().child(find.input.clone()))
            .child(step("Find previous", up, "Shift+Enter", true))
            .child(step("Find next", down, "Enter", false))
            .child(close.on_click(cx.listener(|view, _, w, cx| view.close_find(w, cx))));
        let partial = self.file.as_ref().is_some_and(Shown::is_partial);
        let failed = find.failed.then(|| {
            tr(if partial {
                "Not in the part that is shown. The file is longer."
            } else {
                "No matches. Try a shorter search."
            })
        });
        // The preview has a button with the same name.
        div()
            .id("host-find")
            .flex_none()
            .child(bar)
            .children(failed.map(|text| notice(ui, text)))
    }

    fn encoding_list(
        &self,
        list: &Encodings,
        now: Encoding,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let scroll = &list.scroll;
        let rows = encodings().enumerate().map(|(at, encoding)| {
            let marked = at == list.cursor;
            let row = choice(encoding, now.without_bom() == encoding, marked, cx);
            let row = row.said_when(marked, encoding.label());
            row.on_click(cx.listener(move |view, _, w, cx| {
                view.choose_encoding(encoding, cx);
                w.focus(&view.text_focus, cx);
            }))
        });
        let list = div()
            .id("host-encoding-list")
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(scroll)
            .children(rows)
            .children(crate::scrollbar::vertical(scroll, cx));
        crate::context_menu::popup(cx)
            .id("host-encodings")
            .occlude()
            .absolute()
            .top(px(28.))
            .right_1()
            .max_h(relative(0.75))
            .w(px(224.))
            .max_w_full()
            .on_mouse_down_out(cx.listener(|view, _, _, cx| {
                view.encodings = None;
                cx.notify();
            }))
            .child(list)
    }

    pub(super) fn preview(&self, file: &Shown, ui: UiColors, cx: &Context<Self>) -> Div {
        let size = crate::speech::text(data::byte_size(file.size));
        let mut bar = div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .child(path_end(self.label(&file.path)).flex_1())
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(ui.muted))
                    .child(size),
            );
        if file.picture.is_some() && file.text.is_some() {
            let mode = |label, icon, picture| {
                let selected = file.pictured == picture;
                crate::button::mode(label, icon, 24., selected, cx)
                    .aria_toggled(selected.into())
                    .on_click(cx.listener(move |view, _, _, cx| {
                        if let Some(file) = &mut view.file {
                            file.pictured = picture;
                        }
                        view.encodings = None;
                        cx.notify();
                    }))
            };
            let text = mode("Text", crate::icon!("file-text", 16.), false);
            let image = mode("Image", crate::icon!("image", 16.), true);
            bar = bar.child(crate::button::switch(2., cx).child(text).child(image));
        }
        let mut open = None;
        if let (Some((encoding, _)), Some(_)) = (&file.text, file.code()) {
            let now = *encoding;
            let choose = tool("Change Encoding", div().child(encoding.label()), ui)
                .w_auto()
                .px_1()
                .aria_expanded(self.encodings.is_some());
            let choose = crate::button::opener(
                choose,
                self.encodings.is_some(),
                cx.listener(move |view, _, _, cx| {
                    match view.encodings {
                        Some(_) => view.encodings = None,
                        None => view.open_encodings(now),
                    }
                    cx.notify();
                }),
            );
            let search = crate::icons::search()
                .size(px(15.))
                .text_color(rgb(ui.text));
            let find = tool("Find", div().child(search), ui)
                .on_click(cx.listener(|view, _, w, cx| view.open_find(w, cx)));
            let copy = tool("Copy", crate::icon!("copy", 15.), ui)
                .on_click(cx.listener(|view, _, _, cx| view.copy_text(cx)));
            bar = bar.child(choose).child(find).child(copy);
            open = self
                .encodings
                .as_ref()
                .map(|list| self.encoding_list(list, now, cx));
        }
        let close = tool("Close", crate::icon!("x", 15.), ui);
        let bar = bar.child(close.on_click(cx.listener(|view, _, w, cx| view.leave_file(w, cx))));
        let pane = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(rgb(ui.border))
            .child(bar);
        if let Some(picture) = file.picture.as_ref().filter(|_| file.pictured) {
            let picture = picture.view(&self.viewport, |view: &mut Self| &mut view.viewport, cx);
            return pane.child(picture);
        }
        if file.text.is_none() {
            return pane.child(notice(ui, tr("No preview for files on a host yet.")));
        }
        let pane = pane.children(self.outdated().map(|text| notice(ui, &text)));
        let Some(code) = file.code() else {
            return pane.child(note(ui, tr("This file is empty.")));
        };
        pane.children(self.save_notice(ui, cx))
            .children(self.find.as_ref().map(|find| self.find_bar(find, ui, cx)))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(code.clone()),
            )
            .children(open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_io::{Timer, block_on};
    use std::time::{Duration, Instant};

    #[test]
    fn only_a_text_that_saves_to_the_same_bytes_can_be_edited() {
        let got = |bytes: &[u8], id, partial, chosen| {
            let start = Start {
                size: bytes.len() as u64,
                id,
                bytes: bytes.to_vec(),
                partial,
                saves: true,
            };
            let got = Got::new(start, chosen);
            (got.version.is_some(), got.exact)
        };
        let id = Some([1, 2]);
        let bom = b"\xef\xbb\xbfa\r\nb\rc\n";
        let wide = b"\xff\xfea\0\r\0\n\0";
        let (gbk, _, _) = encoding_rs::GBK.encode("中文编码的文本\n中文编码的文本\n");
        for bytes in [b"", &b"one\r\ntwo"[..], bom, wide, &gbk] {
            assert_eq!(got(bytes, id, false, None), (true, true), "{bytes:?}");
            assert_eq!(got(bytes, id, true, None), (false, false));
            assert_eq!(got(bytes, None, false, None), (false, false));
        }
        assert_eq!(got(b"\x7fELF\0\0\x01", id, false, None), (true, false));
    }

    #[test]
    fn a_choice_during_a_load_decodes_all_of_it_again() {
        let (gbk, _, _) = encoding_rs::GBK.encode("中文");
        let start = |bytes: &[u8]| Start {
            size: bytes.len() as u64,
            id: Some([1, 2]),
            bytes: bytes.to_vec(),
            partial: false,
            saves: true,
        };
        let gbk = Step::Done(Ok(Got::new(start(&gbk), Some(Encoding::ALL[0]))));
        let chosen = Encoding::ALL.iter().find(|e| e.label() == "GBK").copied();
        assert!(chosen.is_some() && !gbk.follows(chosen));
        let gbk = gbk.follow(chosen);
        assert!(gbk.follows(chosen));
        let Step::Done(Ok(got)) = gbk else {
            panic!("another step");
        };
        assert_eq!(got.text.unwrap().1.to_string(), "中文");
        assert!(got.exact && got.version.is_some());
        // This one has no text, and must not be asked for ever.
        let picture = Step::Done(Ok(Got::picture(9, Picture::too_large())));
        assert!(picture.follow(chosen).follows(chosen));
    }

    /// Reading again after a save with an unknown end, also to discard the text.
    #[cfg(unix)]
    #[test]
    fn every_read_after_an_unknown_save_waits_for_its_end() {
        use gladterm_control::files::PART;
        use serde_json::{Value, json};
        use std::io::{BufRead, BufReader, Write};
        let folder = tempfile::tempdir().unwrap();
        let socket = folder.path().join("host");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        // One connection for the start of a longer text, and one for all of it.
        let size = START + 1;
        let host = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for stream in listener.incoming().take(5) {
                let mut stream = stream.unwrap();
                let (mut left, mut lines) = (0, BufReader::new(stream.try_clone().unwrap()));
                let mut line = String::new();
                while lines.read_line(&mut line).is_ok_and(|read| read > 0) {
                    let request: Value = serde_json::from_str(&line).unwrap();
                    line.clear();
                    let (answer, bytes) = match request["op"].as_str().unwrap() {
                        "files" => (json!({"ok":true}), 0),
                        "open" => (json!({"root":"/s", "id":[1, 2], "saves":true}), 0),
                        "read" => {
                            asked.push(request["settled"] == true);
                            left = size.min(request["most"].as_u64().unwrap() as usize);
                            (json!({"size":size, "id":[1, 2]}), 0)
                        }
                        _ => {
                            let bytes = left.min(PART);
                            left -= bytes;
                            (json!({"bytes":bytes, "end":left == 0}), bytes)
                        }
                    };
                    let part = format!("{answer}\n{}", "a".repeat(bytes));
                    // The window leaves as soon as it has the start.
                    if stream.write_all(part.as_bytes()).is_err() {
                        break;
                    }
                }
            }
            asked
        });
        let read = |check, settled| {
            let route = Route::Primary(socket.to_str().unwrap().into());
            let root = Root::example();
            let path = HostPath::default().join("a");
            let (send, mut steps) = futures_channel::mpsc::unbounded();
            block_on(fetch(route, root, path, check, settled, None, send));
            let mut done = None;
            while let Ok(step) = steps.try_recv() {
                if let Step::Done(result) = step {
                    done = Some(result.unwrap().start.bytes.len());
                }
            }
            assert_eq!(done, Some(size));
        };
        read(false, false);
        read(false, true);
        read(true, true);
        assert_eq!(host.join().unwrap(), [false, false, true, true, true]);
    }

    #[test]
    fn the_arrows_go_round_the_encodings() {
        let last = encodings().count() - 1;
        assert!(last > 1);
        assert_eq!([moved(0, false), moved(last, false)], [1, 0]);
        assert_eq!([moved(1, true), moved(0, true)], [0, last]);
    }

    #[test]
    fn a_file_waits_for_a_place_until_another_ends() {
        let pause = |ms| async move {
            Timer::after(Duration::from_millis(ms)).await;
            Ok(Instant::now())
        };
        let (short, long, next) = block_on(async {
            futures_util::join!(
                in_turn(pause(100)),
                in_turn(pause(1000)),
                in_turn(async { Ok(Instant::now()) })
            )
        });
        let next = next.unwrap();
        assert!(short.unwrap() <= next && next < long.unwrap());
    }
}
