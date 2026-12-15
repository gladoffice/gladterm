//! A desktop process owns one window. Load only the dictionaries it uses.
//! English source text is the lookup key. Never look up PTY or user content.
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    env,
    fmt::{Display, Write},
    sync::{
        LazyLock,
        atomic::{AtomicU8, Ordering},
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Language {
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "en")]
    En,
    #[serde(rename = "fr")]
    Fr,
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "zh-TW")]
    ZhTw,
}
impl Language {
    pub const ALL: [Self; 5] = [Self::System, Self::En, Self::Fr, Self::ZhCn, Self::ZhTw];
    pub fn name(self) -> &'static str {
        match self {
            Self::System => tr("System"),
            Self::En => "English",
            Self::Fr => "Français",
            Self::ZhCn => "简体中文",
            Self::ZhTw => &TW["Traditional Chinese (Taiwan)"],
        }
    }

    fn from_locale(value: &str) -> Self {
        let name = value
            .split(['.', '@'])
            .next()
            .unwrap_or_default()
            .replace('_', "-")
            .to_ascii_lowercase();
        let mut parts = name.split('-');
        match parts.next() {
            Some("fr") => Self::Fr,
            Some("zh") => {
                if parts.any(|p| matches!(p, "tw" | "hant" | "mo" | "hk")) {
                    Self::ZhTw
                } else {
                    Self::ZhCn
                }
            }
            _ => Self::En,
        }
    }
}

type Catalog = HashMap<String, String>;
static FR: LazyLock<Catalog> =
    LazyLock::new(|| serde_json::from_str(include_str!("../locales/fr.json")).unwrap());
static CN: LazyLock<Catalog> =
    LazyLock::new(|| serde_json::from_str(include_str!("../locales/zh-CN.json")).unwrap());
static TW: LazyLock<Catalog> =
    LazyLock::new(|| serde_json::from_str(include_str!("../locales/zh-TW.json")).unwrap());
static CURRENT: AtomicU8 = AtomicU8::new(Language::En as u8);

pub fn set_language(lang: Language) {
    let lang = if lang == Language::System {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(|k| env::var(k).ok().filter(|v| !v.is_empty()))
            .map_or(Language::En, |s| Language::from_locale(&s))
    } else {
        lang
    };
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn tr(key: &str) -> &str {
    let catalog = match Language::ALL[CURRENT.load(Ordering::Relaxed) as usize] {
        Language::Fr => &FR,
        Language::ZhCn => &CN,
        Language::ZhTw => &TW,
        _ => return key,
    };
    catalog.get(key).map_or(key, String::as_str)
}

pub fn msg(key: &str, args: &[&dyn Display]) -> String {
    let mut parts = tr(key).split("{}");
    let mut text = parts.next().unwrap().to_owned();
    for (arg, suffix) in args.iter().zip(parts) {
        write!(text, "{arg}{suffix}").unwrap();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locales_follow_system_scripts_and_regions() {
        for value in ["zh_TW.UTF-8", "zh-Hant", "zh_HK"] {
            assert_eq!(Language::from_locale(value), Language::ZhTw);
        }
        assert_eq!(Language::from_locale("zh_CN"), Language::ZhCn);
        assert_eq!(Language::from_locale("fr_CA.UTF-8"), Language::Fr);
        assert_eq!(Language::from_locale("C.UTF-8"), Language::En);
    }
    #[test]
    fn catalogs_agree_on_keys_and_substitutions() {
        for other in [&*FR, &*TW] {
            assert_eq!(CN.len(), other.len());
            for key in CN.keys() {
                for value in [&other[key], &CN[key]] {
                    assert!(!value.is_empty());
                    assert_eq!(
                        key.matches("{}").count(),
                        value.matches("{}").count(),
                        "{key}"
                    );
                }
            }
        }
        for item in gladterm_control::Action::ALL {
            for key in [item.title, item.detail, item.group] {
                assert!(CN.contains_key(key), "{key}");
            }
        }
    }
}
