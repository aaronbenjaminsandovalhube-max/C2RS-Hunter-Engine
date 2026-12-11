//! The endpoint end to end over loopback, with the client the consoles use
//! (`c2_formats::net::lan`). Builds are synthetic.

#![allow(clippy::expect_used)]

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpStream, UdpSocket};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use c2_formats::net::lan::auth::Side;
use c2_formats::net::lan::{
    decode_announce, encode_discover, Client, ClientError, ErrorCode, FileCheck, Key, Link,
    Package, PackageId, PackageKind, Request, Session, StdLink, HEADER_LEN, MAX_REPLY, VERSION,
};
use c2_formats::net::{Fingerprint, PackIdentity, PROTOCOL_VERSION};

use super::catalog::{Library, Roots};
use super::interfaces::Subnet;
use super::lock;
use super::pairing::Gate;
use super::server::{Limits, Options, Server};
use crate::safe_file::tests::Temp;

mod client;

/// Bytes that are not the same twice running.
fn noise(n: usize, seed: u32) -> Vec<u8> {
    let mut x = seed.wrapping_mul(2_654_435_761) | 1;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x >> 24) as u8
        })
        .collect()
}

fn identity() -> PackIdentity {
    PackIdentity::new(Fingerprint([0x5a; 32]))
}

fn write(path: &Path, data: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(path, data).expect("write");
}

fn pack(payload: &[u8]) -> Vec<u8> {
    let info = format!(
        "pack = 5\ntarget = o3ds\nareas = AREA1,TROPHY\n{}",
        identity().info_lines()
    );
    c2_formats::cooked::write_pack(&[
        ("C2RS/INFO.TXT".into(), info.into_bytes()),
        ("HUNTDAT/BIG.BIN".into(), payload.to_vec()),
    ])
}

/// A Wii U install of `extra` listed files, with a save beside them.
fn wiiu_install(dir: &Path, extra: usize) {
    let mut list = String::new();
    for i in 0..extra {
        let name = format!("HUNTDAT/AREAS/FILE{i:03}.BIN");
        write(&dir.join(&name), &noise(100 + i, i as u32));
        list += &name;
        list.push('\n');
    }
    write(&dir.join("FILES.TXT"), list.as_bytes());
    let info = format!(
        "wiiu = 1\nname = Test game\nareas = AREA1\n{}",
        identity().info_lines()
    );
    write(&dir.join("INFO.TXT"), info.as_bytes());
    write(&dir.join("triassic.wuhb"), b"the app");
    write(&dir.join("trophy00.sav"), b"private");
    write(&dir.join("log.txt"), b"private");
}

struct Pc {
    temp: Temp,
    gate: Arc<Mutex<Gate>>,
    library: Arc<Library>,
    server: Server,
    payload: Vec<u8>,
}

impl Pc {
    fn new(name: &str) -> Self {
        Self::with(name, Limits::default(), [127, 0, 0, 0], 3 << 20)
    }

    fn with(name: &str, limits: Limits, network: [u8; 4], payload: usize) -> Self {
        let temp = Temp::new(&format!("lan-{name}"));
        let sd = temp.0.join("sd");
        let payload = noise(payload, 7);
        write(&sd.join("3ds/mine/mine.c2pk"), &pack(&payload));
        wiiu_install(&sd.join("wiiu/apps/triassic"), 80);
        let library = Arc::new(Library::default());
        library.set_roots(Roots {
            three_ds: vec![sd.clone()],
            wiiu: vec![sd],
            android: Vec::new(),
        });
        let gate = Arc::new(Mutex::new(
            Gate::load(&temp.0.join("lan.toml")).expect("gate"),
        ));
        let server = serve(limits, network, gate.clone(), library.clone());
        Self {
            temp,
            gate,
            library,
            server,
            payload,
        }
    }

    fn pack_file(&self) -> std::path::PathBuf {
        self.temp.0.join("sd/3ds/mine/mine.c2pk")
    }

    /// The code now showing, after starting to pair.
    fn open(&self) -> [u8; 4] {
        let mut gate = lock(&self.gate);
        gate.open(Instant::now()).expect("open");
        let (code, _) = gate.showing(Instant::now()).expect("code");
        code.as_bytes().try_into().expect("digits")
    }

