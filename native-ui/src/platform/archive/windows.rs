//! The tar of Windows prints names in the code page of the system.
use super::NAMES;
use crate::platform::preview;
use std::{fs::File, io};
use windows::Win32::Globalization::{
    GetLocaleInfoEx, LOCALE_IDEFAULTANSICODEPAGE, LOCALE_NAME_SYSTEM_DEFAULT, LOCALE_RETURN_NUMBER,
    MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar,
};

pub fn list(file: &File, program: &str, max_bytes: usize) -> io::Result<Vec<u8>> {
    let [option, names] = NAMES;
    let args = ["--numeric-owner", option, names, "-tvf", "-"];
    let rows = preview::run(file, program, &args, max_bytes)?;
    Ok(decode(&rows).replace("\r\n", "\n").into_bytes())
}

/// Text in the code page of the system. The manifest of GladTerm selects UTF-8
/// for this process alone, so CP_ACP does not name the one of other programs.
fn decode(text: &[u8]) -> String {
    // A character takes at least one byte.
    let mut wide = vec![0; text.len()];
    if text.is_empty() {
        return String::new();
    }
    let mut number = [0; 2];
    // SAFETY: with this flag the call writes a number of 32 bits.
    unsafe {
        GetLocaleInfoEx(
            LOCALE_NAME_SYSTEM_DEFAULT,
            LOCALE_IDEFAULTANSICODEPAGE | LOCALE_RETURN_NUMBER,
            Some(&mut number),
        )
    };
    let page = u32::from(number[0]) | u32::from(number[1]) << 16;
    // SAFETY: the call writes at most the length of the buffer.
    let length = unsafe {
        MultiByteToWideChar(
            page,
            MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0),
            text,
            Some(&mut wide),
        )
    };
    String::from_utf16_lossy(&wide[..length as usize])
}
