//! One saved conversation, read in pages around the opened search result.
use super::{
    Job, Search,
    picked::{Area, Part, Picked, selectable},
};
use crate::{
    chat_view::{over, selection_highlight},
    history::{Entry, Hit, Info, Page, Reader, Role as Author},
    i18n::{shortcut, tr},
    speech::Spoken,
    tabs::{
        picker,
        search_window::{SearchWindow, Section},
        tip,
    },
    theme::{Theme, ui_text},
};
use gpui::{
    AnyElement, ClickEvent, ClipboardItem, Context, Div, FontWeight, HighlightStyle, ListAlignment,
    ListOffset, ListState, MouseButton, Pixels, SharedString, StyledText, Window, div, list,
    prelude::*, px, rgb,
};
use std::{
    borrow::Cow,
    collections::BTreeSet,
    io,
    ops::Range,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};

// Load the next page while this many messages remain outside the view.
const AHEAD: usize = 8;

pub(super) struct Conversation {
    hit: Hit,
    reader: Arc<Reader>,
    entries: Vec<Entry>,
    list: ListState,
    /// The message that moves with the arrow keys.
    selected: usize,
    /// The match in the opened message, until the first layout shows it.
    reveal: Option<usize>,
    /// Where a range starts.
    anchor: usize,
    pub(super) marked: BTreeSet<usize>,
    /// Text selected with the mouse. Copy prefers it to whole messages.
    pub(super) picked: Option<Picked>,
    older: Option<u64>,
    newer: Option<u64>,
    loading: Option<Job>,
    info: Info,
    _info: Job,
}

