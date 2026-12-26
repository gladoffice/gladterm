//! The name of a color profile.
use crate::views::facts::line;

/// The description in an ICC profile, in English if there are several.
pub(in crate::views) fn profile_name(icc: &[u8]) -> Option<String> {
    let long = |at: usize| {
        let bytes = icc.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes) as usize)
    };
    // The list of parts: a name, a place and a length for each.
    let mut parts = (0..long(128)?.min(256)).map(|i| 132 + 12 * i);
    let part = parts.find(|at| icc.get(*at..at + 4) == Some(b"desc"))?;
    let start = long(part + 4)?;
    let text = |at: usize, length: usize| icc.get(at..at.checked_add(length.min(1024))?);
    match icc.get(start..)?.get(..4)? {
        b"desc" => {
            let text = text(start + 12, long(start + 8)?)?;
            line(String::from_utf8_lossy(text).split('\0').next()?)
        }
        b"mluc" => {
            let count = long(start + 8)?.min(256);
            let mut records = (0..count).map(|i| start + 16 + 12 * i);
            let english = |at: &usize| icc.get(*at..at + 2) == Some(b"en");
            let record = records.clone().find(english).or_else(|| records.next())?;
            let text = text(start.checked_add(long(record + 8)?)?, long(record + 4)?)?;
            let letters = text.as_chunks::<2>().0.iter();
            let letters: Vec<_> = letters.map(|pair| u16::from_be_bytes(*pair)).collect();
            line(&String::from_utf16_lossy(&letters))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_has_one_name_or_one_for_each_language() {
        let profile = |text: &[u8]| {
            let mut icc = vec![0; 128];
            icc.extend(b"\0\0\0\x01desc\0\0\0\x90");
            icc.extend((text.len() as u32).to_be_bytes());
            icc.extend(text);
            icc
        };
        let plain = profile(b"desc\0\0\0\0\0\0\0\x05sRGB\0");
        assert_eq!(profile_name(&plain).as_deref(), Some("sRGB"));
        let both = profile(
            b"mluc\0\0\0\0\0\0\0\x02\0\0\0\x0cdeDE\0\0\0\x04\0\0\0\x28enUS\0\0\0\x04\0\0\0\x2c\0A\0B\0P\x003",
        );
        assert_eq!(profile_name(&both).as_deref(), Some("P3"));
        for icc in [plain, both] {
            for length in 0..icc.len() {
                profile_name(&icc[..length]);
            }
            for at in 128..icc.len() {
                let mut icc = icc.clone();
                icc[at] = 0xff;
                profile_name(&icc);
            }
        }
    }
}
