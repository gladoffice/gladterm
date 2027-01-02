//! Looks for a text in the files of the folder on screen. The host walks and
//! matches. The results take the place of the tree until the search closes.
use super::{HostView, git::Mode, open, plain, plain_path, save::Stamp};
use crate::{
    chat_view::{Column, Draft, TextEdit},
    i18n::{msg, tr},
    tabs::tip,
    theme::{UiColors, ui_text},
    views::{browser::tool, explorer, strip},
    wire::host::{Found, HostPath},
};
use crop::Rope;
use futures_channel::mpsc;
use futures_util::StreamExt;
use gladterm_control::{
    files::{Cut, MATCHES, Search as Query},
    search::{PREVIEW, Query as Pattern, pattern},
};
use gpui::{
    Context, Div, HighlightStyle, KeyDownEvent, Modifiers, MouseButton, Role, ScrollStrategy,
    Stateful, StyledText, Subscription, Task, UniformListScrollHandle, Window, div, prelude::*, px,
    rgb, uniform_list,
};
use regex::Regex;
use std::{io, ops::Range, time::Duration};

/// Each search starts a program on the host, so wait for a pause in typing.
const PAUSE: Duration = Duration::from_millis(300);

/// Said for every search that ended before the host was done.
const STOPPED: &str = "Search stopped early. Matches can be missing.";

pub(super) struct Search {
    input: gpui::Entity<Draft>,
    /// What the rows are for.
    pub query: Query,
    /// Marks the matches in the text on screen.
    pub pattern: Option<Regex>,
    /// Dropping it closes the connection, which ends the search on the host.
    running: Option<Task<()>>,
    /// The rows are old or not all there, so look again once they are back.
    old: bool,
    rows: Vec<Found>,
    selected: usize,
    status: String,
    scroll: UniformListScrollHandle,
    _typing: Subscription,
}

/// A place in a file whose text is still on its way.
pub(super) struct Jump {
    pub path: HostPath,
    pub line: usize,
    /// Bytes before the place in its line.
    pub column: usize,
    /// What stands there, and the bytes of it before the place.
    pub text: Option<(String, usize)>,
}

/// Without the text of a match, only the number of its line is left.
const MOVED: &str = "The text has changed since the search. This may be another line.";
const MISSING: &str = "Not in the part that is shown. The file is longer.";

/// Lines before and after a place where its text is looked for.
const NEAR: usize = 1000;

/// The nearest line that has the text of a place, and the column there. Where that
/// was the whole line, a line that only contains it is the second choice.
fn nearest(file: &Rope, jump: &Jump) -> Option<(usize, usize)> {
    let (text, before) = jump.text.as_ref()?;
    let look = |whole: bool, line: usize| {
        let index = line.checked_sub(1).filter(|at| *at < file.line_len())?;
        let found = file.line(index).to_string();
        if whole && found.trim_end_matches(['\n', '\r']) != text {
            return None;
        }
        let same = jump.column.checked_sub(*before);
        let same = same.filter(|at| found.get(*at..).is_some_and(|end| end.starts_with(text)));
        Some((line, same.or_else(|| found.find(text))? + before))
    };
    let near = |whole| {
        (0..=NEAR).find_map(|away| {
            look(whole, jump.line + away).or_else(|| look(whole, jump.line.checked_sub(away)?))
        })
    };
    // A longer text can be cut.
    let whole = jump.column == *before && text.len() < before + PREVIEW;
    whole.then(|| near(true)).flatten().or_else(|| near(false))
}

/// A complex pattern takes a while, so call this off the UI thread. Without a
/// pattern for the text if the search is for names.
fn compile(query: &Query) -> Result<Option<Regex>, String> {
    let (case, word) = (query.case_sensitive, query.whole_word);
    let check = if query.names {
        Pattern::names
    } else {
        Pattern::contents
    };
    check(&query.query, case, word, query.regex)?;
    let pattern = (!query.names).then(|| pattern(&query.query, case, word, query.regex));
    pattern.transpose().map_err(|error| error.to_string())
}

