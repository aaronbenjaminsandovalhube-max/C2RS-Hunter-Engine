//! The server: a TCP listener for the protocol and a UDP socket that answers
//! discovery. Every peer is untrusted. Only addresses on the shared network
//! are answered, replies carry a TTL of 1 so they cannot be routed beyond it,
//! a request is read into a fixed buffer under a deadline, and nothing but
//! `Hello` and `Pair` is answered without a paired device's token.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use c2_formats::net::lan::{
    is_discover, ErrorCode, FileEntry, PackageId, PageWriter, Reply, Request, ServerInfo, Token,
    HEADER_LEN, MAX_REPLY, MAX_REQUEST, VERSION,
};
use c2_formats::net::PROTOCOL_VERSION;

use super::catalog::Library;
use super::interfaces::Subnet;
use super::lock;
use super::pairing::{Gate, Refusal};

#[derive(Debug, Clone)]
pub struct Limits {
    /// How long a device that has not shown a token has for each request.
    pub stranger_wait: Duration,
    /// The same for a paired device, which may be busy writing to its card.
    pub paired_wait: Duration,
    /// How long one piece of a reply may take to send.
    pub send_wait: Duration,
    pub connections: usize,
    pub per_address: usize,
    /// Requests without a token on one connection.
    pub stranger_requests: u8,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            stranger_wait: Duration::from_secs(10),
            paired_wait: Duration::from_secs(120),
            send_wait: Duration::from_secs(60),
            connections: 8,
            per_address: 3,
            stranger_requests: 4,
        }
    }
}

pub struct Options {
    /// The TCP address to listen on: the shared network's own.
    pub listen: SocketAddrV4,
    /// Where discovery datagrams arrive.
    pub discovery: SocketAddrV4,
    /// Who is answered.
    pub subnet: Subnet,
    pub name: String,
    pub limits: Limits,
}

struct Shared {
    stop: AtomicBool,
    gate: Arc<Mutex<Gate>>,
    library: Arc<Library>,
    subnet: Subnet,
    name: String,
    port: u16,
    limits: Limits,
    /// The open connections, to count them and to close them on stop.
    open: Mutex<Vec<(u64, IpAddr, TcpStream)>>,
}

impl Shared {
    fn running(&self) -> bool {
        !self.stop.load(Ordering::Relaxed)
    }

    fn info(&self) -> ServerInfo<'_> {
        ServerInfo {
            protocol: PROTOCOL_VERSION,
            port: self.port,
            pairing_open: lock(&self.gate).showing(Instant::now()).is_some(),
            name: &self.name,
        }
    }
}

/// A running endpoint; dropping it stops it.
pub struct Server {
    shared: Arc<Shared>,
    address: SocketAddr,
    discovery: Option<SocketAddr>,
    threads: Vec<JoinHandle<()>>,
}

