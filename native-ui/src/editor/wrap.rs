//! GPUI wraps an already shaped line. Programming fonts can place a blank
//! advance on '-' and draw the entire arrow from '>' with a negative bearing.
//! Keep the original layout for editing, but shape the visible rows separately
//! when a wrap splits an operator.
use super::Draft;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, Element, ElementId, Entity, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, StyledText, Window, prelude::*, size,
};

/// Whether a break divides an operator, so that each row needs a shape of its own.
pub(crate) fn splits_operator(breaks: &[usize], byte: impl Fn(usize) -> Option<u8>) -> bool {
    let mark = |at| byte(at).is_some_and(|byte| byte.is_ascii_punctuation());
    breaks.iter().any(|&at| at > 0 && mark(at - 1) && mark(at))
}

pub(super) fn text(styled: StyledText, base: usize, cx: &Context<Draft>) -> AnyElement {
    let prefs = cx.global::<crate::theme::Preferences>();
    if !prefs.editor_wrap || !prefs.editor_ligatures {
        return styled.into_any_element();
    }
    WrappedCode {
        styled,
        base,
        draft: cx.entity(),
    }
    .into_any_element()
}

struct WrappedCode {
    styled: StyledText,
    base: usize,
    draft: Entity<Draft>,
}

impl Element for WrappedCode {
    type RequestLayoutState = ();
    type PrepaintState = Option<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        self.styled.request_layout(id, inspector, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.styled
            .prepaint(id, inspector, bounds, state, window, cx);
        let layout = self.styled.layout();
        let draft = self.draft.read(cx);
        let source = draft.file();
        let lines = layout.line_layouts();
        let mut breaks = Vec::new();
        let mut start = 0;
        // A row of text from right to left can take another direction alone. Such a
        // line wraps again in the copy.
        let mut width = AvailableSpace::MaxContent;
        for line in &lines {
            if let Some(wrap) = line.wrap_width.filter(|_| line.has_rtl()) {
                width = AvailableSpace::Definite(wrap);
            } else {
                breaks.extend(line.row_starts().map(|at| start + at));
            }
            start += line.len() + 1;
        }
        if !splits_operator(&breaks, |at| {
            let at = self.base + at;
            (at < source.byte_len()).then(|| source.byte(at))
        }) {
            return None;
        }
        let mut text = layout.text();
        for &at in breaks.iter().rev() {
            text.insert(at, '\n');
        }
        let mut rows = draft
            .styled_code(text, self.base, &breaks, cx)
            .into_any_element();
        rows.prepaint_as_root(
            bounds.origin,
            size(width, AvailableSpace::MaxContent),
            window,
            cx,
        );
        Some(rows)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut (),
        rows: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(rows) = rows {
            rows.paint(window, cx);
        } else {
            self.styled
                .paint(id, inspector, bounds, state, &mut (), window, cx);
        }
    }
}
