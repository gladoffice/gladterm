//! Desktop integration of each operating system. Keep OS handles, environment discovery and
//! system calls here. The caller owns focus, user intent and protocol state.
#![allow(unsafe_code)]

pub mod archive;
pub mod conversation;
#[cfg_attr(target_os = "macos", path = "disks/macos.rs")]
#[cfg_attr(windows, path = "disks/windows.rs")]
pub mod disks;
pub mod files;
pub mod fonts;
pub mod input;
pub mod install;
pub mod local;
pub mod log;
#[cfg(target_os = "macos")]
pub mod menu;
#[cfg(test)]
pub(crate) mod mutations;
#[cfg_attr(not(target_os = "linux"), path = "notification/gpui.rs")]
pub mod notification;
pub mod office;
#[cfg(target_os = "macos")]
mod oldest;
#[cfg_attr(target_os = "macos", path = "portal/macos.rs")]
#[cfg_attr(windows, path = "portal/windows.rs")]
pub mod portal;
pub mod preview;
pub mod process;
#[cfg_attr(not(target_os = "linux"), path = "screencast/missing.rs")]
pub mod screencast;
#[cfg(not(target_os = "macos"))]
#[cfg_attr(target_os = "linux", path = "session_end/linux.rs")]
pub mod session_end;
pub mod shortcuts;
#[cfg_attr(target_os = "macos", path = "sound/macos.rs")]
#[cfg_attr(windows, path = "sound/windows.rs")]
pub mod sound;
pub mod ssh;
pub mod stitch;
pub mod text;
pub mod transcript;
pub mod video;
pub mod window;

use gpui::OperatingSystem;

/// Why this system cannot run a command. Menus and the palette leave it out.
pub fn unsupported(command: gladterm_control::Action) -> Option<&'static str> {
    let os = if cfg!(target_os = "macos") {
        OperatingSystem::Mac
    } else if cfg!(windows) {
        OperatingSystem::Windows
    } else {
        OperatingSystem::Linux
    };
    unsupported_on(os, command)
}

/// The same for a given system. Such a command has no keys there.
pub fn unsupported_on(
    os: OperatingSystem,
    command: gladterm_control::Action,
) -> Option<&'static str> {
    use gladterm_control::Action::*;
    match (os, command) {
        // There is no source of pictures yet and no primary selection.
        (OperatingSystem::Mac, ScreenshotScroll | Primary) => Some("Not available on macOS."),
        // Windows has no tool that returns a selected area or a color.
        (OperatingSystem::Windows, ScreenshotArea | ScreenshotScroll | PickColor | Primary) => {
            Some("Not available on Windows.")
        }
        _ => None,
    }
}
