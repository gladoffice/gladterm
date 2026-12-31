//! GPUI installs the text backend through Platform. Intercept shaping before
//! its line cache and wrapping, leaving the window system unchanged.
use crate::{
    fonts,
    spacing::{self, Spacing, mono_cell},
};
use futures_channel::oneshot;
use gpui::*;
use std::{
    borrow::Cow,
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, OnceLock, RwLock},
};

pub struct Rasterizer(pub Arc<dyn PlatformTextSystem>);
impl Global for Rasterizer {}

pub fn application() -> (Application, Rasterizer) {
    let platform = gpui_platform::current_platform(false);
    let rasterizer = Rasterizer(platform.text_system());
    (
        Application::with_platform(Rc::new(Desktop(platform))),
        rasterizer,
    )
}

/// Shape and draw text without a window.
#[cfg(test)]
pub fn rasterizer() -> Arc<dyn PlatformTextSystem> {
    // The macOS platform belongs to the main thread, which tests do not have.
    #[cfg(target_os = "macos")]
    return Arc::new(gpui_platform_apple::AppleTextSystem::new());
    // Without a window the Windows platform draws no text.
    #[cfg(windows)]
    return Arc::new(gpui_platform_windows::DirectWriteTextSystem::new().unwrap());
    #[cfg(target_os = "linux")]
    gpui_platform::current_platform(true).text_system()
}

/// Copy something and tell whether the clipboard took it. On Windows another
/// program can have it open. macOS reports nothing.
pub fn copied(item: ClipboardItem, cx: &App) -> bool {
    cx.write_to_clipboard(item);
    #[cfg(target_os = "linux")]
    return gpui_platform_linux::clipboard_written();
    #[cfg(windows)]
    return gpui_platform_windows::clipboard_written();
    #[cfg(target_os = "macos")]
    true
}

struct Desktop(Rc<dyn Platform>);

#[cfg(all(test, target_os = "linux"))]
pub(crate) fn copy_in_a_test(text: &str) {
    let desktop = Desktop(gpui_platform::current_platform(true));
    desktop.write_to_clipboard(ClipboardItem::new_string(text.into()));
}

struct Text {
    inner: Arc<dyn PlatformTextSystem>,
    spacing: RwLock<HashMap<FontId, Spacing>>,
    /// The fonts in use, each with the one for icons once a text has any.
    fonts: RwLock<HashMap<FontId, (Font, OnceLock<FontId>)>>,
}

impl Text {
    fn new(inner: Arc<dyn PlatformTextSystem>) -> Self {
        Self {
            inner,
            spacing: Default::default(),
            fonts: Default::default(),
        }
    }

    /// A monospaced family keeps its own icons, which fit its cells. Terminal
    /// fonts have the usual ones. Others use the same codes for anything.
    fn icon_font(&self, id: FontId) -> FontId {
        let fonts = self.fonts.read().unwrap();
        let Some((font, icons)) = fonts.get(&id) else {
            return id;
        };
        *icons.get_or_init(|| {
            if mono_cell(self.inner.as_ref(), id).is_some() {
                return id;
            }
            self.inner.font_id(&fonts::icons(font)).unwrap_or(id)
        })
    }

    /// Give icons a run of their own.
    fn split_icons(&self, text: &str, runs: &[FontRun]) -> Vec<FontRun> {
        let mut result = Vec::with_capacity(runs.len() + 2);
        let mut rest = text;
        for run in runs {
            let (mut part, after) = rest.split_at(run.len);
            rest = after;
            while let Some(first) = part.chars().next() {
                let private = fonts::is_private(first);
                let len = part
                    .find(|ch| fonts::is_private(ch) != private)
                    .unwrap_or(part.len());
                let font_id = if private {
                    self.icon_font(run.font_id)
                } else {
                    run.font_id
                };
                result.push(FontRun { len, font_id });
                part = &part[len..];
            }
        }
        result
    }

