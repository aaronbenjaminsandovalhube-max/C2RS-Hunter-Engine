#![allow(clippy::unwrap_used)]

use super::*;
use crate::net::lan::auth::TAG_LEN;
use crate::net::lan::{MAX_REPLY, MAX_REQUEST};
use alloc::vec::Vec;

fn split(message: &[u8]) -> (u8, &[u8]) {
    let (version, kind, len) = parse_header(message.first_chunk().unwrap()).unwrap();
    assert_eq!((version, len), (VERSION, message.len() - HEADER_LEN));
    (kind, &message[HEADER_LEN..])
}

fn requests() -> [Request<'static>; 7] {
    [
        Request::Hello,
        Request::Pair {
            client: [1; 16],
            share: [2; 32],
            name: "abcdefghijklmnopqrstuvwxyz012345",
        },
        Request::Confirm { confirm: [3; 32] },
        Request::Auth {
            client: [4; 16],
            nonce: [5; 16],
        },
        Request::List { start: 7 },
        Request::Files {
            package: [4; 8],
            start: u32::MAX,
        },
        Request::Get {
            package: [6; 8],
            file: 9,
            offset: u64::MAX,
            sha256: [7; 32],
        },
    ]
}

#[test]
fn requests_read_back_and_fit_the_limit() {
    for r in requests() {
        let mut b = [0; MAX_REPLY];
        let n = r.encode(&mut b).unwrap();
        let (kind, body) = split(&b[..n]);
        let tag = if Request::is_tagged(kind) { TAG_LEN } else { 0 };
        assert!(n + tag <= HEADER_LEN + MAX_REQUEST, "{r:?}");
        assert_eq!(Request::decode(kind, body), Some(r));
    }
}

#[test]
fn short_long_and_wrong_requests_are_refused() {
    for r in requests() {
        let mut b = [0; MAX_REPLY];
        let n = r.encode(&mut b).unwrap();
        let (kind, body) = split(&b[..n]);
        for cut in 0..body.len() {
            assert_eq!(Request::decode(kind, &body[..cut]), None, "{r:?} at {cut}");
        }
        let mut longer = Vec::from(&b[HEADER_LEN..n]);
        longer.push(0);
        assert_eq!(Request::decode(kind, &longer), None, "{r:?} with a tail");
    }
    // A name that is not UTF-8, an unknown kind.
    let mut pair = [0u8; 16 + 32 + 2];
    pair[48] = 1;
    pair[49] = 0xFF;
    assert_eq!(Request::decode(PAIR, &pair), None);
    assert_eq!(Request::decode(0x42, &[]), None);
    // A name longer than allowed does not encode.
    let long = Request::Pair {
        client: [0; 16],
        share: [0; 32],
        name: "abcdefghijklmnopqrstuvwxyz0123456",
    };
    assert_eq!(long.encode(&mut [0; MAX_REPLY]), None);
}

#[test]
fn discovery_datagrams_read_back() {
    let mut b = [0; 128];
    let n = encode_discover(&mut b).unwrap();
    assert_eq!(n, DISCOVER_LEN);
    assert!(is_discover(&b[..n]));
    assert!(!is_discover(&b[..n - 1]));
    assert_eq!(decode_announce(&b[..n]), None);
    let info = ServerInfo {
        protocol: 1,
        port: 47_624,
        pairing_open: true,
        name: "abcdefghijklmnopqrstuvwxyz012345",
    };
    let m = info.encode_announce(&mut b).unwrap();
    // The reply is no longer than the request.
    assert!(m <= DISCOVER_LEN);
    assert_eq!(decode_announce(&b[..m]), Some(info));
    assert!(!is_discover(&b[..m]));
    for cut in 0..m {
        assert_eq!(decode_announce(&b[..cut]), None, "{cut}");
    }
    b[0] = b'X';
    assert_eq!(decode_announce(&b[..m]), None);
}

fn package(folder: &str) -> Package<'_> {
    Package {
        id: [1; 8],
        kind: PackageKind::N3dsPack,
        files: 1,
        bytes: 200 << 20,
        identity: Some(PackIdentity::new(Fingerprint([9; 32]))),
        folder,
        title: "Carnivores 2",
        areas: "AREA1,AREA2,TROPHY",
        target: "o3ds",
        version: "",
    }
}

