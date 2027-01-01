//! Reach the buttons of the window with the keyboard. In a terminal every key
//! belongs to the program, so one shortcut takes the keyboard to the bar at the
//! top, and again to those of the pane that had it. Until it leaves, the shared
//! [`button`](crate::button) is a stop, and the keys only move, press or return.
//! Nothing of this exists at other times.
use super::{Action, Mode, Tabs, docks::Item};
use crate::{
    button::{keyboard, reaching, ring, ring_color, set_origin, set_reach, step},
    platform::input::types_character,
};
use gladterm_control::Action as Cmd;
use gpui::{
    App, Context, Div, ElementId, FocusHandle, IntoElement, KeyDownEvent, Modifiers, Role,
    ScrollHandle, Stateful, Subscription, Window, WindowId, prelude::*,
};
use std::time::{Duration, Instant};

/// How long the keyboard may follow a pressed button to another place. Later
/// it was not the button that moved it.
const FOLLOW: Duration = Duration::from_secs(5);
/// A press that was meant for a button that vanished does not count for the one
/// that got the ring instead.
const SETTLE: Duration = Duration::from_millis(400);

pub(super) struct Walk {
    window: WindowId,
    /// The bar at the top of the window, and the pane that the user left.
    top: FocusHandle,
    pane: FocusHandle,
    in_pane: bool,
    /// The button that has the keyboard, or the bar itself.
    at: FocusHandle,
    left: Left,
    /// The user pressed this button, which may take the keyboard elsewhere.
    pressed: Option<Instant>,
    /// The ring came here by itself, because its button vanished.
    moved: Option<Instant>,
    _lost: Subscription,
}

/// The pane that had the keyboard.
#[derive(Clone)]
enum Left {
    Tool(Item),
    Terminal(u64),
    Nothing,
}

pub(super) enum Key {
    Used,
    /// GPUI presses the button.
    Press,
}

impl Walk {
    fn bar(&self) -> &FocusHandle {
        if self.in_pane { &self.pane } else { &self.top }
    }
}

/// Drop the repeats of the key that is down now, such as an Enter that closed a
/// list. What has the keyboard next would take them.
pub(crate) fn swallow_held(w: &Window, cx: &mut App) {
    if let Some(tabs) = w.root::<Tabs>().flatten() {
        cx.defer(move |cx| tabs.update(cx, |tabs, _| tabs.swallow_held = true));
    }
}

impl Tabs {
    /// Whether something else in this window owns the keys.
    fn covered(&self, w: &Window, cx: &App) -> bool {
        self.dialog.is_some()
            || self.panel.is_some()
            || self.view_menu.is_some()
            || self.input_menu.is_some()
            || self.launcher_has_keyboard()
            || self.search.typing()
            || self.question_focused(w)
            || self.active_page().is_some_and(|(_, page)| {
                let page = page.read(cx);
                page.menu.is_some()
                    || matches!(page.mode, Mode::Review { .. } | Mode::Sending { .. })
            })
    }

