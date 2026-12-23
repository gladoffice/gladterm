//! The tar of Windows prints names in the code page of the system and fails
//! at names outside of it, so read the table of contents of a ZIP file here.
use crate::platform::{files, preview};
use std::{
    fmt::Write as _,
    fs::File,
    io::{self, BufRead as _, BufReader, ErrorKind},
};
use windows::Win32::Globalization::{
    GetLocaleInfoEx, LOCALE_IDEFAULTANSICODEPAGE, LOCALE_IDEFAULTCODEPAGE,
    LOCALE_NAME_SYSTEM_DEFAULT, LOCALE_RETURN_NUMBER, MULTI_BYTE_TO_WIDE_CHAR_FLAGS,
    MultiByteToWideChar,
};
use zip::ZipArchive;

pub fn list(file: &File, program: &str, max_bytes: usize) -> io::Result<Vec<u8>> {
    let mut input = BufReader::new(files::reopen(file)?);
    if input.fill_buf()?.starts_with(b"PK") {
        return zip(ZipArchive::new(input)?, max_bytes);
    }
    // Without this option the names in a tar file count as old text.
    let options = "hdrcharset=UTF-8";
    let args = ["--numeric-owner", "--options", options, "-tvf", "-"];
    let rows = preview::run(file, program, &args, max_bytes)?;
    Ok(decode(LOCALE_IDEFAULTANSICODEPAGE, &rows)
        .replace("\r\n", "\n")
        .into_bytes())
}

/// Rows like those of tar.
fn zip(mut archive: ZipArchive<BufReader<File>>, max_bytes: usize) -> io::Result<Vec<u8>> {
    let mut rows = String::new();
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i)?;
        // Old programs wrote names in the code page of their system.
        let name = match std::str::from_utf8(entry.name_raw()) {
            Ok(name) => name.to_owned(),
            Err(_) => decode(LOCALE_IDEFAULTCODEPAGE, entry.name_raw()),
        };
        let name = name.replace(['\r', '\n'], "\u{fffd}");
        _ = writeln!(rows, "- 0 0 0 {} 0 0 0 {name}", entry.size());
        if rows.len() > max_bytes {
            return Err(ErrorKind::FileTooLarge.into());
        }
    }
    Ok(rows.into_bytes())
}

/// Text in a code page of the system. The manifest of GladTerm selects UTF-8
/// for this process alone, so CP_ACP does not name the one of other programs.
fn decode(page: u32, text: &[u8]) -> String {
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
            page | LOCALE_RETURN_NUMBER,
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
