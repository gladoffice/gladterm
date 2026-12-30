//! Notifications of Linux desktops. GPUI cannot withdraw them there and keeps a
//! thread for each. This uses one connection, which starts with the first one.
use async_channel::{Receiver, Sender};
use futures_lite::{StreamExt, future};
use gpui::{App, AppContext as _, Global, SharedString, SystemNotification};
use std::{collections::HashMap, num::NonZeroU32};
use zbus::{
    Connection, MatchRule, Message, MessageStream, fdo,
    message::{Flags, Type},
    zvariant::{DynamicType, Value},
};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// The action of a click on the notification itself.
const DEFAULT: &str = "default";

enum Order {
    /// And whether it stays in the list of the desktop after its popup.
    Show(SystemNotification, bool),
    Withdraw(SharedString),
    /// Withdraw all. The sender drops when that is done.
    End(Sender<()>),
}

struct Desktop(Sender<Order>);
impl Global for Desktop {}

/// `opened` gets the tag of a notification that the user clicks. The first call
/// decides which function that is. Docks count what stays in the list of the
/// desktop, so without `badge` nothing does.
pub fn show(
    notification: SystemNotification,
    badge: bool,
    opened: fn(&str, &mut App),
    cx: &mut App,
) {
    if !cx.has_global::<Desktop>() {
        let (sender, orders) = async_channel::unbounded();
        let (clicks, clicked) = async_channel::unbounded::<SharedString>();
        cx.background_spawn(serve(orders, clicks)).detach();
        cx.spawn(async move |cx| {
            while let Ok(tag) = clicked.recv().await {
                cx.update(|cx| opened(&tag, cx));
            }
        })
        .detach();
        cx.on_app_quit(|cx| {
            let (done, ended) = async_channel::bounded(1);
            order(Order::End(done), cx);
            async move {
                let _ = ended.recv().await;
            }
        })
        .detach();
        cx.set_global(Desktop(sender));
    }
    order(Order::Show(notification, badge), cx);
}

pub fn withdraw(tag: &str, cx: &mut App) {
    order(Order::Withdraw(SharedString::new(tag)), cx);
}

fn order(order: Order, cx: &App) {
    if let Some(desktop) = cx.try_global::<Desktop>() {
        let _ = desktop.0.try_send(order);
    }
}

/// Show a message of `gladterm` that nobody would see otherwise.
pub async fn notify(message: &str) -> zbus::Result<()> {
    let bus = Connection::session().await?;
    let body = body("GladTerm", "gladterm", "GladTerm", message, &[], true);
    bus.call_method(Some(NAME), PATH, Some(NAME), "Notify", &body)
        .await?;
    Ok(())
}

fn body<'a>(
    app: &'a str,
    icon: &'a str,
    title: &'a str,
    text: &str,
    actions: &'a [&'a str],
    keep: bool,
) -> impl serde::Serialize + DynamicType + use<'a> {
    // Most desktops read the text as markup, including links.
    let text = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let mut hints = HashMap::<&str, Value>::new();
    if !keep {
        hints.insert("transient", true.into());
    }
    (app, 0_u32, icon, title, text, actions, hints, -1_i32)
}

/// Connect for the first notification, and again for the next one after the
/// connection was lost.
async fn serve(orders: Receiver<Order>, clicks: Sender<SharedString>) {
    while let Ok(order) = orders.recv().await {
        if let Order::Show(..) = order
            && let Err(e) = follow(order, &orders, &clicks).await
        {
            eprintln!("Desktop notifications unavailable. {e}");
        }
    }
}

enum Next {
    Order(Order),
    Message(Message),
}

