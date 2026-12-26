//! What the header of a program says about the computers that can run it.
use super::Rows;
use crate::i18n::tr;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
};

/// Enough for the header and its tables in practice.
const START: u64 = 8192;

#[derive(Debug, Default, PartialEq)]
struct Program {
    format: &'static str,
    system: Option<&'static str>,
    /// A universal program for macOS has several.
    processors: Vec<&'static str>,
    wide: Vec<bool>,
    library: Option<bool>,
}

/// Read another place of the file, if the header points to it.
fn within(file: Option<&File>, start: &[u8]) -> Option<Program> {
    parse(start, &mut |at, most| {
        let Some(mut file) = file else {
            let rest = start.get(usize::try_from(at).ok()?..)?;
            return Some(rest[..rest.len().min(most as usize)].to_vec());
        };
        let mut bytes = Vec::new();
        file.seek(SeekFrom::Start(at)).ok()?;
        file.take(most).read_to_end(&mut bytes).ok()?;
        Some(bytes)
    })
}

/// The system, or else the format, and the processors. None for any other file.
/// Without the file, `start` is all of it.
pub(in crate::views) fn short(file: Option<&File>, start: &[u8]) -> Option<Vec<String>> {
    let program = within(file, start)?;
    let mut facts = vec![program.system.unwrap_or(program.format).to_owned()];
    if !program.processors.is_empty() {
        facts.push(program.processors.join(", "));
    }
    Some(facts)
}

/// None for any other file.
pub(super) fn read(file: &File, start: &[u8], rows: &mut Rows) -> Option<()> {
    let program = within(Some(file), start)?;
    rows.section = "Program";
    rows.add("Format", Some(program.format.into()));
    let kind = program.library.map(|library| {
        if library {
            tr("Library")
        } else {
            tr("Program")
        }
    });
    rows.add("Kind", kind.map(str::to_owned));
    rows.add("System", program.system.map(str::to_owned));
    let processors = program.processors.join(", ");
    rows.add("Processor", (!processors.is_empty()).then_some(processors));
    let widths: Vec<_> = [(false, tr("32-bit")), (true, tr("64-bit"))]
        .into_iter()
        .filter(|(wide, _)| program.wide.contains(wide))
        .map(|(_, text)| text)
        .collect();
    rows.add("Word size", (!widths.is_empty()).then(|| widths.join(", ")));
    Some(())
}

type Elsewhere<'a> = &'a mut dyn FnMut(u64, u64) -> Option<Vec<u8>>;

fn parse(start: &[u8], elsewhere: Elsewhere) -> Option<Program> {
    match start.get(..4)? {
        b"\x7fELF" => elf(start, elsewhere),
        [b'M', b'Z', ..] => windows(start),
        [0xca, 0xfe, 0xba, 0xbe] => universal(start, elsewhere),
        _ => apple(start),
    }
}

/// A number of up to eight bytes.
fn number(bytes: &[u8], at: usize, size: usize, little: bool) -> Option<u64> {
    let bytes = bytes.get(at..at.checked_add(size)?)?;
    let add = |number, byte: &u8| number << 8 | u64::from(*byte);
    Some(if little {
        bytes.iter().rev().fold(0, add)
    } else {
        bytes.iter().fold(0, add)
    })
}

fn elf(bytes: &[u8], elsewhere: Elsewhere) -> Option<Program> {
    let wide = *bytes.get(4)? == 2;
    let little = *bytes.get(5)? == 1;
    let get = |at, size| number(bytes, at, size, little);
    let word = if wide { 8 } else { 4 };
    let mut system = match bytes.get(7)? {
        2 => Some("NetBSD"),
        3 => Some("Linux"),
        6 => Some("Solaris"),
        9 => Some("FreeBSD"),
        12 => Some("OpenBSD"),
        // Most programs do not say it here.
        _ => None,
    };
    let processor = match get(18, 2)? {
        2 => Some("SPARC"),
        3 => Some("x86"),
        8 => Some("MIPS"),
        20 => Some("PowerPC"),
        21 => Some("PowerPC 64"),
        22 => Some("s390x"),
        40 => Some("ARM"),
        43 => Some("SPARC V9"),
        62 => Some("x86-64"),
        183 => Some("ARM64"),
        243 => Some("RISC-V"),
        258 => Some("LoongArch"),
        _ => None,
    };

    let table = usize::try_from(get(if wide { 32 } else { 28 }, word)?).ok()?;
    let size = get(if wide { 54 } else { 42 }, 2)? as usize;
    let count = get(if wide { 56 } else { 44 }, 2)? as usize;
    let (mut loader, mut position_independent, mut named) = (false, false, false);
    for i in 0..count.min(START as usize / 32) {
        let Some(at) = table.checked_add(i * size) else {
            break;
        };
        let field = |narrow, large| get(at.checked_add(if wide { large } else { narrow })?, word);
        let (Some(kind), Some(place), Some(length)) = (get(at, 4), field(4, 8), field(16, 32))
        else {
            break;
        };
        match kind {
            // The dynamic section can carry the mark of a program without a
            // loader, or the name of a library that also runs, such as libc.
            2 => {
                let section = elsewhere(place, length.min(START)).unwrap_or_default();
                for entry in section.chunks_exact(2 * word) {
                    let value = number(entry, word, word, little)?;
                    match number(entry, 0, word, little)? {
                        // The end. The rest can be anything.
                        0 => break,
                        14 => named = true,
                        0x6fff_fffb => position_independent = value & 0x0800_0000 != 0,
                        _ => {}
                    }
                }
            }
            // The path of the loader.
            3 => {
                loader = true;
                let path = elsewhere(place, length.min(256)).unwrap_or_default();
                let has = |name: &[u8]| path.windows(name.len()).any(|part| part == name);
                if has(b"/system/bin/linker") {
                    system = Some("Android");
                } else if has(b"ld-linux") || has(b"ld-musl") {
                    system = Some("Linux");
                }
            }
            _ => {}
        }
    }
    let library = match get(16, 2)? {
        2 => Some(false),
        3 => Some(!position_independent && (named || !loader)),
        _ => None,
    };
    Some(Program {
        format: "ELF",
        system,
        processors: processor.into_iter().collect(),
        wide: vec![wide],
        library,
    })
}

