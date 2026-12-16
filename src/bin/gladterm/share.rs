//! One foreground share per desktop panel. Only the restricted phone protocol
//! crosses this connection. The daemon itself never listens on a network port.
use super::{Result, mobile::Bridge};
use gladterm_pair::Invitation;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener},
    path::Path,
    thread,
};

fn line(input: &mut impl BufRead, limit: u64) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    input.take(limit).read_until(b'\n', &mut data)?;
    if !data.ends_with(b"\n") {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(data)
}

fn listen(args: &[String]) -> Result<(TcpListener, Invitation)> {
    match args {
        [kind, addr] if kind == "--lan" => {
            let ip = addr.parse::<Ipv4Addr>()?;
            if !ip.is_private() && !ip.is_link_local() && !ip.is_loopback() {
                return Err("Choose a private LAN address".into());
            }
            let listener = TcpListener::bind((ip, 0))?;
            let invite = Invitation::new(&format!("ws://{}", listener.local_addr()?))?;
            Ok((listener, invite))
        }
        [kind, url] if kind == "--tunnel" && url.starts_with("wss://") => {
            let invite = Invitation::new(url)?;
            Ok((TcpListener::bind((Ipv4Addr::LOCALHOST, 7676))?, invite))
        }
        _ => Err("Open Hosts and choose how to share this computer.".into()),
    }
}

pub(super) fn host(socket: &Path, args: &[String]) -> Result<()> {
    let (args, writable) = match args {
        [args @ .., last] if last == "--control" => (args, true),
        _ => (args, false),
    };
    let mut bridge = Bridge::open(socket, writable)?;
    let (listener, invitation) = listen(args)?;
    // EOF on the parent pipe revokes the share even during a blocking handshake.
    thread::spawn(|| {
        let _ = io::stdin().read(&mut [0]);
        std::process::exit(0);
    });
    // SAFETY: this dedicated helper has no other timers. Bound the total
    // invitation lifetime, including incomplete connection attempts.
    unsafe { libc::alarm(120) };
    println!("{}", invitation.code());
    io::stdout().flush()?;
    let mut peer = loop {
        let (tcp, addr) = listener.accept()?;
        if !addr.ip().is_loopback()
            && !matches!(addr.ip(), std::net::IpAddr::V4(ip) if ip.is_private() || ip.is_link_local())
        {
            continue;
        }
        if let Ok(stream) = invitation.accept(tcp) {
            break BufReader::new(stream);
        }
    };
    drop(listener);
    drop(invitation);
    if line(&mut peer, 16)? != b"mobile\n" {
        return Err("Update both devices.".into());
    }
    // SAFETY: cancel our one-use timer after the authenticated greeting.
    unsafe { libc::alarm(0) };
    peer.get_mut().write_all(b"ok\n")?;
    println!("connected");
    io::stdout().flush()?;
    loop {
        let request = line(&mut peer, 32 * 1024)?;
        let mut reply = serde_json::to_vec(&bridge.reply(&request)?)?;
        reply.push(b'\n');
        peer.get_mut().write_all(&reply)?;
    }
}

pub(super) fn join() -> Result<()> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut stream =
        Invitation::parse(std::str::from_utf8(&line(&mut input, 2048)?)?)?.connect()?;
    stream.write_all(b"mobile\n")?;
    let mut peer = BufReader::new(stream);
    if line(&mut peer, 16)? != b"ok\n" {
        return Err("Check both GladTerm versions.".into());
    }
    loop {
        peer.get_mut().write_all(&line(&mut input, 32 * 1024)?)?;
        output.write_all(&line(&mut peer, 16 * 1024 * 1024)?)?;
        output.flush()?;
    }
}
