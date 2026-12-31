//! App-local typefaces. Regional families in the collection share their outlines.
use crate::{i18n::Language, platform::fonts::emoji as emoji_family, theme::Preferences};
use gpui::{
    Font, FontFallbacks, FontFeatures, FontStyle, FontWeight, HighlightStyle, SharedString,
    StyledText, TextSystem,
};
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, ops::Range};

// Picker order. Status line defaults to the second monospaced family.
pub(crate) const MONO: [&str; 3] = ["JetBrains Mono", "Geist Mono", "Cascadia Code"];
// Private-use icons in shell prompts and tools such as Yazi.
const ICONS: &str = "Symbols Nerd Font Mono";
pub(crate) const SANS: [&str; 3] = ["Inter", "IBM Plex Sans", "Geist"];

/// Typefaces for text inside diagrams, in the order of their use.
pub(crate) static DRAWING: [&[u8]; 3] = [
    include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../../assets/fonts/SourceHanSans-Regular.ttc"),
];

macro_rules! face {
    ($name:literal) => {
        include_bytes!(concat!("../../assets/fonts/", $name))
    };
}

/// Every typeface that comes with GladTerm.
pub(crate) static BUNDLED: &[&[u8]] = &[
    face!("JetBrainsMono-Regular.ttf"),
    face!("JetBrainsMono-Italic.ttf"),
    face!("JetBrainsMono-Bold.ttf"),
    face!("JetBrainsMono-BoldItalic.ttf"),
    face!("GeistMono-Regular.ttf"),
    face!("GeistMono-Italic.ttf"),
    face!("GeistMono-Bold.ttf"),
    face!("GeistMono-BoldItalic.ttf"),
    face!("CascadiaCode-Regular.ttf"),
    face!("CascadiaCode-Italic.ttf"),
    face!("CascadiaCode-Bold.ttf"),
    face!("CascadiaCode-BoldItalic.ttf"),
    DRAWING[0],
    face!("Inter-Italic.ttf"),
    DRAWING[1],
    face!("Inter-Bold.ttf"),
    face!("Inter-BoldItalic.ttf"),
    face!("IBMPlexSans-Regular.ttf"),
    face!("IBMPlexSans-Italic.ttf"),
    face!("IBMPlexSans-Medium.ttf"),
    face!("IBMPlexSans-SemiBold.ttf"),
    face!("IBMPlexSans-Bold.ttf"),
    face!("IBMPlexSans-BoldItalic.ttf"),
    face!("Geist-Regular.ttf"),
    face!("Geist-Italic.ttf"),
    face!("Geist-SemiBold.ttf"),
    face!("Geist-Bold.ttf"),
    face!("Geist-BoldItalic.ttf"),
    face!("JuliaMono-Regular.ttf"),
    DRAWING[2],
    face!("SymbolsNerdFontMono-Regular.ttf"),
    // CoreText reads no color bitmaps from an ordinary font. macOS has its own.
    #[cfg(not(target_os = "macos"))]
    face!("NotoColorEmoji.ttf"),
];

