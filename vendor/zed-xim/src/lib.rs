//! X Input Method client for GPUI's x11rb backend. See the accompanying MIT license.
#![no_std]
#![forbid(unsafe_code)]
#![forbid(future_incompatible)]

extern crate alloc;
extern crate std;

mod client;
pub mod x11rb;
pub use crate::client::{Client, ClientError, ClientHandler};

pub type AHashMap<K, V> = hashbrown::HashMap<K, V, ahash::RandomState>;
pub use xim_parser::*;

#[allow(non_snake_case, dead_code)]
struct Atoms<Atom> {
    XIM_SERVERS: Atom,
    LOCALES: Atom,
    TRANSPORT: Atom,
    XIM_XCONNECT: Atom,
    XIM_PROTOCOL: Atom,
}

impl<Atom> Atoms<Atom> {
    #[allow(unused)]
    pub fn new<E, F>(f: F) -> Result<Self, E>
    where
        F: Fn(&'static str) -> Result<Atom, E>,
    {
        Ok(Self {
            XIM_SERVERS: f("XIM_SERVERS")?,
            LOCALES: f("LOCALES")?,
            TRANSPORT: f("TRANSPORT")?,
            XIM_XCONNECT: f("_XIM_XCONNECT")?,
            XIM_PROTOCOL: f("_XIM_PROTOCOL")?,
        })
    }
}
