//! Linux desktop integration. Keep OS handles, environment discovery and
//! system calls here. The caller owns focus, user intent and protocol state.
#![allow(unsafe_code)]

pub mod conversation;
pub mod files;
pub mod fonts;
pub mod input;
pub mod install;
pub mod local;
pub mod log;
pub mod portal;
pub mod preview;
pub mod process;
pub mod screencast;
pub mod ssh;
pub mod stitch;
pub mod text;
pub mod transcript;
pub mod window;
