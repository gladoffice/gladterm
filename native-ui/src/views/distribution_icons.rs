//! Neutral file categories for the public archive. No product artwork.
use gpui::{AnyElement, prelude::*, rgb};
use std::path::Path;

pub(super) fn entry(path: &Path, is_dir: bool, expanded: bool, light: bool) -> AnyElement {
    let (icon, dark, bright) = if is_dir {
        let icon = if expanded {
            crate::icon!("folder-open", 16.)
        } else {
            crate::icon!("folder", 16.)
        };
        (icon, 0xfbbf24, 0x92400e)
    } else {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        match ext.to_ascii_lowercase().as_str() {
            "rs" | "go" | "py" | "js" | "jsx" | "ts" | "tsx" | "java" | "c" | "cpp" | "h"
            | "sh" | "lua" | "css" | "html" | "json" | "xml" => {
                (crate::icon!("file-code", 16.), 0x67e8f9, 0x0e7490)
            }
            "txt" | "md" | "log" | "toml" | "yaml" | "yml" => {
                (crate::icon!("file-text", 16.), 0x86efac, 0x15803d)
            }
            "jpg" | "jpeg" | "png" | "gif" | "svg" | "webp" => {
                (crate::icon!("file-image", 16.), 0xd8b4fe, 0x7e22ce)
            }
            "tar" | "zip" | "gz" | "bz2" | "xz" | "7z" => {
                (crate::icon!("file-archive", 16.), 0xfda4af, 0xbe123c)
            }
            _ => return crate::icon!("file", 16.).into_any_element(),
        }
    };
    icon.text_color(rgb(if light { bright } else { dark }))
        .into_any_element()
}
