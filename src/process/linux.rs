//! Process details from procfs.
use std::{fs, path::PathBuf};

/// N_TTY discards the rest of a longer line even if the application sees an
/// apparently complete line echoed.
pub const CANONICAL_LINE: usize = 4095;

pub fn directory(pid: u32) -> Option<PathBuf> {
    fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

pub fn executable(pid: u32) -> Option<PathBuf> {
    fs::read_link(format!("/proc/{pid}/exe")).ok()
}

/// Every argument including the program name.
pub fn arguments(pid: u32) -> Option<Vec<Vec<u8>>> {
    let line = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let line = line.strip_suffix(&[0]).unwrap_or(&line);
    Some(line.split(|b| *b == 0).map(<[u8]>::to_vec).collect())
}

/// Whether the process sleeps and has no children.
pub fn waits_alone(pid: u32) -> bool {
    let dir = format!("/proc/{pid}");
    fs::read_to_string(format!("{dir}/stat")).is_ok_and(|s| {
        s.rsplit_once(") ")
            .is_some_and(|(_, fields)| fields.starts_with("S "))
    }) && fs::read(format!("{dir}/task/{pid}/children")).is_ok_and(|b| b.is_empty())
}