    fn connect(&self) -> TcpStream {
        let s = TcpStream::connect(self.server.address()).expect("connect");
        s.set_read_timeout(Some(Duration::from_secs(30)))
            .expect("timeout");
        s.set_write_timeout(Some(Duration::from_secs(30)))
            .expect("timeout");
        s
    }

    fn paired(&self) -> Key {
        let code = self.open();
        let mut buf = [0; MAX_REPLY];
        Client::new(StdLink(self.connect()), &mut buf)
            .pair(DEVICE, "Test 3DS", code, &RANDOM)
            .expect("pair")
    }

    /// A new connection of the paired device, the PC proved.
    fn signed_in<'b>(
        &self,
        key: &Key,
        buf: &'b mut [u8; MAX_REPLY],
    ) -> Client<'b, StdLink<TcpStream>> {
        let mut client = Client::new(StdLink(self.connect()), buf);
        client.authenticate(DEVICE, key, [8; 16]).expect("proved");
        client
    }
}

/// The paired device's ID.
const DEVICE: [u8; 16] = [1; 16];
/// Stands in for the random bytes of a pairing.
const RANDOM: [u8; 64] = [9; 64];

fn serve(
    limits: Limits,
    network: [u8; 4],
    gate: Arc<Mutex<Gate>>,
    library: Arc<Library>,
) -> Server {
    let any = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
    Server::start(
        Options {
            listen: any,
            discovery: any,
            subnet: Subnet {
                address: network.into(),
                mask: [255, 0, 0, 0].into(),
            },
            name: "Test PC".into(),
            limits,
        },
        gate,
        library,
    )
    .expect("server")
}

fn refused<E>(code: ErrorCode) -> impl Fn(&Result<(), ClientError<E>>) -> bool {
    move |r| matches!(r, Err(ClientError::Refused { code: c, .. }) if *c == code)
}

/// The build of `kind`, as `(id, files)`.
fn find<L: Link>(client: &mut Client<L>, kind: PackageKind) -> (PackageId, u32)
where
    L::Error: std::fmt::Debug,
{
    let list = client.packages(0).expect("list");
    let p: Package = list.iter().find(|p| p.kind == kind).expect("the build");
    (p.id, p.files)
}

/// Every file of a build: `(path, size, hash)`.
fn files<L: Link>(client: &mut Client<L>, package: PackageId) -> Vec<(String, u64, [u8; 32])>
where
    L::Error: std::fmt::Debug,
{
    let mut out = Vec::new();
    let mut start = Some(0);
    while let Some(at) = start {
        let page = client.files(package, at).expect("files");
        out.extend(page.iter().map(|f| (f.path.to_string(), f.size, f.sha256)));
        start = page.next_start();
    }
    out
}

/// Downloads into `got` (resuming what it holds) in 32 KiB pieces.
fn fetch<L: Link>(
    client: &mut Client<L>,
    package: PackageId,
    file: u32,
    (size, hash): (u64, [u8; 32]),
    got: &mut Vec<u8>,
) -> Result<(), ClientError<L::Error>> {
    let mut have = FileCheck::new();
    have.update(got);
    let mut download = client.download(package, file, size, hash, have)?;
    let mut piece = [0; 32 << 10];
    loop {
        let n = download.read(&mut piece)?;
        if n == 0 {
            return download.finish();
        }
        got.extend_from_slice(&piece[..n]);
    }
}