impl Server {
    pub fn start(
        options: Options,
        gate: Arc<Mutex<Gate>>,
        library: Arc<Library>,
    ) -> io::Result<Self> {
        let listener = TcpListener::bind(options.listen)?;
        listener.set_ttl(1)?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        // Without discovery a device can still be given the address.
        let udp = discovery_socket(options.discovery).ok();
        let discovery = udp.as_ref().and_then(|u| u.local_addr().ok());
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            gate,
            library,
            subnet: options.subnet,
            name: options.name,
            port: address.port(),
            limits: options.limits,
            open: Mutex::new(Vec::new()),
        });
        let mut server = Self {
            shared: shared.clone(),
            address,
            discovery,
            threads: Vec::new(),
        };
        let spawn = |name: &str, run: Box<dyn FnOnce() + Send>| {
            std::thread::Builder::new().name(name.into()).spawn(run)
        };
        let s = shared.clone();
        server.threads.push(spawn(
            "lan-accept",
            Box::new(move || accept(&s, &listener)),
        )?);
        if let Some(udp) = udp {
            server.threads.push(spawn(
                "lan-discovery",
                Box::new(move || announce(&shared, &udp)),
            )?);
        }
        Ok(server)
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn discoverable(&self) -> bool {
        self.discovery.is_some()
    }

    #[cfg(test)]
    pub fn discovery_address(&self) -> Option<SocketAddr> {
        self.discovery
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        for (_, _, stream) in lock(&self.shared.open).iter() {
            let _ = stream.shutdown(Shutdown::Both);
        }
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

fn discovery_socket(at: SocketAddrV4) -> io::Result<UdpSocket> {
    let udp = UdpSocket::bind(at)?;
    udp.set_ttl(1)?;
    udp.set_read_timeout(Some(Duration::from_millis(200)))?;
    Ok(udp)
}

fn announce(shared: &Shared, udp: &UdpSocket) {
    // One byte more than a discovery datagram, to tell a longer one apart.
    let mut asked = [0; c2_formats::net::lan::DISCOVER_LEN + 1];
    let mut reply = [0; c2_formats::net::lan::DISCOVER_LEN];
    while shared.running() {
        match udp.recv_from(&mut asked) {
            Ok((n, from)) => {
                if shared.subnet.contains(from.ip()) && is_discover(&asked[..n]) {
                    if let Some(n) = shared.info().encode_announce(&mut reply) {
                        let _ = udp.send_to(&reply[..n], from);
                    }
                }
            }
            Err(e) if is_wait(&e) => {}
            // Such as an unreachable earlier reply reported on this socket.
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn is_wait(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
    )
}

fn accept(shared: &Arc<Shared>, listener: &TcpListener) {
    let mut next = 0u64;
    while shared.running() {
        let (stream, peer) = match listener.accept() {
            Ok(c) => c,
            Err(_) => {
                std::thread::sleep(Duration::from_millis(30));
                continue;
            }
        };
        // Dropping the stream closes it.
        if !shared.subnet.contains(peer.ip()) {
            continue;
        }
        let id = next;
        next += 1;
        {
            let mut open = lock(&shared.open);
            // A console that lost its Wi-Fi leaves connections behind that
            // have not timed out yet: its new one takes the oldest's place.
            let from_here = open.iter().filter(|c| c.1 == peer.ip()).count();
            if from_here >= shared.limits.per_address {
                if let Some(oldest) = open.iter().position(|c| c.1 == peer.ip()) {
                    let _ = open.remove(oldest).2.shutdown(Shutdown::Both);
                }
            }
            if open.len() >= shared.limits.connections {
                continue;
            }
            let Ok(handle) = stream.try_clone() else {
                continue;
            };
            open.push((id, peer.ip(), handle));
        }
        let s = shared.clone();
        let run = move || {
            let _ = Connection::new(&s, stream, peer.ip()).and_then(|mut c| c.serve());
            lock(&s.open).retain(|c| c.0 != id);
        };
        if std::thread::Builder::new()
            .name("lan-client".into())
            .spawn(run)
            .is_err()
        {
            lock(&shared.open).retain(|c| c.0 != id);
        }
    }
}

/// Whether to read another request.
#[derive(PartialEq)]
enum Next {
    Go,
    Close,
}

struct Connection<'a> {
    shared: &'a Shared,
    stream: TcpStream,
    peer: IpAddr,
    paired: bool,
    out: [u8; MAX_REPLY],
}

impl<'a> Connection<'a> {
    fn new(shared: &'a Shared, stream: TcpStream, peer: IpAddr) -> io::Result<Self> {
        // Windows hands the listener's non-blocking mode on.
        stream.set_nonblocking(false)?;
        stream.set_ttl(1)?;
        stream.set_nodelay(true)?;
        stream.set_write_timeout(Some(shared.limits.send_wait))?;
        Ok(Self {
            shared,
            stream,
            peer,
            paired: false,
            out: [0; MAX_REPLY],
        })
    }

    /// Fills `into` before `deadline`, however slowly the bytes trickle in.
    fn receive(&mut self, into: &mut [u8], deadline: Instant) -> io::Result<()> {
        let mut at = 0;
        while at < into.len() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || !self.shared.running() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            self.stream
                .set_read_timeout(Some(left.min(Duration::from_millis(200))))?;
            match self.stream.read(&mut into[at..]) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => at += n,
                Err(e) if is_wait(&e) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn send(&mut self, reply: Reply) -> io::Result<()> {
        let n = reply
            .encode(&mut self.out)
            .ok_or_else(|| io::Error::other("reply too long"))?;
        self.stream.write_all(&self.out[..n])
    }

    fn refuse(&mut self, why: impl Into<Refusal>) -> io::Result<Next> {
        let why = why.into();
        self.send(Reply::Error {
            code: why.code,
            attempts_left: why.attempts_left,
        })?;
        // A device can list again on the same connection; after anything
        // else it starts over.
        Ok(match why.code {
            ErrorCode::NotFound | ErrorCode::Changed => Next::Go,
            _ => Next::Close,
        })
    }

    fn serve(&mut self) -> io::Result<()> {
        let limits = &self.shared.limits;
        let mut stranger_requests = limits.stranger_requests;
        loop {
            let wait = if self.paired {
                limits.paired_wait
            } else {
                limits.stranger_wait
            };
            let deadline = Instant::now() + wait;
            let mut head = [0; HEADER_LEN];
            self.receive(&mut head, deadline)?;
            // Not this protocol: say nothing.
            let Some((version, kind, len)) = Request::header(&head) else {
                return Ok(());
            };
            if version != VERSION {
                self.refuse(ErrorCode::Version)?;
                break;
            }
            if len > MAX_REQUEST {
                self.refuse(ErrorCode::Malformed)?;
                break;
            }
            let mut body = [0; MAX_REQUEST];
            self.receive(&mut body[..len], deadline)?;
            let Some(request) = Request::decode(kind, &body[..len]) else {
                self.refuse(ErrorCode::Malformed)?;
                break;
            };
            if matches!(request, Request::Hello | Request::Pair { .. }) {
                if stranger_requests == 0 {
                    break;
                }
                stranger_requests -= 1;
            }
            if self.answer(request)? == Next::Close {
                break;
            }
        }
        // Let the reply arrive before the socket goes.
        self.stream.shutdown(Shutdown::Write)
    }

    fn answer(&mut self, request: Request) -> io::Result<Next> {
        match request {
            Request::Hello => {
                let shared = self.shared;
                self.send(Reply::Server(shared.info()))?;
                Ok(Next::Go)
            }
            Request::Pair { client, code, name } => {
                let paired =
                    lock(&self.shared.gate).pair(Instant::now(), self.peer, client, name, code);
                match paired {
                    Ok(token) => {
                        self.send(Reply::Paired(token))?;
                        Ok(Next::Go)
                    }
                    Err(why) => self.refuse(why),
                }
            }
            Request::List { token, start } => match self.allowed(&token) {
                Ok(()) => self.list(start),
                Err(why) => self.refuse(why),
            },
            Request::Files {
                token,
                package,
                start,
            } => match self.allowed(&token) {
                Ok(()) => self.files(package, start),
                Err(why) => self.refuse(why),
            },
            Request::Get {
                token,
                package,
                file,
                offset,
                sha256,
            } => match self.allowed(&token) {
                Ok(()) => self.get(&token, package, file, offset, sha256),
                Err(why) => self.refuse(why),
            },
        }
    }

    fn allowed(&mut self, token: &Token) -> Result<(), ErrorCode> {
        lock(&self.shared.gate).check(self.peer, token)?;
        self.paired = true;
        Ok(())
    }

    fn list(&mut self, start: u32) -> io::Result<Next> {
        let library = &self.shared.library;
        // The first page looks again, so a build made just now is there.
        let builds = if start == 0 {
            library.rescan()
        } else {
            library.builds()
        };
        let total = builds.len() as u32;
        if start > total {
            return self.refuse(ErrorCode::NotFound);
        }
        let Some(mut page) = PageWriter::packages(&mut self.out, total, start) else {
            return self.refuse(ErrorCode::Failed);
        };
        for build in &builds[start as usize..] {
            if !page.package(&build.package()) {
                break;
            }
        }
        let n = page.finish();
        self.stream.write_all(&self.out[..n])?;
        Ok(Next::Go)
    }

    fn files(&mut self, package: PackageId, start: u32) -> io::Result<Next> {
        let shared = self.shared;
        let Some(build) = shared.library.find(package) else {
            return self.refuse(ErrorCode::NotFound);
        };
        let total = build.files.len() as u32;
        if start > total {
            return self.refuse(ErrorCode::NotFound);
        }
        let Some(mut page) = PageWriter::files(&mut self.out, total, start) else {
            return self.refuse(ErrorCode::Failed);
        };
        let mut failed = false;
        for file in &build.files[start as usize..] {
            // Hashed as the pages are asked for, so no one reply takes long.
            let Ok((size, sha256)) = shared.library.digest(&file.source, &|| shared.running())
            else {
                failed = true;
                break;
            };
            if !page.file(&FileEntry {
                size,
                sha256,
                path: &file.path,
            }) {
                break;
            }
        }
        let n = page.finish();
        if failed {
            return self.refuse(ErrorCode::Failed);
        }
        self.stream.write_all(&self.out[..n])?;
        Ok(Next::Go)
    }

    fn get(
        &mut self,
        token: &Token,
        package: PackageId,
        file: u32,
        offset: u64,
        wanted: [u8; 32],
    ) -> io::Result<Next> {
        let shared = self.shared;
        let build = shared.library.find(package);
        let Some(file) = build.as_ref().and_then(|b| b.files.get(file as usize)) else {
            return self.refuse(ErrorCode::NotFound);
        };
        let Ok((size, sha256)) = shared.library.digest(&file.source, &|| shared.running()) else {
            return self.refuse(ErrorCode::Failed);
        };
        if sha256 != wanted {
            return self.refuse(ErrorCode::Changed);
        }
        if offset > size {
            return self.refuse(ErrorCode::Malformed);
        }
        let opened = File::open(&file.source).and_then(|mut f| {
            f.seek(SeekFrom::Start(offset))?;
            Ok(f)
        });
        let Ok(mut source) = opened else {
            return self.refuse(ErrorCode::Failed);
        };
        let mut left = size - offset;
        self.send(Reply::Data {
            offset,
            length: left,
        })?;
        let mut piece = vec![0; 64 << 10];
        let mut sent = 0u32;
        while left > 0 {
            let want = piece.len().min(usize::try_from(left).unwrap_or(usize::MAX));
            // A file cut short ends the connection; the device sees it.
            source.read_exact(&mut piece[..want])?;
            if !shared.running() {
                return Ok(Next::Close);
            }
            // A device forgotten or blocked mid-file gets no more of it.
            sent = sent.wrapping_add(1);
            if sent.is_multiple_of(16) && lock(&shared.gate).check(self.peer, token).is_err() {
                return Ok(Next::Close);
            }
            self.stream.write_all(&piece[..want])?;
            left -= want as u64;
        }
        Ok(Next::Go)
    }
}
