//! `gladterm window`
commands! {
    "window" "Desktop windows.";
    window {}
    service {}
    launcher {}
}

/// Commands that need no window or several of them, also in other processes.
pub fn launch(request: InLauncher) -> Result<serde_json::Value, super::Failure> {
    match request {}
}