#[test]
fn a_device_finds_the_pc_and_downloads_both_kinds_of_build() {
    let pc = Pc::new("whole");

    // Discovery.
    let udp = UdpSocket::bind("127.0.0.1:0").expect("udp");
    udp.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    let to = pc.server.discovery_address().expect("discovery");
    let mut ask = [0; 128];
    let n = encode_discover(&mut ask).expect("encode");
    udp.send_to(&ask[..n], to).expect("send");
    let mut reply = [0; 128];
    let (n, _) = udp.recv_from(&mut reply).expect("answer");
    let info = decode_announce(&reply[..n]).expect("announce");
    assert_eq!(info.name, "Test PC");
    assert_eq!(info.protocol, PROTOCOL_VERSION);
    assert_eq!(info.port, pc.server.address().port());
    assert!(!info.pairing_open);

    // The same over TCP, for an address typed in by hand; then pairing.
    let code = pc.open();
    let mut buf = [0; MAX_REPLY];
    let mut client = Client::new(StdLink(pc.connect()), &mut buf);
    assert!(client.hello().expect("hello").pairing_open);
    let key = client
        .pair(DEVICE, "Test 3DS", code, &RANDOM)
        .expect("pair");
    client.authenticate(DEVICE, &key, [8; 16]).expect("proved");

    // The list says what each build is.
    let list = client.packages(0).expect("list");
    assert_eq!((list.total, list.len()), (2, 2));
    let n3ds = list
        .iter()
        .find(|p| p.kind == PackageKind::N3dsPack)
        .expect("3DS");
    assert_eq!((n3ds.folder, n3ds.target, n3ds.files), ("mine", "o3ds", 1));
    assert_eq!(n3ds.areas, "AREA1,TROPHY");
    assert_eq!(n3ds.identity, Some(identity()));
    let wiiu = list
        .iter()
        .find(|p| p.kind == PackageKind::WiiUInstall)
        .expect("Wii U");
    assert_eq!((wiiu.folder, wiiu.title), ("triassic", "Test game"));

    // The pack, byte for byte.
    let (id, count) = find(&mut client, PackageKind::N3dsPack);
    let listed = files(&mut client, id);
    assert_eq!((count, listed.len()), (1, 1));
    assert_eq!(listed[0].0, "mine.c2pk");
    let mut got = Vec::new();
    fetch(&mut client, id, 0, (listed[0].1, listed[0].2), &mut got).expect("download");
    assert!(got == pack(&pc.payload));

    // The folder: several pages, every file on one connection, INFO.TXT
    // last, and nothing private.
    let (id, count) = find(&mut client, PackageKind::WiiUInstall);
    let listed = files(&mut client, id);
    assert_eq!(listed.len(), count as usize);
    assert_eq!(listed.len(), 83);
    assert_eq!(listed.last().map(|f| f.0.as_str()), Some("INFO.TXT"));
    assert!(listed.iter().any(|f| f.0 == "triassic.wuhb"));
    assert!(!listed
        .iter()
        .any(|f| f.0.ends_with(".sav") || f.0 == "log.txt"));
    let root = pc.temp.0.join("sd/wiiu/apps/triassic");
    for (i, (path, size, hash)) in listed.iter().enumerate() {
        let mut got = Vec::new();
        fetch(&mut client, id, i as u32, (*size, *hash), &mut got).expect("download");
        assert!(
            got == std::fs::read(root.join(path)).expect("read"),
            "{path}"
        );
    }

    // A number past the end is not a file, and the connection carries on.
    let r = fetch(&mut client, id, 9999, (1, [0; 32]), &mut Vec::new());
    assert!(refused(ErrorCode::NotFound)(&r), "{r:?}");
    let r = client.files([0xEE; 8], 0).map(|_| ());
    assert!(refused(ErrorCode::NotFound)(&r));
    assert!(client.packages(0).is_ok());
}

/// Sends one message and returns the reply's refusal.
fn refusal_of(stream: &mut TcpStream, message: &[u8]) -> Option<ErrorCode> {
    stream.write_all(message).expect("send");
    let mut back = Vec::new();
    // Every refusal here also ends the connection.
    let _ = stream.read_to_end(&mut back);
    error_of(&back)
}

