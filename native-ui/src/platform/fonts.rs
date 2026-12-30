//! Font traits or Fontconfig spacing distinguish fixed-pitch families without loading each face.
use std::{collections::HashSet, process::Command, sync::OnceLock};

const BUNDLED_EMOJI: &str = "Noto Color Emoji";

/// The system's color emoji family, or the bundled one. Named explicitly in fallback lists, because
/// an outline font may otherwise supply emoji first.
pub fn emoji() -> &'static str {
    if cfg!(target_os = "macos") {
        return "Apple Color Emoji";
    }
    // Segoe UI Emoji draws flags as two letters, so Windows keeps this one too.
    SYSTEM_EMOJI.get().map_or(BUNDLED_EMOJI, String::as_str)
}

static SYSTEM_EMOJI: OnceLock<String> = OnceLock::new();

/// Follow the user's Fontconfig choice, such as Twemoji. This can take as long as
/// a folder with fonts does not answer, so no window waits for it. Returns whether
/// `emoji` changed.
pub fn find_emoji() -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let family = Command::new("fc-match")
        .args(["--format", "%{color}\\t%{family[0]}", "emoji"])
        .output()
        .ok()
        .and_then(|result| color_family(&String::from_utf8_lossy(&result.stdout)));
    family.is_some_and(|family| family != BUNDLED_EMOJI && SYSTEM_EMOJI.set(family).is_ok())
}

// Without a color font, Fontconfig answers with an ordinary text family.
fn color_family(reply: &str) -> Option<String> {
    let (color, family) = reply.split_once('\t')?;
    (color == "True" && !family.is_empty()).then(|| family.to_owned())
}

#[cfg(target_os = "linux")]
#[test]
fn windows_use_the_bundled_emoji_until_the_system_answers() {
    // No test looks the family up.
    assert_eq!(emoji(), BUNDLED_EMOJI);
}

#[test]
fn only_a_color_family_is_used_for_emoji() {
    assert_eq!(color_family("True\tTwemoji").as_deref(), Some("Twemoji"));
    assert_eq!(color_family("False\tDejaVu Sans"), None);
    assert_eq!(color_family(""), None);
}

/// Let CoreText find the bundled fonts by name in this process. GPUI keeps them
/// to itself, but lists of fallback fonts only contain names.
#[cfg(target_os = "macos")]
pub fn share(fonts: &[std::borrow::Cow<'static, [u8]>]) -> anyhow::Result<()> {
    use anyhow::Context as _;
    use core_graphics::{data_provider::CGDataProvider, font::CGFont};
    use foreign_types::ForeignType;

    #[link(name = "CoreText", kind = "framework")]
    unsafe extern "C" {
        fn CTFontManagerRegisterGraphicsFont(
            font: core_graphics::sys::CGFontRef,
            error: *mut *mut std::ffi::c_void,
        ) -> bool;
    }
    for font in fonts {
        let std::borrow::Cow::Borrowed(font) = *font else {
            continue;
        };
        // SAFETY: the provider borrows bytes that live as long as the program.
        let provider = unsafe { CGDataProvider::from_slice(font) };
        let font = CGFont::from_data_provider(provider)
            .ok()
            .context("CoreText cannot read a bundled font.")?;
        // This is refused for a font that the user installed too, which the
        // lists then find. SAFETY: the font is live. The error is optional.
        unsafe { CTFontManagerRegisterGraphicsFont(font.as_ptr(), std::ptr::null_mut()) };
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn monospace() -> HashSet<String> {
    use core_foundation::{base::TCFType, string::CFString};
    use core_text::{font_collection::create_for_all_families, font_descriptor::*};
    let fonts = create_for_all_families();
    fonts
        .get_descriptors()
        .iter()
        .flat_map(|list| list.iter())
        .filter(|font| font.traits().symbolic_traits().is_monospace())
        .filter_map(|font| {
            // A damaged font can lack its name.
            // SAFETY: the descriptor is live, and this attribute is a string.
            unsafe {
                let name = CTFontDescriptorCopyAttribute(
                    font.as_concrete_TypeRef(),
                    kCTFontFamilyNameAttribute,
                );
                (!name.is_null()).then(|| CFString::wrap_under_create_rule(name.cast()).to_string())
            }
        })
        .collect()
}

/// Ask the system for the family of each font that the user can choose.
#[cfg(windows)]
pub fn monospace() -> HashSet<String> {
    use windows::{
        Win32::Graphics::DirectWrite::{
            DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory3, IDWriteFont1,
        },
        core::{Interface, w},
    };
    let find = || -> windows::core::Result<HashSet<String>> {
        let mut names = HashSet::new();
        // SAFETY: every interface stays in this function, and each name has
        // room for its length and the final zero.
        unsafe {
            let factory: IDWriteFactory3 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut fonts = None;
            factory.GetSystemFontCollection(false, &mut fonts, false)?;
            let Some(fonts) = fonts else {
                return Ok(names);
            };
            for i in 0..fonts.GetFontFamilyCount() {
                let family = fonts.GetFontFamily(i)?;
                let Ok(font) = family
                    .GetFont(0)
                    .and_then(|font| font.cast::<IDWriteFont1>())
                else {
                    continue;
                };
                if !font.IsMonospacedFont().as_bool() {
                    continue;
                }
                let texts = family.GetFamilyNames()?;
                let (mut at, mut found) = (0, false.into());
                texts.FindLocaleName(w!("en-us"), &mut at, &mut found)?;
                let at = if found.as_bool() { at } else { 0 };
                let mut name = vec![0; texts.GetStringLength(at)? as usize + 1];
                texts.GetString(at, &mut name)?;
                names.insert(String::from_utf16_lossy(&name[..name.len() - 1]));
            }
        }
        Ok(names)
    };
    // Family names still give a useful ranking without this.
    find().unwrap_or_default()
}

#[cfg(windows)]
#[test]
fn consolas_has_a_fixed_width() {
    let names = monospace();
    assert!(
        names.contains("Consolas") && !names.contains("Arial"),
        "{names:?}"
    );
}

#[cfg(target_os = "linux")]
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

#[cfg(target_os = "macos")]
#[test]
fn coretext_finds_bundled_fonts_by_name() {
    crate::fonts::register(&gpui::TextSystem::new(super::text::rasterizer())).unwrap();
    for name in ["Symbols Nerd Font Mono", "JuliaMono", "JetBrains Mono"] {
        let font = core_text::font::new_from_name(name, 12.).unwrap();
        assert_eq!(font.family_name(), name);
    }
    assert!(monospace().contains("Menlo"));
}