    /// Fallback takes a key from the text font and its frame from another one.
    /// Give both to the emoji font, which has one picture for them.
    fn split_keycaps(&self, text: &str, runs: &[FontRun]) -> Vec<FontRun> {
        let mut result = Vec::with_capacity(runs.len() + 2);
        let mut rest = text;
        for &FontRun { len, font_id } in runs {
            let (part, after) = rest.split_at(len);
            rest = after;
            let mut start = 0;
            for key in fonts::keycaps(part) {
                let emoji = self
                    .fonts
                    .read()
                    .unwrap()
                    .get(&font_id)
                    .and_then(|(font, _)| self.inner.font_id(&fonts::emoji(font.clone())).ok());
                for (end, font_id) in [(key.start, font_id), (key.end, emoji.unwrap_or(font_id))] {
                    if end > start {
                        let len = end - start;
                        result.push(FontRun { len, font_id });
                        start = end;
                    }
                }
            }
            if len > start {
                let len = len - start;
                result.push(FontRun { len, font_id });
            }
        }
        result
    }
}

macro_rules! forward {
    ($field:tt; $($method:ident($($param:ident: $ty:ty),*) $(-> $result:ty)?;)*) => {
        $(fn $method(&self, $($param: $ty),*) $(-> $result)? {
            self.$field.$method($($param),*)
        })*
    }
}

impl Platform for Desktop {
    fn text_system(&self) -> Arc<dyn PlatformTextSystem> {
        Arc::new(Text::new(self.0.text_system()))
    }

    #[cfg(target_os = "macos")]
    forward! { 0;
        read_from_find_pasteboard() -> Option<ClipboardItem>;
        write_to_find_pasteboard(item: ClipboardItem);
    }

    // GPUI calls these without a check, but they are new in macOS 12.
    #[cfg(target_os = "macos")]
    fn power_mode(&self) -> PowerMode {
        if objc2::available!(macos = 12.0) {
            self.0.power_mode()
        } else {
            PowerMode::Unknown
        }
    }

    #[cfg(target_os = "macos")]
    fn on_power_mode_change(&self, callback: Box<dyn FnMut()>) {
        if objc2::available!(macos = 12.0) {
            self.0.on_power_mode_change(callback);
        }
    }

    #[cfg(not(target_os = "macos"))]
    forward! { 0;
        power_mode() -> PowerMode;
        on_power_mode_change(callback: Box<dyn FnMut()>);
    }

    #[cfg(target_os = "linux")]
    forward! { 0;
        read_from_primary() -> Option<ClipboardItem>;
    }

    #[cfg(target_os = "linux")]
    fn write_to_primary(&self, item: ClipboardItem) {
        crate::grid::note_copy(true);
        self.0.write_to_primary(item);
    }

    // All copies of all windows come through here.
    fn write_to_clipboard(&self, item: ClipboardItem) {
        crate::grid::note_copy(false);
        self.0.write_to_clipboard(item);
    }

