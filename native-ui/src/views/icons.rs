//! File icons. Only visible rows allocate images.
use crate::theme::{
    LoadNotice, Preferences,
    file_icons::{DEFAULT, Set},
};
use gpui::{AnyElement, App, Global, Image, ImageFormat, RenderImage, img, prelude::*, px};
use std::{cell::RefCell, collections::HashMap, path::Path, sync::Arc};

/// None if the drawing cannot be rendered.
type Large = Option<Arc<RenderImage>>;

pub struct Icons {
    id: String,
    set: Set,
    images: RefCell<HashMap<String, Arc<Image>>>,
    /// Drawn again for each size of the icon view, so that they stay sharp.
    large: RefCell<HashMap<(String, u16), Large>>,
}
impl Global for Icons {}

impl Icons {
    pub fn new(id: &str, set: Set) -> Self {
        Self {
            id: id.to_owned(),
            set,
            images: Default::default(),
            large: Default::default(),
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
            for image in cx.global::<Self>().large.take().into_values().flatten() {
                cx.drop_image(image, None);
            }
        }
        cx.set_global(icons);
    }

    /// Free the drawings of a size that a pane no longer uses. Another pane
    /// with this size draws its visible ones again.
    pub fn forget(size: u16, cx: &mut App) {
        let mut large = cx.global::<Self>().large.borrow_mut();
        let old: Vec<_> = large.extract_if(|(_, s), _| *s == size).collect();
        drop(large);
        for image in old.into_iter().filter_map(|(_, image)| image) {
            cx.drop_image(image, None);
        }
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

    fn draw_large(
        &self,
        path: &Path,
        is_dir: bool,
        light: bool,
        size: u16,
        cx: &App,
    ) -> AnyElement {
        let side = f32::from(size);
        let image = self
            .set
            .lookup(path, is_dir, false, light)
            .and_then(|name| {
                let mut large = self.large.borrow_mut();
                large
                    .entry((name.to_owned(), size))
                    .or_insert_with(|| {
                        let svg = self.set.drawing(name)?.as_bytes();
                        let renderer = cx.svg_renderer();
                        // The result has two pixels for each unit of the drawing.
                        let first = renderer.render_single_frame(svg, 1.).ok()?;
                        let units = first.size(0).width.0.max(first.size(0).height.0) as f32 / 2.;
                        renderer.render_single_frame(svg, side / units).ok()
                    })
                    .clone()
            });
        match image {
            Some(image) => img(image).flex_none().size(px(side)).into_any_element(),
            None if is_dir => crate::icon!("folder", side).into_any_element(),
            None => crate::icon!("file-text", side).into_any_element(),
        }
    }
}

/// The icon of a closed folder or a file in the icon view.
pub(super) fn large(path: &Path, is_dir: bool, light: bool, size: u16, cx: &App) -> AnyElement {
    cx.global::<Icons>()
        .draw_large(path, is_dir, light, size, cx)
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
