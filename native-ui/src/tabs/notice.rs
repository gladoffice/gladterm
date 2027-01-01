//! Results of tools that belong to the window, such as a saved picture. A
//! notice never takes keyboard focus.
use super::{
    Action, Tabs,
    board::{Message, MessagePlace, Moving},
    terminal_picture::file_png,
};
use crate::speech::Spoken;
use crate::{
    button::button,
    context_menu::popup,
    i18n::{msg, tr},
    platform::{files, text::copied},
    theme::Theme,
    update::Updates,
};
use gladterm_control::commands::notification::Urgency;
use gpui::{
    ClipboardItem, Context, Image, ImageFormat, MouseButton, Role, Task, accesskit::Live, div,
    prelude::*, px, relative, rgb,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

enum Subject {
    Plain,
    Picture(PathBuf),
    Color(u32),
    Update,
    /// Sent by a program or the user, not by GladTerm.
    Message {
        number: u64,
        origin: String,
        place: MessagePlace,
    },
}

/// Reads all bytes, so build it in the background.
pub(super) fn png_item(bytes: Vec<u8>) -> ClipboardItem {
    Image::from_bytes(ImageFormat::Png, bytes).into()
}

struct Expiry {
    at: Instant,
    _clock: Task<()>,
}

impl Expiry {
    fn new(at: Instant, cx: &Context<Tabs>) -> Self {
        let clock = cx.spawn(async move |this, cx| {
            async_io::Timer::at(at).await;
            let _ = this.update(cx, |tabs, cx| tabs.set_notice(None, cx));
        });
        Self { at, _clock: clock }
    }
}

pub(super) struct Notice {
    message: String,
    subject: Subject,
    // Errors, warnings and work in progress stay.
    expiry: Option<Expiry>,
}

impl Notice {
    pub(super) fn message(message: String) -> Self {
        Self {
            message,
            subject: Subject::Plain,
            expiry: None,
        }
    }

    /// A new picture, with what can be done with it.
    pub(super) fn created(path: PathBuf, cx: &Context<Tabs>) -> Self {
        let message = msg("Created {}", &[&path.display()]);
        Self::result(message, Subject::Picture(path), cx)
    }

    fn result(message: String, subject: Subject, cx: &Context<Tabs>) -> Self {
        Self {
            message,
            subject,
            expiry: Some(Expiry::new(Instant::now() + Duration::from_secs(10), cx)),
        }
    }
}

impl Tabs {
    pub(super) fn set_notice(&mut self, notice: Option<Notice>, cx: &mut Context<Self>) {
        self.notice = notice;
        cx.notify();
    }

    /// Show where a picture went, or why there is none.
    pub(super) fn finish_screenshot(
        &mut self,
        result: anyhow::Result<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let notice = match result {
            Ok(path) => {
                let message = msg("Screenshot saved to {}", &[&path.display()]);
                Notice::result(message, Subject::Picture(path), cx)
            }
            Err(e) => Notice::message(msg("Could not save screenshot. {}", &[&tr(&e.to_string())])),
        };
        self.set_notice(Some(notice), cx);
    }

    /// Show a message from the command line. It never replaces a result of
    /// GladTerm or a message that is more important.
    pub(super) fn show_notification(&mut self, message: &Message, cx: &mut Context<Self>) -> bool {
        let critical = message.urgency == Urgency::Critical;
        let free = self.has_room(critical);
        if free {
            let subject = Subject::Message {
                number: message.number,
                origin: message.origin(),
                place: message.place.clone(),
            };
            let text = match &message.text {
                Some(text) => format!("{}\n{text}", message.title),
                None => message.title.clone(),
            };
            let mut notice = Notice::result(text, subject, cx);
            if critical {
                notice.expiry = None;
            }
            self.set_notice(Some(notice), cx);
        }
        free
    }

    fn has_room(&self, critical: bool) -> bool {
        self.notice.as_ref().is_none_or(|notice| {
            matches!(notice.subject, Subject::Message { .. })
                && (critical || notice.expiry.is_some())
        })
    }

    /// Hand over the message in the window if it goes to another one. Its number
    /// joins the others.
    pub(super) fn release_notice(
        &mut self,
        moving: &Moving,
        numbers: &mut Vec<u64>,
    ) -> Option<Notice> {
        self.notice.take_if(|notice| match &mut notice.subject {
            Subject::Message { number, place, .. } => {
                let goes = place.follow(moving);
                numbers.extend(goes.then_some(*number));
                goes
            }
            _ => false,
        })
    }

    /// The clock of the other window does not reach this one. The time stays.
    pub(super) fn receive_notice(&mut self, mut notice: Notice, cx: &mut Context<Self>) {
        if self.has_room(notice.expiry.is_none()) {
            notice.expiry = notice.expiry.map(|old| Expiry::new(old.at, cx));
            self.set_notice(Some(notice), cx);
        }
    }

    /// Hide a message that the user has opened.
    pub(super) fn hide_notification(&mut self, id: u64, cx: &mut Context<Self>) {
        self.take_back_notification(id, cx);
        self.program_notice_opened(id, cx);
    }

    /// Hide a message that leaves the list.
    pub(super) fn take_back_notification(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.shows_message(id) {
            self.clear_notice(cx);
        }
    }

    pub(super) fn shows_message(&self, id: u64) -> bool {
        self.notice.as_ref().is_some_and(
            |notice| matches!(notice.subject, Subject::Message { number, .. } if number == id),
        )
    }

    /// The pane that a message leads to is gone.
    pub(super) fn report_closed(&mut self, cx: &mut Context<Self>) {
        self.show_result(tr("Session closed").into(), cx);
    }

    pub(super) fn show_result(&mut self, message: String, cx: &mut Context<Self>) {
        let notice = Notice::result(message, Subject::Plain, cx);
        self.set_notice(Some(notice), cx);
    }

    /// The user canceled. Take back any sign of progress.
    pub(super) fn clear_notice(&mut self, cx: &mut Context<Self>) {
        self.set_notice(None, cx);
    }

    pub(crate) fn show_message(&mut self, message: String, cx: &mut Context<Self>) {
        self.set_notice(Some(Notice::message(message)), cx);
    }

    /// Take back a message whose reason is gone, if it is still there.
    pub(super) fn clear_message(&mut self, message: &str, cx: &mut Context<Self>) {
        if self.notice.as_ref().is_some_and(|n| n.message == message) {
            self.clear_notice(cx);
        }
    }

    pub(super) fn show_progress(&mut self, message: &'static str, cx: &mut Context<Self>) {
        self.set_notice(Some(Notice::message(tr(message).into())), cx);
    }

    /// Add a sentence to the current notice and keep it until dismissed.
    pub(super) fn warn_notice(&mut self, warning: &'static str, cx: &mut Context<Self>) {
        if let Some(notice) = &mut self.notice {
            notice.message = format!("{}\n{}", notice.message, tr(warning));
            notice.expiry = None;
            cx.notify();
        }
    }

    pub(super) fn finish_color(&mut self, result: anyhow::Result<u32>, cx: &mut Context<Self>) {
        let notice = match result {
            Ok(color) => {
                let hex = format!("#{color:06x}");
                cx.write_to_clipboard(ClipboardItem::new_string(hex.clone()));
                Notice::result(msg("Copied {}", &[&hex]), Subject::Color(color), cx)
            }
            Err(e) => Notice::message(msg("Could not pick a color. {}", &[&tr(&e.to_string())])),
        };
        self.set_notice(Some(notice), cx);
    }

    pub(super) fn finish_update_check(&mut self, cx: &mut Context<Self>) {
        let updates = cx.global::<Updates>();
        let notice = updates.message().map(|message| {
            if updates.failed() {
                Notice::message(message)
            } else if updates.newer().is_some() {
                Notice::result(message, Subject::Update, cx)
            } else {
                Notice::result(message, Subject::Plain, cx)
            }
        });
        self.set_notice(notice, cx);
    }

    /// The viewer in Editor limits the size of a picture. The system has no such limit.
    pub(super) fn open_tall_picture(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let open = cx.background_spawn(async move { files::open_default(&path) });
        cx.spawn(async move |this, cx| {
            if let Err(e) = open.await {
                let _ = this.update(cx, |tabs, cx| {
                    tabs.set_notice(Some(Notice::message(e.to_string())), cx);
                });
            }
        })
        .detach();
    }

    fn copy_picture(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let read = cx.background_spawn(async move { Ok(png_item(file_png(&path)?)) });
        self.copy_item(read, cx);
    }

    /// Copy a picture once its file or its pixels are read.
    pub(super) fn copy_item(
        &mut self,
        read: Task<anyhow::Result<ClipboardItem>>,
        cx: &mut Context<Self>,
    ) {
        let number = crate::grid::begin_copy();
        cx.spawn(async move |this, cx| {
            let item = read.await;
            let _ = this.update(cx, |tabs, cx| {
                let notice = match item {
                    // The user copied something else in the meantime.
                    Ok(_) if !crate::grid::is_last_copy(number) => return,
                    Ok(item) => {
                        if copied(item, cx) {
                            Notice::result(tr("Image copied.").into(), Subject::Plain, cx)
                        } else {
                            Notice::message(tr("The clipboard is busy. Copy again.").into())
                        }
                    }
                    Err(e) => Notice::message(e.to_string()),
                };
                tabs.set_notice(Some(notice), cx);
            });
        })
        .detach();
    }

    pub(super) fn render_notice(&self, notice: &Notice, cx: &Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx);
        let ui = theme.ui_on(theme.toolbar);
        let action = |label: &'static str| {
            button(label, tr(label))
                .flex_none()
                .px_2()
                .rounded_md()
                .text_color(rgb(ui.link))
                .hover(|s| s.bg(rgb(ui.hover)))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        };
        let close = action("Close")
            .h(px(22.))
            .flex()
            .items_center()
            .child(crate::icon!("x", 15.))
            .on_click(cx.listener(|tabs, _, _, cx| tabs.clear_notice(cx)));
        let actions = match &notice.subject {
            Subject::Picture(path) => {
                let copy = path.display().to_string();
                let (open, image, folder) = (path.clone(), path.clone(), path.clone());
                Some(
                    div()
                        .flex()
                        .flex_wrap()
                        .child(action("Open").child(tr("Open")).on_click(cx.listener(
                            move |tabs, _, w, cx| {
                                tabs.clear_notice(cx);
                                tabs.choose_action(Action::OpenPicture(open.clone()), w, cx);
                            },
                        )))
                        .child(action("Copy path").child(tr("Copy path")).on_click(
                            move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                            },
                        ))
                        .child(action("Copy image").child(tr("Copy image")).on_click(
                            cx.listener(move |tabs, _, _, cx| tabs.copy_picture(image.clone(), cx)),
                        ))
                        .child(
                            action("Open containing folder")
                                .child(tr("Open containing folder"))
                                .on_click(move |_, _, cx| cx.reveal_path(&folder)),
                        ),
                )
            }
            Subject::Update => Some(
                div()
                    .flex()
                    .child(action("Details").child(tr("Details")).on_click(cx.listener(
                        |tabs, _, w, cx| {
                            tabs.clear_notice(cx);
                            tabs.open_update(w, cx);
                        },
                    ))),
            ),
            Subject::Message { number, place, .. } => {
                let (number, place) = (*number, place.clone());
                Some(
                    div()
                        .flex()
                        .child(action("Open").child(tr("Open")).on_click(cx.listener(
                            move |tabs, _, w, cx| {
                                let action = Action::OpenMessage(number, place.clone());
                                tabs.choose_action(action, w, cx);
                            },
                        ))),
                )
            }
            _ => None,
        };
        let origin = match &notice.subject {
            Subject::Message { origin, .. } => Some(
                div()
                    .text_size(crate::theme::pane_text(cx))
                    .text_color(rgb(ui.muted))
                    .child(origin.clone()),
            ),
            _ => None,
        };
        let label = match &notice.subject {
            Subject::Message { origin, .. } => format!("{origin}\n{}", notice.message),
            _ => notice.message.clone(),
        };
        let swatch = match notice.subject {
            Subject::Color(color) => Some(
                div()
                    .flex_none()
                    .mt(px(2.))
                    .size(px(18.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(rgb(ui.border))
                    .bg(rgb(color)),
            ),
            _ => None,
        };
        popup(cx)
            .id("window-notice")
            .role(Role::Status)
            .occlude()
            .absolute()
            .top(px(crate::BAR + 8.))
            .right(px(16.))
            .max_w(relative(0.9))
            .line_height(px(22.))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .pl_2()
                    .children(swatch)
                    .child(
                        div()
                            .id("notice-text")
                            .spoken(crate::platform::shortcuts::words(label))
                            .announced(Live::Polite)
                            .flex_1()
                            .min_w_0()
                            .whitespace_normal()
                            .children(origin)
                            .child(notice.message.clone()),
                    )
                    .child(close),
            )
            .children(actions)
    }
}
