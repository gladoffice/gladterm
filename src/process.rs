//! What the service asks the system about a session's processes.
#[cfg_attr(target_os = "macos", path = "process/macos.rs")]
#[cfg_attr(not(target_os = "macos"), path = "process/linux.rs")]
mod platform;
pub use platform::*;
