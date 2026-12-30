//! Process details from procfs.
use super::Identity;
use std::{
    ffi::OsStr,
    fs,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::PathBuf,
};

/// N_TTY discards the rest of a longer line even if the application sees an
/// apparently complete line echoed.
pub const CANONICAL_LINE: usize = 4095;

pub fn directory(pid: u32) -> Option<PathBuf> {
    fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

pub fn executable(pid: u32) -> Option<PathBuf> {
    fs::read_link(format!("/proc/{pid}/exe")).ok().map(replaced)
}

/// The kernel marks the path of a program that an update has replaced.
fn replaced(path: PathBuf) -> PathBuf {
    match path.as_os_str().as_bytes().strip_suffix(b" (deleted)") {
        Some(path) => OsStr::from_bytes(path).into(),
        None => path,
    }
}

/// Every argument including the program name.
pub fn arguments(pid: u32) -> Option<Vec<Vec<u8>>> {
    let line = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let line = line.strip_suffix(&[0]).unwrap_or(&line);
    Some(line.split(|b| *b == 0).map(<[u8]>::to_vec).collect())
}

/// A variable that the process started with. It can hide or change it later.
pub fn variable(pid: u32, name: &str) -> Option<String> {
    let environment = fs::read(format!("/proc/{pid}/environ")).ok()?;
    super::find_variable(environment.split(|b| *b == 0), name)
}

/// Only for a running process of this user.
pub fn identity(pid: u32) -> Option<Identity> {
    let own = rustix_openpty::rustix::process::geteuid().as_raw();
    let owner = fs::metadata(format!("/proc/{pid}/stat")).ok()?.uid();
    any_identity(pid).filter(|_| owner == own)
}

/// Also for a program of another user, such as sudo.
pub fn any_identity(pid: u32) -> Option<Identity> {
    let stat = fs::read(format!("/proc/{pid}/stat")).ok()?;
    let fields: Vec<_> = fields(&stat)?.split(' ').collect();
    if matches!(*fields.first()?, "Z" | "X") {
        return None;
    }
    Some(Identity {
        pid,
        parent: fields.get(1)?.parse().ok()?,
        start: fields.get(19)?.parse().ok()?,
    })
}

/// The processes that this one started and that still run.
pub fn started_by(pid: u32) -> Option<Vec<u32>> {
    let list = fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).ok()?;
    list.split_whitespace()
        .map(|pid| pid.parse().ok())
        .collect()
}

/// What follows the program name. The name can contain spaces and parentheses,
/// and the kernel can cut it inside a character.
fn fields(stat: &[u8]) -> Option<&str> {
    let end = stat.windows(2).rposition(|part| part == b") ")?;
    std::str::from_utf8(&stat[end + 2..]).ok()
}

/// Whether the process sleeps and has no children.
pub fn waits_alone(pid: u32) -> bool {
    fs::read(format!("/proc/{pid}/stat"))
        .is_ok_and(|stat| fields(&stat).is_some_and(|fields| fields.starts_with("S ")))
        && started_by(pid).is_some_and(|started| started.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cut_inside_a_character_hides_no_process() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        // The kernel keeps 15 bytes of a name, here two of the last three.
        let program = dir.path().join("a终端程序员");
        std::os::unix::fs::symlink("/bin/sh", &program)?;
        let mut child = std::process::Command::new(&program)
            .args(["-c", "read line"])
            .stdin(std::process::Stdio::piped())
            .spawn()?;
        let found = identity(child.id());
        child.kill()?;
        child.wait()?;
        assert_eq!(found.unwrap().parent, std::process::id());
        assert_eq!(fields(b"7 (a) b) S 1 2"), Some("S 1 2"));
        Ok(())
    }

    #[test]
    fn a_replaced_program_keeps_its_name() {
        for (link, path) in [
            ("/usr/bin/ssh (deleted)", "/usr/bin/ssh"),
            ("/usr/bin/ssh", "/usr/bin/ssh"),
            ("/tmp/a (deleted) b", "/tmp/a (deleted) b"),
        ] {
            assert_eq!(replaced(link.into()), PathBuf::from(path));
        }
    }
}
