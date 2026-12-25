//! The remote's TLS against Windows' own curl: a real handshake, both ways, and the
//! certificate kept from one start to the next.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::process::Command;

use seraphim_win::network::{at, local_addresses};
use seraphim_win::tls::{Acceptor, random, remove};

/// Not the app's own, which a test mustn't touch.
const SUBJECT: &str = "Seraphim test certificate";

/// Longer than one TLS record holds.
const LONG: usize = 50_000;

#[test]
fn curl_talks_to_it_and_the_certificate_stays() {
    // Left by a run that failed.
    let _ = remove(SUBJECT);
    let names = ["localhost".to_owned()];
    let addresses = [Ipv4Addr::LOCALHOST];
    let acceptor = Acceptor::new(SUBJECT, &names, &addresses).unwrap();
    let print = acceptor.fingerprint();
    assert_eq!(print.len(), 32 * 3 - 1, "{print}");

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (socket, _) = listener.accept().unwrap();
        let mut s = acceptor.accept(socket).unwrap();
        let mut asked = Vec::new();
        let mut chunk = [0u8; 1000];
        while !asked.ends_with(b"the end") {
            let n = s.read(&mut chunk).unwrap();
            assert!(n > 0, "closed early");
            asked.extend_from_slice(&chunk[..n]);
        }
        let head =
            format!("HTTP/1.1 200 OK\r\nContent-Length: {LONG}\r\nConnection: close\r\n\r\n");
        s.write_all(head.as_bytes()).unwrap();
        s.write_all(&vec![b'x'; LONG]).unwrap();
        asked.len()
    });
    let body = format!("{}the end", "y".repeat(LONG));
    let file = std::env::temp_dir().join("seraphim-tls-test.txt");
    std::fs::write(&file, body).unwrap();
    let out = Command::new("curl.exe")
        .args([
            "-sS",
            "--insecure",
            "--max-time",
            "20",
            "-H",
            "Expect:",
            "--data-binary",
        ])
        .arg(format!("@{}", file.display()))
        .arg(format!("https://127.0.0.1:{port}/"))
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&file);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout.len(), LONG);
    assert!(server.join().unwrap() > LONG);

    // Another start, on another network: the same certificate.
    let again = Acceptor::new(SUBJECT, &names, &[Ipv4Addr::new(10, 0, 0, 1)]).unwrap();
    assert_eq!(again.fingerprint(), print);
    drop(again);
    remove(SUBJECT).unwrap();
    let new = Acceptor::new(SUBJECT, &names, &addresses).unwrap();
    assert_ne!(new.fingerprint(), print);
    remove(SUBJECT).unwrap();
}

#[test]
fn random_bytes_differ() {
    let (mut a, mut b) = ([0u8; 16], [0u8; 16]);
    random(&mut a).unwrap();
    random(&mut b).unwrap();
    assert_ne!(a, b);
}

#[test]
fn local_addresses_are_the_pcs_own() {
    for a in local_addresses() {
        assert!(!a.is_loopback() && !a.is_unspecified());
        // Only this PC's own addresses can be listened on.
        TcpListener::bind((a, 0)).unwrap();
    }
}

#[test]
fn each_address_is_on_a_network() {
    for a in local_addresses() {
        let found = at(a);
        println!("{found:?}");
        assert!(found.is_some());
    }
    assert_eq!(at(std::net::Ipv4Addr::LOCALHOST), None);
}
