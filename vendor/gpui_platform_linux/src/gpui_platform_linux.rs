// Modified by GladTerm. See NOTICE.md.
#![cfg(any(target_os = "linux", target_os = "freebsd"))]
mod linux;

#[cfg(any(feature = "wayland", feature = "x11"))]
pub use linux::{clipboard_written, file_uri_list};
pub use linux::{current_platform, linux_platform, with_activation_token};
