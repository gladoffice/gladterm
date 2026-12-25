//! The alerts and messages of one main window, in a window of their own. It shows a
//! copy of what `board` collects and exists only while it is open.
use super::{
    Tabs,
    board::{Note, Notes, Text, status},
    child_window::{self, ChildWindow},
    palette::Bindings,
    session_line::{self, line},
    session_title, tip,
    titles::{Mark, shown_path},
    toolbar,
};
use crate::{
    button::{button, first_stop, step, stop},
    i18n::{msg, tr},
    overview::State,
    platform::window::TitleDrag,
    speech::Spoken,
    theme::{Color, Preferences, Theme, pane_text},
    views::show_time,
};
use gladterm_control::Action as Cmd;
use gpui::{
    Context, Div, Entity, FocusHandle, FontWeight, KeyDownEvent, Modifiers, Role, ScrollHandle,
    Stateful, Task, Window, WindowHandle, WindowOptions, div, prelude::*, px, rgb,
};
use std::{
    collections::HashMap,
    rc::Rc,
    time::{Duration, SystemTime},
};

/// What the main window knows about its Inbox window.
#[derive(Default)]
pub(super) enum Link {
    #[default]
    Closed,
    Opening,
    Open(WindowHandle<InboxWindow>),
}

impl Link {
    pub(super) fn window(&self) -> Option<WindowHandle<InboxWindow>> {
        match self {
            Self::Open(window) => Some(*window),
            _ => None,
        }
    }
}

impl Tabs {
    /// Open the Inbox window. `activate` also brings an open one to the front.
    /// The work goes on without the returned task.
    pub(super) fn open_inbox(
        &mut self,
        activate: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<anyhow::Result<()>> {
        if activate {
            self.close_launcher(w, cx);
            self.dismiss_menu(w, cx);
            cx.notify();
        }
        match self.inbox {
            Link::Closed => {}
            Link::Opening => return Task::ready(Ok(())),
            Link::Open(window) => {
                if activate {
                    cx.defer(move |cx| {
                        let _ = window.update(cx, |_, w, _| w.activate_window());
                    });
                }
                return Task::ready(Ok(()));
            }
        }
        self.inbox = Link::Opening;
        let main = w.window_handle().downcast::<Tabs>().unwrap();
        let keys = self.keys.clone();
        let options = WindowOptions {
            focus: activate,
            ..child_window::options([560., 600.], [24., 14.], [380., 260.], w, cx)
        };
        let window = cx.open_window(options, move |w, cx| {
            cx.new(|cx| InboxWindow::new(main, keys, w, cx))
        });
        let work = cx.spawn(async move |this, cx| {
            let opened = window.await.map(drop);
            if let Err(error) = &opened {
                eprintln!("Cannot open the Inbox window. {error:#}");
                this.update(cx, |tabs, _| tabs.inbox = Link::Closed)?;
            }
            opened
        });
        Self::settle(work, cx)
    }
}

pub(super) struct InboxWindow {
    main: WindowHandle<Tabs>,
    /// A copy, see `child_window`.
    keys: Rc<Bindings>,
    notes: Notes,
    /// One for each note. A newer alert of a session keeps the one of the last.
    rows: Vec<FocusHandle>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    drag: TitleDrag,
}

impl InboxWindow {
    fn new(
        main: WindowHandle<Tabs>,
        keys: Rc<Bindings>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let handle = w.window_handle().downcast::<Self>().unwrap();
        let _ = main.update(cx, |tabs, _, cx| {
            tabs.inbox = Link::Open(handle);
            tabs.sync_board(cx);
        });
        let mut inbox = Self {
            main,
            keys,
            notes: Notes::default(),
            rows: Vec::new(),
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            drag: TitleDrag::Idle,
        };
        let Ok(tabs) = main.entity(cx) else {
            // The main window closed meanwhile.
            w.remove_window();
            return inbox;
        };
        inbox.refresh(&tabs, cx);
        cx.observe(&tabs, |inbox, tabs, cx| inbox.refresh(&tabs, cx))
            .detach();
        cx.observe_release_in(&tabs, w, |_, _, w, _| w.remove_window())
            .detach();
        // The copy holds words of the language that the user can change.
        cx.observe_global::<Preferences>(|inbox, cx| {
            if let Ok(tabs) = inbox.main.entity(cx) {
                inbox.refresh(&tabs, cx);
            }
        })
        .detach();
        // A row can leave by itself, also while another window is active.
        cx.on_focus_lost(w, |inbox, w, cx| w.focus(&inbox.focus, cx))
            .detach();
        cx.on_release(|inbox, cx| {
            let _ = inbox.main.update(cx, |tabs, _, cx| {
                tabs.inbox = Link::Closed;
                tabs.sync_board(cx);
            });
        })
        .detach();
        w.set_window_title(&format!("GladTerm · {}", tr("Inbox")));
        w.focus(&inbox.focus, cx);
        inbox
    }

