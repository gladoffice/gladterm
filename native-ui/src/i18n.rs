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
            Self::ZhTw => &TW["Traditional Chinese"],
        }
    }

    pub fn english(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::En => "English",
            Self::Fr => "French",
            Self::ZhCn => "Simplified Chinese",
            Self::ZhTw => "Traditional Chinese",
        }
    }

    pub fn search(input: &str) -> Vec<Self> {
        let query = input.trim().to_lowercase();
        let mut hits = Vec::new();
        for lang in Self::ALL {
            let codes = match lang {
                Self::System => "",
                Self::En => "en eng",
                Self::Fr => "fr fra fre",
                Self::ZhCn => "zh zho chi zh-cn zh-hans",
                Self::ZhTw => "zh zho chi zh-tw zh-hant",
            };
            let exact = codes.split_whitespace().any(|code| code == query);
            if exact
                || lang.name().to_lowercase().contains(&query)
                || lang.english().to_lowercase().contains(&query)
            {
                hits.push((!exact, lang));
            }
        }
        hits.sort_by_key(|&(partial, _)| partial);
        hits.into_iter().map(|(_, lang)| lang).collect()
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
    use regex::Regex;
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
    fn language_search_finds_names_and_iso_codes() {
        for query in ["Français", "FRENCH", " fr ", "fra", "fre"] {
            assert_eq!(Language::search(query)[0], Language::Fr);
        }
        for query in ["中文", "Chinese", "zh", "zho", "chi"] {
            assert_eq!(Language::search(query), [Language::ZhCn, Language::ZhTw]);
        }
        assert_eq!(Language::search("zh-TW"), [Language::ZhTw]);
        assert!(Language::search("xyzzy").is_empty());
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

    // Every string literal in the first argument of a call.
    fn literals(source: &str) -> Vec<String> {
        static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"(?s)"((?:[^"\\]|\\.)*)"|'(?:[^'\\]|\\.)'|//[^\n]*|[()\[\]{},]"#).unwrap()
        });
        static LINE_BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\\n\s*").unwrap());
        let mut found = Vec::new();
        let mut depth = 1;
        for part in TOKEN.captures_iter(source) {
            if let Some(text) = part.get(1) {
                let text = LINE_BREAK.replace_all(text.as_str(), "");
                found.push(text.replace("\\\"", "\"").replace("\\n", "\n"));
                continue;
            }
            match &part[0] {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                "," if depth == 1 => break,
                _ => {}
            }
            if depth == 0 {
                break;
            }
        }
        found
    }

    // A scan, not a parser. It sees literals passed straight to these calls and
    // misses text that first goes through a variable.
    #[test]
    fn interface_text_is_in_the_catalogs() {
        // Same in every language.
        const ALLOWED: [&str; 1] = ["SSH · Chat"];
        // Errors for authors of Lua scripts and plugins, and replies to the CLI.
        const DIAGNOSTICS: [&str; 7] = [
            "dock_plugin.rs",
            "lua.rs",
            "rules.rs",
            "tabs/control.rs",
            "window_events.rs",
            "worker.rs",
            "worker/hooks.rs",
        ];
        let call = Regex::new(
            r"\b(?:tr|msg)\(|\.(?:status|pause)\(|\bPanel::(?:View)?Error\(|\bBlocker::Paused\(",
        )
        .unwrap();
        let error = Regex::new(r#"\bErr\(\s*(?:(?:std::)?io::Error::other\(\s*)?""#).unwrap();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut folders = vec![root.clone()];
        let mut missing = std::collections::BTreeSet::new();
        let mut checked = 0;
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "rs") || path.ends_with("tests.rs") {
                    continue;
                }
                let name = path.strip_prefix(&root).unwrap().to_str().unwrap();
                let source = std::fs::read_to_string(&path).unwrap();
                let code = source.split("#[cfg(test)]\nmod ").next().unwrap();
                let mut texts = Vec::new();
                let commented = |at: usize| {
                    let line = code[..at].rfind('\n').map_or(0, |i| i + 1);
                    code[line..at].trim_start().starts_with("//")
                };
                for found in call.find_iter(code) {
                    if !commented(found.start()) {
                        texts.extend(literals(&code[found.end()..]));
                    }
                }
                if !DIAGNOSTICS.contains(&name) {
                    for found in error.find_iter(code) {
                        if !commented(found.start()) {
                            texts.extend(literals(&code[found.end() - 1..]));
                        }
                    }
                }
                for text in texts {
                    checked += 1;
                    if text.chars().any(char::is_alphabetic)
                        && !ALLOWED.contains(&text.as_str())
                        && !CN.contains_key(&text)
                    {
                        missing.insert(format!("{name}: {text:?}"));
                    }
                }
            }
        }
        assert!(checked > 500, "The scan found only {checked} strings");
        assert!(missing.is_empty(), "Translate:\n{missing:#?}");
    }
}
