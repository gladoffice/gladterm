//! Places that depend on the space left by the terminal or window controls.
use super::*;

/// Free space beside the strip, as beside the text of the terminal.
const SIDE: f32 = 20.;

pub(crate) fn tab(
    width: f32,
    owner: AnyWeakEntity,
    seen: impl FnOnce(&App) -> Seen,
    cx: &mut App,
) -> Option<Div> {
    // Leave room for the name, mark, activity dot and close button.
    let width = (width - 116.).min(72.);
    if width < 24. {
        return None;
    }
    row(Place::Tab, width, 24., owner, seen, cx).map(|row| {
        row.items_center()
            .ml_1()
            .overflow_hidden()
            .max_w(px(width))
            .h(px(24.))
    })
}

/// Use only the space left after laying out the tabs and all their controls.
pub(crate) fn toolbar(
    owner: AnyWeakEntity,
    seen: impl FnOnce() -> Seen,
    cx: &App,
) -> Option<AnyElement> {
    (!placed(Place::Toolbar, cx).is_empty()).then(|| {
        remaining(Place::Toolbar, owner, seen())
            .flex_1()
            .min_w_0()
            .h(px(32.))
            .into_any_element()
    })
}

pub(crate) fn corner(
    owner: AnyWeakEntity,
    seen: impl FnOnce() -> Seen,
    cx: &App,
) -> Option<AnyElement> {
    (!placed(Place::Corner, cx).is_empty()).then(|| {
        remaining(Place::Corner, owner, seen())
            .absolute()
            .top_0()
            .left_0()
            // In line with the messages, beside the scroll bar.
            .right_6()
            .bottom_3()
            .into_any_element()
    })
}

fn remaining(place: Place, owner: AnyWeakEntity, seen: Seen) -> impl IntoElement + Styled {
    canvas(
        move |bounds, w, cx| {
            let width = f32::from(bounds.size.width);
            let height = f32::from(bounds.size.height);
            let corner = place == Place::Corner;
            if width < 96. || height < 24. || !bounds.intersects(&w.content_mask().bounds) {
                return None;
            }
            let width = if corner { width * 0.4 } else { width }.min(192.);
            let height = if corner { height * 0.5 } else { height }.min(96.);
            let row = row(place, width, height, owner, |_| seen, cx)?;
            let mut element = div()
                .size_full()
                .flex()
                .justify_end()
                .overflow_hidden()
                .when(corner, |s| s.items_end())
                .child(
                    row.items_center()
                        .max_w(px(width))
                        .max_h(px(height))
                        .overflow_hidden(),
                )
                .into_any_element();
            element.prepaint_as_root(
                bounds.origin,
                bounds.size.map(gpui::AvailableSpace::Definite),
                w,
                cx,
            );
            Some(element)
        },
        |_, element, w, cx| {
            if let Some(mut element) = element {
                element.paint(w, cx);
            }
        },
    )
}

/// Reserve a single band once a participating plugin has used this pane.
/// While a question is open the band stays empty and the PTY keeps its size.
pub(crate) fn strip(
    width: f32,
    owner: AnyWeakEntity,
    waiting: impl FnOnce(&App) -> bool,
    seen: impl FnOnce(&App) -> Seen,
    cx: &mut App,
) -> Option<(f32, Div)> {
    let host = host(cx)?;
    if placed(Place::Strip, cx).is_empty() {
        return None;
    }
    let height = f32::from(cx.global::<Preferences>().plugin_strip_height);
    let slot = (Place::Strip, owner.entity_id());
    let content = if waiting(cx) {
        None
    } else {
        row(Place::Strip, width - 2. * SIDE, height, owner, seen, cx)
    };
    if content.is_none() {
        let used = host
            .read(cx)
            .plugins
            .iter()
            .filter(|plugin| plugin.has(Place::Strip) && plugin.stopped.is_none())
            .take(TOGETHER)
            .any(|plugin| {
                plugin
                    .run
                    .as_ref()
                    .and_then(|run| run.slots.get(&slot))
                    .is_some_and(|shown| shown.used)
            });
        if !used {
            return None;
        }
    }
    Some((
        height,
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(height))
            .px(px(SIDE))
            .overflow_hidden()
            .children(content.map(|row| row.items_center())),
    ))
}