    /// Runs outside of `Tabs` and outside of drawing.
    fn refresh(&mut self, tabs: &Entity<Tabs>, cx: &mut Context<Self>) {
        let tabs = tabs.read(cx);
        let (keys, notes) = (tabs.keys.clone(), tabs.notes(cx));
        self.keys = keys;
        if notes == self.notes {
            return;
        }
        let sources = self.notes.list.iter().map(|note| note.source);
        let mut known: HashMap<_, _> = sources.zip(self.rows.drain(..)).collect();
        let mut row = |note: &Note| {
            known
                .remove(&note.source)
                .unwrap_or_else(|| cx.focus_handle().tab_index(0).tab_stop(true))
        };
        self.rows = notes.list.iter().map(&mut row).collect();
        self.notes = notes;
        cx.notify();
    }

    fn close(&self, w: &mut Window, cx: &mut Context<Self>) {
        child_window::close(self.main, w, cx);
    }

    /// Go to what an entry is about. This window stays open.
    fn open(&self, number: u64, cx: &mut Context<Self>) {
        let _ = self.main.update(cx, |tabs, w, cx| tabs.jump(number, w, cx));
    }

    /// Remove one entry without opening it. The keyboard goes on with the next.
    fn remove(&self, number: u64, w: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.notes.list.iter().position(|n| n.number == number) else {
            return;
        };
        if self.rows[i].is_focused(w) {
            let next = self.rows.get(i + 1);
            let next = next.or(i.checked_sub(1).map(|i| &self.rows[i]));
            w.focus(next.unwrap_or(&self.focus), cx);
        }
        let _ = self.main.update(cx, |tabs, _, cx| {
            tabs.take_back_notification(number, cx);
            tabs.clear_notifications(&[number], cx);
            cx.notify();
        });
    }

    fn focused(&self, w: &Window) -> Option<usize> {
        self.rows.iter().position(|row| row.is_focused(w))
    }

