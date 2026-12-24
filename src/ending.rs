//! How the terminal and the user end a helper.
#[cfg(unix)]
mod platform {
    use std::io;
    pub use tokio::signal::unix::{Signal as Hangup, Signal as Interrupt};
    use tokio::signal::unix::{SignalKind, signal};

    pub fn hangup() -> io::Result<Hangup> {
        signal(SignalKind::hangup())
    }

    #[allow(dead_code)]
    pub fn interrupt() -> io::Result<Interrupt> {
        signal(SignalKind::interrupt())
    }
}

#[cfg(windows)]
mod platform {
    #[allow(unused_imports)]
    pub use tokio::signal::windows::{
        CtrlC as Interrupt, CtrlClose as Hangup, ctrl_c as interrupt, ctrl_close as hangup,
    };
}

#[allow(unused_imports)]
pub use platform::*;