async fn follow(
    first: Order,
    orders: &Receiver<Order>,
    clicks: &Sender<SharedString>,
) -> zbus::Result<()> {
    let bus = Connection::session().await?;
    // Replies and signals in the order in which they were sent.
    let mut messages = MessageStream::from(&bus);
    let signals = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(NAME)?
        .path(PATH)?
        .interface(NAME)?
        .build();
    fdo::DBusProxy::new(&bus)
        .await?
        .add_match_rule(signals)
        .await?;
    let app = std::env::current_exe().unwrap_or_default();
    let app = app.file_name().unwrap_or_default().to_string_lossy();
    let mut notices = Notices::default();
    let mut ending = None;
    let mut next = Next::Order(first);
    loop {
        match next {
            Next::Order(Order::Show(notice, keep)) => {
                // The new one takes the place of the old one with its tag.
                if let Some(place) = notices.withdraw(&notice.tag) {
                    close(&bus, place).await?;
                }
                let actions = [DEFAULT, DEFAULT];
                let call = Message::method_call(PATH, "Notify")?
                    .destination(NAME)?
                    .interface(NAME)?
                    .build(&body(&app, "", &notice.title, &notice.body, &actions, keep))?;
                notices.asked(notice.tag, call.primary_header().serial_num());
                bus.send(&call).await?;
            }
            Next::Order(Order::Withdraw(tag)) => {
                if let Some(place) = notices.withdraw(&tag) {
                    close(&bus, place).await?;
                }
            }
            Next::Order(Order::End(done)) => {
                ending = Some(done);
                for place in notices.withdraw_all() {
                    close(&bus, place).await?;
                }
            }
            Next::Message(message) => match notices.receive(&message) {
                Some(Event::Close(place)) => close(&bus, place).await?,
                Some(Event::Click(tag)) => _ = clicks.try_send(tag),
                None => {}
            },
        }
        // The rest closes after its replies. GPUI limits how long that can take.
        if ending.is_some() && notices.0.is_empty() {
            return Ok(());
        }
        let order = async {
            if ending.is_some() {
                return future::pending().await;
            }
            orders.recv().await.ok().map(|order| Ok(Next::Order(order)))
        };
        let message = async { Some(messages.next().await?.map(Next::Message)) };
        match future::or(order, message).await {
            Some(event) => next = event?,
            None => return Ok(()),
        }
    }
}

async fn close(bus: &Connection, (service, id): Place) -> zbus::Result<()> {
    let call = Message::method_call(PATH, "CloseNotification")?
        .destination(service)?
        .interface(NAME)?
        .with_flags(Flags::NoReplyExpected)?
        .build(&id)?;
    bus.send(&call).await
}

/// The unique bus name of the service that shows a notification, and its number
/// there. Another service that takes over later counts from the start.
type Place = (String, u32);

struct Notice {
    tag: SharedString,
    /// Of the call that shows it.
    serial: NonZeroU32,
    /// Known after the reply.
    place: Option<Place>,
    /// Before the reply.
    withdrawn: bool,
}

#[derive(Debug, PartialEq)]
enum Event {
    Close(Place),
    Click(SharedString),
}

#[derive(Default)]
struct Notices(Vec<Notice>);

impl Notices {
    fn asked(&mut self, tag: SharedString, serial: NonZeroU32) {
        self.0.push(Notice {
            tag,
            serial,
            place: None,
            withdrawn: false,
        });
    }

    /// Returns what to close now. Without a reply yet, `receive` returns it.
    fn withdraw(&mut self, tag: &str) -> Option<Place> {
        let i = self.0.iter().position(|n| n.tag == tag && !n.withdrawn)?;
        if self.0[i].place.is_none() {
            self.0[i].withdrawn = true;
            return None;
        }
        self.0.swap_remove(i).place
    }

    /// Returns what to close now. `receive` returns the others.
    fn withdraw_all(&mut self) -> Vec<Place> {
        let (shown, mut asked): (Vec<_>, _) = std::mem::take(&mut self.0)
            .into_iter()
            .partition(|n| n.place.is_some());
        for notice in &mut asked {
            notice.withdrawn = true;
        }
        self.0 = asked;
        shown.into_iter().filter_map(|n| n.place).collect()
    }

