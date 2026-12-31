//! How Codex starts PowerShell for a command. The launcher and the approval
//! form in the desktop share it.

/// The words from the script of PowerShell on. Codex shows only the first.
pub fn script(words: &[String]) -> Option<&[String]> {
    let (shell, rest) = words.split_first()?;
    let name = shell.rsplit(['/', '\\']).next()?.to_ascii_lowercase();
    if !["pwsh", "powershell"].contains(&name.split('.').next()?) {
        return None;
    }
    let is = |word: &String, flags: [&str; 2]| flags.iter().any(|f| word.eq_ignore_ascii_case(f));
    let start = rest
        .iter()
        .position(|word| !is(word, ["-nologo", "-noprofile"]))?;
    let (flag, script) = rest[start..].split_first()?;
    (is(flag, ["-command", "-c"]) && !script.is_empty()).then_some(script)
}
