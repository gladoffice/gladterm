// Modified by GladTerm. See NOTICE.md.
#![cfg(any(target_os = "linux", target_os = "freebsd"))]
mod linux;

pub use linux::{current_platform, linux_platform, use_activation_token};