#[test]
fn a_page_takes_entries_until_it_is_full() {
    let mut b = [0; MAX_REPLY];
    let path = alloc::format!("HUNTDAT/{}", "A".repeat(MAX_PATH - 8));
    let file = FileEntry {
        size: 3,
        sha256: [8; 32],
        path: &path,
    };
    let mut page = PageWriter::files(&mut b, 100, 40).unwrap();
    let mut n = 0;
    while page.file(&file) {
        n += 1;
    }
    // The wrong kind of entry is not taken.
    assert!(!page.package(&package("x")));
    let len = page.finish();
    let (kind, body) = split(&b[..len]);
    let Some(Reply::Files(list)) = Reply::decode(kind, body) else {
        panic!("a file list")
    };
    assert_eq!((list.total, list.start, list.len()), (100, 40, n));
    assert!(n >= 16);
    assert_eq!(list.next_start(), Some(40 + n as u32));
    assert!(list.iter().all(|f| f == file));
    assert_eq!(list.iter().count(), n);
}

#[test]
fn the_largest_package_fits_a_page() {
    let (folder, areas) = ("f".repeat(MAX_FOLDER), "A".repeat(MAX_AREAS));
    let title = "t".repeat(MAX_TITLE);
    let p = Package {
        title: &title,
        areas: &areas,
        target: "abcdefgh",
        version: "100.100.100-abcd",
        ..package(&folder)
    };
    let mut b = [0; MAX_REPLY];
    let mut page = PageWriter::packages(&mut b, 1, 0).unwrap();
    assert!(page.package(&p));
    let len = page.finish();
    let (kind, body) = split(&b[..len]);
    let Some(Reply::Packages(list)) = Reply::decode(kind, body) else {
        panic!("a package list")
    };
    assert_eq!(list.iter().next(), Some(p));
    assert_eq!(list.next_start(), None);
}

/// A launcher from before app updates sends entries without a version.
#[test]
fn a_package_without_a_version_still_reads() {
    let mut b = [0; MAX_REPLY];
    let mut page = PageWriter::packages(&mut b, 1, 0).unwrap();
    let p = package("a");
    assert!(page.package(&p));
    let len = page.finish();
    let (kind, body) = split(&b[..len]);
    // Drop the version (one length byte, no text) from the one entry.
    let mut old = Vec::from(&body[..body.len() - 1]);
    let entry = u16::from_le_bytes([old[10], old[11]]) - 1;
    old[10..12].copy_from_slice(&entry.to_le_bytes());
    let Some(Reply::Packages(list)) = Reply::decode(kind, &old) else {
        panic!("a package list")
    };
    assert_eq!(list.iter().next(), Some(p));
}

/// A hostile launcher's names never reach the client.
#[test]
fn a_page_with_an_unsafe_name_is_refused() {
    let mut b = [0; MAX_REPLY];
    let mut page = PageWriter::files(&mut b, 1, 0).unwrap();
    assert!(page.file(&FileEntry {
        size: 1,
        sha256: [0; 32],
        path: "../../boot.firm",
    }));
    let len = page.finish();
    let (kind, body) = split(&b[..len]);
    assert!(Reply::decode(kind, body).is_none());
    let mut page = PageWriter::packages(&mut b, 1, 0).unwrap();
    assert!(page.package(&package("..")));
    let len = page.finish();
    let (kind, body) = split(&b[..len]);
    assert!(Reply::decode(kind, body).is_none());
}

#[test]
fn damaged_replies_are_refused_without_panicking() {
    let mut b = [0; MAX_REPLY];
    let mut page = PageWriter::packages(&mut b, 2, 0).unwrap();
    assert!(page.package(&package("a")));
    assert!(page.package(&package("b")));
    let len = page.finish();
    let (kind, body) = split(&b[..len]);
    let body = Vec::from(body);
    for cut in 0..body.len() {
        assert!(Reply::decode(kind, &body[..cut]).is_none(), "{cut}");
    }
    // Every single-byte change either decodes or is refused.
    for i in 0..body.len() {
        for v in [0x00, 0x01, 0x7F, 0xFF] {
            let mut damaged = body.clone();
            damaged[i] = v;
            if let Some(Reply::Packages(list)) = Reply::decode(kind, &damaged) {
                assert_eq!(list.iter().count(), list.len());
            }
        }
    }
    // More entries claimed than the list holds.
    let mut over = body.clone();
    over[0..4].copy_from_slice(&1u32.to_le_bytes());
    assert!(Reply::decode(kind, &over).is_none());
}

#[test]
fn plain_replies_read_back() {
    for reply in [
        Reply::PairShare([2; 32]),
        Reply::Paired([3; 32]),
        Reply::Challenge {
            nonce: [4; 16],
            proof: [5; 32],
        },
        Reply::Data {
            offset: 5,
            length: u64::MAX,
        },
        Reply::Error {
            code: ErrorCode::WrongCode,
            attempts_left: 4,
        },
    ] {
        let mut b = [0; 64];
        let n = reply.encode(&mut b).unwrap();
        let (kind, body) = split(&b[..n]);
        let back = Reply::decode(kind, body).unwrap();
        let mut again = [0; 64];
        assert_eq!(back.encode(&mut again), Some(n));
        assert_eq!(again, b);
    }
}
