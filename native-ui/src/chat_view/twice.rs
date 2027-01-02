//! Which pictures on the terminal's screen Chat shows already. A program can send
//! a smaller copy, so this compares what they look like.
use super::{ChatView, Client};
use crate::{platform::transcript::picture::Picture, views::chat_sample};
use gpui::{AppContext, Context, ImageId, RenderImage, Task};
use image::{RgbaImage, imageops};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
};

/// Both are compared at this size.
const SIDE: u32 = 32;
/// How much a color can change when a program makes a picture smaller.
const MOST: u8 = 40;
const MEAN: u32 = 5;

#[derive(Clone)]
struct Look {
    size: (u32, u32),
    colors: Vec<u8>,
}

impl Look {
    fn new(image: &RenderImage) -> Option<Self> {
        let size = image.size(0);
        let size = (size.width.0 as u32, size.height.0 as u32);
        let mut all = RgbaImage::from_raw(size.0, size.1, image.as_bytes(0)?.to_vec())?;
        for pixel in all.pixels_mut() {
            let alpha = u16::from(pixel[3]);
            for color in &mut pixel.0[..3] {
                *color = (u16::from(*color) * alpha / 255) as u8;
            }
        }
        let small = imageops::resize(&all, SIDE, SIDE, imageops::FilterType::Triangle);
        Some(Self {
            size,
            colors: small.into_raw(),
        })
    }

    fn same(&self, other: &Self) -> bool {
        let ((w, h), (other_w, other_h)) = (self.size, other.size);
        // A side of a small copy is rounded.
        let (a, b) = (w as f32 * other_h as f32, h as f32 * other_w as f32);
        let differ = self.colors.iter().zip(&other.colors);
        let differ = differ.map(|(a, b)| a.abs_diff(*b));
        (a - b).abs() <= a.max(b) * 0.05
            && differ.clone().all(|n| n <= MOST)
            && differ.map(u32::from).sum::<u32>() <= MEAN * self.colors.len() as u32
    }
}

type Looks = Arc<Mutex<HashMap<Picture, Option<Look>>>>;

#[derive(Default)]
pub(super) struct Twice {
    /// Goes up when the conversation gets other pictures.
    version: usize,
    /// What the last comparison was about.
    compared: Option<(Vec<ImageId>, usize)>,
    looks: Looks,
    /// Pictures of the terminal that the conversation lacks.
    only: Vec<ImageId>,
    task: Option<Task<()>>,
}

impl Twice {
    pub(super) fn changed(&mut self) {
        self.version += 1;
    }

    /// Nothing is on the screen that Chat could show twice.
    pub(super) fn clear(&mut self) {
        *self = Self {
            version: self.version,
            ..Self::default()
        };
    }
}

/// The images that are none of these pictures. This reads each picture once, and
/// only until every image is found.
fn missing(images: &[Arc<RenderImage>], pictures: &[Picture], looks: &Looks) -> Vec<ImageId> {
    let mut left: Vec<_> = images
        .iter()
        .map(|image| (image.id, Look::new(image)))
        .collect();
    for picture in pictures {
        if left.iter().all(|(_, look)| look.is_none()) {
            break;
        }
        let known = looks.lock().unwrap().get(picture).cloned();
        let look = known.unwrap_or_else(|| {
            let look = chat_sample(picture, 256).and_then(|image| Look::new(&image));
            looks.lock().unwrap().insert(picture.clone(), look.clone());
            look
        });
        if let Some(look) = look {
            left.retain(|(_, image)| image.as_ref().is_none_or(|image| !image.same(&look)));
        }
    }
    let current: HashSet<_> = pictures.iter().collect();
    looks
        .lock()
        .unwrap()
        .retain(|picture, _| current.contains(picture));
    left.into_iter().map(|(id, _)| id).collect()
}

impl ChatView {
    pub(crate) fn lacks(&self, image: &RenderImage) -> bool {
        self.twice.only.contains(&image.id)
    }
}

impl Client {
    /// Compare the pictures on the terminal's screen with those of the conversation.
    pub(crate) fn find_pictures(&mut self, cx: &mut Context<Self>) {
        let images = self.frame.pictures.iter();
        let images: Vec<_> = images.map(|(_, p)| p.frame(true).0.clone()).collect();
        let view = &mut self.conversation;
        if images.is_empty() {
            return view.twice.clear();
        }
        let ids: Vec<_> = images.iter().map(|image| image.id).collect();
        let now = Some((ids, view.twice.version));
        if view.twice.compared == now {
            return;
        }
        view.twice.compared = now;
        // The newest first, because those are on the screen.
        let sections = view.layout.sections.iter().rev();
        let shown = sections.filter_map(|section| view.pictures.get(&section.id));
        let pictures: Vec<_> = shown.flat_map(|p| p.iter().rev()).cloned().collect();
        let looks = view.twice.looks.clone();
        view.twice.task = Some(cx.spawn(async move |this, cx| {
            let only = cx
                .background_spawn(async move { missing(&images, &pictures, &looks) })
                .await;
            let _ = this.update(cx, |page, cx| {
                page.conversation.twice.only = only;
                cx.notify();
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Frame, ImageFormat, Rgba};

    #[test]
    fn a_smaller_copy_is_the_same_picture_and_another_one_is_not() {
        let folder = tempfile::tempdir().unwrap();
        let draw = |w, h, seed: u32| {
            RgbaImage::from_fn(w, h, |x, y| {
                let on = (x / 40 + y / 25 * seed).is_multiple_of(3);
                Rgba(if on {
                    [200, 40, 90, 255]
                } else {
                    [20, 30, 40, 255]
                })
            })
        };
        let image = |image: &RgbaImage, w, h| {
            let mut small = imageops::resize(image, w, h, imageops::FilterType::Lanczos3);
            // The screen has blue first.
            small.pixels_mut().for_each(|pixel| pixel.0.swap(0, 2));
            Arc::new(RenderImage::new([Frame::new(small)]))
        };
        let save = |name: &str, image: &RgbaImage| {
            let path = folder.path().join(name);
            image.save_with_format(&path, ImageFormat::Png).unwrap();
            let modified = path.metadata().unwrap().modified().unwrap();
            Picture::File { path, modified }
        };
        let (one, other) = (draw(640, 400, 1), draw(640, 400, 2));
        let pictures = [save("other.png", &other), save("one.png", &one)];
        let looks = Looks::default();
        let images = [
            image(&one, 640, 400),
            image(&one, 179, 112),
            image(&one, 200, 200),
            image(&draw(640, 400, 0), 640, 400),
        ];
        let lacks = missing(&images, &pictures, &looks);
        assert_eq!(lacks, [images[2].id, images[3].id]);
        assert_eq!(
            missing(&images[..1], &pictures[..1], &looks),
            [images[0].id]
        );
        // What left the conversation is not kept.
        assert_eq!(looks.lock().unwrap().len(), 1);
        assert_eq!(missing(&images[3..], &[], &looks), [images[3].id]);
        assert!(looks.lock().unwrap().is_empty());
    }
}
