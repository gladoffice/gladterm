//! Finds the photo in a HEIC or AVIF file. Phones code it as many tiles, next to
//! a small copy, a depth map and a gain map, and FFmpeg gets only the right ones.
//! A file is a tree of boxes, as described in ISO/IEC 14496-12 and 23008-12.
use super::{Header, MAX_FILE, fitted};
use image::{DynamicImage, RgbaImage, metadata::Orientation};
use moxcms::{ColorProfile, Layout, TransformOptions};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Read, Seek, SeekFrom},
    iter,
};

/// What describes a photo of 200 tiles needs less than 100 KiB.
const MAX_META: u64 = 4 * 1024 * 1024;
/// How many pieces all items of a file can have.
const MAX_PIECES: usize = 64 * 1024;
const MAX_EXIF: u64 = 1024 * 1024;

type Name = [u8; 4];

#[derive(Clone, Copy)]
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let (part, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(part)
    }

    /// The highest byte comes first.
    fn number(&mut self, length: usize) -> Option<u64> {
        let bytes = self.take(length)?;
        Some(bytes.iter().fold(0, |n, byte| (n << 8) | u64::from(*byte)))
    }

    fn small(&mut self, length: usize) -> Option<u32> {
        self.number(length)?.try_into().ok()
    }

    fn name(&mut self) -> Option<Name> {
        self.take(4)?.try_into().ok()
    }

    /// The version of a box and its flags.
    fn version(&mut self) -> Option<(u32, u32)> {
        Some((self.small(1)?, self.small(3)?))
    }

    fn boxes(mut self) -> impl Iterator<Item = (Name, Self)> {
        iter::from_fn(move || {
            let (size, name) = (self.number(4)?, self.name()?);
            let content = match size {
                0 => self.0.len(),
                1 => self.number(8)?.checked_sub(16)?.try_into().ok()?,
                _ => usize::try_from(size).ok()?.checked_sub(8)?,
            };
            Some((name, Self(self.take(content)?)))
        })
    }
}

/// Whether a file calls itself a photo or a sequence of pictures in HEVC.
pub(in crate::views) fn has_brand(start: &[u8]) -> bool {
    const BRANDS: [&[u8]; 6] = [b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx"];
    let brands = Reader(start).boxes().next();
    let brands = brands.filter(|(name, _)| name == b"ftyp");
    brands.is_some_and(|(_, brands)| brands.0.chunks(4).any(|brand| BRANDS.contains(&brand)))
}

/// Where the content of the first box with this name lies among the outer ones.
fn find(file: &mut (impl Read + Seek), wanted: &Name) -> Option<(u64, u64)> {
    let mut at = 0u64;
    for number in 0..64 {
        file.seek(SeekFrom::Start(at)).ok()?;
        let mut head = Vec::new();
        file.by_ref().take(16).read_to_end(&mut head).ok()?;
        let mut head = Reader(&head);
        let (size, name) = (head.number(4)?, head.name()?);
        if number == 0 && name != *b"ftyp" {
            return None;
        }
        let (size, before) = match size {
            0 => (u64::MAX - at, 8),
            1 => (head.number(8)?, 16),
            _ => (size, 8),
        };
        let content = size.checked_sub(before)?;
        if name == *wanted {
            return Some((at + before, content));
        }
        at = at.checked_add(size)?;
    }
    None
}

/// Whether a file has no photo but only a sequence of pictures, like a video.
pub(in crate::views) fn is_sequence(mut file: impl Read + Seek) -> bool {
    find(&mut file, b"meta").is_none() && find(&mut file, b"moov").is_some()
}

fn description(file: &mut (impl Read + Seek)) -> Option<Vec<u8>> {
    let (start, length) = find(file, b"meta")?;
    if length > MAX_META {
        return None;
    }
    read(file, start, length)
}

fn read(file: &mut (impl Read + Seek), start: u64, length: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(start)).ok()?;
    file.by_ref().take(length).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 == length).then_some(bytes)
}

#[derive(Default)]
struct Item {
    kind: Name,
    /// In the description itself, not in the rest of the file.
    inside: bool,
    /// The start and length of each piece.
    pieces: Vec<(u64, u64)>,
    /// Numbers of properties, from 1.
    properties: Vec<usize>,
}

