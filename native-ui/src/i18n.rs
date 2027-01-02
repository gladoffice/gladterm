//! A desktop process owns one window. Load only the dictionaries it uses.
//! English source text is the lookup key. Never look up PTY or user content.
use crate::platform::shortcuts;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    env,
    fmt::{Display, Write},
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicU8, Ordering},
    },
};

type Catalog = HashMap<String, String>;

macro_rules! languages {
    ($($id:ident $tag:literal $native:expr, $english:literal, $aliases:literal;)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[repr(u8)]
        pub enum Language {
            #[serde(rename = "en")]
            En,
            $(#[serde(rename = $tag)] $id,)+
        }
        impl Language {
            pub const ALL: &'static [Self] = &[Self::En, $(Self::$id,)+];
            pub fn name(self) -> &'static str {
                match self {
                    Self::En => "English",
                    $(Self::$id => $native,)+
                }
            }
            pub fn english(self) -> &'static str {
                match self {
                    Self::En => "English",
                    $(Self::$id => $english,)+
                }
            }
            /// As in `lang` of a web page, such as `en` or `zh-CN`.
            pub fn tag(self) -> &'static str {
                match self {
                    Self::En => "en",
                    $(Self::$id => $tag,)+
                }
            }
            fn codes(self) -> &'static str {
                match self {
                    Self::En => "en eng",
                    $(Self::$id => concat!($tag, " ", $aliases),)+
                }
            }
            fn catalog(self) -> Option<&'static Catalog> {
                match self {
                    Self::En => None,
                    $(Self::$id => {
                        static DATA: LazyLock<Catalog> = LazyLock::new(||
                            serde_json::from_str(include_str!(concat!("../locales/", $tag, ".json"))).unwrap());
                        Some(&DATA)
                    },)+
                }
            }
        }
    };
}

languages! {
    Fr "fr" "Français", "French", "fra fre";
    De "de" "Deutsch", "German", "deu ger";
    Es "es" "Español", "Spanish", "spa";
    ZhCn "zh-CN" "简体中文", "Simplified Chinese", "zh zho chi zh-hans";
    ZhTw "zh-TW" &Self::ZhTw.catalog().unwrap()["Traditional Chinese"], "Traditional Chinese", "zh zho chi zh-hant";
    Ja "ja" "日本語", "Japanese", "jpn";
    Ko "ko" "한국어", "Korean", "kor";
    PtBr "pt-BR" "Português (Brasil)", "Portuguese (Brazil)", "pt por";
    PtPt "pt-PT" "Português (Portugal)", "Portuguese (Portugal)", "pt por";
    Ar "ar" "العربية", "Arabic", "ara";
    Bg "bg" "Български", "Bulgarian", "bul";
    Bn "bn" "বাংলা", "Bengali", "ben";
    Ca "ca" "Català", "Catalan", "cat";
    Cs "cs" "Čeština", "Czech", "ces cze";
    Da "da" "Dansk", "Danish", "dan";
    El "el" "Ελληνικά", "Greek", "ell gre";
    Et "et" "Eesti", "Estonian", "est";
    Fa "fa" "فارسی", "Persian", "fas per";
    Fi "fi" "Suomi", "Finnish", "fin";
    He "he" "עברית", "Hebrew", "heb";
    Hi "hi" "हिन्दी", "Hindi", "hin";
    Hr "hr" "Hrvatski", "Croatian", "hrv";
    Hu "hu" "Magyar", "Hungarian", "hun";
    Id "id" "Bahasa Indonesia", "Indonesian", "ind";
    It "it" "Italiano", "Italian", "ita";
    Lt "lt" "Lietuvių", "Lithuanian", "lit";
    Lv "lv" "Latviešu", "Latvian", "lav";
    Ms "ms" "Bahasa Melayu", "Malay", "msa may";
    Nb "nb" "Norsk bokmål", "Norwegian Bokmål", "nob nor no";
    Nl "nl" "Nederlands", "Dutch", "nld dut";
    Pl "pl" "Polski", "Polish", "pol";
    Ro "ro" "Română", "Romanian", "ron rum";
    Ru "ru" "Русский", "Russian", "rus";
    Sk "sk" "Slovenčina", "Slovak", "slk slo";
    Sl "sl" "Slovenščina", "Slovenian", "slv";
    Sr "sr" "Српски", "Serbian (Cyrillic)", "srp";
    Sv "sv" "Svenska", "Swedish", "swe";
    Th "th" "ไทย", "Thai", "tha";
    Tr "tr" "Türkçe", "Turkish", "tur";
    Uk "uk" "Українська", "Ukrainian", "ukr";
    Vi "vi" "Tiếng Việt", "Vietnamese", "vie";
}

