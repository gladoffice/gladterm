//! Theme editing shares the Settings draft. Only an explicit export writes outside it.
use super::*;
use crate::theme::{
    exchange::{self, Format, Import},
    file_icons::DEFAULT,
    library::Family,
};
use anyhow::Result;
use std::path::Path;

impl Layer {
    pub(super) fn control(self) -> Control {
        match self {
            Self::Ui => Control::Scheme,
            Self::Terminal => Control::TerminalTheme,
            Self::Editor => Control::EditorTheme,
        }
    }
    pub(super) fn len(self) -> usize {
        match self {
            Self::Ui => 10,
            Self::Terminal => 22,
            Self::Editor => 15,
        }
    }
    pub(super) fn preview(self, index: usize) -> Preview {
        match self {
            Self::Ui if index >= 6 => Preview::Chat,
            Self::Editor => Preview::Editor,
            _ => Preview::Terminal,
        }
    }
    pub(super) fn slot(self, p: &mut Parts, index: usize) -> (String, &mut Color) {
        let (label, color) = match self {
            Self::Ui => {
                let t = p.ui.as_mut().unwrap();
                [
                    ("Accent", &mut t.accent),
                    ("Toolbar", &mut t.toolbar),
                    ("Tab", &mut t.tab),
                    ("Status", &mut t.status),
                    ("Text", &mut t.foreground),
                    ("Background", &mut t.background),
                    ("Chat", &mut t.chat),
                    ("Prompt", &mut t.message),
                    ("Composer", &mut t.composer),
                    ("Input", &mut t.input),
                ]
                .into_iter()
                .nth(index)
                .unwrap()
            }
            Self::Terminal => {
                let t = p.terminal.as_mut().unwrap();
                if index >= 6 {
                    return (format!("ANSI {}", index - 6), &mut t.ansi[index - 6]);
                }
                [
                    ("Foreground", &mut t.foreground),
                    ("Background", &mut t.background),
                    ("Cursor", &mut t.cursor),
                    ("Cursor text", &mut t.cursor_text),
                    ("Selection", &mut t.selection),
                    ("Selected text", &mut t.selected_text),
                ]
                .into_iter()
                .nth(index)
                .unwrap()
            }
            Self::Editor => {
                let t = p.editor.as_mut().unwrap();
                let s = &mut t.syntax;
                [
                    ("Foreground", &mut t.foreground),
                    ("Background", &mut t.background),
                    ("Cursor", &mut t.cursor),
                    ("Selection", &mut t.selection),
                    ("Selected text", &mut t.selected_text),
                    ("Line number", &mut t.line_number),
                    ("Active line number", &mut t.active_line_number),
                    ("Current line", &mut t.current_line),
                    ("Keyword", &mut s.keyword),
                    ("Function", &mut s.function),
                    ("Type", &mut s.r#type),
                    ("String", &mut s.string),
                    ("Number", &mut s.number),
                    ("Comment", &mut s.comment),
                    ("Property", &mut s.property),
                ]
                .into_iter()
                .nth(index)
                .unwrap()
            }
        };
        (tr(label).to_owned(), color)
    }
}

impl Editor {
    pub(super) fn theme_id(&self, l: Layer, index: usize) -> String {
        if l == Layer::Editor && index == 0 {
            return FOLLOW.into();
        }
        self.library
            .list(l)
            .nth(index - usize::from(l == Layer::Editor))
            .unwrap()
            .0
            .clone()
    }
    fn base(&self, l: Layer) -> &Family {
        let id = self.options.id(l);
        let id = if id == FOLLOW {
            &self.options.terminal_theme
        } else {
            id
        };
        self.library
            .get(id)
            .filter(|f| f.has(l))
            .unwrap_or_else(|| l.default_family())
    }
    pub(super) fn modified(&self, l: Layer) -> bool {
        let f = self.base(l);
        [false, true].into_iter().any(|light| {
            let p = self.options.paint[usize::from(light)];
            let b = f.parts(light);
            match l {
                Layer::Ui => p.ui != b.ui,
                Layer::Terminal => p.terminal != b.terminal,
                Layer::Editor => p.editor != b.editor,
            }
        })
    }
    pub(super) fn theme_option(&self, l: Layer, index: usize) -> (String, Color) {
        let id = self.theme_id(l, index);
        let light = self.options.is_light();
        if id == FOLLOW {
            return (
                tr("Follow terminal").into(),
                self.base(l).parts(light).editor.unwrap().syntax.keyword,
            );
        }
        let f = self.library.get(&id).unwrap();
        let data = f.parts(light);
        match l {
            Layer::Ui => {
                let t = data.ui.unwrap();
                if id == "classic" {
                    (
                        if light {
                            tr("Classic White")
                        } else {
                            tr("Classic Black")
                        }
                        .into(),
                        t.background,
                    )
                } else if id.starts_with("user:") {
                    (f.name.clone(), t.accent)
                } else {
                    (tr(&f.name).into(), t.accent)
                }
            }
            Layer::Terminal => (f.name.clone(), data.terminal.unwrap().ansi[4]),
            Layer::Editor => (f.name.clone(), data.editor.unwrap().syntax.keyword),
        }
    }
    pub(super) fn edit_layer(&mut self, l: Layer, cx: &mut Context<SettingsWindow>) {
        self.layer = l;
        self.selected = 0;
        self.preview = l.preview(0);
        self.refresh_hex(cx);
    }
    /// Keep the current icons if the theme cannot be read.
    pub(super) fn select_icons(&mut self, id: String) {
        if self.icons.id() != id {
            match self.icon_library.get(&id) {
                Ok(set) => self.icons = Icons::new(&id, set),
                Err(e) => {
                    self.error = Some(format!("{e:#}"));
                    return;
                }
            }
        }
        self.options.file_icons = id;
    }
    pub(super) fn icon_field(&self, cx: &Context<SettingsWindow>) -> Div {
        let ui = self.options.colors().ui();
        let actions = button(cx, ui, tr("Import / export"))
            .flex()
            .items_center()
            .gap_1()
            .h(px(35.))
            .child(crate::icon!("chevron-down", 14.));
        row()
            .flex_1()
            .flex_wrap()
            .items_end()
            .child(
                self.dropdown(Menu::Icons, cx)
                    .min_w(crate::theme::ui_width(cx, 180.))
                    .max_w(crate::theme::ui_width(cx, 260.)),
            )
            .child(self.command(Control::IconActions, actions, cx))
            .child(icon_samples(&self.icons, ui).h(px(35.)))
    }
    pub(in crate::tabs) fn theme_match(&self, control: Control, q: &str) -> bool {
        if control == Control::FileIcons {
            return self
                .icon_library
                .list()
                .any(|(_, name)| name.to_lowercase().contains(q));
        }
        Layer::ALL.into_iter().any(|l| {
            l.control() == control
                && self.library.list(l).any(|(id, f)| {
                    f.name.to_lowercase().contains(q)
                        || (!id.starts_with("user:") && tr(&f.name).to_lowercase().contains(q))
                })
        })
    }
    fn save_copy(&mut self, l: Layer, name: String) -> Result<()> {
        let mut f = self.options.export(name, Some(l));
        if l == Layer::Terminal {
            let base = self.base(l);
            f.light.editor = base.light.editor;
            f.dark.editor = base.dark.editor;
        }
        let id = self.library.add(f)?;
        self.options.set_id(l, id);
        Ok(())
    }
    pub(super) fn preserve_editor(&mut self) -> Result<()> {
        if self.options.editor_theme == FOLLOW && self.modified(Layer::Editor) {
            self.save_copy(
                Layer::Editor,
                self.library.unique(&self.base(Layer::Editor).name),
            )?;
        }
        Ok(())
    }
    pub(super) fn stage_colors(&mut self) -> Result<()> {
        for l in [Layer::Editor, Layer::Terminal, Layer::Ui] {
            if self.modified(l) {
                self.save_copy(l, self.library.unique(&self.base(l).name))?;
            }
        }
        Ok(())
    }
    pub(super) fn theme_field(&self, c: Control, cx: &Context<SettingsWindow>) -> Div {
        let layer = match c {
            Control::Scheme => Layer::Ui,
            Control::TerminalTheme => Layer::Terminal,
            _ => Layer::Editor,
        };
        let ui = self.options.colors().ui();
        let name = format!("{} · {}", tr("Edit colors"), tr(c.name()));
        row()
            .gap_1()
            .min_w_0()
            .flex_1()
            .items_end()
            .child(self.dropdown(Menu::Theme(layer), cx))
            .child(
                crate::button::button(("edit-theme", layer as usize), name.clone())
                    .tooltip(tip(name))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .h(px(35.))
                    .w(px(27.))
                    .when(self.layer == layer, |b| {
                        b.bg(rgb(ui.selected)).text_color(rgb(ui.link))
                    })
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .child(crate::icon!("pencil", 15.))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if s.filtering(cx) {
                            s.select(Page::Appearance, w, cx);
                            if s.filtering(cx) {
                                return;
                            }
                        }
                        s.editor.edit_layer(layer, cx);
                        s.open_dropdown(Menu::Color, w, cx)
                    })),
            )
    }
    pub(super) fn color_tools(&self, cx: &Context<SettingsWindow>) -> Div {
        let ui = self.options.colors().ui();
        let action = button(cx, ui, tr("Edit colors"))
            .tooltip(tip(shortcut("Alt+8")))
            .flex()
            .items_center()
            .gap_1()
            .h(px(40.))
            .child(crate::icon!("chevron-down", 14.));
        row()
            .items_end()
            .mb_3()
            .child(self.dropdown(Menu::Color, cx))
            .child(self.color_field(cx))
            .child(
                crate::button::button("restore-color", tr("Restore color"))
                    .tooltip(tip(tr("Restore color")))
                    .p_2()
                    .mb_1()
                    .rounded_md()
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .child(crate::icon!("rotate-cw", 16.))
                    .on_click(cx.listener(|s, _, _, cx| {
                        let p = &mut s.editor;
                        let mut original = p.base(p.layer).parts(p.options.is_light());
                        *p.color() = *p.layer.slot(&mut original, p.selected).1;
                        p.refresh_hex(cx);
                        cx.notify()
                    })),
            )
            .child(self.command(Control::ThemeActions, action, cx))
    }
}
fn icon_samples(icons: &Icons, ui: UiColors) -> Div {
    let light = Color(ui.panel).is_light();
    row().gap_2().text_color(rgb(ui.muted)).children(
        [
            ("src", true),
            ("docs", true),
            ("main.rs", false),
            ("app.py", false),
            ("index.ts", false),
            ("package.json", false),
            ("README.md", false),
            ("Dockerfile", false),
        ]
        .map(|(name, folder)| icons.draw(Path::new(name), folder, false, light)),
    )
}
fn swatches(theme: &Import) -> Div {
    let modes = theme.modes.into_iter().flatten();
    row().gap_2().children(modes.map(|parts| {
        let code = parts.editor.map(|t| {
            let s = t.syntax;
            [t.background, t.foreground, s.keyword, s.function, s.string]
        });
        let terminal = parts.terminal.map(|t| {
            let [_, red, green, _, blue, ..] = t.ansi;
            [t.background, t.foreground, red, green, blue]
        });
        let colors = code.or(terminal).into_iter().flatten();
        div()
            .flex()
            .flex_none()
            .rounded_sm()
            .overflow_hidden()
            .children(colors.map(|color| div().size(px(16.)).bg(rgb(color.0))))
    }))
}
fn formats(layer: Option<Layer>, action: Action) -> Vec<Format> {
    match layer {
        Some(l) => Format::colors((action == Action::Export).then_some(l)),
        None => Format::icons(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Menu,
    Save,
    Import,
    Export,
    All,
    Rename,
    Delete,
    Reset,
}
impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Menu => tr("Edit colors"),
            Self::Save => tr("Save as…"),
            Self::Import => tr("Import…"),
            Self::Export => tr("Export…"),
            Self::All => tr("Export all colors"),
            Self::Rename => tr("Rename"),
            Self::Delete => tr("Delete"),
            Self::Reset => tr("Restore defaults"),
        }
    }
    fn path(self) -> bool {
        matches!(self, Self::Import | Self::Export | Self::All)
    }
}
pub(super) struct Dialog {
    motion: crate::tabs::dialog::Motion,
    // Colors have three layers. File icons have none.
    layer: Option<Layer>,
    action: Action,
    input: Entity<Draft>,
    error: Option<String>,
    index: usize,
    import: Option<Family>,
    included: [bool; 3],
    // The icon themes in the chosen file. The index selects one.
    icons: Vec<Icons>,
    // The color themes in the file, until the user chooses one.
    themes: Vec<Import>,
    // The only mode in the imported file, if it has just one.
    only_light: Option<bool>,
    format: usize,
    // The save dialog already asked before returning an existing file.
    confirmed: Option<std::path::PathBuf>,
}
impl SettingsWindow {
    pub(super) fn show_themes(
        &mut self,
        layer: Option<Layer>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editor.menu = None;
        self.editor.spectrum = None;
        self.theme_action(layer, Action::Menu, w, cx);
    }
    fn actions(&self, layer: Option<Layer>) -> Vec<Action> {
        let options = &self.editor.options;
        let (mut actions, id) = match layer {
            Some(l) => (
                vec![
                    Action::Save,
                    Action::Import,
                    Action::Export,
                    Action::All,
                    Action::Reset,
                ],
                options.id(l),
            ),
            None => (
                vec![Action::Import, Action::Export],
                options.file_icons.as_str(),
            ),
        };
        if id.starts_with("user:") {
            actions.extend([Action::Rename, Action::Delete]);
        }
        actions
    }
    fn theme_action(
        &mut self,
        layer: Option<Layer>,
        a: Action,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = &mut self.editor;
        if let (Action::Reset, Some(l)) = (a, layer) {
            let kept = if l == Layer::Terminal {
                p.preserve_editor()
            } else {
                Ok(())
            };
            if let Err(e) =
                kept.and_then(|_| p.options.select_family(l, l.default_id(), &p.library))
            {
                p.error = Some(e.to_string());
            }
            self.close_themes(w, cx);
            return;
        }
        let name = match layer {
            Some(l) => p.base(l).name.as_str(),
            None => p.icon_name(),
        };
        let suffix = Format::GladTerm.suffix(layer.is_none());
        let value = match a {
            Action::Rename => name.to_owned(),
            Action::Save => p.library.unique(name),
            Action::All | Action::Export => std::env::home_dir()
                .unwrap_or_default()
                .join(format!("{name}{suffix}"))
                .display()
                .to_string(),
            _ => String::new(),
        };
        let input = field(
            if a.path() {
                tr("Theme file")
            } else {
                tr("Theme name")
            },
            value,
            cx,
        );
        if matches!(a, Action::Menu | Action::Delete) {
            w.focus(&self.focus, cx);
        } else {
            w.focus(&input.read(cx).focus.clone(), cx);
            input.update(cx, |v, cx| v.edit(TextEdit::SelectAll, w, cx));
        }
        p.dialog = Some(Dialog {
            motion: Default::default(),
            layer,
            action: a,
            input,
            error: None,
            index: 0,
            import: None,
            included: [false; 3],
            icons: Vec::new(),
            themes: Vec::new(),
            only_light: None,
            format: 0,
            confirmed: None,
        });
        cx.notify();
    }
    fn close_themes(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let dialog = self.editor.dialog.take();
        self.editor.refresh_hex(cx);
        self.editor.cursor = Some(match dialog.and_then(|d| d.layer) {
            Some(_) => Control::ThemeActions,
            None => Control::IconActions,
        });
        w.focus(&self.focus, cx);
        cx.notify();
    }
    fn confirm_theme(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.editor;
        if p.dialog.as_ref().unwrap().input.read(cx).composing() {
            return;
        }
        let mut d = p.dialog.take().unwrap();
        let text = d.input.read(cx).text().trim().to_owned();
        let a = d.action;
        if a == Action::Menu {
            let action = self.actions(d.layer)[d.index];
            self.theme_action(d.layer, action, w, cx);
            return;
        }
        let result = (|| -> Result<bool> {
            let Some(l) = d.layer else {
                return p.icon_action(&mut d, text);
            };
            match a {
                Action::Save => p.save_copy(l, text)?,
                Action::Import => {
                    if let Some(f) = &d.import {
                        let mut file = f.clone();
                        for k in Layer::ALL {
                            if !d.included[k as usize] {
                                file.clear(k);
                            }
                        }
                        let id = p.library.add(file)?;
                        if d.included[Layer::Terminal as usize]
                            && !d.included[Layer::Editor as usize]
                        {
                            p.preserve_editor()?;
                        }
                        for k in Layer::ALL {
                            if d.included[k as usize] {
                                p.options.select_family(k, &id, &p.library)?;
                            }
                        }
                        // Show the colors that changed.
                        if let Some(light) = d.only_light {
                            p.options.appearance = if light {
                                Appearance::Light
                            } else {
                                Appearance::Dark
                            };
                        }
                    } else {
                        if d.themes.is_empty() {
                            d.themes = exchange::read_colors(Path::new(&text))?;
                            if d.themes.len() > 1 {
                                return Ok(false);
                            }
                        }
                        let theme = d.themes.swap_remove(d.index);
                        d.themes.clear();
                        d.only_light = match theme.modes {
                            [Some(_), None] => Some(false),
                            [None, Some(_)] => Some(true),
                            _ => None,
                        };
                        let name = p.library.unique(&theme.name);
                        let f = Family::complete(name, theme.modes, &p.options.paint);
                        d.included = Layer::ALL.map(|k| f.has(k));
                        d.import = Some(f);
                        return Ok(false);
                    }
                }
                Action::Export | Action::All => {
                    let path = Path::new(&text);
                    let format = formats(d.layer, a)[d.format];
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let suffix = format.suffix(false);
                    let name = name.strip_suffix(suffix).unwrap_or(&name).to_owned();
                    let family = p.options.export(name, (a == Action::Export).then_some(l));
                    let replace = d.confirmed.as_deref() == Some(path);
                    format.write(&family, p.options.is_light(), path, replace)?;
                }
                Action::Rename | Action::Delete => {
                    let old = p.options.id(l).to_owned();
                    let new = if a == Action::Rename {
                        let mut f = p
                            .library
                            .get(&old)
                            .ok_or_else(|| anyhow::anyhow!(msg("Theme not found: {}", &[&old])))?
                            .clone();
                        f.name = text;
                        Some(p.library.add(f)?)
                    } else {
                        if p.options.id(Layer::Terminal) == old {
                            p.preserve_editor()?;
                        }
                        None
                    };
                    p.library.users.retain(|(id, _)| id != &old);
                    for k in Layer::ALL {
                        if p.options.id(k) == old {
                            if let Some(id) = &new {
                                p.options.set_id(k, id.clone())
                            } else {
                                p.options.select_family(k, k.default_id(), &p.library)?;
                            }
                        }
                    }
                }
                _ => unreachable!(),
            }
            Ok(true)
        })();
        match result {
            Ok(done) => {
                d.error = None;
                p.dialog = Some(d);
                if done {
                    self.close_themes(w, cx);
                } else {
                    w.focus(&self.focus, cx);
                }
            }
            Err(e) => {
                d.error = Some(format!("{e:#}"));
                p.dialog = Some(d);
            }
        }
        cx.notify();
    }

