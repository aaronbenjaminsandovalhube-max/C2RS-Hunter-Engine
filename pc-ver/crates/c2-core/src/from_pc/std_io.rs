//! The card and the sockets where there is a `std`: the 3DS, Android, and the
//! tests on a PC.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use alloc::{string::String, vec::Vec};
use c2_net::lan::{decode_announce, encode_discover, Link, DISCOVER_LEN};

use super::{Address, Card, Found, Kind};

/// A folder as the card.
pub struct StdCard {
    root: PathBuf,
    /// Free bytes under a folder, which `std` cannot say.
    free: fn(&Path) -> Option<u64>,
    writing: Option<File>,
    /// The file last read and where its cursor is.
    reading: Option<(String, File, u64)>,
}

impl StdCard {
    pub fn new(root: impl Into<PathBuf>, free: fn(&Path) -> Option<u64>) -> Self {
        Self {
            root: root.into(),
            free,
            writing: None,
            reading: None,
        }
    }

    fn at(&self, path: &str) -> PathBuf {
        if path.is_empty() {
            self.root.clone()
        } else {
            self.root.join(path)
        }
    }
}

fn say(path: &str, e: io::Error) -> String {
    alloc::format!("{path}: {e}")
}

impl Card for StdCard {
    fn kind(&mut self, path: &str) -> Result<Kind, String> {
        match fs::metadata(self.at(path)) {
            Ok(m) if m.is_dir() => Ok(Kind::Folder),
            Ok(m) => Ok(Kind::File(m.len())),
            // `NotADirectory`: a part of the path is a file.
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                Ok(Kind::Nothing)
            }
            Err(e) => Err(say(path, e)),
        }
    }

    fn read_at(&mut self, path: &str, offset: u64, out: &mut [u8]) -> Result<usize, String> {
        if self.reading.as_ref().is_none_or(|(p, ..)| p != path) {
            let file = File::open(self.at(path)).map_err(|e| say(path, e))?;
            self.reading = Some((path.into(), file, 0));
        }
        let Some((_, file, at)) = self.reading.as_mut() else {
            return Ok(0);
        };
        if *at != offset {
            file.seek(SeekFrom::Start(offset))
                .map_err(|e| say(path, e))?;
        }
        let n = file.read(out).map_err(|e| say(path, e))?;
        *at = offset + n as u64;
        Ok(n)
    }

    fn create(&mut self, path: &str, append: bool) -> Result<(), String> {
        self.reading = None;
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .append(append)
            .truncate(!append)
            .open(self.at(path))
            .map_err(|e| say(path, e))?;
        self.writing = Some(file);
        Ok(())
    }

    fn write(&mut self, data: &[u8]) -> Result<(), String> {
        let file = self.writing.as_mut().ok_or("no file is open")?;
        file.write_all(data)
            .map_err(|e| alloc::format!("writing: {e}"))
    }

    fn close(&mut self) -> Result<(), String> {
        match self.writing.take() {
            Some(file) => file.sync_all().map_err(|e| alloc::format!("saving: {e}")),
            None => Ok(()),
        }
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        self.reading = None;
        fs::rename(self.at(from), self.at(to)).map_err(|e| say(to, e))
    }

    fn remove(&mut self, path: &str) -> Result<(), String> {
        self.reading = None;
        let full = self.at(path);
        let done = match fs::symlink_metadata(&full) {
            Ok(m) if m.is_dir() => fs::remove_dir(&full),
            Ok(_) => fs::remove_file(&full),
            Err(e) => Err(e),
        };
        match done {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(say(path, e)),
            _ => Ok(()),
        }
    }

    fn make_dir(&mut self, path: &str) -> Result<(), String> {
        fs::create_dir_all(self.at(path)).map_err(|e| say(path, e))
    }

    fn list(&mut self, path: &str) -> Result<Vec<(String, bool)>, String> {
        let entries = match fs::read_dir(self.at(path)) {
            Ok(e) => e,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                return Ok(Vec::new())
            }
            Err(e) => return Err(say(path, e)),
        };
        let mut out = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| say(path, e))?;
            let folder = entry.file_type().map_err(|e| say(path, e))?.is_dir();
            out.push((entry.file_name().to_string_lossy().into_owned(), folder));
        }
        out.sort();
        Ok(out)
    }

    fn free(&mut self) -> Option<u64> {
        (self.free)(&self.root)
    }
}

/// How long a connect, and silence on a connection, may last. The launcher
/// hashes a build before it lists it the first time, so allow minutes.
const CONNECT: Duration = Duration::from_secs(8);
const SILENCE: Duration = Duration::from_secs(120);
const ASK_EVERY: Duration = Duration::from_millis(50);

/// A TCP stream that is polled, so a wait can be cancelled. (The 3DS has no
/// socket timeouts.)
pub struct PollLink<F> {
    stream: TcpStream,
    /// Asked while waiting; `false` gives up.
    go_on: F,
}

