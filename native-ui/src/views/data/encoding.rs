//! Text editors work in Unicode. Keep the disk encoding and signature separate
//! so neither the cursor nor edits to the first line can move the signature.
use chardetng::EncodingDetector;
use encoding_rs::{
    BIG5, DecoderResult, EUC_JP, EUC_KR, Encoding as Codec, GB18030, GBK, SHIFT_JIS, UTF_8,
    UTF_16BE, UTF_16LE, WINDOWS_1251, WINDOWS_1252,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Encoding(&'static Codec, &'static [u8]);

impl Encoding {
    pub const UTF8: Self = Self(UTF_8, b"");
    pub const ALL: &'static [Self] = &[
        Self::UTF8,
        Self(UTF_8, b"\xef\xbb\xbf"),
        Self(UTF_16LE, b"\xff\xfe"),
        Self(UTF_16BE, b"\xfe\xff"),
        Self(UTF_16LE, b""),
        Self(UTF_16BE, b""),
        Self(GBK, b""),
        Self(GB18030, b""),
        Self(BIG5, b""),
        Self(SHIFT_JIS, b""),
        Self(EUC_JP, b""),
        Self(EUC_KR, b""),
        Self(WINDOWS_1252, b""),
        Self(WINDOWS_1251, b""),
    ];

    pub fn label(self) -> &'static str {
        match self.1 {
            b"\xef\xbb\xbf" => "UTF-8 BOM",
            b"\xff\xfe" => "UTF-16LE BOM",
            b"\xfe\xff" => "UTF-16BE BOM",
            _ => self.0.name(),
        }
    }

    pub(super) fn signature_bytes(self) -> &'static [u8] {
        self.1
    }

    pub fn without_bom(self) -> Self {
        Self(self.0, b"")
    }

    pub(super) fn signature(bytes: &[u8]) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|e| !e.1.is_empty() && bytes.starts_with(e.1))
    }

    pub(in crate::views) fn detect(bytes: &[u8], truncated: bool) -> Option<(Self, String)> {
        if let Some(encoding) = Self::signature(bytes) {
            return Some((encoding, encoding.decode(bytes, truncated)?));
        }
        if bytes.contains(&0) {
            // Unmarked UTF-16 often has a zero high byte on ASCII characters.
            // Isolated NULs in arbitrary data are not an encoding signal.
            let pairs = bytes.as_chunks::<2>().0.iter();
            let threshold = (pairs.len() / 4).max(2);
            let codec = if pairs.clone().filter(|p| p[1] == 0).count() >= threshold {
                UTF_16LE
            } else if pairs.filter(|p| p[0] == 0).count() >= threshold {
                UTF_16BE
            } else {
                return None;
            };
            let encoding = Self(codec, b"");
            return Some((encoding, encoding.decode(bytes, truncated)?));
        }
        if let Some(text) = Self::UTF8.decode(bytes, truncated) {
            return Some((Self::UTF8, text));
        }
        let mut detector = EncodingDetector::new();
        detector.feed(bytes, !truncated);
        let encoding = Self(detector.guess(None, false), b"");
        Some((encoding, encoding.decode(bytes, truncated)?))
    }

    pub(super) fn decode(self, bytes: &[u8], truncated: bool) -> Option<String> {
        let bytes = bytes.strip_prefix(self.1)?;
        let mut decoder = self.0.new_decoder_without_bom_handling();
        let size = decoder.max_utf8_buffer_length_without_replacement(bytes.len())?;
        let mut text = String::with_capacity(size);
        // A partial preview can end inside a character. A complete file cannot.
        let (result, _) =
            decoder.decode_to_string_without_replacement(bytes, &mut text, !truncated);
        if !matches!(result, DecoderResult::InputEmpty)
            || text
                .chars()
                .any(|c| c.is_control() && !c.is_ascii_whitespace())
        {
            return None;
        }
        Some(text)
    }

    pub(in crate::views) fn encode(self, text: &str) -> Option<Vec<u8>> {
        let mut bytes = self.1.to_vec();
        // encoding_rs uses UTF-8 output for UTF-16 encoders.
        if self.0 == UTF_16LE {
            bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        } else if self.0 == UTF_16BE {
            bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
        } else {
            let (encoded, _, errors) = self.0.encode(text);
            // Some encodings map distinct characters to the same byte.
            if errors
                || self
                    .0
                    .decode_without_bom_handling_and_without_replacement(&encoded)
                    .as_deref()
                    != Some(text)
            {
                return None;
            }
            bytes.extend_from_slice(&encoded);
        }
        Some(bytes)
    }
}