    pub(in crate::tabs) fn theme_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(d) = &mut self.editor.dialog else {
            return false;
        };
        let k = e.keystroke.key.as_str();
        let menu = d.action == Action::Menu;
        let count = d.icons.len().max(d.themes.len());
        if d.input.read(cx).composing() {
            return true;
        }
        match k {
            "escape" => self.close_themes(w, cx),
            "enter" if !e.is_held => self.confirm_theme(w, cx),
            "up" | "down" | "tab" if menu || count > 0 => {
                let (i, layer) = (d.index, d.layer);
                let n = if menu {
                    self.actions(layer).len()
                } else {
                    count
                };
                let back = k == "up" || e.keystroke.modifiers.shift;
                self.editor.dialog.as_mut().unwrap().index = (i + if back { n - 1 } else { 1 }) % n;
                cx.notify();
            }
            "up" | "down" if matches!(d.action, Action::Export | Action::All) => {
                let n = formats(d.layer, d.action).len();
                let next = (d.format + if k == "up" { n - 1 } else { 1 }) % n;
                self.choose_format(next, cx);
            }
            _ => return true,
        }
        cx.stop_propagation();
        true
    }
    fn choose_format(&mut self, i: usize, cx: &mut Context<Self>) {
        let d = self.editor.dialog.as_mut().unwrap();
        let formats = formats(d.layer, d.action);
        let [old, new] = [d.format, i].map(|i| formats[i].suffix(d.layer.is_none()));
        d.format = i;
        let path = d.input.read(cx).text();
        let path = format!("{}{new}", path.strip_suffix(old).unwrap_or(path));
        d.input.update(cx, |field, cx| field.set_text(path, cx));
        cx.notify();
    }
    fn browse_theme(&mut self, cx: &mut Context<Self>) {
        let dialog = self.editor.dialog.as_ref().unwrap();
        let input = dialog.input.clone();
        let receiver = if dialog.action == Action::Import {
            let r = cx.prompt_for_paths(gpui::PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some(tr("Import theme").into()),
            });
            cx.background_spawn(async move { Ok(r.await??.and_then(|mut paths| paths.pop())) })
        } else {
            let value = Path::new(input.read(cx).text());
            let home = std::env::home_dir().unwrap_or_default();
            let r = cx.prompt_for_new_path(&home, value.file_name().and_then(|name| name.to_str()));
            cx.background_spawn(async move { r.await? })
        };
        cx.spawn(async move |this, cx| {
            let value: Result<Option<std::path::PathBuf>> = receiver.await;
            let _ = this.update(cx, |s, cx| {
                if let Some(d) = &mut s.editor.dialog
                    && d.input == input
                {
                    match value {
                        Ok(Some(v)) => {
                            input.update(cx, |f, cx| f.set_text(v.display().to_string(), cx));
                            d.confirmed = Some(v);
                        }
                        Ok(None) => return,
                        Err(e) => d.error = Some(format!("{e:#}")),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }
    pub(in crate::tabs) fn theme_dialog(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let p = &self.editor;
        let d = p.dialog.as_ref()?;
        let ui = Theme::get(cx).ui();
        let a = d.action;
        let caption = if a == Action::Menu {
            tr(d.layer.map_or(Control::FileIcons, Layer::control).name())
        } else {
            a.label()
        };
        let mut card = div()
            .max_w_full()
            .flex()
            .flex_col()
            .gap_2()
            .w(px(480.))
            .p_4()
            .border_1()
            .border_color(rgb(ui.border))
            .rounded_lg()
            .shadow_lg()
            .bg(rgb(ui.panel))
            .text_color(rgb(ui.text))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(caption));
        let mut cancel = row().justify_end().child(
            button(cx, ui, tr("Cancel")).on_click(cx.listener(|s, _, w, cx| s.close_themes(w, cx))),
        );
        if a == Action::Menu {
            let layer = d.layer;
            for (i, act) in self.actions(d.layer).into_iter().enumerate() {
                card = card.child(
                    button(cx, ui, act.label())
                        .when(i == d.index, |s| s.bg(rgb(ui.selected)))
                        .on_click(
                            cx.listener(move |s, _, w, cx| s.theme_action(layer, act, w, cx)),
                        ),
                );
            }
        } else {
            if !d.icons.is_empty() || !d.themes.is_empty() {
                let icons = d.icons.iter().map(|icons| {
                    let name = icons.set().name.clone();
                    (name, icon_samples(icons, ui))
                });
                let themes = d
                    .themes
                    .iter()
                    .map(|theme| (theme.name.clone(), swatches(theme)));
                let list = icons.chain(themes).enumerate().map(|(i, (name, sample))| {
                    row()
                        .id(("import-theme", i))
                        .role(Role::Button)
                        .aria_label(name.clone())
                        .cursor_pointer()
                        .flex_none()
                        .px_2()
                        .h(px(35.))
                        .rounded_md()
                        .hover(|s| s.bg(rgb(ui.hover)))
                        .when(i == d.index, |s| s.bg(rgb(ui.selected)))
                        .child(div().flex_1().min_w_0().truncate().child(name))
                        .child(sample)
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.editor.dialog.as_mut().unwrap().index = i;
                            cx.notify();
                        }))
                });
                card = card
                    .child(
                        div()
                            .id("import-themes")
                            .flex()
                            .flex_col()
                            .max_h(px(280.))
                            .overflow_y_scroll()
                            .children(list),
                    )
                    .when(!d.icons.is_empty(), |s| {
                        s.child(label(cx, ui, tr("Save to keep the imported icons.")))
                    });
            } else if let Some(f) = &d.import {
                card = card.child(f.name.clone());
                for l in Layer::ALL {
                    if !f.has(l) {
                        continue;
                    }
                    let mut line = row()
                        .id(("import-layer", l as usize))
                        .cursor_pointer()
                        .child(crate::icons::checkbox(d.included[l as usize], ui))
                        .child(tr(l.control().name()))
                        .child(div().flex_1());
                    let modes = [(true, f.light), (false, f.dark)].into_iter();
                    let modes = modes.filter(|(light, _)| d.only_light.is_none_or(|o| o == *light));
                    for (_, mut parts) in modes {
                        for i in [0, 1, 3] {
                            line = line.child(
                                div()
                                    .size(px(19.))
                                    .rounded_sm()
                                    .bg(rgb(l.slot(&mut parts, i).1.0)),
                            );
                        }
                    }
                    card = card.child(line.on_click(cx.listener(move |s, _, _, cx| {
                        let v = &mut s.editor.dialog.as_mut().unwrap().included[l as usize];
                        *v = !*v;
                        cx.notify();
                    })));
                }
                if let Some(light) = d.only_light {
                    card = card.child(help_text(cx, ui).child(if light {
                        tr("This theme has only light colors. Dark mode keeps its current colors.")
                    } else {
                        tr("This theme has only dark colors. Light mode keeps its current colors.")
                    }));
                }
                card = card.child(label(cx, ui, tr("Save to keep the imported colors.")));
            } else if a == Action::Delete {
                card = card.child(msg(
                    "Delete {}?",
                    &[&d.layer.map_or(p.icon_name(), |l| p.base(l).name.as_str())],
                ));
            } else {
                card = card
                    .child(label(
                        cx,
                        ui,
                        if a.path() {
                            tr("Theme file")
                        } else {
                            tr("Theme name")
                        },
                    ))
                    .child(
                        row()
                            .child(div().flex_1().min_w_0().child(d.input.clone()))
                            .when(a.path(), |r| {
                                r.child(
                                    crate::button::button("browse-theme", tr("Theme file"))
                                        .p_2()
                                        .hover(|s| s.bg(rgb(ui.hover)))
                                        .child(crate::icon!("folder-open", 18.))
                                        .on_click(cx.listener(|s, _, _, cx| s.browse_theme(cx))),
                                )
                            }),
                    );
            }
            let formats = formats(d.layer, a);
            if matches!(a, Action::Export | Action::All) && formats.len() > 1 {
                let chips = formats.iter().enumerate().map(|(i, format)| {
                    choice(cx, ui, format.name(), i == d.format)
                        .on_click(cx.listener(move |s, _, _, cx| s.choose_format(i, cx)))
                });
                card = card.child(row().flex_wrap().children(chips));
                if formats[d.format].single_mode() {
                    card = card.child(help_text(cx, ui).child(tr(
                        "This format holds one color mode. GladTerm exports the one shown in Settings.",
                    )));
                }
            } else if a == Action::Import
                && d.import.is_none()
                && d.icons.is_empty()
                && d.themes.is_empty()
            {
                card = card.child(help_text(cx, ui).child(if d.layer.is_none() {
                    tr("Choose a .gladicons file, a VS Code .vsix file or the package.json of an extension folder.")
                } else {
                    tr("Choose a theme from GladTerm, VS Code, Zed, iTerm2, Ghostty, Kitty, Alacritty, WezTerm, Windows Terminal, Sublime Text, TextMate or JetBrains.")
                }));
            }
            let name = match a {
                Action::Import => tr("Import"),
                Action::Export | Action::All => tr("Export"),
                Action::Save => tr("Save as"),
                _ => a.label(),
            };
            cancel = cancel.child(
                button(cx, ui, name)
                    .bg(rgb(ui.accent))
                    .text_color(rgb(ui.on_accent))
                    .hover(|s| s.bg(rgb(ui.accent_hover)))
                    .on_click(cx.listener(|s, _, w, cx| s.confirm_theme(w, cx))),
            );
        }
        let card = card
            .when_some(d.error.clone(), |s, error| {
                s.child(div().text_color(rgb(ui.error)).child(error))
            })
            .child(cancel);
        Some(
            d.motion.wrap(
                div()
                    .id("theme-overlay")
                    .role(Role::Dialog)
                    .aria_label(caption)
                    .occlude()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(gpui::rgba(0x00000077)),
                card,
                cx,
            ),
        )
    }
}

