//! File icons. Only visible rows allocate images.
use crate::theme::{
    LoadNotice, Preferences,
    file_icons::{DEFAULT, Set},
};
use gpui::{AnyElement, App, Global, Image, ImageFormat, img, prelude::*, px};
use std::{cell::RefCell, collections::HashMap, path::Path, sync::Arc};

pub struct Icons {
    id: String,
    set: Set,
    images: RefCell<HashMap<String, Arc<Image>>>,
}
impl Global for Icons {}

impl Icons {
    pub fn new(id: &str, set: Set) -> Self {
        Self {
            id: id.to_owned(),
            set,
            images: Default::default(),
        }
    }

    /// A missing theme keeps its ID and shows the default icons.
    pub fn fallback(id: &str) -> Self {
        Self::new(id, Set::load(DEFAULT).unwrap())
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn set(&self) -> &Set {
        &self.set
    }

    /// Load the theme in the preferences.
    pub fn install(cx: &mut App) {
        let id = cx.global::<Preferences>().file_icons.clone();
        let icons = Set::load(&id).map_or_else(
            |e| {
                if !cx.has_global::<LoadNotice>() {
                    cx.set_global(LoadNotice(format!("{e:#}")));
                }
                Self::fallback(&id)
            },
            |set| Self::new(&id, set),
        );
        if cx.has_global::<Self>() {
            for (_, image) in cx.global::<Self>().images.take() {
                image.remove_asset(cx);
            }
        }
        cx.set_global(icons);
    }

    pub fn draw(&self, path: &Path, is_dir: bool, expanded: bool, light: bool) -> AnyElement {
        let Some(name) = self.set.lookup(path, is_dir, expanded, light) else {
            // Some themes draw no folders or no unknown files.
            return match (is_dir, expanded) {
                (true, true) => crate::icon!("folder-open", 16.),
                (true, false) => crate::icon!("folder", 16.),
                _ => crate::icon!("file-text", 16.),
            }
            .into_any_element();
        };
        let mut images = self.images.borrow_mut();
        if !images.contains_key(name) {
            let svg = self
                .set
                .drawing(name)
                .unwrap_or_default()
                .as_bytes()
                .to_vec();
            let image = Image::from_bytes(ImageFormat::Svg, svg);
            images.insert(name.to_owned(), Arc::new(image));
        }
        img(images[name].clone())
            .flex_none()
            .size(px(16.))
            .into_any_element()
    }
}

pub(super) fn entry(
    path: &Path,
    is_dir: bool,
    expanded: bool,
    light: bool,
    cx: &App,
) -> AnyElement {
    cx.global::<Icons>().draw(path, is_dir, expanded, light)
}
