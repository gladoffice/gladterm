//! Choose the font of text on a picture.
use super::{drawing::Shape, editor::ImageEditor};
use crate::{
    chat_view::Draft,
    fonts::{MONO, SANS},
    i18n::tr,
    tabs::{Families, input_menu, tip},
    theme::UiColors,
};
use gpui::{
    Context, Div, Entity, KeyDownEvent, Modifiers, MouseButton, SharedString, Subscription, Window,
    anchored, deferred, div, prelude::*, px, rgb,
};

/// Rows that fit in the menu.
const ROWS: usize = 8;

pub(super) struct FontMenu {
    pub(super) field: Entity<Draft>,
    families: Families,
    _update: Subscription,
}

/// The fonts of GladTerm come first.
fn group(name: &str) -> usize {
    let mut bundled = SANS.iter().chain(&MONO);
    (bundled.position(|family| *family == name)).unwrap_or(SANS.len() + MONO.len())
}

impl ImageEditor {
    /// The font of the selected or open text, or of the next one.
    fn family(&self) -> SharedString {
        match self.chosen().map(|object| &object.shape) {
            Some(Shape::Text { font, .. }) => font.clone(),
            _ => self.font.clone(),
        }
    }

    fn open_fonts(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| Draft::pane_field("Font name", cx).localized());
        w.focus(&field.read(cx).focus.clone(), cx);
        let update = cx.observe(&field, |editor, field, cx| {
            let field = field.read(cx);
            if let Some(menu) = &mut editor.font_menu
                && !field.composing()
            {
                let query = field.text().trim().to_lowercase();
                (menu.families).search(query, &editor.typefaces.names, group);
                cx.notify();
            }
        });
        let mut families = Families::default();
        families.rank(&self.typefaces.names, group);
        families.go_to(&self.typefaces.names, &self.family());
        self.font_menu = Some(FontMenu {
            field,
            families,
            _update: update,
        });
        cx.notify();
    }

    fn close_fonts(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.font_menu = None;
        w.focus(&self.focus, cx);
        cx.notify();
    }

    fn choose_font(&mut self, name: SharedString, w: &mut Window, cx: &mut Context<Self>) {
        self.close_fonts(w, cx);
        self.font = name.clone();
        let set = |shape: &mut Shape| {
            if let Shape::Text { font, .. } = shape {
                *font = name;
            }
        };
        self.restyle(None, |object| set(&mut object.shape), cx);
    }

    fn font_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.font_menu else {
            return;
        };
        if e.prefer_character_input
            || e.keystroke.modifiers != Modifiers::default()
            || menu.field.read(cx).canceling_composition()
        {
            return;
        }
        match e.keystroke.key.as_str() {
            "escape" | "tab" => self.close_fonts(w, cx),
            "enter" => {
                if let Some(id) = menu.families.current() {
                    let name = self.typefaces.names[id].clone();
                    self.choose_font(name.into(), w, cx);
                }
            }
            key if menu.families.step(key, ROWS) => cx.notify(),
            _ => return,
        }
        w.prevent_default();
        cx.stop_propagation();
    }

    pub(super) fn font_button(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let family = self.family();
        let open = self.font_menu.is_some();
        // The name gives way in a narrow pane, so the row does not wrap.
        let button = crate::button::button("text-font", tr("Font name"))
            .aria_expanded(open)
            .tooltip(tip(family.clone()))
            .min_h(px(24.))
            .w_full()
            .px(px(4.))
            .flex()
            .items_center()
            .gap(px(2.))
            .rounded_md()
            .when(open, |button| button.bg(rgb(ui.selected)))
            .hover(move |button| button.bg(rgb(ui.hover)))
            .child(div().flex_1().min_w_0().truncate().child(family))
            .child(crate::icon!("chevron-down", 12.).flex_none())
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_hover(cx.listener(|editor, over: &bool, _, _| editor.over_font_button = *over))
            .on_click(cx.listener(|editor, _, w, cx| {
                if editor.font_menu.is_some() {
                    editor.close_fonts(w, cx);
                } else {
                    editor.open_fonts(w, cx);
                }
            }));
        div()
            .relative()
            .flex_grow(1.)
            .flex_shrink(1.)
            .flex_basis(px(24.))
            .min_w(px(24.))
            .max_w(px(180.))
            .child(button)
            .children(
                self.font_menu
                    .as_ref()
                    .map(|menu| self.font_list(menu, ui, cx)),
            )
    }

    fn font_list(&self, menu: &FontMenu, ui: UiColors, cx: &Context<Self>) -> Div {
        let family = self.family();
        let list = (menu.families).list(ROWS, ui, cx, move |editor: &mut Self, i, cx| {
            let menu = editor.font_menu.as_ref()?;
            let name = SharedString::from(editor.typefaces.names[menu.families.at(i)?].clone());
            let row = menu.families.row(i, name.clone(), name == family, ui);
            Some(row.on_click(cx.listener(move |editor, _, w, cx| {
                editor.choose_font(name.clone(), w, cx);
            })))
        });
        let popup = crate::context_menu::popup(cx)
            .id("text-fonts")
            .occlude()
            .w(px(300.))
            .gap_1()
            .capture_key_down(cx.listener(Self::font_key))
            .on_mouse_down_out(cx.listener(|editor, _, w, cx| {
                // The button closes its own menu on click.
                if !editor.over_font_button && !input_menu::active(w, cx) {
                    editor.close_fonts(w, cx);
                }
            }))
            .child(menu.field.clone())
            .child(list);
        div().absolute().left_0().top_full().child(
            deferred(anchored().snap_to_window_with_margin(px(6.)).child(popup)).with_priority(2),
        )
    }
}