fn windows(bytes: &[u8]) -> Option<Program> {
    let get = |at: usize, size| number(bytes, at, size, true);
    let header = get(0x3c, 4)? as usize;
    // Old programs for DOS have only the first two letters.
    if bytes.get(header..)?.get(..4)? != b"PE\0\0" {
        return None;
    }
    let processor = match get(header + 4, 2)? {
        0x014c => Some("x86"),
        0x01c0 | 0x01c4 => Some("ARM"),
        0x0200 => Some("Itanium"),
        0x8664 => Some("x86-64"),
        0xaa64 => Some("ARM64"),
        _ => None,
    };
    let system = match get(header + 24 + 68, 2)? {
        1..=3 | 9 | 16 => Some("Windows"),
        10..=13 => Some("UEFI"),
        _ => None,
    };
    let wide = match get(header + 24, 2)? {
        0x10b => Some(false),
        0x20b => Some(true),
        _ => None,
    };
    Some(Program {
        format: "PE",
        system,
        processors: processor.into_iter().collect(),
        wide: wide.into_iter().collect(),
        library: Some(get(header + 22, 2)? & 0x2000 != 0),
    })
}

fn apple_processor(kind: u64) -> Option<&'static str> {
    Some(match kind {
        7 => "x86",
        12 => "ARM",
        18 => "PowerPC",
        0x0100_0007 => "x86-64",
        0x0100_000c => "ARM64",
        0x0100_0012 => "PowerPC 64",
        0x0200_000c => "ARM64_32",
        _ => return None,
    })
}

fn apple(bytes: &[u8]) -> Option<Program> {
    let (little, wide) = match bytes.get(..4)? {
        [0xce, 0xfa, 0xed, 0xfe] => (true, false),
        [0xcf, 0xfa, 0xed, 0xfe] => (true, true),
        [0xfe, 0xed, 0xfa, 0xce] => (false, false),
        [0xfe, 0xed, 0xfa, 0xcf] => (false, true),
        _ => return None,
    };
    let get = |at: usize, size| number(bytes, at, size, little);
    let library = match get(12, 4)? {
        2 => Some(false),
        6 | 8 | 9 => Some(true),
        _ => None,
    };
    let mut system = None;
    let mut at = if wide { 32 } else { 28 };
    // Each command is at least eight bytes long, so this ends.
    while let (Some(command), Some(size)) = (get(at, 4), get(at + 4, 4)) {
        system = match command {
            0x24 => Some("macOS"),
            0x25 => Some("iOS"),
            0x32 => match get(at + 8, 4) {
                Some(1) => Some("macOS"),
                Some(2) => Some("iOS"),
                Some(3) => Some("tvOS"),
                Some(4) => Some("watchOS"),
                Some(11) => Some("visionOS"),
                _ => None,
            },
            _ => None,
        };
        if system.is_some() || size < 8 {
            break;
        }
        at += size as usize;
    }
    Some(Program {
        format: "Mach-O",
        system,
        processors: apple_processor(get(4, 4)?).into_iter().collect(),
        wide: vec![wide],
        library,
    })
}