    fn receive(&mut self, message: &Message) -> Option<Event> {
        let header = message.header();
        let sender = header.sender()?.as_str();
        let body = message.body();
        let shown =
            |id| move |n: &Notice| n.place.as_ref().is_some_and(|p| p.0 == sender && p.1 == id);
        match message.message_type() {
            Type::MethodReturn | Type::Error => {
                let serial = header.reply_serial()?;
                let i = self.0.iter().position(|n| n.serial == serial)?;
                let Ok(id) = body.deserialize::<u32>() else {
                    self.0.swap_remove(i);
                    return None;
                };
                let place = (sender.to_owned(), id);
                if self.0[i].withdrawn {
                    self.0.swap_remove(i);
                    return Some(Event::Close(place));
                }
                self.0[i].place = Some(place);
                None
            }
            Type::Signal if header.interface()?.as_str() == NAME => {
                match header.member()?.as_str() {
                    "ActionInvoked" => {
                        let (id, action): (u32, &str) = body.deserialize().ok()?;
                        let notice = self.0.iter().find(|n| shown(id)(n))?;
                        (action == DEFAULT).then(|| Event::Click(notice.tag.clone()))
                    }
                    "NotificationClosed" => {
                        let (id, _): (u32, u32) = body.deserialize().ok()?;
                        self.0.retain(|n| !shown(id)(n));
                        None
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVICE: &str = ":1.7";

    #[test]
    fn request_markup_reaches_the_desktop_as_literal_text() {
        let data = body("app", "", "title", "Run: <b> & </b>", &[], true);
        let fields = serde_json::to_value(data).unwrap();
        assert_eq!(fields[4], "Run: &lt;b&gt; &amp; &lt;/b&gt;");
    }

    fn ask(notices: &mut Notices, tag: &'static str) -> Message {
        let call = Message::method_call(PATH, "Notify").unwrap();
        let call = call.build(&()).unwrap();
        notices.asked(tag.into(), call.primary_header().serial_num());
        call
    }

    fn reply(call: &Message, id: u32) -> Message {
        let reply = Message::method_return(&call.header()).unwrap();
        reply.sender(SERVICE).unwrap().build(&id).unwrap()
    }

    fn click(sender: &str, id: u32) -> Message {
        let signal = Message::signal(PATH, NAME, "ActionInvoked").unwrap();
        let signal = signal.sender(sender).unwrap();
        signal.build(&(id, DEFAULT)).unwrap()
    }

    #[test]
    fn a_withdrawal_before_the_reply_closes_the_notification_after_it() {
        let mut notices = Notices::default();
        let (first, second) = (ask(&mut notices, "a"), ask(&mut notices, "b"));
        assert_eq!(notices.withdraw("a"), None);
        let place = (SERVICE.to_owned(), 4);
        let close = Some(Event::Close(place));
        assert_eq!(notices.receive(&reply(&first, 4)), close);
        assert_eq!(notices.receive(&reply(&second, 5)), None);
        assert_eq!(notices.withdraw("b"), Some((SERVICE.to_owned(), 5)));
        assert!(notices.0.is_empty());
    }

    #[test]
    fn the_end_waits_for_the_replies() {
        let mut notices = Notices::default();
        let calls = ["a", "b", "c"].map(|tag| ask(&mut notices, tag));
        notices.receive(&reply(&calls[0], 4));
        notices.withdraw("b");
        let place = |id| (SERVICE.to_owned(), id);
        assert_eq!(notices.withdraw_all(), [place(4)]);
        for (call, id) in [(&calls[1], 5), (&calls[2], 6)] {
            assert!(!notices.0.is_empty());
            let close = Some(Event::Close(place(id)));
            assert_eq!(notices.receive(&reply(call, id)), close);
        }
        assert!(notices.0.is_empty());
    }

    #[test]
    fn only_the_service_that_shows_a_notification_can_report_a_click() {
        let mut notices = Notices::default();
        let call = ask(&mut notices, "a");
        notices.receive(&reply(&call, 4));
        assert_eq!(notices.receive(&click(":1.8", 4)), None);
        assert_eq!(notices.receive(&click(SERVICE, 5)), None);
        let opened = Some(Event::Click("a".into()));
        assert_eq!(notices.receive(&click(SERVICE, 4)), opened);
        let closed = Message::signal(PATH, NAME, "NotificationClosed").unwrap();
        let closed = closed.sender(SERVICE).unwrap();
        notices.receive(&closed.build(&(4_u32, 2_u32)).unwrap());
        assert!(notices.0.is_empty());
    }
}
