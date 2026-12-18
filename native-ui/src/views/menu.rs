//! Commands belong to the loaded page and disappear with it.
use super::{Kind, Load, Page, Preview, Views};
pub(super) use crate::context_menu::Actions as Menu;
use gpui::{ClipboardItem, Context, KeyDownEvent, MouseDownEvent, Window};

#[derive(Clone, Copy)]
pub(super) enum ViewerAction {
    Row(usize),
    Line(usize),
    Location(usize),
    Page,
    Path,
    RelativePath,
    Refresh,
}

impl Preview {
    pub(super) fn line_number(&self, index: usize) -> u64 {
        if self.doc.text_part.is_some() {
            self.doc.rows[index].line
        } else {
            index as u64 + 1
        }
    }
}

impl Views {
    pub(super) fn open_viewer_menu(
        &mut self,
        index: usize,
        event: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Load::Ready(Page::Preview(page))) = self.pages.get_mut(&Kind::Editor) else {
            return;
        };
        let Some(file) = self.file.as_deref() else {
            return;
        };
        w.prevent_default();
        cx.stop_propagation();
        w.focus(&self.editor_focus, cx);
        let mut items = vec![
            ("Copy row", "Ctrl+C", Some(ViewerAction::Row(index))),
            ("Copy line number", "", Some(ViewerAction::Line(index))),
        ];
        if page.doc.page_text.is_some() {
            items.push(("Copy page", "", Some(ViewerAction::Page)));
        }
        items.extend([
            ("Copy path", "", file.to_str().map(|_| ViewerAction::Path)),
            (
                "Copy path & line #",
                "",
                file.to_str().map(|_| ViewerAction::Location(index)),
            ),
            (
                "Copy relative path",
                "",
                file.strip_prefix(&self.root)
                    .ok()
                    .and_then(|p| p.to_str())
                    .map(|_| ViewerAction::RelativePath),
            ),
            ("Refresh", "", Some(ViewerAction::Refresh)),
        ]);
        page.menu = Some(Menu::new(event.position, items));
        cx.notify();
    }

    pub(super) fn viewer_menu_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(Load::Ready(Page::Preview(page))) = self.pages.get_mut(&Kind::Editor) else {
            return false;
        };
        let Some(menu) = &mut page.menu else {
            return false;
        };
        w.prevent_default();
        cx.stop_propagation();
        if let Some(action) = menu.key(event, cx) {
            self.viewer_command(action, w, cx);
        }
        cx.notify();
        true
    }

    pub(super) fn viewer_command(
        &mut self,
        action: Option<ViewerAction>,
        _w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Load::Ready(Page::Preview(page))) = self.pages.get_mut(&Kind::Editor) else {
            return;
        };
        // A menu from the last paint can outlive its page.
        if page.menu.take().is_none() {
            return;
        }
        cx.notify();
        let text = match action {
            None => return,
            Some(ViewerAction::Row(i)) => {
                page.copied = Some(i);
                page.doc.rows[i].copy_text()
            }
            Some(ViewerAction::Location(i)) => format!(
                "{}#L{}",
                self.file.as_ref().unwrap().display(),
                page.line_number(i)
            ),
            Some(ViewerAction::Line(i)) => page.line_number(i).to_string(),
            Some(ViewerAction::Page) => page.doc.page_text.clone().unwrap(),
            Some(ViewerAction::Path) => self.file.as_ref().unwrap().display().to_string(),
            Some(ViewerAction::RelativePath) => self
                .file
                .as_ref()
                .unwrap()
                .strip_prefix(&self.root)
                .unwrap()
                .display()
                .to_string(),
            Some(ViewerAction::Refresh) => return self.refresh(Kind::Editor, cx),
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
}