    /// Move between the rows. GPUI presses the focused one.
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let shortcut = self.keys.lookup(k) == Some(Cmd::Inbox);
        let plain = k.modifiers == Modifiers::default();
        let back = match k.key.as_str() {
            // The key that opened the window can still be held.
            _ if shortcut && e.is_held => return cx.stop_propagation(),
            _ if shortcut => return self.close(w, cx),
            "escape" if plain => return self.close(w, cx),
            // The keyboard of a Mac has only Backspace. Each press removes one
            // entry, because nothing brings it back.
            key if plain
                && (key == "delete" || key == "backspace" && cfg!(target_os = "macos")) =>
            {
                if let Some(i) = self.focused(w).filter(|_| !e.is_held) {
                    self.remove(self.notes.list[i].number, w, cx);
                }
                return cx.stop_propagation();
            }
            "up" if plain => true,
            "down" | "home" | "end" if plain => false,
            "tab" if plain || k.modifiers == Modifiers::shift() => k.modifiers.shift,
            _ => return,
        };
        let row = match k.key.as_str() {
            "home" => self.rows.first(),
            "end" => self.rows.last(),
            "down" if self.focused(w).is_none() => self.rows.first(),
            _ => None,
        };
        match row {
            Some(row) => w.focus(row, cx),
            None => step(back, w, cx),
        }
        if let Some(i) = self.focused(w) {
            let above = usize::from(self.notes.notice.is_some());
            self.scroll.scroll_to_item(above + i);
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn bar(&self, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        type Change = fn(&mut Tabs, &[u64], &mut Context<Tabs>) -> Vec<u64>;
        let theme = Theme::get(cx);
        let ui = theme.ui_on(theme.toolbar);
        let action = |label: &'static str, icon: Div, read: bool, change: Change| {
            let notes = self.notes.list.iter().filter(|note| note.read == read);
            let numbers: Vec<_> = notes.map(|note| note.number).collect();
            stop(child_window::action(label, tr(label), cx), cx)
                .tab_stop(!numbers.is_empty())
                .child(icon)
                .map(|s| {
                    // It keeps the keyboard when a press leaves nothing to do.
                    if numbers.is_empty() {
                        return crate::button::disabled(s).opacity(0.4);
                    }
                    s.on_click(cx.listener(move |inbox, _, _, cx| {
                        let _ = inbox.main.update(cx, |tabs, _, cx| {
                            change(tabs, &numbers, cx);
                            cx.notify();
                        });
                    }))
                })
        };
        let bar = Self::title_bar(cx)
            .gap_2()
            .child(
                crate::icon!("inbox", 17.)
                    .flex_none()
                    .text_color(rgb(ui.link)),
            )
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Inbox")),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(ui.muted))
                    .child(self.notes.host.clone()),
            )
            .child(action(
                "Mark all read",
                crate::icon!("check-check", 17.),
                false,
                Tabs::mark_notifications_read,
            ))
            .child(action(
                "Clear read",
                crate::icon!("trash", 17.),
                true,
                Tabs::clear_notifications,
            ));
        toolbar::window_buttons(bar, w, cx, cx.listener(|s, _, w, cx| s.close(w, cx)))
    }