/// Where the opened result is in its message. A line can hold the text again.
fn found(entry: &Entry, line: Option<&str>) -> Option<usize> {
    let mut start = 0;
    let mut from = 0;
    for part in entry.text.split_inclusive('\n') {
        if Some(part.trim_end_matches(['\r', '\n'])) == line {
            from = start;
        }
        start += part.len();
    }
    let mut starts = entry.matches.iter().map(|range| range.start);
    starts.find(|&at| at >= from)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Load {
    Older,
    Newer,
    Start,
    End,
}

/// A title in one paragraph of a few lines at most.
fn shorten(title: &str) -> String {
    const MOST: usize = 200;
    let words: Vec<_> = title.split_whitespace().collect();
    let title = words.join(" ");
    match title.char_indices().nth(MOST) {
        Some((end, _)) => format!("{}…", &title[..end]),
        None => title,
    }
}

impl Conversation {
    pub fn new(
        hit: Hit,
        reader: Reader,
        page: Page,
        w: &mut Window,
        cx: &mut Context<SearchWindow>,
    ) -> Self {
        let reader = Arc::new(reader);
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        let source = reader.clone();
        let read = cx.background_spawn(async move { source.info(&stopped) });
        let _info = Job {
            cancel,
            _reader: cx.spawn_in(w, async move |this, cx| {
                let info = read.await;
                let _ = this.update(cx, |search, cx| {
                    if let Section::Project(p) = &mut search.section
                        && let Some(page) = &mut p.detail
                    {
                        page.info = info.unwrap_or_default();
                        page.picked.take_if(|picked| picked.area == Area::Session);
                        cx.notify();
                    }
                });
            }),
        };
        let list = ListState::new(page.entries.len(), ListAlignment::Top, px(400.));
        list.scroll_to(ListOffset {
            item_ix: page.selected,
            offset_in_item: px(0.),
        });
        let opened = page.entries.get(page.selected);
        Self {
            reveal: opened.and_then(|entry| found(entry, hit.excerpt.line.as_deref())),
            older: page.before,
            newer: page.next,
            list,
            entries: page.entries,
            selected: page.selected,
            anchor: page.selected,
            marked: BTreeSet::from([page.selected]),
            picked: None,
            loading: None,
            info: Info::default(),
            hit,
            reader,
            _info,
        }
    }

    fn author(&self, entry: &Entry) -> String {
        match entry.role {
            Author::User => tr("User").to_owned(),
            Author::Assistant => self.hit.agent.to_string(),
        }
    }

    /// What the page shows above the messages. The place of each fact is fixed.
    fn facts(&self) -> [Option<String>; 6] {
        let info = &self.info;
        let project = self.hit.cwd.as_deref();
        let agent = self.hit.agent.to_string();
        let title = info.title.clone().or_else(|| {
            let name = project?.file_name()?;
            Some(name.to_string_lossy().into_owned())
        });
        let times = [&info.started, &info.updated];
        let times: Vec<_> = times.into_iter().flatten().cloned().collect();
        let session = &self.hit.session;
        [
            // The page shows all of it, so a drag copies what it highlights.
            Some(title.map_or_else(|| agent.clone(), |title| shorten(&title))),
            project.map(|path| path.display().to_string()),
            Some(if session.is_empty() {
                agent
            } else {
                format!("{agent} · {} {session}", tr("Session ID"))
            }),
            (!times.is_empty()).then(|| times.join(" – ")),
            info.branch.clone(),
            info.model.clone(),
        ]
    }

    /// The author, time and text of a message.
    fn parts(&self, index: usize) -> Option<[Cow<'_, str>; 3]> {
        let entry = self.entries.get(index)?;
        let author = self.author(entry).into();
        Some([author, (&entry.time).into(), (&*entry.text).into()])
    }

    pub(super) fn part(&self, area: Area, (item, part): Part) -> Option<Cow<'_, str>> {
        match area {
            Area::Session => self.facts().into_iter().nth(item)?.map(Cow::from),
            Area::Messages => self.parts(item)?.into_iter().nth(part),
        }
    }

    pub(super) fn pick(&mut self, picked: Picked) {
        self.reveal = None;
        if !picked.is_empty() {
            self.marked.clear();
        }
        self.picked = Some(picked);
    }

    fn picked_text(&self) -> Option<String> {
        let picked = self.picked.as_ref().filter(|picked| !picked.is_empty())?;
        let parts: Vec<(Part, Cow<str>)> = match picked.area {
            Area::Session => {
                let facts = self.facts().into_iter().enumerate();
                facts
                    .filter_map(|(i, fact)| Some(((i, 0), fact?.into())))
                    .collect()
            }
            Area::Messages => {
                let messages = picked.items().filter_map(|i| Some((i, self.parts(i)?)));
                let numbered = |(i, parts): (usize, [_; 3])| {
                    let parts = parts.into_iter().enumerate();
                    parts.map(move |(part, text)| ((i, part), text))
                };
                messages.flat_map(numbered).collect()
            }
        };
        let text = picked.text(parts.iter().map(|(part, text)| (*part, &**text)));
        Some(text).filter(|text| !text.is_empty())
    }

    /// The bytes that the mouse selected in this part.
    fn picked_in(
        &self,
        area: Area,
        part: Part,
        text: &str,
    ) -> Option<(Range<usize>, HighlightStyle)> {
        let picked = self.picked.as_ref().filter(|picked| picked.area == area)?;
        // White letters read well on this blue with every theme.
        Some((picked.within(part, text), selection_highlight(true)))
            .filter(|(range, _)| !range.is_empty())
    }

    /// The text selected with the mouse, or else the selected messages in order,
    /// each below its author and time.
    pub fn text(&self) -> String {
        if let Some(text) = self.picked_text() {
            return text;
        }
        let messages = self.marked.iter().filter_map(|&i| self.entries.get(i));
        messages
            .map(|entry| {
                let author = self.author(entry);
                if entry.time.is_empty() {
                    format!("{author}:\n{}", entry.text)
                } else {
                    format!("{author} ({}):\n{}", entry.time, entry.text)
                }
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// `extend` selects everything from the anchor. `toggle` keeps the rest.
    fn select(&mut self, index: usize, extend: bool, toggle: bool) {
        self.reveal = None;
        self.picked = None;
        if !toggle {
            self.marked.clear();
        }
        self.selected = index;
        if extend {
            let (first, last) = (self.anchor.min(index), self.anchor.max(index));
            self.marked.extend(first..=last);
        } else {
            self.anchor = index;
            if !self.marked.remove(&index) {
                self.marked.insert(index);
            }
        }
    }

    /// Scroll to the match if the first screen of the message ends above it.
    fn reveal(&mut self, offset: Pixels) {
        let height = self.list.viewport_bounds().size.height;
        if self.reveal.take().is_some() && offset > height * 0.6 {
            self.list.scroll_to(ListOffset {
                item_ix: self.selected,
                offset_in_item: offset - height * 0.3,
            });
        }
    }

    /// Returns false for a key this view does not use.
    pub fn key(
        &mut self,
        key: &str,
        shift: bool,
        w: &mut Window,
        cx: &mut Context<SearchWindow>,
    ) -> bool {
        let page = self.list.viewport_bounds().size.height * 0.9;
        match key {
            "up" | "down" => {
                let last = self.entries.len().saturating_sub(1);
                let next = if key == "up" {
                    self.selected.saturating_sub(1)
                } else {
                    (self.selected + 1).min(last)
                };
                self.select(next, shift, false);
                self.list.scroll_to_reveal_item(self.selected);
            }
            _ if shift => return false,
            "pageup" => self.list.scroll_by(-page),
            "pagedown" => self.list.scroll_by(page),
            "home" => self.load(Load::Start, w, cx),
            "end" => self.load(Load::End, w, cx),
            _ => return false,
        }
        true
    }

    fn load(&mut self, load: Load, w: &mut Window, cx: &mut Context<SearchWindow>) {
        let at = match load {
            Load::Older => self.older,
            Load::Newer => self.newer,
            Load::Start => Some(0),
            Load::End => None,
        };
        if matches!(load, Load::Older | Load::Newer) && (at.is_none() || self.loading.is_some()) {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        let reader = self.reader.clone();
        let read = cx.background_spawn(async move {
            match load {
                Load::Older | Load::End => reader.older(at, &stopped),
                Load::Newer | Load::Start => reader.newer(at.unwrap_or_default(), &stopped),
            }
        });
        self.loading = Some(Job {
            cancel,
            _reader: cx.spawn_in(w, async move |this, cx| {
                let page = read.await;
                let _ = this.update_in(cx, |search, w, cx| {
                    if let Section::Project(p) = &mut search.section {
                        if let Some(conversation) = &mut p.detail
                            && conversation.loaded(load, page).is_err()
                        {
                            p.changed(w, cx);
                        }
                        cx.notify();
                    }
                });
            }),
        });
    }

    fn loaded(&mut self, load: Load, page: io::Result<Page>) -> io::Result<()> {
        self.loading = None;
        let page = page?;
        let count = page.entries.len();
        match load {
            Load::Older => {
                // Keep the messages on screen where they are.
                let top = self.list.logical_scroll_top();
                self.entries.splice(0..0, page.entries);
                self.list.splice(0..0, count);
                self.list.scroll_to(ListOffset {
                    item_ix: top.item_ix + count,
                    ..top
                });
                self.selected += count;
                self.anchor += count;
                self.marked = self.marked.iter().map(|i| i + count).collect();
                if let Some(picked) = &mut self.picked {
                    picked.shift(count);
                }
                self.older = page.next;
            }
            Load::Newer => {
                let end = self.entries.len();
                self.entries.extend(page.entries);
                self.list.splice(end..end, count);
                self.newer = page.next;
            }
            Load::Start => {
                self.entries = page.entries;
                self.list.reset(count);
                self.select(0, false, false);
                (self.older, self.newer) = (None, page.next);
            }
            Load::End => {
                self.entries = page.entries;
                self.list.reset(count);
                self.list.scroll_to_end();
                self.select(count.saturating_sub(1), false, false);
                (self.older, self.newer) = (page.next, None);
            }
        }
        Ok(())
    }

    fn row(&mut self, index: usize, w: &mut Window, cx: &mut Context<SearchWindow>) -> AnyElement {
        if index < AHEAD {
            self.load(Load::Older, w, cx);
        }
        if index + AHEAD >= self.entries.len() {
            self.load(Load::Newer, w, cx);
        }
        let ui = Theme::get(cx).ui();
        let entry = &self.entries[index];
        let style = HighlightStyle {
            color: Some(rgb(ui.on_accent).into()),
            background_color: Some(rgb(ui.accent).into()),
            ..Default::default()
        };
        let highlights = entry.matches.iter().map(|range| (range.clone(), style));
        let text = StyledText::new(SharedString::from(entry.text.clone()));
        let author = self.author(entry);
        let small = |part, text: String| {
            let picked = self.picked_in(Area::Messages, (index, part), &text);
            StyledText::new(text).with_highlights(picked)
        };
        let label = format!("{author}: {}", entry.text);
        let (author, time) = (small(0, author), small(1, entry.time.clone()));
        let picked = self.picked_in(Area::Messages, (index, 2), &entry.text);
        let parts = [&author, &time, &text].into_iter().enumerate();
        let parts = parts.map(|(part, text)| ((index, part), text.layout().clone()));
        let parts = parts.collect();
        let reveal = self.reveal.filter(|_| index == self.selected);
        let layout = text.layout().clone();
        let search = cx.weak_entity();
        div()
            .when_some(reveal, |row, at| {
                row.on_children_prepainted(move |children, w, cx| {
                    let (Some(top), Some(at)) = (children.first(), layout.position_for_index(at))
                    else {
                        return;
                    };
                    let offset = at.y - top.top();
                    let search = search.clone();
                    // The list is in use until this frame is done.
                    w.defer(cx, move |_, cx| {
                        let _ = search.update(cx, |search, cx| {
                            if let Section::Project(p) = &mut search.section
                                && let Some(page) = &mut p.detail
                            {
                                page.reveal(offset);
                                cx.notify();
                            }
                        });
                    });
                })
            })
            .id(("conversation-message", index))
            .role(gpui::Role::ListItem)
            .aria_label(label)
            .aria_description(entry.time.clone())
            .aria_selected(self.marked.contains(&index))
            // Screen readers follow the message, as the window keeps the focus.
            .when(index == self.selected, |row| row.aria_active_descendant())
            .w_full()
            .px_3()
            .py_2()
            .rounded_md()
            .map(|s| {
                if self.marked.contains(&index) {
                    s.bg(rgb(ui.selected))
                } else {
                    s.hover(|s| s.bg(rgb(ui.hover)))
                }
            })
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ui.link))
                            .child(author),
                    )
                    .child(div().text_color(rgb(ui.muted)).child(time)),
            )
            .cursor_text()
            .child(text.with_highlights(over(highlights, picked)))
            .map(|row| selectable(row, Area::Messages, parts, cx))
            .on_click(cx.listener(move |search, e: &ClickEvent, _, cx| {
                if let Section::Project(p) = &mut search.section
                    && let Some(page) = &mut p.detail
                {
                    let keys = e.modifiers();
                    let whole = keys.shift || keys.secondary(cx);
                    if !whole && page.picked.as_ref().is_some_and(|p| !p.is_empty()) {
                        return; // The end of a drag, not a click.
                    }
                    page.select(index, keys.shift, keys.secondary(cx));
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    pub fn render(&self, card: Div, cx: &Context<SearchWindow>) -> Div {
        let ui = Theme::get(cx).ui();
        let [title, project, agent, times, branch, model] = self.facts();
        let mut parts = Vec::new();
        let mut words = |item, text: String| {
            let picked = self.picked_in(Area::Session, (item, 0), &text);
            let text = StyledText::new(text).with_highlights(picked);
            parts.push(((item, 0), text.layout().clone()));
            text
        };
        let name = title.clone().unwrap_or_default();
        let title = title.map(|title| words(0, title));
        let mut fact = |item: usize, icon: Div, text: String| {
            let label = text.clone();
            div()
                .id(("conversation-fact", item))
                .spoken(label)
                .flex()
                .min_w_0()
                .items_center()
                .gap_1()
                .child(icon.flex_none())
                .child(div().min_w_0().cursor_text().child(words(item, text)))
        };
        let session = self.hit.session.clone();
        let facts = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .gap_x_3()
            .gap_y_1()
            .text_size(ui_text(cx))
            .text_color(rgb(ui.muted))
            .when_some(project, |s, path| {
                s.child(fact(1, crate::icon!("folder", 15.), path))
            })
            .children(agent.map(|agent| {
                let copy = format!("{} · {}", tr("Copy"), tr("Session ID"));
                fact(2, crate::icon!("bot", 15.), agent).when(!session.is_empty(), |s| {
                    s.child(
                        crate::button::stop(crate::button::button("copy-session-id", copy), cx)
                            .p_1()
                            .rounded_md()
                            .hover(|s| s.bg(rgb(ui.hover)))
                            .tooltip(tip(tr("Copy")))
                            .child(crate::icon!("copy", 14.))
                            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(session.clone()));
                            }),
                    )
                })
            }))
            .when_some(times, |s, times| {
                s.child(fact(3, crate::icon!("clock", 15.), times))
            })
            .when_some(branch, |s, branch| {
                s.child(fact(4, crate::icon!("git-branch", 15.), branch))
            })
            .when_some(model, |s, model| {
                let label = format!("{}: {model}", tr("Model"));
                s.child(
                    fact(5, crate::icon!("brain-circuit", 15.), model)
                        .spoken(label)
                        .tooltip(tip(tr("Model"))),
                )
            });
        // Starting at the title, a drag can go on over the facts and back.
        let below = parts.clone();
        let facts = selectable(facts, Area::Session, below, cx);
        card.child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .child(
                    picker::button(ui, "Back").on_click(cx.listener(|search, _, w, cx| {
                        if let Section::Project(p) = &mut search.section {
                            p.back(w, cx);
                        }
                    })),
                )
                .child(selectable(
                    // A drag often begins just before the first letter.
                    div()
                        .id("conversation-title")
                        .role(gpui::Role::Heading)
                        .aria_label(name)
                        .ml(px(-8.))
                        .pl_2()
                        .min_w_0()
                        .flex_1()
                        .cursor_text()
                        .font_weight(FontWeight::SEMIBOLD)
                        .children(title),
                    Area::Session,
                    parts,
                    cx,
                ))
                .child(
                    picker::button(ui, "Copy")
                        .tooltip(tip(shortcut("Ctrl+C")))
                        .on_click(cx.listener(|search, _, _, cx| {
                            if let Section::Project(p) = &mut search.section {
                                p.copy(cx);
                            }
                        })),
                ),
        )
        .child(facts)
        .child(
            // The color of the window border is too close to this background.
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .p_1()
                .border_1()
                .border_color(rgb(ui.border))
                .rounded_md()
                .overflow_hidden()
                .child(
                    list(
                        self.list.clone(),
                        cx.processor(|search, index, w, cx| {
                            if let Section::Project(p) = &mut search.section
                                && let Some(page) = &mut p.detail
                                && index < page.entries.len()
                            {
                                page.row(index, w, cx)
                            } else {
                                div().into_any_element()
                            }
                        }),
                    )
                    .flex_1()
                    .pr_3(),
                ),
        )
        .children(crate::scrollbar::vertical(&self.list, cx))
    }
}

impl Search {
    pub(in crate::tabs) fn open_conversation(
        &mut self,
        hit: Hit,
        w: &mut Window,
        cx: &mut Context<SearchWindow>,
    ) {
        let query = self.query();
        let needle = (self.related.is_none() && !query.text.is_empty())
            .then(|| query.pattern().ok())
            .flatten();
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        let opened = hit.clone();
        let read = cx.background_spawn(async move { Reader::open(&opened, needle, &stopped) });
        self.reading = Some(Job {
            cancel,
            _reader: cx.spawn_in(w, async move |this, cx| {
                let opened = read.await;
                let _ = this.update_in(cx, |search, w, cx| {
                    if let Section::Project(p) = &mut search.section {
                        p.reading = None;
                        match opened {
                            Ok((reader, page)) => {
                                p.detail = Some(Conversation::new(hit, reader, page, w, cx));
                                w.focus(&search.focus, cx);
                            }
                            Err(_) => p.changed(w, cx),
                        }
                        cx.notify();
                    }
                });
            }),
        });
        cx.notify();
    }

    fn changed(&mut self, w: &mut Window, cx: &mut Context<SearchWindow>) {
        self.back(w, cx);
        self.status = tr("Conversation changed. Search again to read the latest message.").into();
    }
}

/// Name the project of a result.
pub(super) fn project(path: Option<&Path>, cx: &Context<SearchWindow>) -> Option<Div> {
    Some(
        crate::tabs::toolbar::path_end(path?.display().to_string())
            .flex_1()
            .text_right()
            .text_color(rgb(Theme::get(cx).ui().muted)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_opened_line_is_found_below_other_matches() {
        let entry = Entry {
            role: Author::Assistant,
            text: "a key\nmore\nthe key\r\nend".into(),
            time: String::new(),
            matches: vec![2..5, 15..18],
        };
        assert_eq!(found(&entry, None), Some(2));
        assert_eq!(found(&entry, Some("the key")), Some(15));
        assert_eq!(found(&entry, Some("gone")), Some(2));
    }
}
