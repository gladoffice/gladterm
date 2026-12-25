//! Notifications of macOS and Windows, which GPUI can also withdraw.
use gpui::{App, SystemNotification};

/// `opened` gets the tag of a notification that the user clicks. The icon of the
/// app never has a badge here.
pub fn show(
    notification: SystemNotification,
    _badge: bool,
    opened: fn(&str, &mut App),
    cx: &mut App,
) {
    // Installing it again replaces the same handler.
    cx.on_system_notification_response(move |response, cx| opened(&response.tag, cx));
    cx.show_system_notification(notification);
}

pub fn withdraw(tag: &str, cx: &mut App) {
    cx.dismiss_system_notification(tag).detach();
}