impl Default for Language {
    fn default() -> Self {
        static DEFAULT: LazyLock<Language> =
            LazyLock::new(|| Language::from_locale(system_locale()));
        *DEFAULT
    }
}

impl Language {
    /// The language of the interface.
    pub fn current() -> Self {
        Self::ALL[CURRENT.load(Ordering::Relaxed) as usize]
    }

    pub fn search(input: &str) -> Vec<Self> {
        let query = input.trim().to_lowercase();
        let mut hits = Vec::new();
        for &lang in Self::ALL {
            let exact = lang
                .codes()
                .split_whitespace()
                .any(|code| code.eq_ignore_ascii_case(&query));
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
    pub(crate) fn from_locale(value: &str) -> Self {
        let tag = value
            .split(['.', '@'])
            .next()
            .unwrap_or_default()
            .replace('_', "-")
            .to_ascii_lowercase();
        let mut parts = tag.split('-');
        let base = parts.next().unwrap();
        match base {
            "zh" if parts.any(|p| matches!(p, "tw" | "hant" | "mo" | "hk")) => Self::ZhTw,
            "pt" if parts.any(|p| p == "pt") => Self::PtPt,
            _ => Self::ALL
                .iter()
                .copied()
                .find(|lang| lang.codes().split_whitespace().any(|c| c == base))
                .unwrap_or(Self::En),
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(Language::En as u8);

pub(crate) fn system_locale() -> &'static str {
    static LOCALE: LazyLock<String> = LazyLock::new(|| {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(|k| env::var(k).ok().filter(|v| !v.is_empty()))
            .or_else(crate::platform::input::language)
            .unwrap_or_default()
    });
    &LOCALE
}

pub fn set_language(lang: Language) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn tr(key: &str) -> &str {
    translate(Language::current(), key)
}

pub(crate) fn translate(language: Language, key: &str) -> &str {
    match language.catalog().and_then(|d| d.get(key)) {
        // Other words can look like a key in a translation.
        Some(text) if names_keys(key) => shortcut(text),
        Some(text) => text,
        None => english(key),
    }
}

/// Paths, labels and errors also pass through tr. Rename keys only in texts of
/// the interface, which every catalog lists.
fn english(text: &str) -> &str {
    if !names_keys(text) {
        return text;
    }
    let known = Language::De.catalog().and_then(|d| d.get_key_value(text));
    known.map_or(text, |(key, _)| shortcut(key))
}

/// Parts of the texts that name a shortcut.
const KEYS: [&str; 4] = ["Ctrl", "Strg", "Alt", "Shift"];

fn names_keys(text: &str) -> bool {
    cfg!(target_os = "macos") && KEYS.iter().any(|key| text.contains(key))
}

/// Name the keys of a shortcut written in the code the way this system does.
pub fn shortcut(keys: &'static str) -> &'static str {
    if !cfg!(target_os = "macos") {
        return keys;
    }
    // The code and the catalogs hold a few dozen of these, each kept once.
    static NAMES: LazyLock<Mutex<HashMap<&str, &str>>> = LazyLock::new(Mutex::default);
    let mut names = NAMES.lock().unwrap();
    names
        .entry(keys)
        .or_insert_with(|| shortcuts::label(keys).into_owned().leak())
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
    fn only_texts_of_the_interface_rename_keys() {
        for text in ["CtrlPanel.tsx", "Alt.tsx", "Ctrl+K"] {
            assert_eq!(english(text), text);
        }
        let known = "Use Ctrl or Alt with a key.";
        assert_eq!(english(known), shortcut(known));
    }
    /// macOS shows symbols in place of these names in every language.
    #[test]
    fn translated_shortcuts_become_symbols() {
        let show = |text: &str| shortcuts::symbols(&shortcuts::sentence(text));
        for lang in Language::ALL {
            let Some(catalog) = lang.catalog() else {
                continue;
            };
            assert_eq!(show(&catalog["Ctrl+Shift+E"]), "⇧⌘E");
            for (key, symbols) in [
                (
                    "Only when Send is enabled. Shift+Enter inserts a line break.",
                    "⇧↩",
                ),
                ("Enter to send    ·    Shift Enter for a new line", "⇧↩"),
                (
                    "Return to the same live terminal with F6. There, Shift+F6 sends F6 to the program.",
                    "⇧F6",
                ),
                (
                    "Input contains control characters. Use Ctrl+Shift+V to paste.",
                    "⇧⌘V",
                ),
                (
                    "Alt+Delete   Skip local drafts, read-only tabs and sessions controlled elsewhere.",
                    "⌥⌦",
                ),
            ] {
                let text = show(&catalog[key]);
                assert!(text.contains(symbols), "{lang:?}: {text}");
            }
        }
    }
    #[test]
    fn locales_follow_system_scripts_and_regions() {
        for value in ["zh_TW.UTF-8", "zh-Hant", "zh_HK"] {
            assert_eq!(Language::from_locale(value), Language::ZhTw);
        }
        assert_eq!(Language::from_locale("pt_PT"), Language::PtPt);
        assert_eq!(Language::from_locale("pt_BR"), Language::PtBr);
        assert_eq!(Language::from_locale("ja_JP.UTF-8"), Language::Ja);
        assert_eq!(Language::search("deu")[0], Language::De);
        assert_eq!(Language::from_locale("zh_CN"), Language::ZhCn);
        assert_eq!(Language::from_locale("fr_CA.UTF-8"), Language::Fr);
        assert_eq!(Language::from_locale("C.UTF-8"), Language::En);
    }
    #[test]
    fn picker_starts_with_preferred_languages_then_sorts_by_code() {
        let options = Language::search("");
        let tags = options
            .iter()
            .map(|lang| lang.codes().split_whitespace().next().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            &tags[..10],
            &[
                "en", "fr", "de", "es", "zh-CN", "zh-TW", "ja", "ko", "pt-BR", "pt-PT"
            ]
        );
        assert!(tags[10..].windows(2).all(|pair| pair[0] < pair[1]));
        assert!(Language::search("system").is_empty());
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
        for &language in Language::ALL {
            for query in [language.english(), language.name()] {
                assert!(Language::search(query).contains(&language), "{query}");
            }
            for code in language.codes().split_whitespace() {
                assert!(Language::search(code).contains(&language), "{code}");
            }
            let tag = serde_json::to_value(language).unwrap();
            assert_eq!(Language::from_locale(tag.as_str().unwrap()), language);
        }
    }
    #[test]
    fn catalogs_agree_on_keys_and_substitutions() {
        let cn = Language::ZhCn.catalog().unwrap();
        for other in Language::ALL.iter().filter_map(|lang| lang.catalog()) {
            assert_eq!(cn.len(), other.len());
            for key in cn.keys() {
                let value = &other[key];
                assert!(!value.is_empty());
                assert_eq!(
                    key.matches("{}").count(),
                    value.matches("{}").count(),
                    "{key}"
                );
            }
        }
        assert!(cn.contains_key(gladterm_control::ELEVATED));
        for item in gladterm_control::Action::ALL {
            for key in [item.title, item.detail, item.group] {
                assert!(cn.contains_key(key), "{key}");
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
                let text = text.replace("\\\"", "\"").replace("\\n", "\n");
                found.push(text.replace(r"\\", r"\"));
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
    // misses text that first goes through a variable, except constants of the file.
    #[test]
    fn interface_text_is_in_the_catalogs() {
        // Same in every language.
        const ALLOWED: [&str; 2] = ["SSH · Chat", "settings.json"];
        // Errors for authors of Lua scripts and plugins, and replies to the CLI.
        const DIAGNOSTICS: [&str; 10] = [
            "dock_plugin.rs",
            "lua.rs",
            "packages.rs",
            "packages/",
            "rules.rs",
            "tabs/control.rs",
            "tabs/control/",
            "window_events.rs",
            "worker.rs",
            "worker/hooks.rs",
        ];
        let call = Regex::new(
            r"\b(?:tr|msg)\(|\.(?:status|pause)\(|\bPanel::(?:View)?Error\(|\bBlocker::Paused\(",
        )
        .unwrap();
        let constant = Regex::new(r"\btr\(([A-Z][A-Z0-9_]+)\)").unwrap();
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
                // Windows has other separators, and Git may check out other line ends.
                let name = name.replace('\\', "/");
                let source = std::fs::read_to_string(&path).unwrap();
                let source = source.replace("\r\n", "\n");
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
                for found in constant.captures_iter(code) {
                    let value = format!("const {}: &str =", &found[1]);
                    if let Some(at) = code.find(&value) {
                        let value = &code[at + value.len()..];
                        texts.extend(literals(&value[..value.find(";\n").unwrap()]));
                    }
                }
                if !DIAGNOSTICS.iter().any(|path| name.starts_with(path)) {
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
                        && !Language::ZhCn.catalog().unwrap().contains_key(&text)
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
