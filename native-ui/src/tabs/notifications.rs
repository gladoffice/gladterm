//! The list below the bell in the title bar. It shows what `board` collects and
//! the user has not read yet, and keeps no copy of it.
use super::{
    Tabs,
    board::{Note, Source, Text, alert_label, status},
    preview::Popup,
    session_line::{self, line},
    session_title,
    titles::{Mark, shown_path},
    toolbar::menu_tip,
};
use crate::{
    button::{button, disabled, ring},
    context_menu::{self, MENU_MARGIN, popup},
    i18n::tr,
    speech::Spoken,
    theme::{Theme, pane_text, ui_width},
    views::show_time,
};
use gladterm_control::Action as Cmd;
use gpui::{
    App, Context, Div, FocusHandle, FontWeight, KeyDownEvent, Modifiers, MouseButton, Role,
    ScrollHandle, SharedString, Stateful, Window, anchored, deferred, div, point, prelude::*, px,
    rgb,
};
use std::{
    cell::RefCell,
    time::{Duration, SystemTime},
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cursor {
    Clear,
    /// A newer alert of a session keeps the cursor of the last.
    Row(Source),
}

#[derive(Default)]
pub(super) struct List {
    /// Keys and Clear all mean what the user sees, not what has arrived since.
    shown: RefCell<Shown>,
    scroll: ScrollHandle,
    /// The pointer is on the panel.
    pub over: bool,
}

/// The rows as last drawn, as number and source, and the selection.
#[derive(Default)]
struct Shown {
    rows: Vec<(u64, Source)>,
    cursor: Option<Cursor>,
}

impl Shown {
    fn selected(&self) -> Option<usize> {
        let Some(Cursor::Row(source)) = self.cursor else {
            return None;
        };
        self.rows.iter().position(|(_, row)| *row == source)
    }

    /// The next row takes the place of a selected one that is gone.
    fn update(&mut self, rows: Vec<(u64, Source)>) {
        let at = self.selected();
        self.rows = rows;
        if let Some(at) = at
            && self.selected().is_none()
        {
            let row = self.rows.get(at).or(self.rows.last());
            self.cursor = row.map(|(_, source)| Cursor::Row(*source));
        }
    }
}

#[derive(Debug, PartialEq)]
enum Key {
    Clear,
    Open(u64),
    Close,
    Stay,
}

impl List {
    fn key(&mut self, e: &KeyDownEvent) -> Key {
        let k = &e.keystroke;
        let key = k.key.as_str();
        let back = key == "tab" && k.modifiers == Modifiers::shift();
        if !back && k.modifiers != Modifiers::default()
            || e.is_held && !matches!(key, "up" | "down")
        {
            return Key::Stay;
        }
        let shown = self.shown.get_mut();
        let last = shown.rows.len().saturating_sub(1);
        let next = match (key, shown.selected()) {
            ("escape", _) => return Key::Close,
            ("enter" | "space", Some(i)) => return Key::Open(shown.rows[i].0),
            ("enter" | "space", None) if shown.cursor == Some(Cursor::Clear) => return Key::Clear,
            ("tab", Some(_)) => {
                shown.cursor = Some(Cursor::Clear);
                return Key::Stay;
            }
            ("down", Some(i)) if i < last => i + 1,
            ("up", Some(i)) if i > 0 => i - 1,
            ("up", _) | ("end", _) => last,
            ("down" | "home" | "tab", _) => 0,
            _ => return Key::Stay,
        };
        let row = shown.rows.get(next);
        shown.cursor = row.map(|(_, source)| Cursor::Row(*source));
        self.scroll.scroll_to_item(next);
        Key::Stay
    }
}

/// What the list shows of these.
fn rows(notes: &[Note]) -> Vec<(u64, Source)> {
    notes
        .iter()
        .map(|note| (note.number, note.source))
        .collect()
}

impl Tabs {
    fn notification_list(&mut self) -> Option<&mut List> {
        match self.popup_mut()? {
            Popup::Notifications(list) => Some(list),
            Popup::Tools(_) => None,
        }
    }

    pub(super) fn notifications_content(&self, keyboard: bool, cx: &App) -> List {
        let rows = rows(&self.notes(cx).list);
        let first = rows.first().filter(|_| keyboard);
        let cursor = first.map(|(_, source)| Cursor::Row(*source));
        List {
            shown: Shown { rows, cursor }.into(),
            ..Default::default()
        }
    }

    pub(super) fn notifications_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.keys.pressed(e) == Some(Cmd::Notifications) {
            // The key that opened the list can still be held.
            if !e.is_held {
                self.dismiss_menu(w, cx);
            }
            return;
        }
        let Some(list) = self.notification_list() else {
            return;
        };
        match list.key(e) {
            Key::Clear => self.clear_shown_notifications(cx),
            Key::Open(number) => self.open_notification(number, true, w, cx),
            Key::Close => self.dismiss_menu(w, cx),
            Key::Stay => cx.notify(),
        }
    }

    fn clear_shown_notifications(&mut self, cx: &mut Context<Self>) {
        if let Some(list) = self.notification_list() {
            let rows = &list.shown.get_mut().rows;
            let numbers: Vec<_> = rows.iter().map(|(number, _)| *number).collect();
            self.clear_notifications(&numbers, cx);
            cx.notify();
        }
    }

    fn open_notification(
        &mut self,
        number: u64,
        keyboard: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // It can leave the list between two frames.
        if let Some(action) = self.notification_action(number) {
            self.run_popup(action, keyboard, w, cx);
        }
    }

    /// `focus` has the keyboard, if the list is more than a preview.
    pub(super) fn render_notifications(
        &self,
        list: &List,
        focus: Option<&FocusHandle>,
        w: &Window,
        cx: &Context<Self>,
    ) -> Div {
        const HEIGHT: f32 = 560.;
        let ui = Theme::get(cx).ui();
        let notes = self.notes(cx);
        let cursor = {
            let mut shown = list.shown.borrow_mut();
            shown.update(rows(&notes.list));
            shown.cursor
        };
        let bell = self.bell.bounds();
        let room = w.viewport_size();
        let clear = button("clear-notifications", tr("Clear all"))
            .flex_none()
            .px_2()
            .rounded_md()
            .text_color(rgb(ui.link))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .child(tr("Clear all"))
            .map(|s| {
                if notes.list.is_empty() {
                    return disabled(s).opacity(0.4);
                }
                s.hover(|s| s.bg(rgb(ui.hover)))
                    .when(cursor == Some(Cursor::Clear), |s| {
                        ring(s, cx).aria_active_descendant()
                    })
                    .on_click(cx.listener(|tabs, _, _, cx| tabs.clear_shown_notifications(cx)))
            });
        let header = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .pl_2()
            .pb_1()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Notifications")),
            )
            .child(clear);
        let notice = notes.notice.map(|text| {
            div()
                .id("notifications-notice")
                .spoken(text.clone())
                .flex_none()
                .p_2()
                .whitespace_normal()
                .text_color(rgb(ui.muted))
                .child(text)
        });
        let rows = notes.list.iter().map(|note| {
            let current = cursor == Some(Cursor::Row(note.source));
            self.notification_row(note, current, cx)
        });
        let rows = div()
            .id("notification-list")
            .track_scroll(&list.scroll)
            .min_h_0()
            .overflow_y_scroll()
            .children(rows)
            .children(crate::scrollbar::vertical(&list.scroll, cx));
        let panel = popup(cx)
            .id("notifications-panel")
            .role(Role::Group)
            .aria_label(tr("Notifications"))
            .occlude()
            .w(ui_width(cx, 400.).min(room.width - MENU_MARGIN * 2.))
            // It never covers the bell, which would close it.
            .max_h((room.height - bell.bottom() - MENU_MARGIN).min(px(HEIGHT)))
            .when_some(focus, |s, focus| s.track_focus(focus))
            .on_hover(cx.listener(|tabs, over: &bool, w, cx| {
                if let Some(list) = tabs.notification_list() {
                    list.over = *over;
                }
                tabs.update_hover(w, cx);
            }))
            .when(focus.is_none(), |s| {
                s.on_mouse_down_out(cx.listener(|tabs, _, w, cx| tabs.close_launcher(w, cx)))
            })
            .child(header)
            .children(notice)
            .child(rows)
            .child(context_menu::Mark);
        div().absolute().child(
            deferred(
                anchored()
                    .position(point(bell.left() - px(12.), bell.bottom()))
                    .snap_to_window_with_margin(MENU_MARGIN)
                    .child(panel),
            )
            .priority(4),
        )
    }

    fn notification_row(&self, note: &Note, current: bool, cx: &Context<Self>) -> Stateful<Div> {
        let ui = Theme::get(cx).ui();
        let number = note.number;
        let small = pane_text(cx);
        let time = clock(note.time, SystemTime::now());
        let mut details = vec![time.clone()];
        let muted = |text: Div| text.text_size(small).text_color(rgb(ui.muted));
        let (second, message) = match &note.text {
            Text::State(state) => {
                let (text, color) = (alert_label(*state), status(*state, ui).1);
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
                    let new = |text: &&String| !origin.contains(*text);
                    details.extend(Some(&about.program).filter(new).cloned());
                    // A short name such as "1" can be part of something else.
                    details.extend(about.name.clone());
                    details.extend(Some(session).filter(|text| new(&text)));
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
                    .font_weight(FontWeight::SEMIBOLD)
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
                // Under the bell a number alone does not say what it counts.
                let name = about.name.as_ref().unwrap_or(&about.program);
                session_line::lines(
                    line(session_line::name(Some(name), about.number, cx), time),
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
            .tooltip(menu_tip(SharedString::from(program.to_owned())));
        button(("open-notification", number), note.title.clone())
            .aria_description(details.clone())
            .when(current, |s| s.aria_active_descendant())
            .mb_1()
            .p_2()
            .rounded_md()
            .bg(rgb(if current { ui.selected } else { ui.field }))
            .hover(|s| s.bg(rgb(ui.hover)))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .child(
                div().flex().items_center().gap_2().child(logo).child(
                    lines
                        .id(("notification-lines", number))
                        .tooltip(menu_tip(format!("{}  ·  {details}", note.title).into())),
                ),
            )
            // Below the text beside the logo.
            .children(message.map(|message| message.pl(px(26.))))
            .on_click(cx.listener(move |tabs, _, w, cx| {
                tabs.open_notification(number, false, w, cx);
            }))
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Keystroke;

    #[test]
    fn a_row_shows_the_time_today_and_the_date_before() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let shown = show_time(now);
        let (_, time) = shown.split_once(' ').unwrap();
        assert_eq!(clock(1_700_000_000., now), time);
        let before = clock(1_700_000_000. - 3. * 86_400., now);
        assert_eq!((before.len(), before.contains(':')), (10, false));
    }

    fn list(rows: &[(u64, Source)]) -> List {
        let shown = Shown {
            rows: rows.to_vec(),
            cursor: None,
        };
        List {
            shown: shown.into(),
            ..Default::default()
        }
    }

    fn press(list: &mut List, key: &'static str) -> (Key, Option<Cursor>) {
        let event = KeyDownEvent {
            keystroke: Keystroke::parse(key).unwrap(),
            is_held: false,
            prefer_character_input: false,
        };
        (list.key(&event), list.shown.borrow().cursor)
    }

    const ROWS: [(u64, Source); 3] = [
        (9, Source::Session(4)),
        (7, Source::Message(7)),
        (5, Source::Session(2)),
    ];

    fn row(i: usize) -> (Key, Option<Cursor>) {
        (Key::Stay, Some(Cursor::Row(ROWS[i].1)))
    }

    #[test]
    fn keys_move_between_the_rows_and_the_button() {
        let list = &mut list(&ROWS);
        assert_eq!(press(list, "enter"), (Key::Stay, None));
        for (key, i) in [
            ("down", 0),
            ("down", 1),
            ("end", 2),
            ("down", 0),
            ("up", 2),
            ("home", 0),
        ] {
            assert_eq!(press(list, key), row(i), "{key}");
        }
        assert_eq!(press(list, "tab"), (Key::Stay, Some(Cursor::Clear)));
        assert_eq!(press(list, "enter").0, Key::Clear);
        assert_eq!(press(list, "shift-tab"), row(0));
        assert_eq!(press(list, "enter").0, Key::Open(9));
        list.shown.get_mut().update(vec![]);
        assert_eq!(press(list, "down"), (Key::Stay, None));
        assert_eq!(press(list, "escape").0, Key::Close);
    }

    #[test]
    fn the_next_row_replaces_a_selected_one_that_is_gone() {
        let list = &mut list(&ROWS);
        press(list, "home");
        press(list, "down");
        // Enter means the row on screen until the list is drawn again.
        assert_eq!(press(list, "enter").0, Key::Open(7));
        list.shown.get_mut().update(vec![ROWS[0], ROWS[2]]);
        assert_eq!(press(list, "enter"), (Key::Open(5), row(2).1));
        assert_eq!(press(list, "up"), row(0));
        // The last one gives way to the one above it.
        press(list, "end");
        list.shown.get_mut().update(vec![ROWS[0]]);
        assert_eq!(press(list, "enter").0, Key::Open(9));
        // A newer alert of the same session keeps the selection.
        list.shown
            .get_mut()
            .update(vec![(12, Source::Message(12)), (11, ROWS[0].1)]);
        assert_eq!(press(list, "enter").0, Key::Open(11));
        list.shown.get_mut().update(vec![]);
        assert_eq!(press(list, "enter"), (Key::Stay, None));
    }
}
