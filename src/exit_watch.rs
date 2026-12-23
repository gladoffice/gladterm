//! A descriptor that becomes readable when one exact process exits. It
//! follows the process through exec and never moves to a reused number.
use rustix_openpty::rustix::process::Pid;
use std::{io, os::fd::OwnedFd};

#[cfg(not(target_os = "macos"))]
pub fn exit_watch(pid: Pid) -> io::Result<OwnedFd> {
    use rustix_openpty::rustix::process::{PidfdFlags, pidfd_open};
    Ok(pidfd_open(pid, PidfdFlags::empty())?)
}

#[cfg(target_os = "macos")]
pub fn exit_watch(pid: Pid) -> io::Result<OwnedFd> {
    use std::{
        os::fd::{AsRawFd, FromRawFd},
        ptr::{null, null_mut},
    };
    // SAFETY: kqueue returns a new descriptor that nothing else owns.
    let queue = unsafe {
        let fd = libc::kqueue();
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        OwnedFd::from_raw_fd(fd)
    };
    let exit = event(
        pid.as_raw_nonzero().get() as usize,
        libc::EVFILT_PROC,
        libc::NOTE_EXIT,
    );
    // SAFETY: the kernel reads one event and returns none.
    if unsafe { libc::kevent(queue.as_raw_fd(), &exit, 1, null_mut(), 0, null()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(queue)
}

#[cfg(target_os = "macos")]
pub fn event(ident: usize, filter: i16, fflags: u32) -> libc::kevent {
    libc::kevent {
        ident,
        filter,
        flags: libc::EV_ADD | libc::EV_ONESHOT,
        fflags,
        data: 0,
        udata: std::ptr::null_mut(),
    }
}
