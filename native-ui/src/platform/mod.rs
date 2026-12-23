//! Desktop integration of each operating system. Keep OS handles, environment discovery and
//! system calls here. The caller owns focus, user intent and protocol state.
#![allow(unsafe_code)]

pub mod archive;
pub mod conversation;
#[cfg_attr(target_os = "macos", path = "disks/macos.rs")]
pub mod disks;
pub mod files;
pub mod fonts;
pub mod input;
pub mod install;
pub mod local;
pub mod log;
#[cfg(target_os = "macos")]
pub mod menu;
#[cfg(target_os = "macos")]
mod oldest;
#[cfg_attr(target_os = "macos", path = "portal/macos.rs")]
pub mod portal;
pub mod preview;
pub mod process;
#[cfg_attr(target_os = "macos", path = "screencast/macos.rs")]
pub mod screencast;
pub mod shortcuts;
pub mod ssh;
pub mod stitch;
pub mod text;
pub mod transcript;
pub mod window;

/// Why this system cannot run a command. Menus and the palette leave it out.
pub fn unsupported(command: gladterm_control::Action) -> Option<&'static str> {
    use gladterm_control::Action::*;
    match command {
        // There is no source of pictures yet and no primary selection.
        ScreenshotScroll | Primary if cfg!(target_os = "macos") => Some("Not available on macOS."),
        _ => None,
    }
}