/// The pictures and other items of a file, and how they belong together.
struct Items<'a> {
    main: u32,
    all: BTreeMap<u32, Item>,
    properties: Vec<(Name, Reader<'a>)>,
    /// The kind, the item that refers to others, and these.
    references: Vec<(Name, u32, Vec<u32>)>,
    data: &'a [u8],
}

impl<'a> Items<'a> {
    fn new(description: &'a [u8]) -> Option<Self> {
        let mut description = Reader(description);
        description.version()?;
        let boxes: BTreeMap<_, _> = description.boxes().collect();
        let open = |name: &Name| {
            let mut content = *boxes.get(name)?;
            let (version, _) = content.version()?;
            Some((version, content))
        };

        let (version, mut main) = open(b"pitm")?;
        let main = main.small(if version == 0 { 2 } else { 4 })?;

        let mut all = BTreeMap::new();
        let (version, mut infos) = open(b"iinf")?;
        infos.take(if version == 0 { 2 } else { 4 })?;
        for (_, mut info) in infos.boxes().filter(|(name, _)| name == b"infe") {
            let (version, _) = info.version()?;
            if !matches!(version, 2 | 3) {
                continue;
            }
            let id = info.small(if version == 2 { 2 } else { 4 })?;
            // Zero, unless the item is encrypted.
            info.take(2)?;
            let kind = info.name()?;
            all.insert(
                id,
                Item {
                    kind,
                    ..Item::default()
                },
            );
        }

        let (version, mut places) = open(b"iloc")?;
        let sizes = places.number(2)?;
        let size = |shift: u32| (sizes >> shift) as usize & 15;
        let wide = if version < 2 { 2 } else { 4 };
        let mut left = MAX_PIECES;
        for _ in 0..places.number(wide)? {
            let id = places.small(wide)?;
            let method = if version == 0 {
                0
            } else {
                places.number(2)? & 15
            };
            let elsewhere = places.number(2)? != 0;
            let base = places.number(size(4))?;
            let count = places.number(2)? as usize;
            left = left.checked_sub(count)?;
            let mut pieces = Vec::new();
            for _ in 0..count {
                if version > 0 {
                    places.take(size(0))?;
                }
                let start = base.checked_add(places.number(size(12))?)?;
                pieces.push((start, places.number(size(8))?));
            }
            // Other files and parts of other items are never used for photos.
            if !elsewhere
                && method < 2
                && let Some(item) = all.get_mut(&id)
            {
                (item.inside, item.pieces) = (method == 1, pieces);
            }
        }

        let mut references = Vec::new();
        if let Some((version, content)) = open(b"iref") {
            let wide = if version == 0 { 2 } else { 4 };
            for (name, mut content) in content.boxes() {
                let from = content.small(wide)?;
                let count = content.number(2)?;
                let to = (0..count).map(|_| content.small(wide));
                references.push((name, from, to.collect::<Option<_>>()?));
            }
        }

        let mut properties = Vec::new();
        for (name, mut content) in boxes.get(b"iprp")?.boxes() {
            if name == *b"ipco" {
                properties = content.boxes().collect();
            } else if name == *b"ipma" {
                let (version, flags) = content.version()?;
                for _ in 0..content.number(4)? {
                    let id = content.small(if version == 0 { 2 } else { 4 })?;
                    let mut item = all.get_mut(&id);
                    for _ in 0..content.number(1)? {
                        // The highest bit marks a property that a reader must know.
                        let number = if flags & 1 == 0 {
                            content.number(1)? & 0x7f
                        } else {
                            content.number(2)? & 0x7fff
                        };
                        if let Some(item) = &mut item {
                            item.properties.push(number as usize);
                        }
                    }
                }
            }
        }
        Some(Self {
            main,
            all,
            properties,
            references,
            data: boxes.get(b"idat").map_or(&[], |data| data.0),
        })
    }

    fn properties(&self, id: u32) -> impl Iterator<Item = (Name, Reader<'a>)> {
        let numbers = self.all.get(&id).into_iter().flat_map(|i| &i.properties);
        numbers.filter_map(|number| self.properties.get(number.checked_sub(1)?).copied())
    }