    forward! { 0;
        platform_info() -> PlatformInfo;
        background_executor() -> BackgroundExecutor;
        foreground_executor() -> ForegroundExecutor;
        run(on_finish_launching: Box<dyn 'static + FnOnce()>);
        quit();
        set_initial_windowing(request: WindowingRequest);
        request_windowing(request: WindowingRequest) -> Task<Result<()>>;
        restart(binary_path: Option<PathBuf>, arguments: Vec<OsString>);
        activate(ignoring_other_apps: bool);
        set_activation_policy(policy: ActivationPolicy);
        hide();
        hide_other_apps();
        unhide_other_apps();
        displays() -> Vec<Rc<dyn PlatformDisplay>>;
        primary_display() -> Option<Rc<dyn PlatformDisplay>>;
        on_displays_changed(callback: Box<dyn FnMut()>);
        active_window() -> Option<AnyWindowHandle>;
        window_stack() -> Option<Vec<AnyWindowHandle>>;
        is_screen_capture_supported() -> bool;
        screen_capture_sources() -> oneshot::Receiver<Result<Vec<Rc<dyn ScreenCaptureSource>>>>;
        open_window(handle: AnyWindowHandle, options: WindowParams) -> Result<Box<dyn PlatformWindow>>;
        window_appearance() -> WindowAppearance;
        set_window_appearance(appearance: Option<WindowAppearance>);
        button_layout() -> Option<WindowButtonLayout>;
        text_scale_factor() -> f32;
        on_text_scale_factor_change(callback: Box<dyn FnMut()>);
        open_url(url: &str);
        on_open_urls(callback: Box<dyn FnMut(Vec<String>)>);
        register_url_scheme(url: &str) -> Task<Result<()>>;
        prompt_for_paths(options: PathPromptOptions) -> oneshot::Receiver<Result<Option<Vec<PathBuf>>>>;
        prompt_for_new_path(directory: &Path, suggested_name: Option<&str>) -> oneshot::Receiver<Result<Option<PathBuf>>>;
        can_select_mixed_files_and_dirs() -> bool;
        reveal_path(path: &Path);
        open_with_system(path: &Path);
        on_quit(callback: Box<dyn FnMut() -> bool>);
        on_reopen(callback: Box<dyn FnMut()>);
        on_system_sleep(callback: Box<dyn FnMut()>);
        on_system_wake(callback: Box<dyn FnMut()>);
        on_app_lifecycle(callback: Box<dyn FnMut(AppLifecyclePhase)>);
        on_memory_warning(callback: Box<dyn FnMut()>);
        gestures() -> Option<Rc<dyn PlatformGestures>>;
        set_menus(menus: Vec<Menu>, keymap: &Keymap);
        get_menus() -> Option<Vec<OwnedMenu>>;
        set_dock_menu(menu: Vec<MenuItem>, keymap: &Keymap);
        perform_dock_menu_action(action: usize);
        add_recent_document(path: &Path);
        on_app_menu_action(callback: Box<dyn FnMut(&dyn Action)>);
        on_will_open_app_menu(callback: Box<dyn FnMut()>);
        on_validate_app_menu_command(callback: Box<dyn FnMut(&dyn Action) -> bool>);
        debug_state() -> serde_json::Value;
        thermal_state() -> ThermalState;
        on_thermal_state_change(callback: Box<dyn FnMut()>);
        prevent_idle_sleep(reason: &str) -> Task<Result<ActivityGuard>>;
        set_app_identity(identifier: &str, name: &str);
        show_system_notification(notification: SystemNotification);
        dismiss_system_notification(tag: &str) -> Task<()>;
        on_system_notification_response(callback: Box<dyn FnMut(SystemNotificationResponse)>);
        compositor_name() -> &'static str;
        graphical_environment() -> Option<GraphicalEnvironment>;
        app_path() -> Result<PathBuf>;
        path_for_auxiliary_executable(name: &str) -> Result<PathBuf>;
        set_cursor_style(style: CursorStyle);
        hide_cursor_until_mouse_moves();
        is_cursor_visible() -> bool;
        should_auto_hide_scrollbars() -> bool;
        read_from_clipboard() -> Option<ClipboardItem>;
        read_from_clipboard_async() -> Task<Result<Option<ClipboardItem>, ClipboardReadError>>;
        write_credentials(url: &str, username: &str, password: &[u8]) -> Task<Result<()>>;
        read_credentials(url: &str) -> Task<Result<Option<(String, Vec<u8>)>>>;
        delete_credentials(url: &str) -> Task<Result<()>>;
        keyboard_layout() -> Box<dyn PlatformKeyboardLayout>;
        keyboard_mapper() -> Rc<dyn PlatformKeyboardMapper>;
        on_keyboard_layout_change(callback: Box<dyn FnMut()>);
    }
}

impl PlatformTextSystem for Text {
    fn font_id(&self, font: &Font) -> Result<FontId> {
        let literal = spacing::unmark(font);
        let font = literal.as_ref().unwrap_or(font);
        let id = self.inner.font_id(font)?;
        if let Some(mode) = Spacing::resolve(font, id, self.inner.as_ref()) {
            self.spacing.write().unwrap().insert(id, mode);
        }
        let entry = (font.clone(), OnceLock::new());
        self.fonts.write().unwrap().insert(id, entry);
        Ok(id)
    }

    fn layout_line(&self, text: &str, size: Pixels, runs: &[FontRun]) -> LineLayout {
        let mut shaped = Cow::Borrowed(runs);
        if !text.is_ascii() && text.contains(fonts::is_private) {
            shaped = self.split_icons(text, runs).into();
        }
        if !text.is_ascii() && text.contains(fonts::KEYCAP) {
            shaped = self.split_keycaps(text, &shaped).into();
        }
        let mut line = self.inner.layout_line(text, size, &shaped);
        if text.is_ascii() {
            return line;
        }
        let modes = self.spacing.read().unwrap();
        if let Some(mode) = runs.first().and_then(|run| modes.get(&run.font_id)) {
            let mut start = 0;
            let mut prose = Vec::new();
            for run in runs {
                let end = start + run.len;
                if modes.get(&run.font_id).is_some_and(|mode| mode.replaces()) {
                    prose.push(start..end);
                }
                start = end;
            }
            mode.apply(text, &prose, &mut line);
        }
        line
    }