impl Editor {
    fn icon_name(&self) -> &str {
        let id = &self.options.file_icons;
        // A theme whose file is missing still has its name in the ID.
        self.icon_library
            .list()
            .find(|(key, _)| key == id)
            .map_or(id, |(_, name)| name)
    }

    fn icon_action(&mut self, d: &mut Dialog, text: String) -> Result<bool> {
        let old = self.options.file_icons.clone();
        match d.action {
            Action::Import if d.icons.is_empty() => {
                d.icons = exchange::read_icons(Path::new(&text))?
                    .into_iter()
                    .map(|set| Icons::new("", set))
                    .collect();
                return Ok(false);
            }
            Action::Import => {
                let set = d.icons[d.index].set();
                let set = set.renamed(&self.icon_library.unique(&set.name));
                let id = self.icon_library.add(set)?;
                self.select_icons(id);
            }
            Action::Export => exchange::write_icons(
                &self.icon_library.get(&old)?,
                Path::new(&text),
                d.confirmed.as_deref() == Some(Path::new(&text)),
            )?,
            Action::Rename => {
                let set = self.icon_library.get(&old)?.renamed(&text);
                let id = self.icon_library.add(set)?;
                self.icon_library.remove(&old);
                self.select_icons(id);
            }
            Action::Delete => {
                self.icon_library.remove(&old);
                self.select_icons(DEFAULT.into());
            }
            _ => unreachable!(),
        }
        Ok(true)
    }
}
