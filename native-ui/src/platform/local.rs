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
    let mut peer = std::mem::MaybeUninit::<libc::ucred>::uninit();
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: Linux fills ucred on a successful SO_PEERCRED query.
    unsafe {
        if libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            peer.as_mut_ptr().cast(),
            &mut len,
        ) != 0
        {
            return Err(io::Error::last_os_error());
        }
        if peer.assume_init().pid as u32 != pid {
            return Err(io::Error::other(
                "ACP process changed. Reopen this session.",
            ));
        }
    }
    Ok(())
}

pub fn suggested_remote_socket() -> String {
    // The remote UID can differ. The host editor always shows this value.
    // SAFETY: getuid has no preconditions.
    let uid = unsafe { libc::getuid() };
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
