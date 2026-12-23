//! Local byte transport. Authenticate the live ACP helper on the same
//! connected stream that will carry the prompt, before writing any bytes.
use async_io::Async;
use std::{
    io,
    os::{fd::AsRawFd, unix::net::UnixStream},
};

pub type Stream = Async<UnixStream>;

pub async fn connect(path: &str) -> io::Result<Stream> {
    Stream::connect(path).await
}

pub fn verify_peer(stream: &Stream, pid: u32) -> io::Result<()> {
    if peer(stream)? != pid {
        return Err(io::Error::other(
            "ACP process changed. Reopen this session.",
        ));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn peer(stream: &Stream) -> io::Result<u32> {
    // SAFETY: macOS writes a pid_t for LOCAL_PEERPID.
    unsafe { option::<libc::pid_t>(stream, libc::SOL_LOCAL, libc::LOCAL_PEERPID) }
        .map(|pid| pid as u32)
}

#[cfg(not(target_os = "macos"))]
fn peer(stream: &Stream) -> io::Result<u32> {
    // SAFETY: Linux writes a ucred for SO_PEERCRED.
    unsafe { option::<libc::ucred>(stream, libc::SOL_SOCKET, libc::SO_PEERCRED) }
        .map(|peer| peer.pid as u32)
}

/// # Safety
/// T must be the plain C type that the system writes for this option.
unsafe fn option<T>(stream: &Stream, level: i32, name: i32) -> io::Result<T> {
    let mut value = std::mem::MaybeUninit::<T>::uninit();
    let mut len = size_of::<T>() as libc::socklen_t;
    // SAFETY: the system writes at most len bytes and fills in the value on success.
    unsafe {
        if libc::getsockopt(
            stream.as_raw_fd(),
            level,
            name,
            value.as_mut_ptr().cast(),
            &mut len,
        ) != 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(value.assume_init())
    }
}

pub fn suggested_remote_socket() -> String {
    // The remote UID can differ. The host editor always shows this value.
    // The first user of a Linux host is 1000, but 501 on macOS.
    let uid = if cfg!(target_os = "macos") {
        1000
    } else {
        // SAFETY: getuid has no preconditions.
        unsafe { libc::getuid() }
    };
    format!("/run/user/{uid}/gladterm-{uid}/control")
}

pub fn lan_addresses() -> Vec<(String, String)> {
    let mut list = Vec::new();
    if let Ok(interfaces) = if_addrs::get_if_addrs() {
        for interface in interfaces {
            if let std::net::IpAddr::V4(ip) = interface.ip()
                && (ip.is_private() || ip.is_link_local())
            {
                list.push((interface.name, ip.to_string()));
            }
        }
    }
    list.sort_by_key(|(name, _)| !name.starts_with(['w', 'e']));
    list
}

#[test]
fn a_peer_is_identified_by_its_process() {
    let (here, _there) = UnixStream::pair().unwrap();
    let stream = Stream::new(here).unwrap();
    assert!(verify_peer(&stream, std::process::id()).is_ok());
    assert!(verify_peer(&stream, 1).is_err());
}
