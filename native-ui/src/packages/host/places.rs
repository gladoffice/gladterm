//! Places that depend on the space left by the terminal or window controls.
use super::*;

/// Free space beside the strip, as beside the text of the terminal.
const SIDE: f32 = 20.;

/// Leave room for the name, mark, activity dot and close button.
fn tab_room(width: f32) -> Option<f32> {
    let width = (width - 116.).min(72.);
    (width >= 24.).then_some(width)
}

/// Whether plugins can draw in a tab of this width.
pub(crate) fn offers_tab(width: f32, cx: &App) -> bool {
    is_used(Place::Tab, cx) && tab_room(width).is_some()
}

pub(crate) fn tab(
    width: f32,
    owner: AnyWeakEntity,
    seen: impl FnOnce(&App) -> Seen,
    cx: &mut App,
) -> Option<Div> {
    let width = tab_room(width)?;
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
    is_used(Place::Toolbar, cx).then(|| {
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
    is_used(Place::Corner, cx).then(|| {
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

/// The terminal needs the room of a short pane itself.
fn band(height: f32, strip: f32, used: bool) -> f32 {
    if used && height >= 180. + strip {
        strip
    } else {
        0.
    }
}

/// Whether plugins drew in the strip of this pane. `None` if they have not
/// answered for it yet.
fn strip_used(owner: EntityId, cx: &App) -> Option<bool> {
    placed(Place::Strip, cx)
        .filter_map(|(plugin, _)| plugin.run.as_ref()?.slots.get(&(Place::Strip, owner)))
        .filter(|shown| shown.answered)
        .map(|shown| shown.used)
        .reduce(|a, b| a || b)
}

/// The height that the strip takes from a pane of this height. A pane that no
/// plugin has answered for yet probably gets the same as the others.
pub(crate) fn strip_height(owner: Option<EntityId>, height: f32, cx: &App) -> f32 {
    let used = owner.and_then(|owner| strip_used(owner, cx));
    let used = used.unwrap_or_else(|| {
        placed(Place::Strip, cx)
            .flat_map(|(plugin, _)| plugin.run.iter().flat_map(|run| &run.slots))
            .any(|((place, _), shown)| *place == Place::Strip && shown.used)
    });
    let strip = cx.global::<Preferences>().plugin_strip_height;
    band(height, strip.into(), used)
}

/// Reserve a single band once a participating plugin has used this pane.
/// While a question is open the band stays empty and the PTY keeps its size.
pub(crate) fn strip(
    (width, pane): (f32, f32),
    owner: AnyWeakEntity,
    waiting: impl FnOnce(&App) -> bool,
    seen: impl FnOnce(&App) -> Seen,
    cx: &mut App,
) -> Option<(f32, Div)> {
    let height = f32::from(cx.global::<Preferences>().plugin_strip_height);
    if band(pane, height, true) == 0. || !is_used(Place::Strip, cx) {
        return None;
    }
    let id = owner.entity_id();
    let content = if waiting(cx) {
        None
    } else {
        row(Place::Strip, width - 2. * SIDE, height, owner, seen, cx)
    };
    if content.is_none() && strip_used(id, cx) != Some(true) {
        return None;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pane_loses_the_strip_when_it_gets_short() {
        assert_eq!(band(228., 48., true), 48.);
        assert_eq!(band(227., 48., true), 0.);
        assert_eq!(band(800., 48., false), 0.);
        // A grid of this height gets its room either way.
        for grid in [100., 179., 180., 181., 400.] {
            let strip = band(grid + 48., 48., true);
            assert_eq!(band(grid + strip, 48., true), strip, "{grid}");
        }
    }
}
