use super::{ChatView, Client, Layout};
use crate::worker::rich::Gutter;
use gladterm_plugin::ActivityState;
use gpui::Context;
use std::rc::Rc;

pub(super) fn activity_badge(state: ActivityState) -> (&'static str, u32, u32) {
    match state {
        ActivityState::Pending => ("PENDING", 0xffd08f, 0x453526),
        ActivityState::Started => ("STARTED", 0xa3ceff, 0x243b56),
        ActivityState::Running => ("RUNNING", 0x9dcfff, 0x204366),
        ActivityState::Finished => ("FINISHED", 0x7dd3fc, 0x123f5c),
        ActivityState::Failed => ("FAILED", 0xffacb3, 0x522837),
        ActivityState::Attention => ("CHECK", 0xffbf94, 0x583524),
        ActivityState::Unknown => ("UNKNOWN", 0xc3cfde, 0x344354),
    }
}

/// Mark a folded run of calls that needs a look. A finished one stays plain.
pub(super) fn activity_glyph(state: ActivityState) -> Option<(gpui::Div, u32)> {
    let color = activity_badge(state).1;
    Some(match state {
        ActivityState::Running => (crate::icon!("circle-fill", 8.), color),
        ActivityState::Failed | ActivityState::Attention => {
            (crate::icon!("triangle-exclamation-point", 14.), color)
        }
        _ => return None,
    })
}

pub(super) fn diff_background(gutter: Gutter) -> Option<u32> {
    match gutter {
        Gutter::Hunk => Some(0x20324b),
        Gutter::Patch { added: true, .. }
        | Gutter::Diff {
            old: None,
            new: Some(_),
        } => Some(0x153630),
        Gutter::Patch { added: false, .. }
        | Gutter::Diff {
            old: Some(_),
            new: None,
        } => Some(0x38232e),
        _ => None,
    }
}

pub(super) fn chevron(folded: bool) -> gpui::Div {
    if folded {
        crate::icon!("chevron-right", 14.)
    } else {
        crate::icon!("chevron-down", 14.)
    }
}

impl ChatView {
    pub(super) fn change_view(
        &mut self,
        source: &Rc<Layout>,
        cx: &mut Context<Client>,
        change: impl FnOnce(&mut Layout, usize),
    ) {
        // A live update can replace the rows between painting and clicking.
        if Rc::ptr_eq(source, &self.layout) {
            change(Rc::make_mut(&mut self.layout), self.blocks.len());
            self.selection = None;
            self.reflow(self.layout.len(self.blocks.len()));
            cx.notify();
        }
    }
}