impl<F: FnMut() -> bool> PollLink<F> {
    /// Over a stream the app connected itself. `go_on` is asked while a read
    /// or write waits.
    pub fn new(stream: TcpStream, go_on: F) -> Result<Self, String> {
        #[cfg(target_os = "horizon")]
        stream.set_nonblocking(true).map_err(|e| e.to_string())?;
        #[cfg(not(target_os = "horizon"))]
        {
            stream.set_nonblocking(false).map_err(|e| e.to_string())?;
            stream
                .set_read_timeout(Some(ASK_EVERY))
                .map_err(|e| e.to_string())?;
            stream
                .set_write_timeout(Some(ASK_EVERY))
                .map_err(|e| e.to_string())?;
        }
        Ok(Self { stream, go_on })
    }
}

/// Connects to the launcher. `go_on` is asked while a read or write waits.
///
/// Not for the 3DS, where `std`'s connect with a timeout reports a failure
/// for a connection that would succeed.
pub fn connect<F: FnMut() -> bool>(at: Address, go_on: F) -> Result<PollLink<F>, String> {
    let to = SocketAddr::from(SocketAddrV4::new(Ipv4Addr::from(at.ip), at.port));
    let stream = TcpStream::connect_timeout(&to, CONNECT).map_err(|e| e.to_string())?;
    PollLink::new(stream, go_on)
}

impl<F: FnMut() -> bool> PollLink<F> {
    #[cfg(target_os = "horizon")]
    fn wait<T>(&mut self, mut op: impl FnMut(&mut TcpStream) -> io::Result<T>) -> io::Result<T> {
        let started = Instant::now();
        let mut asked = started;
        loop {
            match op(&mut self.stream) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if started.elapsed() > SILENCE {
                        return Err(io::ErrorKind::TimedOut.into());
                    }
                    if asked.elapsed() >= ASK_EVERY {
                        asked = Instant::now();
                        if !(self.go_on)() {
                            return Err(io::ErrorKind::ConnectionAborted.into());
                        }
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
                done => return done,
            }
        }
    }

    #[cfg(not(target_os = "horizon"))]
    fn wait<T>(&mut self, mut op: impl FnMut(&mut TcpStream) -> io::Result<T>) -> io::Result<T> {
        let started = Instant::now();
        loop {
            match op(&mut self.stream) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    if started.elapsed() > SILENCE {
                        return Err(io::ErrorKind::TimedOut.into());
                    }
                    if !(self.go_on)() {
                        return Err(io::ErrorKind::ConnectionAborted.into());
                    }
                }
                done => return done,
            }
        }
    }
}

impl<F: FnMut() -> bool> Link for PollLink<F> {
    type Error = io::Error;

    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.wait(|s| s.read(out))
    }

    fn write_all(&mut self, mut data: &[u8]) -> io::Result<()> {
        while !data.is_empty() {
            match self.wait(|s| s.write(data))? {
                0 => return Err(io::ErrorKind::WriteZero.into()),
                n => data = &data[n.min(data.len())..],
            }
        }
        Ok(())
    }
}

/// Broadcasts the discovery datagram to each of `to` and collects the
/// launchers that answer within `wait`.
pub fn discover(to: &[SocketAddrV4], wait: Duration) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    let Ok(udp) = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)) else {
        return found;
    };
    // A system that refuses broadcasting can still be given the address.
    let _ = udp.set_broadcast(true);
    if udp.set_nonblocking(true).is_err() {
        return found;
    }
    let mut ask = [0; DISCOVER_LEN];
    let Some(n) = encode_discover(&mut ask) else {
        return found;
    };
    let send = || {
        for address in to {
            let _ = udp.send_to(&ask[..n], *address);
        }
    };
    send();
    let started = Instant::now();
    let mut again = false;
    let mut reply = [0; 128];
    while started.elapsed() < wait && found.len() < 8 {
        // Datagrams get lost: ask twice.
        if !again && started.elapsed() > wait / 2 {
            again = true;
            send();
        }
        match udp.recv_from(&mut reply) {
            Ok((len, SocketAddr::V4(from))) => {
                let Some(info) = reply.get(..len).and_then(decode_announce) else {
                    continue;
                };
                let one = Found {
                    address: Address {
                        ip: from.ip().octets(),
                        port: info.port,
                    },
                    // The name is another host's text.
                    name: info.name.chars().filter(|c| !c.is_control()).collect(),
                };
                if one.address.port != 0 && !found.iter().any(|f| f.address == one.address) {
                    found.push(one);
                }
            }
            _ => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn poll_link_reads_and_cancels_via_timeout() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let client = TcpStream::connect(addr).unwrap();
        let (mut peer, _) = listener.accept().unwrap();

        let checks = Cell::new(0usize);
        let mut link = PollLink::new(client, || {
            let n = checks.get() + 1;
            checks.set(n);
            n < 3
        })
        .unwrap();

        peer.write_all(b"hi").unwrap();
        let mut buf = [0u8; 2];
        assert_eq!(link.read(&mut buf).unwrap(), 2);
        assert_eq!(&buf, b"hi");
        assert_eq!(checks.get(), 0);

        let err = link.read(&mut buf).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::ConnectionAborted);
        assert_eq!(checks.get(), 3);
    }
}