/// Like `plain`, and where the match is afterwards.
fn preview(text: &str, matched: Range<usize>) -> (String, Range<usize>) {
    let mut shown = plain(text[..matched.start].trim_start());
    let start = shown.len();
    shown += &plain(&text[matched.clone()]);
    let end = shown.len();
    shown += &plain(&text[matched.end..]);
    (shown, start..end)
}

impl HostView {
    pub(crate) fn open_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.tree.is_none() {
            return;
        }
        if self.search.is_none() {
            self.search = self.kept.take();
            if self.search.as_ref().is_some_and(|search| search.old) {
                self.search_again(cx);
            }
            self.mark_found(cx);
        }
        let search = self.search.get_or_insert_with(|| {
            let input = cx.new(|cx| Draft::pane_field("Search files", cx).localized());
            let typing = cx.observe(&input, |view: &mut Self, _, cx| view.typed(PAUSE, cx));
            Search {
                input,
                query: Query::default(),
                pattern: None,
                running: None,
                old: false,
                rows: Vec::new(),
                selected: 0,
                status: String::new(),
                scroll: Default::default(),
                _typing: typing,
            }
        });
        let input = search.input.clone();
        w.focus(&input.read(cx).focus.clone(), cx);
        input.update(cx, |field, cx| field.edit(TextEdit::SelectAll, w, cx));
        cx.notify();
    }

    pub(super) fn close_search(&mut self, cx: &mut Context<Self>) {
        self.leave_search(cx);
        self.kept = None;
    }

    /// Make room for another list.
    pub(super) fn leave_search(&mut self, cx: &mut Context<Self>) {
        let stopped = self.stop_search();
        if let Some(mut search) = self.search.take() {
            search.old |= stopped;
            self.old_field = Some(search.input.read(cx).focus.clone());
            self.kept = Some(search);
            self.mark_found(cx);
            cx.notify();
        }
    }

    /// The path or the ID of what is selected in the list on screen.
    pub(super) fn chosen_path(&self) -> Option<String> {
        let folder = &self.tree.as_ref()?.root.folder;
        let found = self.search.as_ref().map(|search| {
            let found = search.rows.get(search.selected);
            found.map(|found| &found.path)
        });
        self.git.chosen(folder, found, self.selected.as_ref())
    }

    /// Returns whether one was running.
    pub(super) fn stop_search(&mut self) -> bool {
        let Some(search) = &mut self.search else {
            return false;
        };
        let running = search.running.take().is_some();
        if running {
            search.status = tr(STOPPED).into();
        }
        running
    }

    /// The field also reports a moved caret.
    fn typed(&mut self, pause: Duration, cx: &mut Context<Self>) {
        let Some(search) = &self.search else {
            return;
        };
        let input = search.input.read(cx);
        if !input.composing() && input.text() != search.query.query {
            self.look_for(pause, cx);
        }
    }

    /// Ask the host, instead of what it still looks for.
    fn look_for(&mut self, pause: Duration, cx: &mut Context<Self>) {
        let (Some(search), Some(tree)) = (&mut self.search, &self.tree) else {
            return;
        };
        search.query.query = search.input.read(cx).text().to_owned();
        search.running = None;
        search.old = false;
        search.pattern = None;
        search.rows.clear();
        search.selected = 0;
        search.scroll = Default::default();
        search.status.clear();
        let query = search.query.clone();
        if !query.query.is_empty() {
            search.status = tr("Searching…").into();
            let (route, root) = (self.route.clone(), tree.root.clone());
            search.running = Some(cx.spawn(async move |this, cx| {
                async_io::Timer::after(pause).await;
                let asked = query.clone();
                let compiled = cx.background_spawn(async move { compile(&asked) }).await;
                // A wrong pattern needs no answer of the host.
                let fine = this.update(cx, |view, cx| view.compiled(compiled, cx));
                if !fine.unwrap_or_default() {
                    return;
                }
                let (send, mut pages) = mpsc::unbounded();
                let work = cx.background_spawn(async move {
                    let files = open(&route, &root).await?;
                    let page = |found| _ = send.unbounded_send(found);
                    files.search(query, page).await
                });
                while let Some(found) = pages.next().await {
                    let _ = this.update(cx, |view, cx| view.found(found, cx));
                }
                let ended = work.await;
                let _ = this.update(cx, |view, cx| view.searched(ended, cx));
            }));
        }
        self.mark_found(cx);
        cx.notify();
    }

    /// The same search in the files as they are now.
    pub(super) fn search_again(&mut self, cx: &mut Context<Self>) {
        if let Some(kept) = &mut self.kept {
            kept.old = true;
        }
        if self
            .search
            .as_ref()
            .is_some_and(|search| !search.query.query.is_empty())
        {
            self.look_for(Duration::ZERO, cx);
        }
    }

    /// Returns whether the host can look for it.
    fn compiled(&mut self, result: Result<Option<Regex>, String>, cx: &mut Context<Self>) -> bool {
        let Some(search) = &mut self.search else {
            return false;
        };
        let fine = result.is_ok();
        match result {
            Ok(pattern) => search.pattern = pattern,
            Err(error) => {
                search.status = tr(error.lines().last().unwrap_or_default()).into();
                search.running = None;
            }
        }
        self.mark_found(cx);
        cx.notify();
        fine
    }

    fn found(&mut self, mut found: Vec<Found>, cx: &mut Context<Self>) {
        if let Some(search) = &mut self.search {
            search.rows.append(&mut found);
            cx.notify();
        }
    }

    fn searched(&mut self, ended: io::Result<crate::wire::host::Ended>, cx: &mut Context<Self>) {
        let status = match &ended {
            Err(error) => self.explain(error),
            Ok(ended) => {
                let count = self.search.as_ref().map_or(0, |search| search.rows.len());
                match (ended.cut, ended.skipped) {
                    (Some(Cut::Many), _) => msg(
                        "Showing the first {} matches. Refine your search.",
                        &[&MATCHES],
                    ),
                    (Some(Cut::Time), _) => tr(STOPPED).into(),
                    (None, 0) if count == 0 => tr("No matches").into(),
                    (None, 0) => String::new(),
                    (None, skipped) => msg("{} matches · {} skipped", &[&count, &skipped]),
                }
            }
        };
        self.reached(ended.as_ref().err());
        if let Some(search) = &mut self.search {
            search.running = None;
            search.status = status;
        }
        cx.notify();
    }

    fn toggle(&mut self, option: fn(&mut Query) -> &mut bool, cx: &mut Context<Self>) {
        if let Some(search) = &mut self.search {
            let on = option(&mut search.query);
            *on = !*on;
            self.look_for(Duration::ZERO, cx);
        }
    }

    fn select_match(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(search) = &mut self.search {
            search.selected = at.min(search.rows.len().saturating_sub(1));
            search
                .scroll
                .scroll_to_item(search.selected, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    fn open_match(&mut self, at: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.select_match(at, cx);
        self.drop_location(cx);
        let found = self.search.as_ref().and_then(|search| search.rows.get(at));
        let Some(found) = found else {
            return;
        };
        let path = found.path.clone();
        if found.folder {
            // Show it in the tree, which can be older than the folder.
            self.stale = true;
            self.set_mode(Mode::Files, cx);
            self.selected = Some(path.clone());
            if let Some(tree) = &mut self.tree {
                tree.open.extend(path.above());
                tree.open.insert(path);
            }
            self.sync(cx);
            self.reveal();
        } else if found.line == 0 {
            self.selected = Some(path.clone());
            self.leave_for(path, None, w, cx);
        } else {
            let jump = Jump {
                path,
                line: found.line,
                column: found.column,
                text: Some((found.text.clone(), found.matched.start)),
            };
            self.selected = Some(jump.path.clone());
            self.leave_for(jump.path.clone(), Some(jump), w, cx);
        }
    }

    /// Ask about unsaved text before another file takes its place.
    pub(super) fn leave_for(
        &mut self,
        path: HostPath,
        jump: Option<Jump>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let here = self.shows(&path);
        let go = move |view: &mut Self, given_up, cx: &mut Context<Self>| match jump {
            Some(jump) if here => view.move_to(jump, cx),
            Some(jump) => view.read_at(jump, given_up, cx),
            None => view.read_text(path, given_up, cx),
        };
        if here {
            go(self, None, cx);
        } else {
            self.leave(w, cx, go);
        }
    }

    /// Go to a place in the text on screen, also during a save.
    pub(super) fn move_to(&mut self, jump: Jump, cx: &mut Context<Self>) {
        if self.asked.as_ref() != Some(&jump.path) {
            self.ask_for_shown();
        }
        self.git.asked = None;
        self.jump = Some(jump);
        // The rest of the text can still be on its way.
        self.follow_jump(self.reading.is_none(), cx);
        cx.notify();
    }

    /// Read a file and go to a place in it as soon as that is here.
    pub(super) fn read_at(&mut self, jump: Jump, given_up: Option<Stamp>, cx: &mut Context<Self>) {
        self.read_text(jump.path.clone(), given_up, cx);
        // Nothing is read during a save.
        self.jump = self.reading.is_some().then_some(jump);
    }

    /// The text on screen is from after the click. Unless it is `all`, the rest
    /// can still have the place.
    pub(super) fn follow_jump(&mut self, all: bool, cx: &mut Context<Self>) {
        let (Some(jump), Some(file)) = (&self.jump, &mut self.file) else {
            return;
        };
        if jump.path != file.path {
            return;
        }
        let old = |error: &mut String| [MOVED, MISSING].map(tr).contains(&error.as_str());
        self.file_error.take_if(old);
        let partial = file.is_partial();
        // A drawing has the place only in its source.
        file.show_source();
        let here = file.code().cloned().filter(|code| {
            let lines = code.read(cx).line_count();
            // The last line of a part can be cut.
            jump.line < lines || !partial && all
        });
        if let Some(code) = here {
            let found = nearest(code.read(cx).file(), jump);
            if found.is_none() && jump.text.is_some() {
                self.file_error = Some(tr(MOVED).to_owned());
            }
            let (line, column) = found.unwrap_or((jump.line, jump.column));
            let column = Column::Bytes(column);
            code.update(cx, |code, cx| code.jump_to_location(line, column, cx));
        } else if !all {
            return;
        } else if partial {
            self.file_error = Some(tr(MISSING).to_owned());
        }
        self.jump = None;
    }

    fn in_query(&self, w: &Window, cx: &gpui::App) -> bool {
        let search = self.search.as_ref();
        search.is_some_and(|search| search.input.read(cx).focus.is_focused(w))
    }

    /// Keys of the results, also while the keyboard is in the field. This sees
    /// them before the field does. Returns whether a key was used.
    pub(super) fn search_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(search) = &self.search else {
            return false;
        };
        let typing = self.in_query(w, cx);
        if search.input.read(cx).canceling_composition()
            || e.keystroke.modifiers != Modifiers::default()
            || !typing && !self.focus.is_focused(w)
        {
            return false;
        }
        let (at, last) = (search.selected, search.rows.len().saturating_sub(1));
        let page = || explorer::page_lines(&search.scroll, search.rows.len());
        let to = match e.keystroke.key.as_str() {
            "down" => at + 1,
            "up" => at.saturating_sub(1),
            "pagedown" => at + page(),
            "pageup" => at.saturating_sub(page()),
            "home" if !typing => 0,
            "end" if !typing => last,
            "enter" if !e.is_held => {
                if typing && search.input.read(cx).text() != search.query.query {
                    self.look_for(Duration::ZERO, cx);
                } else {
                    self.open_match(at, w, cx);
                }
                return true;
            }
            "escape" if self.stop_search() => {
                cx.notify();
                return true;
            }
            "escape" if typing => {
                self.close_search(cx);
                return true;
            }
            // The tree is not on screen.
            "left" | "right" | "backspace" => return !typing,
            _ => return false,
        };
        self.select_match(to, cx);
        true
    }

    fn option(
        &self,
        label: &'static str,
        icon: Div,
        on: bool,
        option: fn(&mut Query) -> &mut bool,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        tool(label, icon, ui)
            .aria_toggled(on.into())
            .text_color(rgb(if on { ui.link } else { ui.muted }))
            .when(on, |s| s.bg(rgb(ui.selected)))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |view, _, _, cx| view.toggle(option, cx)))
    }

    /// The field and the results.
    pub(super) fn results(
        &self,
        search: &Search,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let close = tool("Close", crate::icon!("x", 15.), ui);
        let bar = strip(ui, cx)
            .min_h(px(40.))
            .py_1()
            .child(div().min_w(px(70.)).flex_1().child(search.input.clone()))
            .child(close.on_click(cx.listener(|view, _, _, cx| view.close_search(cx))));
        let query = &search.query;
        let case = crate::icon!("case-sensitive", 15.);
        let word = crate::icon!("whole-word", 15.);
        let regex = crate::icon!("regex", 15.);
        let hidden = crate::icon!("eye", 15.);
        let ignored = crate::icon!("list-collapse", 15.);
        let names = crate::icon!("file-text", 15.);
        // A narrow view has no room for it beside the buttons.
        let status = (!search.status.is_empty()).then(|| {
            div()
                .id("host-search-status")
                .flex_none()
                .px_3()
                .pb_1()
                .truncate()
                .text_color(rgb(ui.muted))
                .tooltip(tip(search.status.clone()))
                .child(crate::speech::text(search.status.clone()))
        });
        let options = div()
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_1()
            .px_2()
            .py_1()
            .child(self.option(
                "Search filenames only",
                names,
                query.names,
                |query| &mut query.names,
                ui,
                cx,
            ))
            .child(self.option(
                "Match case",
                case,
                query.case_sensitive,
                |query| &mut query.case_sensitive,
                ui,
                cx,
            ))
            .child(self.option(
                "Whole word",
                word,
                query.whole_word,
                |query| &mut query.whole_word,
                ui,
                cx,
            ))
            .child(self.option(
                "Regex",
                regex,
                query.regex,
                |query| &mut query.regex,
                ui,
                cx,
            ))
            .child(self.option(
                "Include hidden files",
                hidden,
                query.hidden,
                |query| &mut query.hidden,
                ui,
                cx,
            ))
            .child(self.option(
                "Include ignored files",
                ignored,
                query.ignored,
                |query| &mut query.ignored,
                ui,
                cx,
            ));
        let count = search.rows.len();
        let rows = uniform_list(
            "host-matches",
            count,
            cx.processor(move |view, range: Range<usize>, _, cx| {
                let rows = view.search.as_ref().map_or(0, |search| search.rows.len());
                let rows = range.filter(|at| *at < rows);
                rows.map(|at| view.match_row(at, ui, cx)).collect()
            }),
        );
        // The preview has a button with the same name.
        div()
            .id("host-search")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(bar)
            .child(options)
            .children(status)
            .child(
                div()
                    .id("host-match-list")
                    .role(Role::ListBox)
                    .aria_label(tr("Search files"))
                    .aria_size_of_set(count)
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(rows.track_scroll(&search.scroll).flex_1().min_h_0()),
            )
            .children(crate::scrollbar::vertical(&search.scroll, cx))
    }

    fn match_row(&self, at: usize, ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        let search = self.search.as_ref().unwrap();
        let found = &search.rows[at];
        let path = plain_path(found.path.text());
        let (mut text, mut matched) = preview(&found.text, found.matched.clone());
        let (place, spoken) = if found.line == 0 {
            (path.clone(), if found.folder { path + "/" } else { path })
        } else {
            let place = format!("{path}:{}", found.line);
            (place.clone(), format!("{place}: {text}"))
        };
        if found.line == 0 {
            // The path is above it, and the name matters most.
            let name = text.rfind('/').map_or(0, |at| at + 1);
            text.drain(..name);
            matched = matched.start.saturating_sub(name)..matched.end.saturating_sub(name);
        }
        let selected = search.selected == at;
        let mark = HighlightStyle {
            color: Some(rgb(ui.on_accent).into()),
            background_color: Some(rgb(ui.accent).into()),
            ..Default::default()
        };
        let marks = (!matched.is_empty()).then_some((matched, mark));
        let line = ui_text(cx) + px(6.);
        div()
            .id(("host-match", at))
            .role(Role::ListBoxOption)
            .aria_label(spoken)
            .aria_position_in_set(at)
            .aria_selected(selected)
            .when(selected, |row| row.aria_active_descendant())
            .h(line * 2. + px(8.))
            .w_full()
            .px_3()
            .py_1()
            .line_height(line)
            .cursor_pointer()
            .hover(move |row| row.bg(rgb(ui.hover)))
            .when(selected, |row| {
                row.bg(rgb(ui.selected)).child(explorer::selection_bar(ui))
            })
            .tooltip(tip(place.clone()))
            .child(
                div()
                    .text_color(rgb(ui.link))
                    .child(crate::tabs::path_end(place)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .children(found.folder.then(|| crate::icon!("folder", 14.)))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child(StyledText::new(text).with_highlights(marks)),
                    ),
            )
            .on_click(cx.listener(move |view, _, w, cx| view.open_match(at, w, cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_moves_with_its_text() {
        let jump = |line, column, text: &str, before| Jump {
            path: HostPath::default(),
            line,
            column,
            text: Some((text.into(), before)),
        };
        let file = Rope::from("new\r\n\r\n  let a = a;\r\nlet b;\r\n  let a = a;\r\n");
        // The second `a`, whose line has moved down by two.
        assert_eq!(
            nearest(&file, &jump(1, 10, "  let a = a;", 10)),
            Some((3, 10))
        );
        assert_eq!(
            nearest(&file, &jump(5, 10, "  let a = a;", 10)),
            Some((5, 10))
        );
        assert_eq!(
            nearest(&file, &jump(9, 10, "  let a = a;", 10)),
            Some((5, 10))
        );
        // The same line is better than a nearer one that only contains it.
        let longer = Rope::from("foobar\nfoo\nmy foo\n");
        assert_eq!(nearest(&longer, &jump(1, 0, "foo", 0)), Some((2, 0)));
        assert_eq!(nearest(&longer, &jump(3, 3, "foo", 0)), Some((3, 3)));
        let edited = Rope::from("new needle\nold needles\n");
        assert_eq!(nearest(&edited, &jump(1, 4, "old needle", 4)), Some((2, 4)));
        // A cut line can equal the whole of another one.
        let cut = format!("needle{}", "a".repeat(PREVIEW - 6));
        let both = Rope::from(format!("{cut}aa\n{cut}\n"));
        assert_eq!(nearest(&both, &jump(1, 0, &cut, 0)), Some((1, 0)));
        // A part of a line stays where it was, or else moves in it.
        assert_eq!(nearest(&file, &jump(3, 10, "a", 0)), Some((3, 10)));
        assert_eq!(nearest(&file, &jump(4, 9, "t b", 2)), Some((4, 4)));
        assert_eq!(nearest(&file, &jump(3, 0, "gone", 0)), None);
        assert_eq!(nearest(&Rope::new(), &jump(1, 0, "a", 0)), None);
        let text = None;
        assert_eq!(
            nearest(
                &file,
                &Jump {
                    text,
                    ..jump(1, 0, "", 0)
                }
            ),
            None
        );
    }

    #[test]
    fn the_match_stays_marked_when_a_line_of_the_host_is_made_harmless() {
        let line = "\t a\u{1b}[31m中\u{202e}b";
        let start = line.find('中').unwrap();
        let (shown, matched) = preview(line, start..start + 3);
        assert_eq!(&shown[matched], "中");
        assert!(!shown.contains(['\u{1b}', '\u{202e}', '\t']));
        // A match can begin in the space at the start of the line.
        let (shown, matched) = preview("  ab", 1..3);
        assert_eq!(&shown[matched], " a");
    }
}