    forward! { inner;
        add_fonts(fonts: Vec<Cow<'static, [u8]>>) -> Result<()>;
        set_missing_glyph_sink(sink: Option<Arc<dyn MissingGlyphSink>>);
        all_font_names() -> Vec<String>;
        prewarm_fonts(font_ids: &[FontId]);
        font_metrics(font_id: FontId) -> FontMetrics;
        typographic_bounds(font_id: FontId, glyph_id: GlyphId) -> Result<Bounds<f32>>;
        advance(font_id: FontId, glyph_id: GlyphId) -> Result<Size<f32>>;
        glyph_for_char(font_id: FontId, ch: char) -> Option<GlyphId>;
        glyph_raster_bounds(params: &RenderGlyphParams) -> Result<Bounds<DevicePixels>>;
        rasterize_glyph(params: &RenderGlyphParams, raster_bounds: Bounds<DevicePixels>) -> Result<(Size<DevicePixels>, Vec<u8>)>;
        recommended_rendering_mode(font_id: FontId, font_size: Pixels) -> TextRenderingMode;
        glyph_dilation_for_color(color: Hsla) -> u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // GPUI has an attribute of the same name.
    use core::prelude::v1::test;

    /// The branch, a folder and a check of Nerd Fonts, as shells and tools print them.
    const ICONS: &str = "\u{e0a0}\u{f07b}\u{f00c}";

    fn system() -> WindowTextSystem {
        let text = Arc::new(TextSystem::new(Arc::new(Text::new(rasterizer()))));
        fonts::register(&text).unwrap();
        WindowTextSystem::new(text)
    }

    fn shape(system: &WindowTextSystem, text: &str, font: Font) -> Arc<LineLayout> {
        let run = TextRun {
            len: text.len(),
            font,
            color: black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        system.layout_line(text, px(16.), &[run], None)
    }

    fn glyphs(line: &LineLayout) -> Vec<(usize, GlyphId)> {
        let glyphs = line.runs.iter().flat_map(|run| run.glyphs.iter());
        glyphs.map(|glyph| (glyph.index, glyph.id)).collect()
    }

    #[test]
    fn names_keep_their_spaces_and_so_does_code_in_prose() {
        let system = system();
        let p = crate::theme::Preferences::default();
        let width = |text: &str, font: &Font| shape(&system, text, font.clone()).width;
        for face in [
            fonts::Face::Interface,
            fonts::Face::Pane,
            fonts::Face::Chat,
            fonts::Face::Input,
            fonts::Face::Bar,
            fonts::Face::Status,
        ] {
            let font = face.font(&p);
            assert!(width("工作 folder", &font) > width("工作folder", &font));
        }
        let mut prose = fonts::Face::Chat.font(&p);
        prose.features = fonts::Face::prose(&p);
        let near = |a: Pixels, b: Pixels| (a - b).abs() < px(0.01);
        let spaced = width("工作 folder", &prose);
        assert!(near(spaced, width("工作folder", &prose)));

        let mut code = prose.clone();
        code.family = spacing::literal(&code.family);
        let mixed = |text: &str| {
            let run = |len, font: &Font| TextRun {
                len,
                font: font.clone(),
                color: black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let start = "第 3 行 ".len();
            let runs = [run(start, &prose), run(text.len() - start, &code)];
            system.layout_line(text, px(16.), &runs, None)
        };
        let line = mixed("第 3 行 工作 folder");
        let compact = mixed("第 3 行 工作folder");
        assert!(line.width > compact.width);
        let start = "第 3 行 ".len();
        assert!(near(line.x_for_index(start), compact.x_for_index(start)));
    }

    #[test]
    fn a_keycap_has_a_run_of_its_own() {
        let text = Arc::new(Text::new(rasterizer()));
        fonts::register(&TextSystem::new(text.clone())).unwrap();
        let plain = text.font_id(&font(fonts::MONO[0])).unwrap();
        let line = "1️⃣ 2 #⃣中";
        let whole = [FontRun {
            len: line.len(),
            font_id: plain,
        }];
        let split = text.split_keycaps(line, &whole);
        let lengths: Vec<_> = split.iter().map(|run| run.len).collect();
        assert_eq!(lengths, ["1️⃣", " 2 ", "#⃣", "中"].map(str::len));
        let changed: Vec<_> = split.iter().map(|run| run.font_id != plain).collect();
        assert_eq!(changed, [true, false, true, false]);
    }

    /// Every sequence is one picture as wide as a simple emoji.
    #[cfg(windows)]
    #[test]
    fn emoji_sequences_are_joined() {
        let system = system();
        let p = crate::theme::Preferences::default();
        let chat = fonts::Face::Chat.font(&p);
        let terminal = fonts::emoji(fonts::Face::Terminal.font(&p));
        let mut report = String::new();
        let mut failed = false;
        for (face, font) in [("terminal", terminal), ("chat", chat)] {
            let plain = shape(&system, "😀", font.clone()).width;
            let mut seen = Vec::new();
            for text in [
                "😀",
                "👨\u{200d}👩\u{200d}👧\u{200d}👦",
                "👩🏽\u{200d}🚀",
                "🇨🇳",
                "🏴",
                "🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}",
                "🏴\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
                "1\u{fe0f}\u{20e3}",
                "2\u{20e3}",
            ] {
                let line = shape(&system, text, font.clone());
                let all: Vec<_> = line.runs.iter().flat_map(|run| run.glyphs.iter()).collect();
                let between = shape(&system, &format!("a{text}b"), font.clone());
                let joined = matches!(all[..], [glyph] if glyph.is_emoji && !seen.contains(&glyph.id))
                    && (line.width - plain).abs() < px(0.01)
                    && glyphs(&between).len() == 3;
                failed |= !joined;
                seen.extend(all.first().map(|glyph| glyph.id));
                report += &format!(
                    "{face} {} joined={joined} width={:?} of {plain:?} between={:?} {:?}\n",
                    text.escape_unicode(),
                    line.width,
                    glyphs(&between),
                    line.runs,
                );
            }
        }
        assert!(!failed, "{report}");
    }

    /// The icon font draws these partly outside the cell of a terminal.
    #[test]
    fn segment_edges_come_from_a_terminal_font() {
        let system = system();
        let expected = |family, edge| glyphs(&shape(&system, edge, font(family)));
        for family in fonts::MONO {
            let face = fonts::Face::Terminal.font(&crate::theme::Preferences {
                font_family: family.into(),
                ..Default::default()
            });
            for (edge, source) in [("\u{e0b2}", fonts::MONO[0]), ("\u{e0b6}", "JuliaMono")] {
                let line = shape(&system, edge, fonts::segment_edges(face.clone()));
                assert_eq!(glyphs(&line), expected(source, edge), "{family}");
            }
        }
    }

    #[test]
    fn proportional_text_takes_icons_from_the_icon_font() {
        let system = system();
        // This family has no icons, so its fallback supplies them.
        let mut plain = font("Cascadia Code");
        plain.fallbacks = Some(FontFallbacks::from_fonts(vec![
            "Symbols Nerd Font Mono".into(),
        ]));
        let expected = glyphs(&shape(&system, ICONS, plain));
        assert_eq!(expected.len(), 3);
        for family in fonts::SANS {
            for weight in [FontWeight::NORMAL, FontWeight::BOLD] {
                let mut face = fonts::Face::Chat.font(&crate::theme::Preferences {
                    chat_family: family.into(),
                    ..Default::default()
                });
                face.weight = weight;
                let text = format!("{ICONS} main");
                let line = shape(&system, &text, face.clone());
                assert_eq!(glyphs(&line)[..3], expected, "{family}");
                // The letters after them do not change.
                let letters = shape(&system, "main", face);
                let last = |line: &LineLayout| glyphs(line).last().unwrap().1;
                assert_eq!(last(&line), last(&letters), "{family}");
            }
        }
    }
}
