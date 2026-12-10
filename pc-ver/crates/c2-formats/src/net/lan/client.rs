//! A device's side of a connection. It uses only the buffers it is given
//! (one of [`MAX_REPLY`] bytes for messages, and the caller's for file
//! data), so a download costs the same memory whatever the file's size.

use super::wire::{parse_header, FileList, PackageList, Reply, Request, ServerInfo};
use super::{ClientId, ErrorCode, PackageId, Token, CODE_LEN, HEADER_LEN, MAX_REPLY, VERSION};
use sha2::{Digest, Sha256};

/// A connected TCP stream, as each platform has it. Set a read and write
/// timeout on the socket (30 s is plenty): this code has no clock.
pub trait Link {
    type Error;
    /// Reads some bytes; 0 means the connection closed.
    fn read(&mut self, out: &mut [u8]) -> Result<usize, Self::Error>;
    fn write_all(&mut self, data: &[u8]) -> Result<(), Self::Error>;
}

/// [`Link`] over anything `std` can read and write, such as a `TcpStream`.
#[cfg(feature = "std")]
pub struct StdLink<T>(pub T);

#[cfg(feature = "std")]
impl<T: std::io::Read + std::io::Write> Link for StdLink<T> {
    type Error = std::io::Error;

    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        loop {
            match self.0.read(out) {
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                done => return done,
            }
        }
    }

    fn write_all(&mut self, data: &[u8]) -> std::io::Result<()> {
        self.0.write_all(data)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientError<E> {
    /// The socket failed or timed out.
    Link(E),
    /// The connection closed early. Reconnect; a download can resume.
    Closed,
    /// The other end sent something this protocol does not allow.
    Protocol,
    /// The launcher said no.
    Refused { code: ErrorCode, attempts_left: u8 },
    /// The downloaded file is not the one listed: delete it and start over.
    HashMismatch,
}

/// The running check of a file being received: its length and SHA-256.
///
/// To resume a download, make a new one and [`update`](Self::update) it with
/// the part already on the card; [`Client::download`] asks for the rest.
#[derive(Clone, Default)]
pub struct FileCheck {
    hash: Sha256,
    len: u64,
}

impl FileCheck {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(&mut self, data: &[u8]) {
        self.hash.update(data);
        self.len += data.len() as u64;
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The SHA-256 of what was fed in.
    pub fn digest(self) -> [u8; 32] {
        self.hash.finalize().into()
    }

    /// Whether what was fed in is exactly the listed file.
    pub fn matches(self, size: u64, sha256: &[u8; 32]) -> bool {
        self.len == size && self.digest() == *sha256
    }
}

/// One connection to the launcher. After any error but
/// [`ClientError::Refused`], drop it and connect again.
pub struct Client<'b, L: Link> {
    link: L,
    buf: &'b mut [u8; MAX_REPLY],
    /// File bytes the launcher is still sending.
    unread: u64,
}

impl<'b, L: Link> Client<'b, L> {
    pub fn new(link: L, buf: &'b mut [u8; MAX_REPLY]) -> Self {
        Self {
            link,
            buf,
            unread: 0,
        }
    }

    pub fn hello(&mut self) -> Result<ServerInfo<'_>, ClientError<L::Error>> {
        match self.ask(&Request::Hello)? {
            Reply::Server(info) => Ok(info),
            _ => Err(ClientError::Protocol),
        }
    }

    /// Pairs with the code the launcher is showing. Keep the token; it works
    /// until the launcher forgets this device.
    pub fn pair(
        &mut self,
        client: ClientId,
        name: &str,
        code: [u8; CODE_LEN],
    ) -> Result<Token, ClientError<L::Error>> {
        match self.ask(&Request::Pair { client, code, name })? {
            Reply::Paired(token) => Ok(token),
            _ => Err(ClientError::Protocol),
        }
    }

    /// The builds the launcher offers, from number `start` (follow
    /// [`next_start`](super::wire::Page::next_start)).
    pub fn packages(
        &mut self,
        token: &Token,
        start: u32,
    ) -> Result<PackageList<'_>, ClientError<L::Error>> {
        let request = Request::List {
            token: *token,
            start,
        };
        match self.ask(&request)? {
            Reply::Packages(list) if list.start == start => Ok(list),
            _ => Err(ClientError::Protocol),
        }
    }

    /// A build's files, from number `start`. The first time, the launcher
    /// hashes them before it answers, so allow a minute.
    pub fn files(
        &mut self,
        token: &Token,
        package: PackageId,
        start: u32,
    ) -> Result<FileList<'_>, ClientError<L::Error>> {
        let request = Request::Files {
            token: *token,
            package,
            start,
        };
        match self.ask(&request)? {
            Reply::Files(list) if list.start == start => Ok(list),
            _ => Err(ClientError::Protocol),
        }
    }

    /// Starts receiving file number `file` of `package`, listed with `size`
    /// and `sha256`, from where `have` ends.
    ///
    /// Write each piece [`Download::read`] returns to a temporary file, and
    /// rename it into place only after [`Download::finish`] succeeds.
    pub fn download(
        &mut self,
        token: &Token,
        package: PackageId,
        file: u32,
        size: u64,
        sha256: [u8; 32],
        have: FileCheck,
    ) -> Result<Download<'_, 'b, L>, ClientError<L::Error>> {
        let offset = have.len();
        if offset > size {
            return Err(ClientError::HashMismatch);
        }
        let request = Request::Get {
            token: *token,
            package,
            file,
            offset,
            sha256,
        };
        match self.ask(&request)? {
            Reply::Data {
                offset: from,
                length,
            } if from == offset && length == size - offset => {
                self.unread = length;
                Ok(Download {
                    client: self,
                    check: have,
                    size,
                    sha256,
                })
            }
            _ => Err(ClientError::Protocol),
        }
    }

    fn ask(&mut self, request: &Request) -> Result<Reply<'_>, ClientError<L::Error>> {
        // A download that was dropped part way left its bytes in the stream.
        if self.unread > 0 {
            return Err(ClientError::Closed);
        }
        let n = request
            .encode(&mut self.buf[..])
            .ok_or(ClientError::Protocol)?;
        self.link
            .write_all(&self.buf[..n])
            .map_err(ClientError::Link)?;
        let mut head = [0; HEADER_LEN];
        read_exact(&mut self.link, &mut head)?;
        let (version, kind, len) = parse_header(&head).ok_or(ClientError::Protocol)?;
        if version != VERSION {
            return Err(ClientError::Refused {
                code: ErrorCode::Version,
                attempts_left: 0,
            });
        }
        let body = self.buf.get_mut(..len).ok_or(ClientError::Protocol)?;
        read_exact(&mut self.link, body)?;
        match Reply::decode(kind, &self.buf[..len]).ok_or(ClientError::Protocol)? {
            Reply::Error {
                code,
                attempts_left,
            } => Err(ClientError::Refused {
                code,
                attempts_left,
            }),
            reply => Ok(reply),
        }
    }
}

