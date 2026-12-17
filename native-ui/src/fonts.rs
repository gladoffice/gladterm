//! App-local typefaces. Regional families in the collection share their outlines.
use crate::{i18n::Language, theme::Preferences};
use gpui::{Font, FontFallbacks, SharedString, TextSystem};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

pub fn register(system: &TextSystem) -> anyhow::Result<()> {
    macro_rules! face {
        ($name:literal) => {
            Cow::Borrowed(&include_bytes!(concat!("../../assets/fonts/", $name))[..])
        };
    }
    system.add_fonts(vec![
        face!("Inter-Regular.ttf"),
        face!("Inter-Italic.ttf"),
        face!("Inter-SemiBold.ttf"),
        face!("Inter-Bold.ttf"),
        face!("Inter-BoldItalic.ttf"),
        face!("JetBrainsMono-Regular.ttf"),
        face!("JetBrainsMono-Italic.ttf"),
        face!("JetBrainsMono-Bold.ttf"),
        face!("JetBrainsMono-BoldItalic.ttf"),
        face!("SourceHanSans-Regular.ttc"),
    ])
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

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => crate::i18n::tr("Auto"),
            Self::Cn => "大陆",
            Self::Tw => "臺灣",
            Self::Hk => "香港",
            Self::Jp => "日本",
            Self::Kr => "한국",
        }
    }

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
            Self::Auto => unreachable!(),
            Self::Cn => "Source Han Sans SC",
            Self::Tw => "Source Han Sans TC",
            Self::Hk => "Source Han Sans HC",
            Self::Jp => "Source Han Sans",
            Self::Kr => "Source Han Sans K",
        }
    }
}

impl Preferences {
    pub fn face(&self, family: SharedString) -> Font {
        let mut face = gpui::font(family);
        let fallback = self
            .cjk
            .resolve(self.language, crate::i18n::system_locale())
            .family();
        if face.family.as_str() != fallback {
            face.fallbacks = Some(FontFallbacks::from_fonts(vec![fallback.to_owned()]));
        }
        face
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regional_glyphs_follow_explicit_choice_then_ui_then_locale() {
        use Cjk::*;
        assert_eq!(Auto.resolve(Language::ZhCn, "ja_JP"), Cn);
        assert_eq!(Auto.resolve(Language::ZhTw, "en_US"), Tw);
        assert_eq!(Auto.resolve(Language::ZhTw, "zh_HK.UTF-8"), Tw);
        assert_eq!(Auto.resolve(Language::System, "zh-Hant-MO"), Tw);
        assert_eq!(Hk.resolve(Language::ZhTw, "zh_MO"), Hk);
        assert_eq!(Auto.resolve(Language::En, "en_US"), Cn);
        assert_eq!(Auto.resolve(Language::En, "ja_JP"), Jp);
        assert_eq!(Auto.resolve(Language::Ko, "zh_CN"), Kr);
        assert_eq!(Jp.resolve(Language::ZhCn, "zh_TW"), Jp);
    }
}
