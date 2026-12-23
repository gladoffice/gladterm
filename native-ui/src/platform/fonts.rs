//! Font traits or Fontconfig spacing distinguish fixed-pitch families without loading each face.
use std::{collections::HashSet, process::Command, sync::LazyLock};

const BUNDLED_EMOJI: &str = "Noto Color Emoji";

/// The system's color emoji family, or the bundled one. Named explicitly in fallback lists, because
/// an outline font may otherwise supply emoji first.
pub static EMOJI: LazyLock<String> = LazyLock::new(|| {
    if cfg!(target_os = "macos") {
        return "Apple Color Emoji".to_owned();
    }
    // Segoe UI Emoji draws flags as two letters.
    if cfg!(windows) {
        return BUNDLED_EMOJI.to_owned();
    }
    // Follow the user's Fontconfig choice, such as Twemoji.
    Command::new("fc-match")
        .args(["--format", "%{color}\\t%{family[0]}", "emoji"])
        .output()
        .ok()
        .and_then(|result| color_family(&String::from_utf8_lossy(&result.stdout)))
        .unwrap_or_else(|| BUNDLED_EMOJI.to_owned())
});

// Without a color font, Fontconfig answers with an ordinary text family.
fn color_family(reply: &str) -> Option<String> {
    let (color, family) = reply.split_once('\t')?;
    (color == "True" && !family.is_empty()).then(|| family.to_owned())
}

#[test]
fn only_a_color_family_is_used_for_emoji() {
    assert_eq!(color_family("True\tTwemoji").as_deref(), Some("Twemoji"));
    assert_eq!(color_family("False\tDejaVu Sans"), None);
    assert_eq!(color_family(""), None);
}

#[cfg(target_os = "macos")]
pub fn monospace() -> HashSet<String> {
    use core_text::{font_collection::create_for_all_families, font_descriptor::*};
    let fonts = create_for_all_families();
    fonts
        .get_descriptors()
        .iter()
        .flat_map(|list| list.iter())
        .filter(|font| font.traits().symbolic_traits().is_monospace())
        .map(|font| font.family_name())
        .collect()
}

#[cfg(not(target_os = "macos"))]
pub fn monospace() -> HashSet<String> {
    let Ok(result) = Command::new("fc-list")
        .args(["--format", "%{spacing}\\t%{family}\\n"])
        .output()
    else {
        // Family names still give a useful ranking without the Fontconfig tools.
        return HashSet::new();
    };
    String::from_utf8_lossy(&result.stdout)
        .lines()
        .filter_map(|row| row.split_once('\t'))
        .filter(|(spacing, _)| matches!(*spacing, "100" | "110"))
        .flat_map(|(_, names)| names.split(','))
        .map(str::to_owned)
        .collect()
}