fn read_exact<L: Link>(link: &mut L, out: &mut [u8]) -> Result<(), ClientError<L::Error>> {
    let mut at = 0;
    while at < out.len() {
        match link.read(&mut out[at..]).map_err(ClientError::Link)? {
            0 => return Err(ClientError::Closed),
            // A link that claims more than it was given is not trusted.
            n if n > out.len() - at => return Err(ClientError::Protocol),
            n => at += n,
        }
    }
    Ok(())
}

/// A file arriving.
pub struct Download<'c, 'b, L: Link> {
    client: &'c mut Client<'b, L>,
    check: FileCheck,
    size: u64,
    sha256: [u8; 32],
}

impl<L: Link> Download<'_, '_, L> {
    /// How much of the file there is, counting a resumed part: for progress.
    pub fn received(&self) -> u64 {
        self.check.len()
    }

    /// The next bytes into `out` (32 KiB or so is a good size): how many,
    /// and 0 once the file is complete.
    pub fn read(&mut self, out: &mut [u8]) -> Result<usize, ClientError<L::Error>> {
        let want = usize::try_from(self.client.unread)
            .unwrap_or(usize::MAX)
            .min(out.len());
        if want == 0 {
            return Ok(0);
        }
        let n = self
            .client
            .link
            .read(&mut out[..want])
            .map_err(ClientError::Link)?;
        if n == 0 {
            return Err(ClientError::Closed);
        }
        let piece = out.get(..n.min(want)).ok_or(ClientError::Protocol)?;
        self.check.update(piece);
        self.client.unread -= piece.len() as u64;
        Ok(piece.len())
    }

    /// Checks the whole file. Call it after [`read`](Self::read) returned 0.
    pub fn finish(self) -> Result<(), ClientError<L::Error>> {
        if self.client.unread > 0 {
            return Err(ClientError::Closed);
        }
        if self.check.matches(self.size, &self.sha256) {
            Ok(())
        } else {
            Err(ClientError::HashMismatch)
        }
    }
}