/// The same program for several processors.
fn universal(bytes: &[u8], elsewhere: Elsewhere) -> Option<Program> {
    let get = |at, size| number(bytes, at, size, false);
    // A class of Java starts with the same letters and has its version here.
    let count = get(4, 4).filter(|count| (1..=20).contains(count))? as usize;
    let mut all: Option<Program> = None;
    for i in 0..count {
        let place = get(8 + 20 * i + 8, 4)?;
        let one = apple(&elsewhere(place, START)?)?;
        if let Some(all) = &mut all {
            for processor in one.processors {
                // Variants of one processor have the same name.
                if !all.processors.contains(&processor) {
                    all.processors.push(processor);
                }
            }
            all.wide.extend(one.wide);
        } else {
            all = Some(one);
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers with their places in an otherwise empty file.
    fn file(length: usize, little: bool, parts: &[(usize, usize, u64)]) -> Vec<u8> {
        let mut bytes = vec![0; length];
        for (at, size, number) in parts {
            for i in 0..*size {
                let shift = 8 * if little { i } else { size - 1 - i };
                bytes[at + i] = (number >> shift) as u8;
            }
        }
        bytes
    }

    fn of(bytes: &[u8]) -> Option<Program> {
        within(None, bytes)
    }

    #[test]
    fn programs_name_their_system_processor_and_kind() {
        // Position-independent, with a dynamic section at 200.
        let shared = |flags| {
            let mut bytes = file(
                300,
                true,
                &[
                    (4, 1, 2),
                    (5, 1, 1),
                    (16, 2, 3),
                    (18, 2, 62),
                    (32, 8, 64),
                    (54, 2, 56),
                    (56, 2, 1),
                    (64, 4, 2),
                    (72, 8, 200),
                    (96, 8, 32),
                    (200, 8, 1),
                    (216, 8, 0x6fff_fffb),
                    (224, 8, flags),
                ],
            );
            bytes[..4].copy_from_slice(b"\x7fELF");
            bytes
        };
        let library = of(&shared(1)).unwrap();
        assert_eq!(library.library, Some(true));
        assert_eq!(
            (library.processors, library.wide),
            (vec!["x86-64"], vec![true])
        );
        let mut program = shared(0x0800_0001);
        assert_eq!(of(&program).unwrap().library, Some(false));
        // A second part of the program has the path of a loader.
        let mut libc = shared(1);
        libc[56] = 2;
        libc[120] = 3;
        assert_eq!(of(&libc).unwrap().library, Some(false));
        libc[200] = 14;
        assert_eq!(of(&libc).unwrap().library, Some(true));
        // Turn the dynamic section into the path of a loader.
        program[64] = 3;
        program[200..216].copy_from_slice(b"/lib/ld-musl.so\0");
        let program = of(&program).unwrap();
        assert_eq!(
            (program.library, program.system),
            (Some(false), Some("Linux"))
        );

        let mut library = file(
            400,
            true,
            &[
                (0x3c, 4, 128),
                (132, 2, 0xaa64),
                (150, 2, 0x2002),
                (152, 2, 0x20b),
                (220, 2, 3),
            ],
        );
        library[..2].copy_from_slice(b"MZ");
        library[128..130].copy_from_slice(b"PE");
        let library = of(&library).unwrap();
        assert_eq!((library.format, library.system), ("PE", Some("Windows")));
        assert_eq!(
            (library.library, library.processors),
            (Some(true), vec!["ARM64"])
        );

        let mut both = file(
            500,
            false,
            &[(0, 4, 0xcafe_babe), (4, 4, 2), (16, 4, 100), (36, 4, 300)],
        );
        for (at, processor) in [(100, 0x0100_0007), (300, 0x0100_000c)] {
            let one = [
                (0, 4, 0xfeed_facf),
                (4, 4, processor),
                (12, 4, 2),
                (32, 4, 0x32),
                (36, 4, 24),
                (40, 4, 1),
            ];
            both[at..at + 200].copy_from_slice(&file(200, true, &one));
        }
        let expected = Program {
            format: "Mach-O",
            system: Some("macOS"),
            processors: vec!["x86-64", "ARM64"],
            wide: vec![true, true],
            library: Some(false),
        };
        assert_eq!(of(&both), Some(expected));
        let mut twice = both.clone();
        twice.copy_within(100..108, 300);
        assert_eq!(of(&twice).unwrap().processors, ["x86-64"]);

        for bytes in [shared(1), both] {
            for length in 0..bytes.len() {
                of(&bytes[..length]);
            }
            for at in 4..bytes.len() {
                let mut bytes = bytes.clone();
                bytes[at] = 0xff;
                of(&bytes);
            }
        }
        // A class of Java, a program for DOS and a text.
        assert_eq!(of(b"\xca\xfe\xba\xbe\0\0\0\x41\0\0\0\0"), None);
        assert_eq!(of(&[b"MZ".as_slice(), &[0; 100]].concat()), None);
        assert_eq!(of(b"MZ is a text"), None);
    }
}
