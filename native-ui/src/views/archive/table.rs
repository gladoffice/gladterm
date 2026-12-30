//! An open archive in Editor, with the look of the detail view of Files.
use super::{
    super::{
        Color, Load, UiColors, Views,
        data::byte_size,
        explorer::{row_height, title, title_bar, value},
        icons,
        inspection::Inspection,
        look::Column,
        notice, tip, tr,
    },
    Listing, Row,
};
use gpui::{
    ClipboardItem, Context, Div, Role, Stateful, Window, div, prelude::*, px, rgb, uniform_list,
};
use std::{ops::Range, path::Path};

impl Row {
    /// With the target of a link, for the tooltip.
    fn whole(&self) -> String {
        match &self.target {
            Some(target) => format!("{} -> {target}", self.name),
            None => self.name.to_string(),
        }
    }

    fn render(&self, index: usize, ui: UiColors, cx: &Context<Views>) -> Stateful<Div> {
        let size = if self.is_dir {
            String::new()
        } else {
            byte_size(self.size)
        };
        let whole = self.whole();
        let kind = if self.is_dir {
            tr("Folder")
        } else {
            size.as_str()
        };
        let name = self.name.clone();
        div()
            .id(("entry", index))
            .role(Role::ListItem)
            .aria_label(format!("{whole}, {kind}"))
            .aria_position_in_set(index)
            .h(row_height(cx))
            .w_full()
            .flex()
            .items_center()
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(ui.hover)))
            .tooltip(tip(whole))
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(name.to_string()));
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .px_2()
                    .child(div().mr(px(6.)).flex_none().child(icons::entry(
                        // The theme only compares the name.
                        Path::new(&*self.name),
                        self.is_dir,
                        false,
                        Color(ui.panel).is_light(),
                        cx,
                    )))
                    .child(crate::tabs::path_end(self.name.clone()))
                    .when(self.target.is_some(), |d| {
                        let mark = crate::icon!("link", 12.).text_color(rgb(ui.muted));
                        d.child(mark.ml_1().flex_none())
                    }),
            )
            .child(value(Column::Size, Column::Size.width(), size))
    }
}

impl Views {
    fn archive_rows(
        &mut self,
        range: Range<usize>,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let Some(Load::Ready(page)) = &self.page else {
            return Vec::new();
        };
        let Some(Inspection::Archive {
            listing: Ok(listing),
            ..
        }) = page.inspection()
        else {
            return Vec::new();
        };
        range
            .map(|index| listing.rows[index].render(index, ui, cx))
            .collect()
    }

    pub(in crate::views) fn archive_table(
        &self,
        listing: &Result<Listing, String>,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Div {
        let pane = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .children(self.extract_buttons(ui, cx))
            .children(self.notice.as_ref().map(|text| notice(ui, text)));
        let listing = match listing {
            Ok(listing) => listing,
            Err(message) => return pane.child(notice(ui, message)),
        };
        let pane = pane.children(listing.notice.map(|text| notice(ui, text)));
        if listing.rows.is_empty() {
            return pane;
        }
        let scroll = &self.viewport.archive;
        pane.child(
            title_bar(ui, cx)
                .flex()
                .child(title(Column::Name, ui).flex_1().min_w_0())
                .child(
                    title(Column::Size, ui)
                        .flex_none()
                        .w(px(Column::Size.width().into())),
                ),
        )
        .child(crate::speech::list(
            tr("Archive"),
            listing.rows.len(),
            uniform_list(
                "archive-entries",
                listing.rows.len(),
                cx.processor(move |views, range, _: &mut Window, cx| {
                    views.archive_rows(range, ui, cx)
                }),
            )
            .track_scroll(scroll)
            .flex_1()
            .min_h_0(),
        ))
        .children(crate::scrollbar::vertical(scroll, cx))
    }
}