pub fn register(system: &TextSystem) -> anyhow::Result<()> {
    let fonts = BUNDLED.iter().copied();
    // CoreText reads only one face of a collection, and macOS has its own
    // regional fonts.
    #[cfg(target_os = "macos")]
    let fonts = fonts.filter(|font| !std::ptr::eq(*font, DRAWING[2]));
    let fonts: Vec<_> = fonts.map(Cow::Borrowed).collect();
    #[cfg(target_os = "macos")]
    crate::platform::fonts::share(&fonts)?;
    system.add_fonts(fonts)
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Cjk {
    #[default]
    Auto,
    Cn,
    Tw,
    Hk,
    Jp,
    Kr,
}

impl Cjk {
    pub const ALL: [Self; 6] = [Self::Auto, Self::Cn, Self::Tw, Self::Hk, Self::Jp, Self::Kr];

    fn resolve(self, language: Language, locale: &str) -> Self {
        if self != Self::Auto {
            return self;
        }
        let region = |lang| match lang {
            Language::ZhCn => Some(Self::Cn),
            Language::ZhTw => Some(Self::Tw),
            Language::Ja => Some(Self::Jp),
            Language::Ko => Some(Self::Kr),
            _ => None,
        };
        region(language)
            .or_else(|| region(Language::from_locale(locale)))
            .unwrap_or(Self::Cn)
    }

    fn family(self) -> &'static str {
        match self {
            Self::Cn if cfg!(target_os = "macos") => "PingFang SC",
            Self::Tw if cfg!(target_os = "macos") => "PingFang TC",
            Self::Hk if cfg!(target_os = "macos") => "PingFang HK",
            Self::Jp if cfg!(target_os = "macos") => "Hiragino Sans",
            Self::Kr if cfg!(target_os = "macos") => "Apple SD Gothic Neo",
            _ => self.bundled(),
        }
    }

    fn bundled(self) -> &'static str {
        match self {
            Self::Auto => unreachable!(),
            Self::Cn => "Source Han Sans SC",
            Self::Tw => "Source Han Sans TC",
            Self::Hk => "Source Han Sans HC",
            Self::Jp => "Source Han Sans",
            Self::Kr => "Source Han Sans K",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Face {
    Terminal,
    Editor,
    Interface,
    Pane,
    Chat,
    Input,
    Bar,
    Status,
}

impl Face {
    pub const ALL: [Self; 8] = [
        Self::Terminal,
        Self::Editor,
        Self::Interface,
        Self::Pane,
        Self::Chat,
        Self::Input,
        Self::Bar,
        Self::Status,
    ];

    pub fn fields(self, p: &mut Preferences) -> [&mut SharedString; 3] {
        let (primary, [second, third]) = match self {
            Self::Terminal => (&mut p.font_family, &mut p.font_fallbacks),
            Self::Interface => (&mut p.ui_family, &mut p.ui_fallbacks),
            Self::Pane => (&mut p.pane_family, &mut p.pane_fallbacks),
            Self::Chat => (&mut p.chat_family, &mut p.chat_fallbacks),
            Self::Input => (&mut p.composer_family, &mut p.composer_fallbacks),
            Self::Editor => (&mut p.editor_family, &mut p.editor_fallbacks),
            Self::Bar => (&mut p.bar_family, &mut p.bar_fallbacks),
            Self::Status => (&mut p.status_family, &mut p.status_fallbacks),
        };
        [primary, second, third]
    }

    pub fn size(self, p: &Preferences) -> f32 {
        f32::from(match self {
            Self::Terminal => p.font_size,
            Self::Editor => p.editor_size,
            Self::Interface => p.ui_size,
            Self::Pane => p.pane_size,
            Self::Chat => p.chat_size,
            Self::Input => p.composer_size,
            Self::Bar => p.bar_size,
            Self::Status => p.status_size,
        })
    }

    pub fn current(self, cx: &gpui::App) -> Font {
        self.font(cx.global::<Preferences>())
    }

    pub fn font(self, p: &Preferences) -> Font {
        let (primary, extra, ligatures) = match self {
            Self::Terminal => (&p.font_family, &p.font_fallbacks, p.font_ligatures),
            Self::Interface => (&p.ui_family, &p.ui_fallbacks, p.ui_ligatures),
            Self::Pane => (&p.pane_family, &p.pane_fallbacks, p.pane_ligatures),
            Self::Chat => (&p.chat_family, &p.chat_fallbacks, p.chat_ligatures),
            Self::Input => (
                &p.composer_family,
                &p.composer_fallbacks,
                p.composer_ligatures,
            ),
            Self::Editor => (&p.editor_family, &p.editor_fallbacks, p.editor_ligatures),
            Self::Bar => (&p.bar_family, &p.bar_fallbacks, p.bar_ligatures),
            Self::Status => (&p.status_family, &p.status_fallbacks, p.status_ligatures),
        };
        let mut font = p.with_fallbacks(primary.clone(), extra);
        font.features = crate::spacing::features(self, p, primary, ligatures, false);
        font
    }

    /// The features for a reply in Chat, which can adjust its spaces.
    pub fn prose(p: &Preferences) -> FontFeatures {
        crate::spacing::features(Self::Chat, p, &p.chat_family, p.chat_ligatures, true)
    }
}

/// Try a monospaced symbol font before the regional one, whose symbols are too
/// wide for one cell. The user's own second and third fonts still come first.
/// The icon font draws hearts and arrows of its own at odd sizes, so it only
/// goes first for icons.
pub(crate) fn symbols(mut font: Font, ch: char) -> Font {
    let mut chain = font
        .fallbacks
        .take()
        .map_or_else(Vec::new, |f| f.0.to_vec());
    // The chain ends with the regional, emoji and icon families.
    let end = chain.len().saturating_sub(3);
    let families = match ch {
        // The branch, the line number and the lock of prompts.
        '\u{e0a0}'..='\u{e0a2}' => [MONO[0], ICONS],
        _ if is_private(ch) => [ICONS, "JuliaMono"],
        _ => ["JuliaMono", ICONS],
    };
    chain.splice(end..end, families.map(str::to_owned));
    font.fallbacks = Some(FontFallbacks::from_fonts(chain));
    font
}

/// Whether a character is an edge of a prompt segment, which joins its neighbors.
pub(crate) fn is_segment_edge(ch: char) -> bool {
    matches!(ch, '\u{e0b0}'..='\u{e0d7}')
}

/// Take the edges of prompt segments from fonts that draw them one cell wide.
/// In the icon font they lie in a wider box, partly outside the cell.
pub(crate) fn segment_edges(mut font: Font) -> Font {
    let mut chain = font
        .fallbacks
        .take()
        .map_or_else(Vec::new, |f| f.0.to_vec());
    // The chain ends with the icon family.
    let end = chain.len().saturating_sub(1);
    chain.splice(end..end, [MONO[0].to_owned(), "JuliaMono".to_owned()]);
    font.fallbacks = Some(FontFallbacks::from_fonts(chain));
    font
}

/// Whether a character has no meaning of its own. Programs use these for icons.
pub(crate) fn is_private(ch: char) -> bool {
    matches!(ch, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{ffffd}')
}

/// Take icons from the icon font even if the family has glyphs of its own for
/// these codes, as Inter does. GPUI loads no family without Latin letters by
/// itself, so one without any icon goes first and the icon font follows. That
/// has one weight, and on Linux another one could select a different font.
pub(crate) fn icons(font: &Font) -> Font {
    let mut chain = vec![ICONS.to_owned(), font.family.to_string()];
    chain.extend(font.fallbacks.iter().flat_map(|f| f.0.iter().cloned()));
    Font {
        family: MONO[2].into(),
        fallbacks: Some(FontFallbacks::from_fonts(chain)),
        weight: FontWeight::NORMAL,
        style: FontStyle::Normal,
        ..font.clone()
    }
}

/// The frame around the key before it.
pub(crate) const KEYCAP: char = '\u{20e3}';

/// Keys such as 1️⃣. The Ghostty engine keeps them without the emoji selector.
pub(crate) fn keycaps(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    text.match_indices(KEYCAP).filter_map(|(at, frame)| {
        let key = text[..at].trim_end_matches('\u{fe0f}');
        key.ends_with(|ch: char| ch.is_ascii_digit() || matches!(ch, '#' | '*'))
            .then(|| key.len() - 1..at + frame.len())
    })
}

/// Prefer the color font for text that a program wrote as emoji.
pub(crate) fn emoji(mut font: Font) -> Font {
    let family = std::mem::replace(&mut font.family, emoji_family().into());
    let mut chain = vec![family.to_string()];
    chain.extend(font.fallbacks.iter().flat_map(|f| f.0.iter().cloned()));
    font.fallbacks = Some(FontFallbacks::from_fonts(chain));
    font
}

fn chinese_punctuation(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    text.match_indices(['“', '”', '‘', '’', '…'])
        .filter_map(|(start, ch)| {
            let end = start + ch.len();
            let before = &text[..start];
            let after = &text[end..];
            match ch {
                "’" if before.ends_with(|c: char| c.is_ascii_alphanumeric())
                    && after.starts_with(|c: char| c.is_ascii_alphanumeric()) =>
                {
                    None
                }
                "…" if !before.ends_with('…') && !after.starts_with('…') => None,
                _ => Some(start..end),
            }
        })
}

impl Preferences {
    pub fn bar_height(&self) -> f32 {
        // The text line has 4 px of leading and 5 px of space on either side.
        f32::from(self.bar_size) + 14.
    }

    pub fn status_bar(&self, bar: gpui::Div) -> gpui::Div {
        use gpui::{Styled, px};
        let size = f32::from(self.bar_size);
        bar.font(Face::Bar.font(self))
            .text_size(px(size))
            .line_height(px(size + 4.))
    }

    pub fn input_text(
        &self,
        text: String,
        highlight: Option<(Range<usize>, HighlightStyle)>,
    ) -> StyledText {
        if !self.chinese_punctuation || text.is_ascii() {
            return StyledText::new(text).with_highlights(highlight);
        }
        let marks: Vec<_> = chinese_punctuation(&text).collect();
        if marks.is_empty() {
            return StyledText::new(text).with_highlights(highlight);
        }
        let form = match self.region() {
            region @ (Cjk::Tw | Cjk::Hk) => region,
            _ => Cjk::Cn,
        };
        // GPUI applies family overrides to whole runs. Split at each mark,
        // keeping selection colors and IME underlines on the same byte ranges.
        let runs = gpui::combine_highlights(
            highlight,
            marks
                .iter()
                .cloned()
                .map(|r| (r, HighlightStyle::default())),
        );
        StyledText::new(text)
            .with_highlights(runs)
            .with_font_family_overrides(marks.into_iter().map(|r| (r, form.family().into())))
    }

    fn region(&self) -> Cjk {
        self.cjk
            .resolve(self.language, crate::i18n::system_locale())
    }

    /// The families for text on a picture, which is drawn from font files. New
    /// versions of macOS keep the outlines of PingFang where only CoreText can
    /// read them, so the bundled regional family takes its place.
    pub(crate) fn picture_families(&self) -> Vec<String> {
        let font = Face::Interface.font(self);
        let region = self.region();
        let mut families = vec![font.family.to_string()];
        families.extend(font.fallbacks.iter().flat_map(|f| f.0.iter().cloned()));
        for family in &mut families {
            if family == region.family() {
                *family = region.bundled().to_owned();
            }
        }
        families
    }

    fn with_fallbacks(&self, family: SharedString, extra: &[SharedString]) -> Font {
        let mut face = gpui::font(family);
        let regional = self.region().family();
        let mut chain = Vec::with_capacity(5);
        for name in extra
            .iter()
            .map(SharedString::as_str)
            .chain([regional, emoji_family(), ICONS])
        {
            if !name.is_empty() && name != face.family.as_str() && !chain.iter().any(|s| s == name)
            {
                chain.push(name.to_owned());
            }
        }
        if !chain.is_empty() {
            face.fallbacks = Some(FontFallbacks::from_fonts(chain));
        }
        face
    }

    pub fn region_preview(&self) -> Font {
        self.with_fallbacks(SANS[0].into(), &[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_quotes_preserve_latin_apostrophes_and_single_ellipsis() {
        let text = "“你好‘朋友’……” don’t I’m 123’45 … \"abc\"";
        let marked: String = chinese_punctuation(text).map(|r| &text[r]).collect();
        assert_eq!(marked, "“‘’……”");
    }

    /// The bundled font has pictures only, which DirectWrite needs help with.
    #[cfg(windows)]
    #[test]
    fn emoji_have_colors_as_family_and_as_fallback() {
        use gpui::{FontRun, RenderGlyphParams, px};
        let system = crate::platform::text::rasterizer();
        system
            .add_fonts(BUNDLED.iter().copied().map(Cow::Borrowed).collect())
            .unwrap();
        let mut text = gpui::font(MONO[0]);
        text.fallbacks = Some(FontFallbacks::from_fonts(vec![emoji_family().to_owned()]));
        let system_emoji = gpui::font("Segoe UI Emoji");
        for (font, yellow) in [
            (emoji(gpui::font(MONO[0])), true),
            (text, true),
            // Newer versions of this font have gradients, which GPUI draws
            // without color. They must not become blank.
            (system_emoji, false),
        ] {
            let font_id = system.font_id(&font).unwrap();
            let line = system.layout_line("😀", px(14.), &[FontRun { len: 4, font_id }]);
            let run = &line.runs[0];
            let glyph = &run.glyphs[0];
            assert!(glyph.is_emoji || !yellow, "{line:?}");
            let params = RenderGlyphParams {
                font_id: run.font_id,
                glyph_id: glyph.id,
                font_size: px(14.),
                subpixel_variant: Default::default(),
                scale_factor: 1.,
                is_emoji: glyph.is_emoji,
                subpixel_rendering: false,
                dilation: 0,
            };
            let bounds = system.glyph_raster_bounds(&params).unwrap();
            assert!(
                bounds.size.width.0 > 8 && bounds.size.height.0 > 8,
                "{bounds:?}"
            );
            let (_, pixels) = system.rasterize_glyph(&params, bounds).unwrap();
            if !yellow {
                assert!(pixels.iter().any(|value| *value > 200));
                continue;
            }
            // Blue, green, red, alpha. The face is yellow.
            let colors = pixels.as_chunks().0;
            assert!(
                colors
                    .iter()
                    .any(|[b, _, r, a]| *a > 200 && *r > 200 && *b < 120)
            );
        }
    }

    #[test]
    fn fallback_order_is_per_role_and_precedes_the_regional_family() {
        let prefs = Preferences {
            cjk: Cjk::Jp,
            ui_fallbacks: ["Source Han Sans SC".into(), "DejaVu Sans".into()],
            status_fallbacks: ["".into(), "DejaVu Serif".into()],
            ..Preferences::default()
        };
        let names = |role: Face| role.font(&prefs).fallbacks.unwrap().0;
        assert_eq!(
            *names(Face::Interface),
            [
                "Source Han Sans SC",
                "DejaVu Sans",
                Cjk::Jp.family(),
                emoji_family(),
                ICONS
            ]
        );
        assert_eq!(
            *names(Face::Status),
            ["DejaVu Serif", Cjk::Jp.family(), emoji_family(), ICONS]
        );
        assert_eq!(
            *names(Face::Chat),
            [Cjk::Jp.family(), emoji_family(), ICONS]
        );
        let status = |ch| symbols(Face::Status.font(&prefs), ch).fallbacks.unwrap().0;
        let regional = [Cjk::Jp.family(), emoji_family(), ICONS];
        for (ch, families) in [
            ('\u{276f}', ["JuliaMono", ICONS]),
            ('\u{f07b}', [ICONS, "JuliaMono"]),
            ('\u{e0a0}', [MONO[0], ICONS]),
        ] {
            let expected: Vec<_> = ["DejaVu Serif"]
                .into_iter()
                .chain(families)
                .chain(regional)
                .collect();
            assert_eq!(*status(ch), expected, "{ch:?}");
        }
    }

    #[test]
    fn regional_glyphs_follow_explicit_choice_then_ui_then_locale() {
        use Cjk::*;
        assert_eq!(Auto.resolve(Language::ZhCn, "ja_JP"), Cn);
        assert_eq!(Auto.resolve(Language::ZhTw, "en_US"), Tw);
        assert_eq!(Auto.resolve(Language::ZhTw, "zh_HK.UTF-8"), Tw);
        assert_eq!(Auto.resolve(Language::En, "zh-Hant-MO"), Tw);
        assert_eq!(Hk.resolve(Language::ZhTw, "zh_MO"), Hk);
        assert_eq!(Auto.resolve(Language::En, "en_US"), Cn);
        assert_eq!(Auto.resolve(Language::En, "ja_JP"), Jp);
        assert_eq!(Auto.resolve(Language::Ko, "zh_CN"), Kr);
        assert_eq!(Jp.resolve(Language::ZhCn, "zh_TW"), Jp);
    }
}