    fn property(&self, id: u32, wanted: &Name) -> Option<Reader<'a>> {
        self.properties(id)
            .find_map(|(name, content)| (name == *wanted).then_some(content))
    }

    /// The items that refer to this one in some way.
    fn about(&self, kind: Name, id: u32) -> impl Iterator<Item = u32> {
        let about = move |(name, _, to): &&(Name, u32, Vec<u32>)| *name == kind && to.contains(&id);
        self.references
            .iter()
            .filter(about)
            .map(|(_, from, _)| *from)
    }

    /// The content of an item. `left` limits that of all items together, because
    /// they can share their bytes.
    fn content(&self, file: &mut (impl Read + Seek), id: u32, left: &mut u64) -> Option<Vec<u8>> {
        let item = self.all.get(&id)?;
        let mut content = Vec::new();
        for &(start, length) in &item.pieces {
            *left = left.checked_sub(length)?;
            if item.inside {
                let mut data = Reader(self.data);
                data.take(start.try_into().ok()?)?;
                content.extend(data.take(length.try_into().ok()?)?);
            } else {
                content.extend(read(file, start, length)?);
            }
        }
        (!content.is_empty()).then_some(content)
    }

    /// Before it is turned.
    fn size(&self, id: u32) -> Option<(u32, u32)> {
        let mut size = self.property(id, b"ispe")?;
        size.version()?;
        let size = (size.small(4)?, size.small(4)?);
        (size.0 > 0 && size.1 > 0).then_some(size)
    }

    /// The left and top edge and the size of the part to show, before it is turned.
    fn visible(&self, id: u32, size: (u32, u32)) -> (u32, u32, u32, u32) {
        let part = || {
            let mut clip = self.property(id, b"clap")?;
            // Each number is a fraction.
            let mut fraction = || {
                let (above, below) = (clip.small(4)? as i32, clip.small(4)? as i32);
                (below != 0).then(|| f64::from(above) / f64::from(below))
            };
            let (width, height) = (fraction()?.round(), fraction()?.round());
            // From the middle of the photo to the middle of the part.
            let left = (fraction()? + (f64::from(size.0) - width) / 2.).round();
            let top = (fraction()? + (f64::from(size.1) - height) / 2.).round();
            let fits = |start: f64, length: f64, all: u32| {
                start >= 0. && length >= 1. && start + length <= f64::from(all)
            };
            (fits(left, width, size.0) && fits(top, height, size.1)).then_some((
                left as u32,
                top as u32,
                width as u32,
                height as u32,
            ))
        };
        part().unwrap_or((0, 0, size.0, size.1))
    }

    /// The items that make up a grid, row by row.
    fn tiles(&self, id: u32) -> Option<&[u32]> {
        let parts = |(name, from, _): &&(Name, u32, _)| name == b"dimg" && *from == id;
        Some(&self.references.iter().find(parts)?.2)
    }

    /// The colors of the whole photo count before those of a tile.
    fn colors(&self, id: u32) -> Vec<(Name, Reader<'a>)> {
        let tile = self.tiles(id).and_then(|tiles| tiles.first().copied());
        let colors = [Some(id), tile].into_iter().flatten().map(|id| {
            let colors = self.properties(id).filter(|(name, _)| name == b"colr");
            let colors = colors.filter_map(|(_, mut color)| Some((color.name()?, color)));
            colors.collect::<Vec<_>>()
        });
        colors
            .into_iter()
            .find(|c| !c.is_empty())
            .unwrap_or_default()
    }

    /// How to turn the pixels. The Exif data repeats this and does not count.
    fn orientation(&self, id: u32) -> Orientation {
        // Mirror left and right first, and then turn clockwise so many times.
        let (mut mirrored, mut turns) = (false, 0);
        for (name, mut content) in self.properties(id) {
            let value = content.number(1).unwrap_or(0) as usize;
            match &name {
                b"irot" => turns = (turns + 4 - value % 4) % 4,
                b"imir" => {
                    // 0 exchanges top and bottom, and 1 left and right.
                    let sum = if value & 1 == 0 { 6 } else { 4 };
                    turns = (sum - turns) % 4;
                    mirrored = !mirrored;
                }
                _ => {}
            }
        }
        let exif = if mirrored { [2, 7, 4, 5] } else { [1, 6, 3, 8] };
        Orientation::from_exif(exif[turns]).unwrap_or(Orientation::NoTransforms)
    }

    fn exif(&self, file: &mut (impl Read + Seek)) -> Option<Vec<u8>> {
        let is_exif = |id: &u32| self.all.get(id).is_some_and(|item| item.kind == *b"Exif");
        let id = self.about(*b"cdsc", self.main).find(is_exif)?;
        let content = self.content(file, id, &mut { MAX_EXIF })?;
        let mut content = Reader(&content);
        let before = content.number(4)?.try_into().ok()?;
        content.take(before)?;
        Some(content.0.to_vec())
    }
}

