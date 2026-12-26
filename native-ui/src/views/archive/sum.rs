//! What the list of an archive says about all of it.
use crate::platform::archive::{self, Kind};

/// The name for people. `tar` tells that the names of a compressed tar were read,
/// because the start only shows how it is compressed.
pub(in crate::views) fn format(mime: &str, tar: bool) -> String {
    let name = match mime {
        "application/x-tar" => "TAR",
        "application/gzip" => "gzip",
        "application/x-bzip2" => "bzip2",
        "application/x-xz" => "xz",
        "application/zstd" => "Zstandard",
        "application/zip" => "ZIP",
        "application/x-7z-compressed" => "7z",
        _ => "RAR",
    };
    if tar && name != "TAR" {
        format!("TAR, {name}")
    } else {
        name.into()
    }
}

struct Member {
    folder: bool,
    /// Some formats do not know it.
    bytes: Option<u64>,
    encrypted: bool,
}

/// What the members have together.
#[derive(Debug, PartialEq)]
pub(in crate::views) struct Sum {
    pub(in crate::views) files: u64,
    pub(in crate::views) folders: u64,
    /// None if one size is unknown.
    pub(in crate::views) bytes: Option<u64>,
    pub(in crate::views) encrypted: bool,
}

impl Sum {
    /// From what the program for this kind lists.
    pub(in crate::views) fn read(kind: Kind, names: &str) -> Option<Self> {
        if kind.needs_tar() {
            Self::of(names.lines().map(tar_entry))
        } else {
            Self::of(names.split_terminator("\n\n").map(member))
        }
    }

    /// None if one of the members is unclear, because then the sum is wrong.
    fn of(members: impl Iterator<Item = Option<Member>>) -> Option<Self> {
        let mut sum = Self {
            files: 0,
            folders: 0,
            bytes: Some(0),
            encrypted: false,
        };
        for member in members {
            let member = member?;
            if member.folder {
                sum.folders += 1;
            } else {
                sum.files += 1;
                let both = sum.bytes.zip(member.bytes);
                sum.bytes = both.map(|(all, one)| all.saturating_add(one));
            }
            sum.encrypted |= member.encrypted;
        }
        Some(sum)
    }
}

fn tar_entry(row: &str) -> Option<Member> {
    let member = archive::tar_row(row)?;
    Some(Member {
        folder: member.is_dir,
        bytes: Some(member.size),
        encrypted: false,
    })
}

/// What 7-Zip says about one member, in lines such as `Size = 12`.
fn member(record: &str) -> Option<Member> {
    // The name comes first and can look like anything.
    let about = || record.lines().skip(1);
    let bytes = about().find_map(|line| line.strip_prefix("Size = "))?;
    let folder = |line: &str| line == "Folder = +" || line.starts_with("Attributes = D");
    Some(Member {
        folder: about().any(folder),
        bytes: bytes.parse().ok(),
        encrypted: about().any(|line| line == "Encrypted = +"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_members_of_an_archive_add_up() {
        let list = "Path = Encrypted = +
Folder = +
Size = 0

Path = a
Folder = -
Size = 18446744073709551615
Encrypted = -

Path = b
Size = 12
Attributes = A

Path = c
Size = ?
Encrypted = +
";
        assert_eq!(
            Sum::of(list.split_terminator("\n\n").map(member)),
            Some(Sum {
                files: 3,
                folders: 1,
                bytes: None,
                encrypted: true,
            })
        );
        let known = list.split_terminator("\n\n").take(3).map(member);
        assert_eq!(Sum::of(known).unwrap().bytes, Some(u64::MAX));
        assert_eq!(Sum::of(["Path = a"].into_iter().map(member)), None);
    }
}
