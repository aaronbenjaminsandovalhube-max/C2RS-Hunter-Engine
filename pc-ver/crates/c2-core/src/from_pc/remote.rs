//! The conversation with the launcher: what it offers, copied out of the
//! client's buffer, and what its refusals mean to the player.

use alloc::{format, string::String, vec::Vec};

use c2_formats::net::lan::{
    Client, ClientError, ClientId, ErrorCode, Key, Link, PackageId, PackageKind,
};
use c2_formats::net::PackIdentity;

use super::Kind;

/// More than any launcher offers one kind of device.
const MAX_BUILDS: usize = 100;
/// The launcher's own limit.
pub(crate) const MAX_FILES: usize = 20_000;

/// What a paired device shows on each connection.
#[derive(Clone, Copy)]
pub(crate) struct Credentials {
    pub client: ClientId,
    pub key: Key,
}

/// A build the launcher offers.
#[derive(Debug, Clone)]
pub(crate) struct Build {
    pub id: PackageId,
    pub kind: PackageKind,
    pub files: u32,
    pub bytes: u64,
    pub identity: Option<PackIdentity>,
    pub folder: String,
    pub title: String,
    pub areas: String,
    pub target: String,
    /// A console app's version.
    pub version: String,
}

#[derive(Debug, Clone)]
pub(crate) struct RemoteFile {
    pub path: String,
    pub size: u64,
    pub sha256: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fail {
    /// The player stopped it.
    Cancelled,
    /// No connection, or it dropped.
    Lost,
    Refused {
        code: ErrorCode,
        attempts_left: u8,
    },
    Space {
        need: u64,
        free: u64,
    },
    /// The PC did not prove it is the one this device paired with.
    Unproven,
    /// The card failed.
    Card(String),
    /// What the PC sent cannot be used.
    Unusable(String),
}

/// Megabytes, as the launcher shows them.
pub(crate) fn mb(bytes: u64) -> String {
    format!("{} MB", bytes.saturating_add(500_000) / 1_000_000)
}

impl Fail {
    pub fn card(e: String) -> Self {
        Self::Card(e)
    }

    /// What to tell the player.
    pub fn text(&self) -> String {
        match self {
            Self::Cancelled => "Stopped.".into(),
            Self::Lost => "No connection to the PC. Check that sharing is still on.".into(),
            Self::Refused { code, .. } => match code {
                ErrorCode::Version => {
                    "This app and the PC launcher don't match. Update both.".into()
                }
                ErrorCode::Unauthorized => "The PC no longer knows this device. Pair again.".into(),
                ErrorCode::Banned => {
                    "This device is blocked after 5 wrong codes. Unblock it on the PC.".into()
                }
                ErrorCode::PairingClosed => {
                    "The PC is not showing a code. On the PC, press \"Pair a console\".".into()
                }
                ErrorCode::WrongCode => "Wrong code.".into(),
                ErrorCode::NotFound | ErrorCode::Changed => {
                    "The build changed on the PC. Choose it again.".into()
                }
                ErrorCode::Failed => "The PC could not read the file.".into(),
                ErrorCode::Malformed | ErrorCode::Other(_) => "The PC refused the request.".into(),
            },
            Self::Space { need, free } => format!(
                "Not enough free space: {} needed, {} free.",
                mb(*need),
                mb(*free)
            ),
            Self::Unproven => "This PC could not prove it is the one you paired with.".into(),
            Self::Card(e) => format!("Card error: {e}"),
            Self::Unusable(e) => format!("Cannot use what the PC sent: {e}"),
        }
    }
}

impl<E> From<ClientError<E>> for Fail {
    fn from(e: ClientError<E>) -> Self {
        match e {
            ClientError::Link(_) | ClientError::Closed => Self::Lost,
            ClientError::Protocol => Self::Unusable("an unreadable reply".into()),
            ClientError::Refused {
                code,
                attempts_left,
            } => Self::Refused {
                code,
                attempts_left,
            },
            ClientError::HashMismatch => Self::Unusable("a damaged file".into()),
            ClientError::Unproven => Self::Unproven,
        }
    }
}

/// The builds the launcher offers that `wanted` picks.
pub(crate) fn builds<L: Link>(
    client: &mut Client<L>,
    wanted: &dyn Fn(&Build) -> bool,
) -> Result<Vec<Build>, Fail> {
    let mut out = Vec::new();
    let mut next = Some(0);
    while let Some(start) = next {
        let page = client.packages(start)?;
        out.extend(
            page.iter()
                .map(|p| Build {
                    id: p.id,
                    kind: p.kind,
                    files: p.files,
                    bytes: p.bytes,
                    identity: p.identity,
                    folder: p.folder.into(),
                    title: p.title.into(),
                    areas: p.areas.into(),
                    target: p.target.into(),
                    version: p.version.into(),
                })
                .filter(|b| wanted(b)),
        );
        next = page.next_start();
        if out.len() >= MAX_BUILDS {
            out.truncate(MAX_BUILDS);
            break;
        }
    }
    Ok(out)
}

/// A build's files, in the launcher's order (a file's place is its number).
/// `limit`: more than this is not a build this device takes.
pub(crate) fn files<L: Link>(
    client: &mut Client<L>,
    build: &Build,
    limit: usize,
    go_on: &mut dyn FnMut(usize) -> bool,
) -> Result<Vec<RemoteFile>, Fail> {
    let too_many = || Fail::Unusable("too many files".into());
    if build.files as usize > limit {
        return Err(too_many());
    }
    let mut out = Vec::new();
    let mut next = Some(0);
    while let Some(start) = next {
        if !go_on(out.len()) {
            return Err(Fail::Cancelled);
        }
        let page = client.files(build.id, start)?;
        if out.len() + page.len() > limit || page.total != build.files {
            return Err(too_many());
        }
        out.extend(page.iter().map(|f| RemoteFile {
            path: f.path.into(),
            size: f.size,
            sha256: f.sha256,
        }));
        next = page.next_start();
    }
    if out.len() != build.files as usize {
        return Err(Fail::Unusable("the file list is incomplete".into()));
    }
    Ok(out)
}

/// The size of the file at a path, 0 if there is none.
pub(crate) fn file_len(kind: Kind) -> u64 {
    match kind {
        Kind::File(n) => n,
        _ => 0,
    }
}