/// The size after turning the photo, its Exif data and maybe its color profile.
pub(super) fn header(mut file: impl Read + Seek, profile: bool) -> Option<Header> {
    let description = description(&mut file)?;
    let items = Items::new(&description)?;
    let (_, _, mut width, mut height) = items.visible(items.main, items.size(items.main)?);
    if items.orientation(items.main).to_exif() > 4 {
        (width, height) = (height, width);
    }
    Some(Header {
        width,
        height,
        exif: items.exif(&mut file),
        profile: profile
            .then(|| items.colors(items.main))
            .and_then(|colors| Some(colors.into_iter().find(is_profile)?.1.0.to_vec())),
    })
}

fn is_profile((kind, _): &(Name, Reader)) -> bool {
    matches!(kind, b"prof" | b"rICC")
}

pub(in crate::views) struct Photo {
    /// HEIC or AVIF, for people.
    pub(in crate::views) format: &'static str,
    /// FFmpeg's demuxer for the stream.
    pub(in crate::views) demuxer: &'static str,
    /// All tiles as the frames of a video.
    pub(in crate::views) stream: Vec<u8>,
    /// FFmpeg's filters, which put the tiles together and shrink the photo.
    pub(in crate::views) filters: String,
    /// What the filters return.
    pub(in crate::views) width: u32,
    pub(in crate::views) height: u32,
    /// Before it was shrunk, but turned.
    pub(in crate::views) original: (u32, u32),
    orientation: Orientation,
    profile: Option<ColorProfile>,
}

impl Photo {
    /// To fit a square, or as large as the Editor shows a picture.
    pub(in crate::views) fn read(mut file: impl Read + Seek, side: Option<u32>) -> Option<Self> {
        let description = description(&mut file)?;
        let items = Items::new(&description)?;
        // The camera has already made a small copy.
        let large_enough = |id: &u32| {
            let size = items.size(*id);
            // A copy of all of a photo that shows only a part is of no use.
            let cut = |id| items.property(id, b"clap").is_some();
            (cut(*id) || !cut(items.main))
                && side.is_some_and(|side| size.is_some_and(|(w, h)| w.max(h) >= side))
        };
        let copy = items.about(*b"thmb", items.main).find(large_enough);
        let id = copy.unwrap_or(items.main);

        let mut left = MAX_FILE;
        let (mut width, mut height) = items.size(id)?;
        let mut filters = String::new();
        let single = [id];
        let mut tiles = &single[..];
        if items.all.get(&id)?.kind == *b"grid" {
            let grid = items.content(&mut file, id, &mut left)?;
            let mut grid = Reader(&grid);
            let (_, flags) = (grid.number(1)?, grid.number(1)?);
            let (rows, columns) = (grid.small(1)? + 1, grid.small(1)? + 1);
            let wide = if flags & 1 == 0 { 2 } else { 4 };
            (width, height) = (grid.small(wide)?, grid.small(wide)?);
            tiles = items.tiles(id)?;
            // A tile that comes back would cost its time again and again.
            let different = tiles.iter().collect::<BTreeSet<_>>().len() == tiles.len();
            if !different || tiles.len() != (rows * columns) as usize || width == 0 || height == 0 {
                return None;
            }
            // The last tiles can reach beyond the photo.
            filters = format!("tile={columns}x{rows},crop={width}:{height}:0:0:exact=1,");
        }

        let (left_edge, top, w, h) = items.visible(id, (width, height));
        if (w, h) != (width, height) {
            filters += &format!("crop={w}:{h}:{left_edge}:{top}:exact=1,");
            (width, height) = (w, h);
        }

        let kind = items.all.get(tiles.first()?)?.kind;
        let (format, demuxer) = match &kind {
            b"hvc1" | b"hev1" => ("HEIC", "hevc"),
            b"av01" => ("AVIF", "obu"),
            _ => return None,
        };
        let mut stream = Vec::new();
        for tile in tiles {
            if items.all.get(tile)?.kind != kind {
                return None;
            }
            let content = items.content(&mut file, *tile, &mut left)?;
            if demuxer == "hevc" {
                hevc(items.property(*tile, b"hvcC")?, &content, &mut stream)?;
            } else {
                // The mark between two frames.
                stream.extend([0x12, 0]);
                stream.extend(content);
            }
            // The settings of the decoder come again with each tile.
            if stream.len() as u64 > 2 * MAX_FILE {
                return None;
            }
        }

        let orientation = items.orientation(id);
        let original = if orientation.to_exif() > 4 {
            (height, width)
        } else {
            (width, height)
        };
        (width, height) = fitted(width, height, side);
        filters += &format!("scale={width}:{height}:flags=bilinear");
        let mut profile = None;
        for (kind, mut color) in items.colors(id) {
            match &kind {
                b"prof" | b"rICC" => profile = ColorProfile::new_from_slice(color.0).ok(),
                b"nclx" => {
                    let (primaries, transfer) = (color.number(2)?, color.number(2)?);
                    match color.number(2)? {
                        1 => filters += ":in_color_matrix=bt709",
                        5 | 6 => filters += ":in_color_matrix=bt601",
                        9 => filters += ":in_color_matrix=bt2020",
                        _ => {}
                    }
                    let full = color.number(1)? >> 7 == 1;
                    filters += if full {
                        ":in_range=full"
                    } else {
                        ":in_range=limited"
                    };
                    // Display P3, unless a profile says it better.
                    if (primaries, transfer) == (12, 13) {
                        profile = profile.or_else(|| Some(ColorProfile::new_display_p3()));
                    }
                }
                _ => {}
            }
        }
        filters += ",format=rgba";
        Some(Self {
            format,
            demuxer,
            stream,
            filters,
            width,
            height,
            original,
            orientation,
            profile,
        })
    }

