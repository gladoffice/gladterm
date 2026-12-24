use gladterm_pair::Invitation;
use std::{
    io::{Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    thread,
    time::{Duration, Instant},
};

#[test]
fn scan_after_failed_pairing_then_read_large_screen() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let host = Invitation::new(&url).unwrap();
    let code = host.code();
    let task = thread::spawn(move || {
        assert!(host.accept(listener.accept().unwrap().0).is_err());
        let mut connection = host.accept(listener.accept().unwrap().0).unwrap();
        let mut command = [0; 8];
        connection.read_exact(&mut command).unwrap();
        assert_eq!(&command, b"sessions");
        connection
            .write_all("中文".repeat(30000).as_bytes())
            .unwrap();
    });
    assert!(Invitation::new(&url).unwrap().connect().is_err());
    let mut device = Invitation::parse(&code).unwrap().connect().unwrap();
    device.write_all(b"sessions").unwrap();
    let mut screen = vec![0; 180000];
    device.read_exact(&mut screen).unwrap();
    assert_eq!(String::from_utf8(screen).unwrap(), "中文".repeat(30000));
    task.join().unwrap();
}

#[test]
fn stalled_peers_are_dropped_while_a_slow_phone_can_pair() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let relay = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = Invitation::new(&format!("ws://{}", relay.local_addr().unwrap())).unwrap();
    let phone = Invitation::parse(&host.code()).unwrap();
    thread::scope(|scope| {
        let pinging = TcpStream::connect(addr).unwrap();
        let tcp = listener.accept().unwrap().0;
        scope.spawn(|| {
            let start = Instant::now();
            assert!(host.accept(tcp).is_err());
            assert!(start.elapsed() < Duration::from_secs(10));
        });
        scope.spawn(move || {
            let (mut socket, _) = tungstenite::client(format!("ws://{addr}/"), pinging).unwrap();
            for _ in 0..12 {
                if socket
                    .send(tungstenite::Message::Ping("wait".into()))
                    .is_err()
                {
                    break;
                }
                thread::sleep(Duration::from_secs(1));
            }
        });

        let mut dribbling = TcpStream::connect(addr).unwrap();
        let tcp = listener.accept().unwrap().0;
        scope.spawn(|| {
            let start = Instant::now();
            assert!(host.accept(tcp).is_err());
            assert!(start.elapsed() < Duration::from_secs(20));
        });
        scope.spawn(move || {
            for byte in b"GET / HTTP/1.1\r\nHost: 127.0.0.1" {
                if dribbling.write_all(&[*byte]).is_err() {
                    break;
                }
                thread::sleep(Duration::from_secs(1));
            }
        });

        // Delay the upgrade, key and proof by three seconds each.
        scope.spawn(|| {
            let mut from = relay.accept().unwrap().0;
            let mut to = TcpStream::connect(addr).unwrap();
            let (mut back, mut reply) = (to.try_clone().unwrap(), from.try_clone().unwrap());
            scope.spawn(move || std::io::copy(&mut back, &mut reply));
            let mut data = [0; 4096];
            while let Ok(len @ 1..) = from.read(&mut data) {
                thread::sleep(Duration::from_secs(3));
                to.write_all(&data[..len]).unwrap();
            }
            let _ = to.shutdown(Shutdown::Both);
        });
        let slow = scope.spawn(|| phone.connect().unwrap());
        let mut connection = host.accept(listener.accept().unwrap().0).unwrap();
        let mut device = slow.join().unwrap();
        connection.write_all(b"ok").unwrap();
        let mut reply = [0; 2];
        device.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"ok");
    });
}

#[test]
fn a_host_that_never_finishes_does_not_hold_up_the_phone() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = Invitation::new(&format!("ws://{}", listener.local_addr().unwrap())).unwrap();
    let phone = Invitation::parse(&host.code()).unwrap();
    thread::spawn(move || {
        let mut tcp = listener.accept().unwrap().0;
        for byte in b"HTTP/1.1 101 Switching Protocols" {
            if tcp.write_all(&[*byte]).is_err() {
                break;
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
    let start = Instant::now();
    assert!(phone.connect().is_err());
    assert!(start.elapsed() < Duration::from_secs(20));
}

#[test]
fn only_accept_local_ipv4_or_a_tls_host() {
    for url in ["ws://192.168.1.1:8080", "wss://my.example.org/"] {
        let code = Invitation::new(url).unwrap().code();
        assert_eq!(Invitation::parse(&code).unwrap().code(), code);
    }
    for url in [
        "ws://example.org",
        "ws://1.1.1.1",
        "wss://user@example.com",
        "wss://example.org?q=1",
        "wss://example.org:bogus",
    ] {
        assert!(Invitation::new(url).is_err(), "{url}");
    }
    assert!(Invitation::parse("gladterm://pair/url#bad").is_err());
}