#[test]
fn without_the_key_nothing_is_listed_or_sent() {
    let pc = Pc::new("stranger");
    let key = pc.paired();
    let mut buf = [0; MAX_REPLY];
    let mut owner = pc.signed_in(&key, &mut buf);
    let (id, _) = find(&mut owner, PackageKind::N3dsPack);
    let (_, size, hash) = files(&mut owner, id).remove(0);

    // A request without a challenge first, tagged or not, gets nothing.
    let requests = [
        Request::List { start: 0 },
        Request::Files {
            package: id,
            start: 0,
        },
        Request::Get {
            package: id,
            file: 0,
            offset: 0,
            sha256: hash,
        },
    ];
    for request in requests {
        let mut message = [0; 160];
        let n = request.encode(&mut message).expect("encode");
        for length in [n, n + 32] {
            message[6] = (length - HEADER_LEN) as u8;
            let reply = refusal_of(&mut pc.connect(), &message[..length]);
            assert_eq!(reply, Some(ErrorCode::Unauthorized), "{request:?}");
        }
    }

    // After a challenge, a tag made with another key is refused.
    let mut stream = pc.connect();
    let mut hello = [0; 64];
    let n = Request::Auth {
        client: DEVICE,
        nonce: [8; 16],
    }
    .encode(&mut hello)
    .expect("encode");
    stream.write_all(&hello[..n]).expect("send");
    stream
        .read_exact(&mut [0; HEADER_LEN + 48])
        .expect("challenge");
    let mut forger = Session::new(&[0x11; 32], &DEVICE, &[8; 16], &[0; 16], Side::Device);
    let mut message = [0; 160];
    let n = Request::List { start: 0 }
        .encode(&mut message)
        .expect("encode");
    let n = forger.seal(&mut message, n).expect("seal");
    assert_eq!(
        refusal_of(&mut stream, &message[..n]),
        Some(ErrorCode::Unauthorized)
    );

    // A device that never paired is not challenged.
    let mut buf2 = [0; MAX_REPLY];
    let r = Client::new(StdLink(pc.connect()), &mut buf2).authenticate([3; 16], &key, [8; 16]);
    assert!(refused(ErrorCode::Unauthorized)(&r), "{r:?}");

    // Forgetting a device in the launcher ends its access, mid-connection too.
    lock(&pc.gate).forget(0).expect("forget");
    let r = fetch(&mut owner, id, 0, (size, hash), &mut Vec::new());
    assert!(refused(ErrorCode::Unauthorized)(&r), "{r:?}");
}

/// What the consoles rely on: a PC that does not hold the key, or a reply
/// changed on the way, is caught before anything in it is used.
#[test]
fn a_pc_without_the_key_and_a_changed_reply_are_caught() {
    let pc = Pc::new("impostor");
    let key = pc.paired();

    // The device's key is not the one this PC has: the PC's proof fails, and
    // the client then asks it for nothing.
    let mut buf = [0; MAX_REPLY];
    let mut client = Client::new(StdLink(pc.connect()), &mut buf);
    let r = client.authenticate(DEVICE, &[0x22; 32], [8; 16]);
    assert!(matches!(r, Err(ClientError::Unproven)), "{r:?}");
    let r = client.packages(0).map(|_| ());
    assert!(matches!(r, Err(ClientError::Unproven)), "{r:?}");

    // One byte of the list changed between the PC and the device. The
    // challenge's reply is 56 bytes; the list follows it.
    let mut buf = [0; MAX_REPLY];
    let link = Faulty {
        inner: StdLink(pc.connect()),
        after: 70,
        cut: false,
    };
    let mut client = Client::new(link, &mut buf);
    client.authenticate(DEVICE, &key, [8; 16]).expect("proved");
    let r = client.packages(0).map(|_| ());
    assert!(matches!(r, Err(ClientError::Unproven)), "{r:?}");
}

