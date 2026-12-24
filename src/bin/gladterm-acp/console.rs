//! The mode of the terminal while it only shows diagnostics.
use std::io;

/// Diagnostics are read-only even for a terminal attached over the wire.
/// Ctrl-S must not block the single RPC task on its next status line.
#[cfg(unix)]
mod platform {
    use super::io;
    use rustix_openpty::rustix::termios::{
        self, InputModes, LocalModes, OptionalActions, SpecialCodeIndex as Key, Termios,
    };

    pub struct Quiet(Termios);

    impl Quiet {
        pub fn start(inline: bool) -> io::Result<Self> {
            let original = termios::tcgetattr(io::stdin())?;
            let mut tty = original.clone();
            tty.input_modes.remove(InputModes::IXON);
            tty.local_modes.remove(LocalModes::ECHO);
            tty.local_modes.set(LocalModes::ISIG, inline);
            if inline {
                tty.special_codes[Key::VINTR] = 3;
                tty.special_codes[Key::VQUIT] = 0;
                tty.special_codes[Key::VSUSP] = 0;
            }
            termios::tcsetattr(io::stdin(), OptionalActions::Now, &tty)?;
            Ok(Self(original))
        }

        /// Never let queued diagnostics keystrokes reach the shell.
        pub fn end(self) -> io::Result<()> {
            termios::tcsetattr(io::stdin(), OptionalActions::Flush, &self.0)?;
            Ok(())
        }
    }
}

#[cfg(windows)]
mod platform {
    use super::io;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::{
        Win32::System::Console::{
            ENABLE_ECHO_INPUT, ENABLE_LINE_INPUT, ENABLE_PROCESSED_INPUT, FlushConsoleInputBuffer,
            GetConsoleMode, SetConsoleMode,
        },
        core::BOOL,
    };

    fn check(result: BOOL) -> io::Result<()> {
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub struct Quiet(u32);

    impl Quiet {
        pub fn start(inline: bool) -> io::Result<Self> {
            let input = io::stdin().as_raw_handle();
            let mut original = 0;
            // SAFETY: standard input stays open.
            check(unsafe { GetConsoleMode(input, &mut original) })?;
            // The console pauses output only while it edits lines.
            let mut mode = original & !(ENABLE_ECHO_INPUT | ENABLE_LINE_INPUT);
            if inline {
                mode |= ENABLE_PROCESSED_INPUT;
            } else {
                mode &= !ENABLE_PROCESSED_INPUT;
            }
            // SAFETY: as above.
            check(unsafe { SetConsoleMode(input, mode) })?;
            Ok(Self(original))
        }

        /// Never let queued diagnostics keystrokes reach the shell.
        pub fn end(self) -> io::Result<()> {
            let input = io::stdin().as_raw_handle();
            // SAFETY: as above.
            unsafe {
                check(FlushConsoleInputBuffer(input))?;
                check(SetConsoleMode(input, self.0))
            }
        }
    }
}

pub use platform::Quiet;
