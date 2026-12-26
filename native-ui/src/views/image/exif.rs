//! What a camera writes about a photo. The file can say anything, so every
//! place is checked before it is read. Only the three directories below count.
//! Nothing follows the chain to further ones, which could be a circle.
use crate::{i18n::tr, views::facts::line};
use jiff::civil::DateTime;

const EXIF: u16 = 0x8769;
const GPS: u16 = 0x8825;

const ASCII: u16 = 2;
const RATIONAL: u16 = 5;
const SIGNED_RATIONAL: u16 = 10;

/// The directories of the TIFF format, which EXIF and MPF share.
pub(super) struct Tiff<'a> {
    bytes: &'a [u8],
    little: bool,
}

impl<'a> Tiff<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        let little = bytes.starts_with(b"II");
        Self { bytes, little }
    }

    fn exif(bytes: &'a [u8]) -> Self {
        Self::new(bytes.strip_prefix(b"Exif\0\0").unwrap_or(bytes))
    }

    fn short(&self, at: usize) -> Option<u16> {
        let bytes = self.bytes.get(at..at + 2)?.try_into().ok()?;
        Some(if self.little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    }

    pub(super) fn long(&self, at: usize) -> Option<u32> {
        let bytes = self.bytes.get(at..at + 4)?.try_into().ok()?;
        Some(if self.little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    }

    /// Where the entry of a directory with this tag starts.
    pub(super) fn entry(&self, directory: usize, tag: u16) -> Option<usize> {
        (0..usize::from(self.short(directory)?))
            .map(|i| directory + 2 + 12 * i)
            .find(|entry| self.short(*entry) == Some(tag))
    }

    /// The directory that an entry of the first one points to.
    fn directory(&self, tag: u16) -> Option<usize> {
        let entry = self.entry(self.long(4)? as usize, tag)?;
        Some(self.long(entry + 8)? as usize)
    }

    /// A time without the zero after it.
    fn time(&self, directory: usize, tag: u16) -> Option<DateTime> {
        let start = self.long(self.entry(directory, tag)? + 8)? as usize;
        let text = std::str::from_utf8(self.bytes.get(start..start + 19)?).ok()?;
        DateTime::strptime("%Y:%m:%d %H:%M:%S", text).ok()
    }

    fn text(&self, directory: usize, tag: u16) -> Option<String> {
        let entry = self.entry(directory, tag)?;
        if self.short(entry + 2)? != ASCII {
            return None;
        }
        let count = self.long(entry + 4)? as usize;
        // Up to four bytes stand in the entry itself.
        let start = if count > 4 {
            self.long(entry + 8)? as usize
        } else {
            entry + 8
        };
        let bytes = self.bytes.get(start..start.checked_add(count)?)?;
        // The copyright can have a second part after a zero, for the editor.
        let mut parts = bytes.split(|b| *b == 0);
        // `line` cuts long texts, so do not convert megabytes before.
        parts.find_map(|part| line(&String::from_utf8_lossy(&part[..part.len().min(4096)])))
    }

    /// A whole number of any size.
    fn number(&self, directory: usize, tag: u16) -> Option<u32> {
        let entry = self.entry(directory, tag)?;
        match self.short(entry + 2)? {
            1 => self.bytes.get(entry + 8).copied().map(u32::from),
            3 => self.short(entry + 8).map(u32::from),
            4 => self.long(entry + 8),
            _ => None,
        }
    }

    /// The fraction at this place of a list.
    fn fraction(&self, directory: usize, tag: u16, i: u32) -> Option<f64> {
        let entry = self.entry(directory, tag)?;
        let signed = match self.short(entry + 2)? {
            RATIONAL => false,
            SIGNED_RATIONAL => true,
            _ => return None,
        };
        if i >= self.long(entry + 4)? {
            return None;
        }
        let at = self.long(entry + 8)? as usize + 8 * i as usize;
        let part = |at| {
            let value = self.long(at)?;
            Some(if signed {
                f64::from(value.cast_signed())
            } else {
                f64::from(value)
            })
        };
        let (above, below) = (part(at)?, part(at + 4)?);
        (below != 0.).then(|| above / below)
    }

    fn positive(&self, directory: usize, tag: u16) -> Option<f64> {
        self.fraction(directory, tag, 0).filter(|value| *value > 0.)
    }

    /// Degrees, minutes and seconds as one number, negative in the south and west.
    fn degrees(&self, gps: usize, tag: u16, negative: &str, most: f64) -> Option<f64> {
        let part = |i| self.fraction(gps, tag, i);
        let degrees =
            part(0)? + part(1).unwrap_or_default() / 60. + part(2).unwrap_or_default() / 3600.;
        // The entry before each number names the half of the globe.
        let half = self.text(gps, tag - 1)?;
        let sign = if half.eq_ignore_ascii_case(negative) {
            -1.
        } else {
            1.
        };
        (0. ..=most).contains(&degrees).then_some(sign * degrees)
    }
}

/// The time on the clock of the camera when it took the photo.
pub(in crate::views) fn photographed(exif: &[u8]) -> Option<DateTime> {
    let exif = Tiff::exif(exif);
    let details = exif.directory(EXIF)?;
    // Taken, or digitized for a scan.
    [0x9003, 0x9004]
        .into_iter()
        .find_map(|tag| exif.time(details, tag))
}

/// With at most this many digits after the point, but one or more.
fn decimal(value: f64, digits: usize) -> String {
    let text = format!("{value:.digits$}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.into()
}

fn exposure_time(seconds: f64) -> String {
    if seconds < 0.3 {
        format!("1/{:.0} s", 1. / seconds)
    } else {
        format!("{} s", decimal(seconds, 1))
    }
}

fn compensation(steps: f64) -> String {
    let text = decimal(steps, 2);
    let sign = if steps > 0. && text != "0" { "+" } else { "" };
    format!("{sign}{text} EV")
}

fn metering(mode: u32) -> Option<&'static str> {
    Some(match mode {
        1 => tr("Average"),
        2 => tr("Center-weighted"),
        3 => tr("Spot"),
        4 => tr("Multi-spot"),
        5 => tr("Pattern"),
        6 => tr("Partial"),
        _ => return None,
    })
}

/// Titles and values of everything else that the camera or a program wrote
/// about the picture, in the order of the dialog.
pub(in crate::views) fn photo(exif: &[u8]) -> Vec<(&'static str, String)> {
    let exif = Tiff::exif(exif);
    let mut rows = Vec::new();
    let mut add = |title, value: Option<String>| rows.extend(value.map(|value| (title, value)));
    let first = exif.long(4).map(|at| at as usize);
    let text = |tag| exif.text(first?, tag);

    add("Camera maker", text(0x010f));
    add("Camera model", text(0x0110));
    if let Some(details) = exif.directory(EXIF) {
        let positive = |tag| exif.positive(details, tag);
        let number = |tag| exif.number(details, tag);
        let lens = exif.text(details, 0xa434);
        add("Lens", lens.or_else(|| exif.text(details, 0xa433)));
        add("Exposure time", positive(0x829a).map(exposure_time));
        let aperture = positive(0x829d).map(|n| format!("f/{}", decimal(n, 1)));
        add("Aperture", aperture);
        // Values over 65534 do not fit and stand in another place.
        let iso = number(0x8827).filter(|iso| (1..65535).contains(iso));
        let iso = iso.or_else(|| number(0x8832)).filter(|iso| *iso > 0);
        add("ISO", iso.map(|iso| iso.to_string()));
        let length = positive(0x920a).map(|mm| format!("{} mm", decimal(mm, 2)));
        add("Focal length", length);
        let equivalent = number(0xa405).filter(|mm| *mm > 0);
        add("35 mm equivalent", equivalent.map(|mm| format!("{mm} mm")));
        let flash = number(0x9209).map(|flash| if flash & 1 == 1 { tr("On") } else { tr("Off") });
        add("Flash", flash.map(str::to_owned));
        let steps = exif.fraction(details, 0x9204, 0);
        add("Exposure compensation", steps.map(compensation));
        let mode = number(0x9207).and_then(metering);
        add("Metering mode", mode.map(str::to_owned));
        let white = number(0xa403).and_then(|mode| match mode {
            0 => Some(tr("Automatic")),
            1 => Some(tr("Manual")),
            _ => None,
        });
        add("White balance", white.map(str::to_owned));
    }
    add("Software", text(0x0131));
    add("Artist", text(0x013b));
    add("Copyright", text(0x8298));
    add("Description", text(0x010e));
    if let Some(gps) = exif.directory(GPS) {
        let latitude = exif.degrees(gps, 2, "S", 90.);
        let place = latitude.zip(exif.degrees(gps, 4, "W", 180.));
        add(
            "GPS position",
            place.map(|(latitude, longitude)| format!("{latitude:.6}, {longitude:.6}")),
        );
        // From the sea or from the ellipsoid of the globe, above or below.
        let below = matches!(exif.number(gps, 5), Some(1 | 3));
        let altitude = exif.fraction(gps, 6, 0);
        let altitude = altitude.map(|meters| if below { -meters } else { meters });
        add(
            "Altitude",
            altitude.map(|meters| format!("{} m", decimal(meters, 1))),
        );
    }
    rows
}

#[cfg(test)]
pub(in crate::views) mod tests {
    use super::*;

    enum Value<'a> {
        Text(&'a str),
        Short(u16),
        Fractions(&'a [(i32, u32)]),
        /// A kind, a count and the last four bytes, true or not.
        Raw(u16, u32, u32),
    }
    use Value::{Fractions, Raw, Short, Text};

    struct Writer {
        bytes: Vec<u8>,
        little: bool,
    }

    impl Writer {
        fn new(little: bool) -> Self {
            let mut new = Self {
                bytes: if little { *b"II" } else { *b"MM" }.into(),
                little,
            };
            new.short(42);
            new.long(8);
            new
        }

        fn short(&mut self, n: u16) {
            let bytes = if self.little {
                n.to_le_bytes()
            } else {
                n.to_be_bytes()
            };
            self.bytes.extend(bytes);
        }

        fn long(&mut self, n: u32) {
            let bytes = if self.little {
                n.to_le_bytes()
            } else {
                n.to_be_bytes()
            };
            self.bytes.extend(bytes);
        }

        /// Write a directory with its values behind it.
        fn directory(&mut self, entries: &[(u16, Value)]) {
            let mut free = (self.bytes.len() + 2 + 12 * entries.len() + 4) as u32;
            self.short(entries.len() as u16);
            let mut after = Self {
                bytes: Vec::new(),
                little: self.little,
            };
            for (tag, value) in entries {
                self.short(*tag);
                let before = after.bytes.len();
                match value {
                    Text(text) => {
                        self.short(ASCII);
                        self.long(text.len() as u32 + 1);
                        let mut bytes = text.as_bytes().to_vec();
                        bytes.push(0);
                        if bytes.len() > 4 {
                            after.bytes.extend(bytes);
                            self.long(free);
                        } else {
                            bytes.resize(4, 0);
                            self.bytes.extend(bytes);
                        }
                    }
                    Short(n) => {
                        self.short(3);
                        self.long(1);
                        self.short(*n);
                        self.short(0);
                    }
                    Fractions(list) => {
                        self.short(SIGNED_RATIONAL);
                        self.long(list.len() as u32);
                        for (above, below) in *list {
                            after.long(above.cast_unsigned());
                            after.long(*below);
                        }
                        self.long(free);
                    }
                    Raw(kind, count, last) => {
                        self.short(*kind);
                        self.long(*count);
                        self.long(*last);
                    }
                }
                free += (after.bytes.len() - before) as u32;
            }
            self.long(0);
            self.bytes.extend(after.bytes);
        }
    }

    /// A made-up photo with every value, also for the test of the dialog.
    pub(in crate::views) fn sample(little: bool) -> Vec<u8> {
        let first = |details, gps| {
            let mut exif = Writer::new(little);
            exif.directory(&[
                (0x010e, Text("A \u{202e}hill\nby the sea")),
                (0x010f, Text("Glad")),
                (0x0110, Text("X1")),
                (0x0131, Text("Darkroom 2")),
                (0x013b, Text("Ada")),
                (0x8298, Text("\0Nobody")),
                (EXIF, Raw(4, 1, details)),
                (GPS, Raw(4, 1, gps)),
            ]);
            exif
        };
        let details = first(0, 0).bytes.len() as u32;
        let second = |exif: &mut Writer| {
            exif.directory(&[
                (0x829a, Fractions(&[(10, 2500)])),
                (0x829d, Fractions(&[(18, 10)])),
                (0x8827, Short(400)),
                (0x9003, Text("2025:07:09 18:30:05")),
                (0x9204, Fractions(&[(-2, 3)])),
                (0x9207, Short(5)),
                (0x9209, Short(0x10)),
                (0x920a, Fractions(&[(425, 100)])),
                (0xa403, Short(0)),
                (0xa405, Short(26)),
                (0xa434, Text("Glad 26 mm")),
            ]);
        };
        let mut exif = first(0, 0);
        second(&mut exif);
        let gps = exif.bytes.len() as u32;
        let mut exif = first(details, gps);
        second(&mut exif);
        exif.directory(&[
            (1, Text("S")),
            (2, Fractions(&[(12, 1), (30, 1), (36, 1)])),
            (3, Text("E")),
            (4, Fractions(&[(45, 1), (15, 1), (0, 1)])),
            (5, Raw(1, 1, 0)),
            (6, Fractions(&[(355, 10)])),
        ]);
        exif.bytes
    }

    #[test]
    fn a_photo_tells_about_the_camera_in_both_byte_orders() {
        for little in [false, true] {
            let exif = sample(little);
            assert_eq!(
                photo(&exif),
                [
                    ("Camera maker", "Glad"),
                    ("Camera model", "X1"),
                    ("Lens", "Glad 26 mm"),
                    ("Exposure time", "1/250 s"),
                    ("Aperture", "f/1.8"),
                    ("ISO", "400"),
                    ("Focal length", "4.25 mm"),
                    ("35 mm equivalent", "26 mm"),
                    ("Flash", "Off"),
                    ("Exposure compensation", "-0.67 EV"),
                    ("Metering mode", "Pattern"),
                    ("White balance", "Automatic"),
                    ("Software", "Darkroom 2"),
                    ("Artist", "Ada"),
                    ("Copyright", "Nobody"),
                    ("Description", "A  hill by the sea"),
                    ("GPS position", "-12.510000, 45.250000"),
                    ("Altitude", "35.5 m"),
                ]
                .map(|(title, value)| (title, value.to_owned()))
            );
            let taken = jiff::civil::date(2025, 7, 9).at(18, 30, 5, 0);
            assert_eq!(photographed(&exif), Some(taken));
        }
    }

    #[test]
    fn damaged_and_hostile_photos_only_lose_values() {
        for little in [false, true] {
            let exif = sample(little);
            for length in 0..exif.len() {
                photographed(&exif[..length]);
                assert!(photo(&exif[..length]).len() <= 18);
            }
            for at in 0..exif.len() {
                for byte in [0, 0x7f, 0xff] {
                    let mut exif = exif.clone();
                    exif[at] = byte;
                    photographed(&exif);
                    assert!(photo(&exif).len() <= 18);
                }
            }

            // Both directories are the first one, which is a circle.
            let mut circle = Writer::new(little);
            circle.directory(&[
                (EXIF, Raw(4, 1, 8)),
                (GPS, Raw(4, 1, 8)),
                (0x010f, Raw(ASCII, u32::MAX, 8)),
                (0x0110, Raw(ASCII, u32::MAX, u32::MAX)),
                (0x829a, Raw(RATIONAL, u32::MAX, u32::MAX)),
                (0x829d, Fractions(&[(1, 0)])),
                (0x920a, Fractions(&[(-5, 1)])),
                (2, Raw(RATIONAL, u32::MAX, 8)),
            ]);
            assert!(photo(&circle.bytes).is_empty());
            assert_eq!(photographed(&circle.bytes), None);

            // More entries than the file has room for.
            let mut full = Writer::new(little);
            full.short(u16::MAX);
            assert!(photo(&full.bytes).is_empty());
        }
        assert!(photo(&[0xff; 64]).is_empty());
    }

    #[test]
    fn impossible_places_and_rare_numbers() {
        assert_eq!(exposure_time(1. / 3.), "0.3 s");
        assert_eq!(exposure_time(0.25), "1/4 s");
        assert_eq!(exposure_time(30.), "30 s");
        assert_eq!(compensation(1.), "+1 EV");
        assert_eq!(compensation(0.), "0 EV");
        assert_eq!(compensation(-0.001), "0 EV");
        let mut exif = Writer::new(true);
        exif.directory(&[(GPS, Raw(4, 1, 26))]);
        exif.directory(&[
            (1, Text("N")),
            (2, Fractions(&[(91, 1), (0, 1), (0, 1)])),
            (3, Text("W")),
            (4, Fractions(&[(45, 1)])),
            (5, Raw(1, 1, 1)),
            (6, Fractions(&[(3, 1)])),
        ]);
        let rows = photo(&exif.bytes);
        // In this byte order the first byte of the number says "below".
        assert_eq!(rows, [("Altitude", "-3 m".to_owned())]);
    }
}