#[test]
fn five_wrong_codes_block_the_device_until_it_is_unblocked_by_hand() {
    let pc = Pc::new("blocked");
    let key = pc.paired();
    let code = pc.open();
    let mut wrong = code;
    wrong[3] = b'0' + (wrong[3] - b'0' + 1) % 10;
    let try_code = |code: [u8; 4]| {
        let mut buf = [0; MAX_REPLY];
        Client::new(StdLink(pc.connect()), &mut buf).pair([2; 16], "Guesser", code, &RANDOM)
    };
    for left in (1..5).rev() {
        assert!(matches!(
            try_code(wrong),
            Err(ClientError::Refused { code: ErrorCode::WrongCode, attempts_left }) if attempts_left == left
        ));
    }
    let banned = |r: Result<Key, ClientError<io::Error>>| {
        matches!(
            r,
            Err(ClientError::Refused {
                code: ErrorCode::Banned,
                ..
            })
        )
    };
    assert!(banned(try_code(wrong)));
    // The code is retired with it, and the right one no longer helps.
    assert!(lock(&pc.gate).showing(Instant::now()).is_none());
    assert!(banned(try_code(code)));
    let next = pc.open();
    assert_ne!(next, code);
    assert!(banned(try_code(next)));
    // The block is by address too, so the paired device at this one is out.
    let list = || {
        let mut buf = [0; MAX_REPLY];
        Client::new(StdLink(pc.connect()), &mut buf).authenticate(DEVICE, &key, [8; 16])
    };
    assert!(refused(ErrorCode::Banned)(&list()));

    // It survives a restart of the launcher.
    let gate = Arc::new(Mutex::new(
        Gate::load(&pc.temp.0.join("lan.toml")).expect("reload"),
    ));
    let again = serve(
        Limits::default(),
        [127, 0, 0, 0],
        gate.clone(),
        pc.library.clone(),
    );
    let mut buf = [0; MAX_REPLY];
    let stream = TcpStream::connect(again.address()).expect("connect");
    let r = Client::new(StdLink(stream), &mut buf)
        .pair([2; 16], "Guesser", next, &RANDOM)
        .map(|_| ());
    assert!(refused(ErrorCode::Banned)(&r));

    // Lifted by hand, it pairs again.
    lock(&pc.gate).unblock(0).expect("unblock");
    let code = pc.open();
    assert!(try_code(code).is_ok());
}

#[test]
fn pairing_is_closed_until_asked_for() {
    let pc = Pc::new("closed");
    let mut buf = [0; MAX_REPLY];
    let r = Client::new(StdLink(pc.connect()), &mut buf)
        .pair(DEVICE, "x", *b"0000", &RANDOM)
        .map(|_| ());
    assert!(refused(ErrorCode::PairingClosed)(&r));
    assert!(lock(&pc.gate).blocked().is_empty());
}

/// A link that stops, or changes one byte, after a number of bytes.
struct Faulty {
    inner: StdLink<TcpStream>,
    after: usize,
    cut: bool,
}

impl Link for Faulty {
    type Error = io::Error;

    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.cut && self.after == 0 {
            return Ok(0);
        }
        let room = if self.cut {
            out.len().min(self.after)
        } else {
            out.len()
        };
        let n = self.inner.read(&mut out[..room])?;
        if !self.cut && self.after > 0 && n > self.after {
            out[self.after] ^= 1;
            self.after = 0;
        } else {
            self.after = self.after.saturating_sub(n);
        }
        Ok(n)
    }

    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        self.inner.write_all(data)
    }
}

#[test]
fn a_broken_off_download_resumes_and_a_damaged_one_is_caught() {
    let pc = Pc::new("resume");
    let key = pc.paired();
    let mut buf = [0; MAX_REPLY];
    let mut client = pc.signed_in(&key, &mut buf);
    let (id, _) = find(&mut client, PackageKind::N3dsPack);
    let (_, size, hash) = files(&mut client, id).remove(0);
    let whole = pack(&pc.payload);

    // The connection drops a third of the way.
    let mut buf = [0; MAX_REPLY];
    let link = Faulty {
        inner: StdLink(pc.connect()),
        after: 1 << 20,
        cut: true,
    };
    let mut flaky = Client::new(link, &mut buf);
    flaky.authenticate(DEVICE, &key, [8; 16]).expect("proved");
    let mut got = Vec::new();
    let r = fetch(&mut flaky, id, 0, (size, hash), &mut got);
    assert!(matches!(r, Err(ClientError::Closed)), "{r:?}");
    assert!(!got.is_empty() && got.len() < whole.len());
    // The client knows that connection is spent.
    assert!(matches!(
        flaky.packages(0).map(|_| ()),
        Err(ClientError::Closed)
    ));
    // A new connection takes it from there.
    let mut buf = [0; MAX_REPLY];
    let mut client = pc.signed_in(&key, &mut buf);
    fetch(&mut client, id, 0, (size, hash), &mut got).expect("resume");
    assert!(got == whole);
    // A part that is already whole is only checked.
    fetch(&mut client, id, 0, (size, hash), &mut got).expect("nothing left");
    assert!(got == whole);

    // One byte of the file changed on the way.
    let mut buf = [0; MAX_REPLY];
    let link = Faulty {
        inner: StdLink(pc.connect()),
        after: 1 << 20,
        cut: false,
    };
    let mut changed = Client::new(link, &mut buf);
    changed.authenticate(DEVICE, &key, [8; 16]).expect("proved");
    let r = fetch(&mut changed, id, 0, (size, hash), &mut Vec::new());
    assert!(matches!(r, Err(ClientError::HashMismatch)), "{r:?}");

    // A damaged part on the card is caught too.
    let mut part = whole[..1000].to_vec();
    part[10] ^= 1;
    let r = fetch(&mut client, id, 0, (size, hash), &mut part);
    assert!(matches!(r, Err(ClientError::HashMismatch)), "{r:?}");
}

