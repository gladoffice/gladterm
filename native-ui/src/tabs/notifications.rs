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
use std::time::{Duration, SystemTime};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cursor {
    Clear,
    /// A newer alert of a session keeps the cursor of the last.
    Row(Source),
}

#[derive(Default)]
pub(super) struct List {
    cursor: Option<Cursor>,
    scroll: ScrollHandle,
    /// The pointer is on the panel.
    pub over: bool,
}

#[derive(Debug, PartialEq)]
enum Key {
    Clear,
    Open(Source),
    Close,
    Stay,
}

impl List {
    fn key(&mut self, e: &KeyDownEvent, rows: &[Source]) -> Key {
        let k = &e.keystroke;
        let key = k.key.as_str();
        let back = key == "tab" && k.modifiers == Modifiers::shift();
        if !back && k.modifiers != Modifiers::default()
            || e.is_held && !matches!(key, "up" | "down")
        {
            return Key::Stay;
        }
        let row = match self.cursor {
            Some(Cursor::Row(source)) => rows.iter().position(|row| *row == source),
            _ => None,
        };
        let last = rows.len().saturating_sub(1);
        let next = match (key, row) {
            ("escape", _) => return Key::Close,
            ("enter" | "space", Some(i)) => return Key::Open(rows[i]),
            ("enter" | "space", None) if self.cursor == Some(Cursor::Clear) => return Key::Clear,
            ("tab", Some(_)) => {
                self.cursor = Some(Cursor::Clear);
                return Key::Stay;
            }
            ("down", Some(i)) if i < last => i + 1,
            ("up", Some(i)) if i > 0 => i - 1,
            ("up", _) | ("end", _) => last,
            ("down" | "home" | "tab", _) => 0,
            _ => return Key::Stay,
        };
        self.cursor = rows.get(next).copied().map(Cursor::Row);
        self.scroll.scroll_to_item(next);
        Key::Stay
    }
}

impl Tabs {
    fn notification_list(&mut self) -> Option<&mut List> {
        match self.popup_mut()? {
            Popup::Notifications(list) => Some(list),
            Popup::Tools(_) => None,
        }
    }

    pub(super) fn notifications_content(&self, keyboard: bool, cx: &App) -> List {
        let first = keyboard.then(|| self.notes(cx).list.first().map(|note| note.source));
        List {
            cursor: first.flatten().map(Cursor::Row),
            ..Default::default()
        }
    }

    pub(super) fn notifications_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.keys.lookup(&e.keystroke) == Some(Cmd::Notifications) {
            // The key that opened the list can still be held.
            if !e.is_held {
                self.dismiss_menu(w, cx);
            }
            return;
        }
        let notes = self.notes(cx).list;
        let rows: Vec<_> = notes.iter().map(|note| note.source).collect();
        let Some(list) = self.notification_list() else {
            return;
        };
        match list.key(e, &rows) {
            Key::Clear => self.clear_all_notifications(cx),
            Key::Open(source) => {
                if let Some(note) = notes.iter().find(|note| note.source == source) {
                    self.open_notification(note.number, true, w, cx);
                }
            }
            Key::Close => self.dismiss_menu(w, cx),
            Key::Stay => cx.notify(),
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
                    .when(list.cursor == Some(Cursor::Clear), |s| {
                        ring(s, cx).aria_active_descendant()
                    })
                    .on_click(cx.listener(|tabs, _, _, cx| tabs.clear_all_notifications(cx)))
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
            let current = list.cursor == Some(Cursor::Row(note.source));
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
                let name = about.name.as_deref();
                session_line::lines(
                    line(session_line::name(name, about.number, cx), time),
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

    #[test]
    fn keys_move_between_the_rows_and_the_button() {
        let rows = [Source::Session(4), Source::Message(7), Source::Session(2)];
        let mut list = List::default();
        let mut press = |key: &'static str, rows: &[Source]| {
            let event = KeyDownEvent {
                keystroke: Keystroke::parse(key).unwrap(),
                is_held: false,
                prefer_character_input: false,
            };
            (list.key(&event, rows), list.cursor)
        };
        let row = |i: usize| (Key::Stay, Some(Cursor::Row(rows[i])));
        assert_eq!(press("enter", &rows), (Key::Stay, None));
        for (key, i) in [
            ("down", 0),
            ("down", 1),
            ("end", 2),
            ("down", 0),
            ("up", 2),
            ("home", 0),
        ] {
            assert_eq!(press(key, &rows), row(i), "{key}");
        }
        assert_eq!(press("tab", &rows), (Key::Stay, Some(Cursor::Clear)));
        assert_eq!(press("enter", &rows).0, Key::Clear);
        assert_eq!(press("shift-tab", &rows), row(0));
        assert_eq!(press("enter", &rows).0, Key::Open(rows[0]));
        // The selected one left the list.
        assert_eq!(press("enter", &rows[1..]).0, Key::Stay);
        assert_eq!(press("down", &rows[1..]), row(1));
        assert_eq!(press("down", &[]), (Key::Stay, None));
        assert_eq!(press("escape", &[]).0, Key::Close);
    }
}
