//! Only visible rows allocate images. Names and SVGs borrow the embedded theme.
use gpui::{AnyElement, Image, ImageFormat, img, prelude::*, px, rgb, svg};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, LazyLock, OnceLock},
};

type Names = HashMap<&'static str, [&'static str; 2]>;

struct Icon {
    svg: &'static str,
    image: OnceLock<Arc<Image>>,
}

static ICONS: LazyLock<HashMap<&str, Icon>> = LazyLock::new(|| {
    include_str!("../../../assets/files/material.tsv")
        .lines()
        .map(|line| {
            let (name, svg) = line.split_once('\t').unwrap();
            (
                name,
                Icon {
                    svg,
                    image: OnceLock::new(),
                },
            )
        })
        .collect()
});

// The four sections follow scripts/file_icons.py.
static INDEX: LazyLock<[Names; 4]> = LazyLock::new(|| {
    let mut groups = include_str!("../../../assets/files/index.tsv").split("\n\n");
    std::array::from_fn(|_| {
        groups
            .next()
            .unwrap()
            .lines()
            .map(|line| {
                let mut fields = line.split('\t');
                (
                    fields.next().unwrap(),
                    [fields.next().unwrap(), fields.next().unwrap()],
                )
            })
            .collect()
    })
});

fn lookup(path: &Path, is_dir: bool, expanded: bool, light: bool) -> &'static str {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let [files, extensions, folders, open] = &*INDEX;
    if is_dir {
        let (names, default) = if expanded {
            (open, "folder-open")
        } else {
            (folders, "folder")
        };
        return names
            .get(name.as_str())
            .map_or(default, |icons| icons[light as usize]);
    }
    // Prefer exact names, then the longest matching compound extension.
    files
        .get(name.as_str())
        .or_else(|| {
            name.match_indices('.')
                .find_map(|(i, _)| extensions.get(&name[i + 1..]))
        })
        .map_or("file", |icons| icons[light as usize])
}

pub(super) fn entry(path: &Path, is_dir: bool, expanded: bool, light: bool) -> AnyElement {
    let icon = &ICONS[lookup(path, is_dir, expanded, light)];
    let image = icon.image.get_or_init(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Svg,
            icon.svg.as_bytes().to_vec(),
        ))
    });
    img(image.clone())
        .flex_none()
        .size(px(16.))
        .into_any_element()
}

pub(super) fn chevron(expanded: bool, color: u32) -> AnyElement {
    let data: &'static [u8] = if expanded {
        include_bytes!("../../../assets/files/chevron-down.svg")
    } else {
        include_bytes!("../../../assets/files/chevron-right.svg")
    };
    svg()
        .data(data)
        .flex_none()
        .size(px(14.))
        .text_color(rgb(color))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_icons_match_names_compound_extensions_and_expansion() {
        for (path, dir, expanded, expected) in [
            ("src", true, false, "folder-src"),
            ("src", true, true, "folder-src-open"),
            ("src/main.RS", false, false, "rust"),
            ("app.test.ts", false, false, "test-ts"),
            ("unknown.gladterm", false, false, "file"),
        ] {
            assert_eq!(lookup(Path::new(path), dir, expanded, false), expected);
        }
        for names in &*INDEX {
            for pair in names.values() {
                for name in pair {
                    assert!(ICONS.contains_key(name), "{name}");
                }
            }
        }
    }
}