#[test]
fn a_rebuilt_file_is_not_appended_to_the_old_one() {
    let pc = Pc::new("rebuilt");
    let key = pc.paired();
    let mut buf = [0; MAX_REPLY];
    let mut client = pc.signed_in(&key, &mut buf);
    let (id, _) = find(&mut client, PackageKind::N3dsPack);
    let (_, size, hash) = files(&mut client, id).remove(0);
    let mut new = noise(pc.payload.len() + 5, 99);
    new[0] = 1;
    write(&pc.pack_file(), &pack(&new));
    let r = fetch(&mut client, id, 0, (size, hash), &mut Vec::new());
    assert!(refused(ErrorCode::Changed)(&r), "{r:?}");
    // Listing again gives the new one.
    let (_, size, hash) = files(&mut client, id).remove(0);
    let mut got = Vec::new();
    fetch(&mut client, id, 0, (size, hash), &mut got).expect("download");
    assert!(got == pack(&new));
}

/// Sends `bytes` and returns everything that comes back.
fn raw(pc: &Pc, bytes: &[u8]) -> Vec<u8> {
    let mut s = pc.connect();
    // The server may close before it has taken everything.
    let _ = s.write_all(bytes);
    let mut back = Vec::new();
    let _ = s.read_to_end(&mut back);
    back
}

fn header(version: u8, kind: u8, len: u16) -> Vec<u8> {
    let mut h = b"C2LN".to_vec();
    h.extend([version, kind]);
    h.extend(len.to_le_bytes());
    h
}

fn error_of(reply: &[u8]) -> Option<ErrorCode> {
    (reply.len() == HEADER_LEN + 2 && reply[5] == 0xFF)
        .then(|| ErrorCode::from_code(reply[HEADER_LEN]))
}

