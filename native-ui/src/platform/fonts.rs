//! Fontconfig spacing distinguishes fixed-pitch families without loading each face.
use std::{collections::HashSet, process::Command};

pub fn monospace() -> HashSet<String> {
    let Ok(result) = Command::new("fc-list")
        .args(["--format", "%{spacing}\\t%{family}\\n"])
        .output()
    else {
        // Family names still give a useful ranking without the Fontconfig tools.
        return HashSet::new();
    };
    String::from_utf8_lossy(&result.stdout)
        .lines()
        .filter_map(|row| row.split_once('\t'))
        .filter(|(spacing, _)| matches!(*spacing, "100" | "110"))
        .flat_map(|(_, names)| names.split(','))
        .map(str::to_owned)
        .collect()
}