    fn row(&self, i: usize, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        const GROUP: &str = "notification";
        let ui = Theme::get(cx).ui();
        let (note, focus) = (&self.notes.list[i], &self.rows[i]);
        let number = note.number;
        let small = pane_text(cx);
        let time = clock(note.time, SystemTime::now());
        let unread = (!note.read).then(|| tr("Unread").to_owned());
        let mut details: Vec<_> = unread.into_iter().chain([time.clone()]).collect();
        let muted = |text: Div| text.text_size(small).text_color(rgb(ui.muted));
        let (second, message) = match &note.text {
            Text::State(state) => {
                let (text, color) = status(*state, ui);
                let text = match state {
                    State::Unknown => tr("Message"),
                    State::Approval => tr("Approval requested"),
                    _ => text,
                };
                details.push(text.into());
                (session_line::status((text, color)), None)
            }
            Text::Message {
                origin,
                text,
                urgent,
            } => {
                details.extend(urgent.then(|| tr("Warning").to_owned()));
                details.push(origin.clone());
                if let Some(about) = &note.about {
                    let session = session_title(about.number);
                    let who = [Some(&about.program), about.name.as_ref(), Some(&session)];
                    let new = who.into_iter().flatten().filter(|s| !origin.contains(*s));
                    details.extend(new.cloned());
                }
                details.extend(text.clone());
                // The color of the origin marks an urgent message.
                let color = if *urgent { ui.warning } else { ui.muted };
                let origin = div()
                    .truncate()
                    .text_color(rgb(color))
                    .child(origin.clone());
                let title = div()
                    .whitespace_normal()
                    .when(!note.read, |s| s.font_weight(FontWeight::SEMIBOLD))
                    .child(note.title.clone());
                let text = text
                    .clone()
                    .map(|text| muted(div().whitespace_normal()).child(text));
                (origin, Some(div().child(title).children(text)))
            }
        };
        let second = second.text_size(small);
        let time = muted(div().flex_none().ml_auto()).child(time);
        let about = note.about.as_ref();
        let path = about.and_then(|about| Some(shown_path(about.path.as_ref()?, about.local)));
        let lines = match about {
            Some(about) => {
                let name = about.name.as_deref();
                session_line::lines(
                    line(session_line::name(name, about.number, !note.read, cx), time),
                    line(
                        second,
                        muted(session_line::path(path.clone().unwrap_or_default())),
                    ),
                )
            }
            // The user sent it to a pane without a terminal.
            None => div().flex_1().min_w_0().child(line(second, time)),
        };
        details.extend(path);
        let details = details.join(" · ");
        let (mark, program) = about.map_or((&Mark::Terminal, tr("Terminal")), |about| {
            (&about.mark, &about.program)
        });
        let logo = session_line::logo(mark)
            .id(("notification-program", number))
            .tooltip(tip(program.to_owned()));
        // The mark of the title bar. The yellow alone would fade on a light row.
        let edge = match Color(ui.field).is_light() {
            true => 0x8a5300,
            false => 0xffbb65,
        };
        let dot = div().size(px(8.)).flex_none().when(!note.read, |s| {
            s.rounded_full()
                .bg(rgb(0xffbb65))
                .border_1()
                .border_color(rgb(edge))
        });
        let open = button(("open-notification", number), note.title.clone());
        let open = first_stop(open, focus, cx)
            .aria_description(details.clone())
            .flex_1()
            .min_w_0()
            .rounded_md()
            .p_2()
            .when(note.read, |s| s.text_color(rgb(ui.muted)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(dot)
                    .child(logo)
                    .child(
                        lines
                            .id(("notification-lines", number))
                            .tooltip(tip(format!("{}  ·  {details}", note.title))),
                    ),
            )
            // Below the text beside the dot and the logo.
            .children(message.map(|message| message.pl(px(42.))))
            .on_click(cx.listener(move |inbox, _, _, cx| inbox.open(number, cx)));
        let remove = button(
            ("remove-notification", number),
            msg("Remove {}", &[&note.title]),
        )
        .flex_none()
        .size(px(24.))
        .mt_1()
        .mr_1()
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .text_color(rgb(ui.muted))
        .hover(|s| s.text_color(rgb(ui.text)))
        .opacity(if focus.is_focused(w) { 1. } else { 0. })
        .group_hover(GROUP, |s| s.opacity(1.))
        .tooltip(tip(format!("{}    Delete", tr("Remove"))))
        .child(crate::icon!("x", 14.))
        .on_click(cx.listener(move |inbox, _, w, cx| inbox.remove(number, w, cx)));
        div()
            .id(("notification", number))
            .group(GROUP)
            .mb_1()
            .flex()
            .items_start()
            .gap_1()
            .rounded_md()
            .bg(rgb(ui.field))
            .hover(move |s| s.bg(rgb(ui.hover)))
            .child(open)
            .child(remove)
    }
}

/// The time of an entry of today, otherwise its date.
fn clock(time: f64, now: SystemTime) -> String {
    let time = show_time(SystemTime::UNIX_EPOCH + Duration::from_secs_f64(time));
    let now = show_time(now);
    match (time.split_once(' '), now.split_once(' ')) {
        (Some((day, clock)), Some((today, _))) => if day == today { clock } else { day }.into(),
        _ => time,
    }
}

impl ChildWindow for InboxWindow {
    fn drag(&mut self) -> &mut TitleDrag {
        &mut self.drag
    }
}

impl Render for InboxWindow {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = Theme::get(cx).ui();
        let root = Self::root(&self.focus, cx)
            .id("inbox-window")
            .role(Role::Group)
            .aria_label(tr("Inbox"))
            .capture_key_down(cx.listener(Self::key));
        let root = self.follow_drag(root, w, cx);
        let list = div()
            .id("alerts")
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(self.notes.notice.clone().map(|text| {
                div()
                    .id("inbox-notice")
                    .spoken(text.clone())
                    .p_2()
                    .text_color(rgb(ui.muted))
                    .child(text)
            }))
            .children((0..self.rows.len()).map(|i| self.row(i, w, cx)))
            .children(crate::scrollbar::vertical(&self.scroll, cx));
        let body = div().flex().flex_col().flex_1().min_h_0().p_3().child(list);
        Self::edges(root.child(self.bar(w, cx)).child(body), w, cx)
    }
}

#[test]
fn a_row_shows_the_time_today_and_the_date_before() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let shown = show_time(now);
    let (_, time) = shown.split_once(' ').unwrap();
    assert_eq!(clock(1_700_000_000., now), time);
    let before = clock(1_700_000_000. - 3. * 86_400., now);
    assert_eq!((before.len(), before.contains(':')), (10, false));
}
