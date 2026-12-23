//! Start an agent that never outlives its helper, even if the service kills
//! the helper outright.
#[cfg_attr(target_os = "macos", path = "bound_child/macos.rs")]
#[cfg_attr(not(target_os = "macos"), path = "bound_child/linux.rs")]
mod platform;
pub use platform::*;