    /// Turn what FFmpeg returned the right way up, with the colors of a screen.
    pub(in crate::views) fn finish(self, pixels: Vec<u8>) -> Option<RgbaImage> {
        let mut image = RgbaImage::from_raw(self.width, self.height, pixels)?;
        if let Some(profile) = self.profile {
            to_srgb(&mut image, &profile);
        }
        let mut image = DynamicImage::from(image);
        image.apply_orientation(self.orientation);
        Some(image.into_rgba8())
    }
}

/// Files have the length before each unit, and a stream has a mark there.
fn hevc(mut settings: Reader, content: &[u8], stream: &mut Vec<u8>) -> Option<()> {
    let mut add = |unit: &[u8]| {
        stream.extend([0, 0, 0, 1]);
        stream.extend(unit);
    };
    settings.take(21)?;
    let wide = (settings.number(1)? as usize & 3) + 1;
    for _ in 0..settings.number(1)? {
        settings.take(1)?;
        for _ in 0..settings.number(2)? {
            let length = settings.number(2)? as usize;
            add(settings.take(length)?);
        }
    }
    let mut content = Reader(content);
    while !content.0.is_empty() {
        let length = content.number(wide)?.try_into().ok()?;
        add(content.take(length)?);
    }
    Some(())
}

/// Leave the colors alone if the profile is of no use.
fn to_srgb(image: &mut RgbaImage, profile: &ColorProfile) {
    let srgb = ColorProfile::new_srgb();
    let options = TransformOptions::default();
    let Ok(transform) = profile.create_transform_8bit(Layout::Rgba, &srgb, Layout::Rgba, options)
    else {
        return;
    };
    let mut before = vec![0; image.width() as usize * 4];
    for row in image.chunks_exact_mut(before.len()) {
        before.copy_from_slice(row);
        if transform.transform(&before, row).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::media;
    use std::{fs::File, io::Cursor};

    /// Four tiles of 64 × 64 pixels, of which 120 × 100 show, turned to the right.
    /// The Exif data asks for that turn as well. There is also a gray gain map.
    const PHOTO: &str = "tests/data/photo.heic";

    #[test]
    fn a_photo_has_the_size_and_exif_of_its_main_item() {
        let bytes = std::fs::read(PHOTO).unwrap();
        assert!(has_brand(&bytes[..64]));
        assert!(!is_sequence(Cursor::new(&bytes)));
        let found = header(Cursor::new(&bytes), true).unwrap();
        assert_eq!((found.width, found.height), (100, 120));
        let taken = jiff::civil::date(2025, 7, 9).at(18, 30, 5, 0);
        let exif = found.exif.unwrap();
        assert_eq!(super::super::photographed(&exif), Some(taken));

        let photo = Photo::read(Cursor::new(&bytes), None).unwrap();
        assert_eq!((photo.format, photo.original), ("HEIC", (100, 120)));
        assert!(photo.filters.starts_with("tile=2x2,crop=120:100:0:0"));
        let small = Photo::read(Cursor::new(&bytes), Some(60)).unwrap();
        assert_eq!((small.width, small.height), (60, 50));
    }

    #[test]
    fn a_damaged_photo_never_stops_the_program() {
        let bytes = std::fs::read(PHOTO).unwrap();
        let open = |bytes: &[u8]| {
            has_brand(bytes);
            is_sequence(Cursor::new(bytes));
            header(Cursor::new(bytes), true);
            Photo::read(Cursor::new(bytes), Some(16)).is_some()
        };
        for length in 0..bytes.len() {
            assert!(!open(&bytes[..length]), "{length}");
        }
        for at in 0..bytes.len() {
            for value in [0, 1, 0x7f, 0xff] {
                let mut bytes = bytes.clone();
                bytes[at] = value;
                open(&bytes);
            }
        }
    }

    #[test]
    fn a_photo_shows_only_its_visible_part() {
        // 101 × 77 of 102 × 78, half a pixel from the middle.
        let clip = [101, 1, 77, 1, -1, 2, -1, 2].map(i32::to_be_bytes).concat();
        let visible = |clip: &[u8]| {
            let item = Item {
                properties: vec![1],
                ..Item::default()
            };
            let items = Items {
                main: 1,
                all: [(1, item)].into(),
                properties: vec![(*b"clap", Reader(clip))],
                references: Vec::new(),
                data: &[],
            };
            items.visible(1, (102, 78))
        };
        assert_eq!(visible(&clip), (0, 0, 101, 77));
        let all = (0, 0, 102, 78);
        assert_eq!(visible(&clip[..31]), all);
        assert_eq!(visible(&[0; 32]), all);
        let far = [101, 1, 77, 1, 9, 1, 0, 1].map(i32::to_be_bytes).concat();
        assert_eq!(visible(&far), all);
    }

    #[test]
    fn a_photo_that_repeats_a_tile_is_refused() {
        let mut bytes = std::fs::read(PHOTO).unwrap();
        let tiles = bytes.windows(4).position(|name| name == b"dimg").unwrap() + 8;
        bytes.copy_within(tiles..tiles + 2, tiles + 2);
        assert!(Photo::read(Cursor::new(&bytes), None).is_none());
    }

    #[test]
    fn turns_and_mirrors_follow_each_other() {
        // The property and its value, and the same as an Exif orientation.
        let turned = |steps: &[(&Name, u8)]| {
            let content: Vec<_> = steps.iter().map(|(_, value)| [*value]).collect();
            let properties = steps.iter().zip(&content);
            let item = Item {
                properties: (1..=steps.len()).collect(),
                ..Item::default()
            };
            let items = Items {
                main: 1,
                all: [(1, item)].into(),
                properties: properties
                    .map(|((name, _), value)| (**name, Reader(value)))
                    .collect(),
                references: Vec::new(),
                data: &[],
            };
            items.orientation(1).to_exif()
        };
        let (turn, mirror) = (b"irot", b"imir");
        assert_eq!(turned(&[]), 1);
        assert_eq!([1, 2, 3].map(|n| turned(&[(turn, n)])), [8, 3, 6]);
        assert_eq!([0, 1].map(|n| turned(&[(mirror, n)])), [4, 2]);
        // Turned to the left and then mirrored, and the other way round.
        assert_eq!(turned(&[(turn, 1), (mirror, 1)]), 7);
        assert_eq!(turned(&[(mirror, 1), (turn, 1)]), 5);
        assert_eq!(turned(&[(mirror, 0), (mirror, 0)]), 1);
    }

    #[test]
    fn the_tiles_of_a_photo_show_together_in_the_colors_of_a_screen() {
        let file = File::open(PHOTO).unwrap();
        let photo = match media::thumbnail(&file, "image/heif", 512) {
            Err(media::Error::Missing(_)) => return,
            photo => photo.unwrap(),
        };
        assert_eq!(photo.dimensions(), (100, 120));
        // Blue is at the top left after the turn, and yellow below it.
        for (x, y, color) in [
            (10, 10, [52, 80, 184]),
            (90, 10, [212, 114, 68]),
            (10, 110, [199, 200, 0]),
            (90, 110, [0, 163, 66]),
        ] {
            let shown = photo.get_pixel(x, y).0;
            let close = shown.iter().zip(color).all(|(a, b)| a.abs_diff(b) < 8);
            assert!(close, "{shown:?} at {x}, {y}");
        }
    }
}