    /// Take the keyboard to the first button of the window.
    pub(super) fn walk_bars(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, page)) = self.active_page()
            && page.read(cx).composing(cx)
        {
            return page
                .clone()
                .update(cx, |page, cx| page.status(crate::COMPOSING, cx));
        }
        if self.walk.is_some() || self.tool_composing(cx) || self.covered(w, cx) {
            return;
        }
        self.close_launcher(w, cx);
        let selected = self.groups.get(self.group).map(|group| group.selected);
        let tool = self
            .focused_tool(w, cx)
            .or_else(|| self.tools.get(&selected?).cloned());
        let left = match (tool, selected) {
            (Some(item), _) => Left::Tool(item),
            (None, Some(key)) => Left::Terminal(key),
            (None, None) => Left::Nothing,
        };
        let origin = w.focused(cx).filter(|focus| *focus != self.nowhere);
        let window = w.window_handle().window_id();
        set_origin(
            window,
            Some(origin.unwrap_or_else(|| self.panel_focus.clone())),
            cx,
        );
        let top = cx.focus_handle();
        self.walk = Some(Walk {
            window,
            at: top.clone(),
            top,
            pane: cx.focus_handle(),
            in_pane: false,
            left,
            pressed: None,
            moved: None,
            _lost: cx.on_focus_lost(w, |_, w, cx| {
                // Focus that moves while GPUI draws would show only later.
                cx.defer_in(w, Self::stop_is_gone);
            }),
        });
        self.enter_bar(false, w, cx);
        // The buttons are no stops before the next frame.
        cx.on_next_frame(w, |_, w, cx| {
            cx.on_next_frame(w, |tabs, w, cx| {
                if tabs.walk.as_ref().is_some_and(|walk| walk.at == walk.top) {
                    tabs.step_bar(false, w, cx);
                }
            });
        });
    }

    /// Give the keyboard to the bar as a whole, where Enter does nothing.
    fn enter_bar(&mut self, pane: bool, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(walk) = &mut self.walk {
            walk.in_pane = pane;
            walk.at = walk.bar().clone();
            walk.pressed = None;
            w.focus(&walk.at, cx);
            cx.notify();
        }
    }

    /// Move to the next button of this bar. Returns false if it has none.
    fn step_bar(&mut self, back: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(walk) = &mut self.walk else {
            return false;
        };
        // Pass the stops outside of this bar until they repeat.
        let mut first = None;
        loop {
            step(back, w, cx);
            let now = w.focused(cx).filter(|now| *now != walk.at);
            let Some(now) = now.filter(|now| first.as_ref() != Some(now)) else {
                break;
            };
            if walk.bar().contains(&now, w) {
                walk.at = now;
                walk.pressed = None;
                walk.moved = None;
                cx.notify();
                return true;
            }
            first.get_or_insert(now);
        }
        w.focus(&walk.at, cx);
        false
    }

    pub(super) fn end_walk(&mut self, cx: &mut App) {
        if let Some(walk) = self.walk.take() {
            set_origin(walk.window, None, cx);
        }
    }

    fn left_exists(&self) -> bool {
        match self.walk.as_ref().map(|walk| &walk.left) {
            Some(Left::Terminal(key)) => self.pages.iter().any(|(other, _)| other == key),
            Some(Left::Tool(item)) => self.tool_visible(item),
            _ => true,
        }
    }

    /// Return the keyboard to the place that the user left.
    pub(super) fn leave_bars(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(walk) = &self.walk else {
            return;
        };
        let left = walk.left.clone();
        let origin = keyboard(w, cx).filter(|focus| focus.is_rendered(w));
        if origin.is_none() && !self.left_exists() && self.active_page().is_some() {
            // The terminal is gone. What the user types must not reach the one
            // that took its place, so the user chooses a tab here.
            return self.enter_bar(false, w, cx);
        }
        self.end_walk(cx);
        cx.notify();
        match (origin, left) {
            (Some(origin), _) => w.focus(&origin, cx),
            (None, Left::Terminal(key)) if self.pages.iter().any(|(id, _)| *id == key) => {
                self.select_view(key, w, cx);
            }
            (None, Left::Tool(item)) if self.tool_visible(&item) => self.focus_tool(&item, w, cx),
            _ => self.show(w, cx),
        }
    }

    /// The button with the keyboard disappeared.
    fn stop_is_gone(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(walk) = &self.walk else {
            return;
        };
        if !walk.at.is_focused(w) || walk.at.is_rendered(w) {
            return;
        }
        self.replace_stop(w, cx);
    }

    /// Move the ring from a button that vanished to the first one of its bar.
    fn replace_stop(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let pane = self.walk.as_ref().is_some_and(|walk| walk.in_pane);
        self.enter_bar(pane, w, cx);
        if !self.step_bar(false, w, cx) {
            self.enter_bar(false, w, cx);
            self.step_bar(false, w, cx);
        }
        if let Some(walk) = &mut self.walk {
            walk.moved = Some(Instant::now());
        }
    }

    /// The mouse ends the walk. The press then has its usual effect.
    pub(super) fn click_beside_bars(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.walk.is_none() {
            return;
        }
        let origin = keyboard(w, cx);
        self.leave_bars(w, cx);
        if let Some(walk) = &mut self.walk {
            walk.pressed = Some(Instant::now());
            return;
        }
        // The last frame still has the stops, and GPUI focuses one below the
        // pointer.
        cx.defer_in(w, move |tabs, w, cx| {
            if w.focused(cx).is_some_and(|focus| focus.tab_stop) && !tabs.covered(w, cx) {
                tabs.refocus(origin, w, cx);
            }
        });
    }

    /// Before each frame: end the walk if the keyboard went elsewhere, and
    /// keep it on its button if the user did not send it there. Returns
    /// whether the buttons are stops in this frame.
    pub(super) fn follow_walk(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        set_reach(None);
        let Some(walk) = &self.walk else {
            return false;
        };
        let here = walk.at.is_focused(w);
        if self.covered(w, cx) {
            let origin = keyboard(w, cx);
            self.end_walk(cx);
            if here {
                cx.defer_in(w, move |tabs, w, cx| tabs.refocus(origin, w, cx));
            }
            return false;
        }
        if !here {
            if walk.pressed.is_some_and(|at| at.elapsed() < FOLLOW) {
                self.end_walk(cx);
                return false;
            }
            if walk.at.is_rendered(w) {
                w.focus(&walk.at, cx);
            } else {
                // Its button vanished in the last frame.
                let pane = walk.in_pane;
                self.enter_bar(pane, w, cx);
                cx.defer_in(w, Self::replace_stop);
            }
        }
        set_reach(Some(ring_color(cx)));
        true
    }

    /// What a key does on the bars, or None if the keyboard is elsewhere and
    /// does not go there. This runs before the views, so that no key reaches a
    /// program or a list.
    pub(super) fn bar_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Key> {
        let mut used = self.walk_key(e, w, cx);
        // The key that left the bars or a pane can still be held, such as
        // Escape. A command such as Next tab goes on repeating.
        let command = self.keys.pressed(e).map(super::Action::Run);
        let repeats = command.is_some_and(|c| c.repeats());
        if used.is_none() && self.swallow_held && e.is_held && !repeats {
            used = Some(Key::Used);
        }
        self.swallow_held = used.is_some();
        used
    }

    fn walk_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Key> {
        let k = &e.keystroke;
        let shortcut = self.keys.lookup(k) == Some(Cmd::Buttons) && !types_character(e, cx);
        let Some(walk) = &mut self.walk else {
            if !shortcut || !w.is_window_active() || self.covered(w, cx) {
                return None;
            }
            if !e.is_held {
                self.walk_bars(w, cx);
            }
            return Some(Key::Used);
        };
        let plain = k.modifiers == Modifiers::default();
        let shift = k.modifiers == Modifiers::shift();
        match k.key.as_str() {
            "enter" | "space" if plain => {
                if e.is_held {
                    // GPUI presses the button once the key is up.
                    walk.pressed = walk.pressed.map(|_| Instant::now());
                } else if walk.at != *walk.bar()
                    && walk.moved.is_none_or(|at| at.elapsed() > SETTLE)
                {
                    walk.pressed = Some(Instant::now());
                    return Some(Key::Press);
                }
            }
            "tab" if plain || shift => _ = self.step_bar(shift, w, cx),
            "left" | "up" if plain => _ = self.step_bar(true, w, cx),
            "right" | "down" if plain => _ = self.step_bar(false, w, cx),
            "escape" if plain => {
                if !e.is_held {
                    self.leave_bars(w, cx);
                }
            }
            _ if shortcut => {
                if !e.is_held {
                    self.next_bar(w, cx);
                }
            }
            _ => self.leave_for(e, w, cx),
        }
        Some(Key::Used)
    }

    /// Go to the pane, or back to the top. A pane without buttons is skipped.
    fn next_bar(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let pane = self.walk.as_ref().is_some_and(|walk| !walk.in_pane);
        self.enter_bar(pane, w, cx);
        if !self.step_bar(false, w, cx) && pane {
            self.enter_bar(false, w, cx);
            self.step_bar(false, w, cx);
        }
    }

    /// A shortcut of the window works as if the keyboard had never left. Any
    /// other key does nothing.
    fn leave_for(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if types_character(e, cx) {
            return;
        }
        let tab = self.tab_shortcut(k, cx);
        // The others belong to the text with the keyboard.
        let cmd = self.keys.lookup(k);
        let cmd = cmd.filter(|cmd| !cmd.is_grid() && !cmd.is_editor());
        if tab.is_none() && cmd.is_none()
            || e.is_held && !cmd.is_some_and(|cmd| Action::Run(cmd).repeats())
        {
            return;
        }
        self.leave_bars(w, cx);
        if let Some(walk) = &mut self.walk {
            walk.pressed = Some(Instant::now());
        }
        if let Some(tab) = tab {
            self.select_view(self.groups[tab].selected, w, cx);
        } else if let Some(cmd) = cmd {
            self.command(cmd, w, cx);
        }
    }

    /// Mark the bar at the top as the place of its buttons.
    pub(super) fn top_bar(&self, bar: Stateful<Div>, cx: &App) -> Stateful<Div> {
        match &self.walk {
            Some(walk) => bar
                .role(Role::Toolbar)
                .track_focus(&walk.top)
                .focus(|s| ring(s, cx)),
            None => bar,
        }
    }

    /// Mark the pane that the user left, which shows this tool or terminal.
    pub(super) fn pane_bar(
        &self,
        pane: Stateful<Div>,
        tool: Option<&Item>,
        key: Option<u64>,
    ) -> Stateful<Div> {
        let Some(walk) = &self.walk else {
            return pane;
        };
        let left = match &walk.left {
            Left::Tool(item) => tool == Some(item),
            Left::Terminal(id) => tool.is_none() && key == Some(*id),
            Left::Nothing => false,
        };
        pane.when(left, |pane| pane.track_focus(&walk.pane))
    }
}

/// Only the views of this window have stops. The next one may draw right after.
pub(super) fn end_of_stops() -> impl IntoElement {
    gpui::canvas(|_, _, _| set_reach(None), |_, _, _, _| ()).absolute()
}

/// Let the keyboard reach a tab, and scroll its strip when it gets there.
pub(super) fn reach_tab(
    tab: Stateful<Div>,
    key: impl Into<ElementId>,
    index: usize,
    strip: &ScrollHandle,
    w: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    if !reaching() {
        return tab;
    }
    let state = w.use_keyed_state(key, cx, |_, cx| (cx.focus_handle().tab_stop(true), false));
    let (focus, was_inside) = state.read(cx).clone();
    let inside = focus.contains_focused(w, cx);
    if inside != was_inside {
        state.update(cx, |state, _| state.1 = inside);
        if inside {
            let strip = strip.clone();
            w.on_next_frame(move |w, _| {
                strip.scroll_to_item(index);
                w.refresh();
            });
        }
    }
    crate::button::reach(tab).track_focus(&focus)
}
