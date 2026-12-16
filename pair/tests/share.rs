use gladterm_pair::Invitation;
use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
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
