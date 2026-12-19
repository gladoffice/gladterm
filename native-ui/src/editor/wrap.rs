//! GPUI wraps an already shaped line. Programming fonts can place a blank
//! advance on '-' and draw the entire arrow from '>' with a negative bearing.
//! Keep the original layout for editing, but shape the visible rows separately
//! when a wrap splits an operator.
use super::Draft;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, Element, ElementId, Entity, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, StyledText, Window, prelude::*, size,
};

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
        let mut breaks = Vec::new();
        let mut start = 0;
        let mut split = false;
        for line in layout.line_layouts() {
            for at in line.wrap_boundaries() {
                let index = start + line.runs()[at.run_ix].glyphs[at.glyph_ix].index;
                breaks.push(index);
                let byte = self.base + index;
                split |= byte > 0
                    && byte < source.byte_len()
                    && source.byte(byte - 1).is_ascii_punctuation()
                    && source.byte(byte).is_ascii_punctuation();
            }
            start += line.len() + 1;
        }
        if !split {
            return None;
        }
        let mut rows = draft
            .styled_code(layout.wrapped_text(), self.base, &breaks, cx)
            .into_any_element();
        rows.prepaint_as_root(
            bounds.origin,
            size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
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