#[test]
fn nonsense_and_oversized_input_is_turned_away() {
    let limits = Limits {
        stranger_wait: Duration::from_millis(700),
        ..Default::default()
    };
    let pc = Pc::with("nonsense", limits, [127, 0, 0, 0], 1000);
    // Not this protocol: not a word.
    assert!(raw(&pc, b"GET /../../etc/passwd HTTP/1.1\r\n\r\n").is_empty());
    assert_eq!(
        error_of(&raw(&pc, &header(9, 1, 0))),
        Some(ErrorCode::Version)
    );
    // A length beyond the limit is refused before any of it is read.
    assert_eq!(
        error_of(&raw(&pc, &header(VERSION, 2, u16::MAX))),
        Some(ErrorCode::Malformed)
    );
    for (kind, len) in [(0x77, 0), (1, 3), (2, 5), (6, 31), (7, 128)] {
        let mut m = header(VERSION, kind, len);
        m.resize(HEADER_LEN + usize::from(len), 0xFF);
        assert_eq!(
            error_of(&raw(&pc, &m)),
            Some(ErrorCode::Malformed),
            "kind {kind}"
        );
    }
    // Half a message, then nothing: closed at the deadline.
    let started = Instant::now();
    assert!(raw(&pc, &header(VERSION, 2, 60)).is_empty());
    assert!(started.elapsed() < Duration::from_secs(10));
    // A trickle does not stretch the deadline.
    let mut s = pc.connect();
    let started = Instant::now();
    for byte in header(VERSION, 2, 60).iter().cycle().take(50) {
        if s.write_all(&[*byte]).is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(started.elapsed() < Duration::from_secs(10));
    // `Hello` over and over is cut off.
    let mut hello = [0; 16];
    let n = Request::Hello.encode(&mut hello).expect("encode");
    let many = hello[..n].repeat(20);
    let back = raw(&pc, &many);
    let replies = back.windows(4).filter(|w| *w == b"C2LN").count();
    assert!(replies <= 4, "{replies}");
    // And the server is none the worse.
    let key = pc.paired();
    let mut buf = [0; MAX_REPLY];
    assert!(pc.signed_in(&key, &mut buf).packages(0).is_ok());
}

#[test]
fn an_address_keeps_only_its_newest_connections() {
    let pc = Pc::new("crowd");
    let hello = |s: &TcpStream| {
        let mut buf = [0; MAX_REPLY];
        Client::new(StdLink(s.try_clone().expect("clone")), &mut buf)
            .hello()
            .map(|_| ())
    };
    // Each is answered, so all three are being served.
    let held: Vec<TcpStream> = (0..3).map(|_| pc.connect()).collect();
    for s in &held {
        hello(s).expect("hello");
    }
    // A fourth takes the oldest one's place.
    let fourth = pc.connect();
    hello(&fourth).expect("the newest is served");
    assert!(hello(&held[0]).is_err(), "the oldest is closed");
    hello(&held[2]).expect("the others stay");
}

#[test]
fn the_whole_endpoint_has_a_connection_limit() {
    let limits = Limits {
        connections: 2,
        ..Default::default()
    };
    let pc = Pc::with("full-house", limits, [127, 0, 0, 0], 1000);
    let hello = |s: &TcpStream| {
        let mut buf = [0; MAX_REPLY];
        Client::new(StdLink(s.try_clone().expect("clone")), &mut buf)
            .hello()
            .map(|_| ())
    };
    let held: Vec<TcpStream> = (0..2).map(|_| pc.connect()).collect();
    for s in &held {
        hello(s).expect("hello");
    }
    assert!(hello(&pc.connect()).is_err());
}

#[test]
fn an_address_outside_the_network_gets_nothing() {
    // The shared network is 10.0.0.0/8; the test comes from loopback.
    let pc = Pc::with("outside", Limits::default(), [10, 0, 0, 0], 1000);
    let mut buf = [0; MAX_REPLY];
    assert!(Client::new(StdLink(pc.connect()), &mut buf)
        .hello()
        .is_err());
    let udp = UdpSocket::bind("127.0.0.1:0").expect("udp");
    udp.set_read_timeout(Some(Duration::from_millis(700)))
        .expect("timeout");
    let mut ask = [0; 128];
    let n = encode_discover(&mut ask).expect("encode");
    udp.send_to(&ask[..n], pc.server.discovery_address().expect("discovery"))
        .expect("send");
    assert!(udp.recv_from(&mut ask).is_err());
}

#[test]
fn only_discovery_requests_are_answered() {
    let pc = Pc::new("udp");
    let udp = UdpSocket::bind("127.0.0.1:0").expect("udp");
    udp.set_read_timeout(Some(Duration::from_millis(700)))
        .expect("timeout");
    let to = pc.server.discovery_address().expect("discovery");
    let mut ask = [0; 128];
    let n = encode_discover(&mut ask).expect("encode");
    for bad in [&b"hello"[..], &ask[..n - 1], &[0; 64], &[0xFF; 1500]] {
        udp.send_to(bad, to).expect("send");
    }
    let mut reply = [0; 128];
    assert!(udp.recv_from(&mut reply).is_err());
    udp.send_to(&ask[..n], to).expect("send");
    assert!(udp.recv_from(&mut reply).is_ok());
}

#[test]
fn stopping_closes_what_is_open() {
    let pc = Pc::new("stop");
    let mut s = pc.connect();
    let address = pc.server.address();
    let Pc { server, temp, .. } = pc;
    std::thread::sleep(Duration::from_millis(100));
    drop(server);
    let mut one = [0];
    assert!(matches!(s.read(&mut one), Ok(0) | Err(_)));
    assert!(TcpStream::connect(address).is_err());
    drop(temp);
}

/// Installs that point outside themselves are not offered at all.
#[test]
fn a_file_list_cannot_reach_outside_its_install() {
    let t = Temp::new("lan-traversal");
    let sd = t.0.join("sd");
    write(&t.0.join("secret.txt"), b"secret");
    let apps = sd.join("wiiu/apps");
    let with_list = |name: &str, extra: &str| {
        let dir = apps.join(name);
        wiiu_install(&dir, 1);
        let list = std::fs::read_to_string(dir.join("FILES.TXT")).expect("list");
        write(
            &dir.join("FILES.TXT"),
            format!("{list}{extra}\n").as_bytes(),
        );
        dir
    };
    with_list("good", "");
    with_list("dots", "HUNTDAT/../../../../secret.txt");
    with_list("absolute", "/etc/passwd");
    with_list("backslash", "HUNTDAT\\..\\..\\secret.txt");
    with_list("save", "trophy00.sav");
    with_list("missing", "HUNTDAT/NOT-THERE.BIN");
    #[cfg(unix)]
    {
        let dir = with_list("link", "HUNTDAT/LINK.BIN");
        std::os::unix::fs::symlink(t.0.join("secret.txt"), dir.join("HUNTDAT/LINK.BIN"))
            .expect("link");
        let dir = with_list("linked-folder", "HUNTDAT/OUT/secret.txt");
        std::os::unix::fs::symlink(&t.0, dir.join("HUNTDAT/OUT")).expect("link");
        std::os::unix::fs::symlink(&t.0, sd.join("wiiu/apps/whole-link")).expect("link");
    }
    // Damaged and unfinished packs are left out too.
    let whole = pack(&noise(5000, 1));
    write(&sd.join("3ds/a/whole.c2pk"), &whole);
    write(&sd.join("3ds/a/cut.c2pk"), &whole[..whole.len() - 100]);
    write(&sd.join("3ds/a/junk.c2pk"), &noise(5000, 2));
    write(
        &sd.join("3ds/a/huge-index.c2pk"),
        b"C2PK\x01\0\0\0\x01\0\0\0\xff\xff\xff\x03",
    );
    write(&sd.join("3ds/a/a.sav"), b"save");
    let library = Library::default();
    library.set_roots(Roots {
        three_ds: vec![sd.clone()],
        wiiu: vec![sd],
        android: Vec::new(),
    });
    let builds = library.rescan();
    let found: Vec<&str> = builds.iter().map(|b| b.files[0].path.as_str()).collect();
    let folders: Vec<&str> = builds.iter().map(|b| b.folder.as_str()).collect();
    assert_eq!(folders, ["a", "good"], "{found:?}");
    assert_eq!(found[0], "whole.c2pk");
}

/// About the time a real pack takes on a fast link; run by hand with
/// `cargo test --release -p c2-launcher lan -- --ignored --nocapture`.
#[test]
#[ignore = "moves 220 MiB; a throughput measurement"]
fn a_full_size_pack_arrives() {
    let pc = Pc::with("full", Limits::default(), [127, 0, 0, 0], 220 << 20);
    let key = pc.paired();
    let mut buf = [0; MAX_REPLY];
    let mut client = pc.signed_in(&key, &mut buf);
    let (id, _) = find(&mut client, PackageKind::N3dsPack);
    let started = Instant::now();
    let (_, size, hash) = files(&mut client, id).remove(0);
    println!("hashed in {:?}", started.elapsed());
    let started = Instant::now();
    let mut download = client
        .download(id, 0, size, hash, FileCheck::new())
        .expect("start");
    let mut piece = [0; 32 << 10];
    while download.read(&mut piece).expect("read") > 0 {}
    download.finish().expect("verified");
    println!(
        "{size} bytes received and checked in {:?}",
        started.elapsed()
    );
}
