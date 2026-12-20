//! Update check and launcher self-update (PC). HTTPS only (`update/http.rs`). The latest GitHub release is
//! read in a background thread; a newer one is offered, and only after a Yes
//! is this platform's bundle downloaded, verified against the release's
//! `SHA256SUMS`, and its launcher binary swapped in. The request carries no
//! identifiers beyond the User-Agent. Recipes, saves, instances and games are
//! never touched. The Android app checks only on a tap; a Yes downloads the APK into its internal
//! storage, checks its package, version code and signer against the installed app (`apk_check.rs`)
//! and hands it to the system installer, which asks the player to confirm (`apk_install.rs`).

use std::io::Read;
#[cfg(any(not(target_os = "android"), test))]
use std::io::Seek;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use sha2::{Digest, Sha256};

const REPO: &str = "isaiahboland-dotcom/C2RS-Hunter-Engine";
const USER_AGENT: &str = "c2rs-launcher";
const CHECK_SECS: u64 = 5;
const DOWNLOAD_SECS: u64 = 900;
/// Largest download accepted.
const MAX_BYTES: u64 = 1 << 30;
const SUMS: &str = "SHA256SUMS";
/// Largest release JSON or `SHA256SUMS` accepted.
const MAX_TEXT: u64 = 8 << 20;

/// A release's download.
#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
}

/// The latest release.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub tag: String,
    pub page: String,
    pub assets: Vec<Asset>,
}

impl Release {
    /// The tag without a leading `v`.
    pub fn version(&self) -> &str {
        self.tag.trim_start_matches(['v', 'V'])
    }

    fn asset(&self, name: &str) -> Result<&Asset, String> {
        self.assets
            .iter()
            .find(|a| a.name == name)
            .ok_or_else(|| format!("the release has no {name}"))
    }
}

/// Where HTTP bodies come from; tests supply their own.
pub trait Fetch {
    /// A small body, at most `max` bytes.
    fn get(&self, url: &str, secs: u64, max: u64) -> Result<Vec<u8>, String>;
    /// Streams a body into the file `dest`, at most `max` bytes.
    fn download(&self, url: &str, secs: u64, max: u64, dest: &Path) -> Result<(), String>;
}

/// `1.10.0` or `v1.10` as numbers; None for anything else (pre-releases too).
pub fn parse_version(tag: &str) -> Option<Vec<u64>> {
    let t = tag.trim().trim_start_matches(['v', 'V']);
    let parts: Option<Vec<u64>> = t.split('.').map(|p| p.parse().ok()).collect();
    parts.filter(|p| !p.is_empty())
}

/// Whether `tag` is newer than `current`, compared numerically.
pub fn is_newer(tag: &str, current: &str) -> bool {
    let (Some(mut a), Some(mut b)) = (parse_version(tag), parse_version(current)) else {
        return false;
    };
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

/// The launcher's own version.
pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn parse_release(json: &[u8]) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let assets = v["assets"]
        .as_array()?
        .iter()
        .filter_map(|a| {
            Some(Asset {
                name: a["name"].as_str()?.to_string(),
                url: a["browser_download_url"].as_str()?.to_string(),
            })
        })
        .collect();
    Some(Release {
        tag: v["tag_name"].as_str()?.to_string(),
        page: v["html_url"].as_str()?.to_string(),
        assets,
    })
}

/// Whether the check may run by itself. The one gate: the Android app never
/// checks on its own, and has no such setting; there the check is a button
/// ([`check_now`]).
pub const fn auto_check_allowed() -> bool {
    cfg!(not(target_os = "android"))
}

/// The newer release, if the check is on and one exists. With the setting off
/// (the default) `fetch` is never called.
pub fn check(enabled: bool, fetch: &dyn Fetch, current: &str) -> Option<Release> {
    if !enabled || !auto_check_allowed() {
        return None;
    }
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let body = fetch.get(&url, CHECK_SECS, MAX_TEXT).ok()?;
    let release = parse_release(&body)?;
    is_newer(&release.tag, current).then_some(release)
}

/// One check the user asked for: the newer release, None when up to date.
pub fn check_now(fetch: &dyn Fetch, current: &str) -> Result<Option<Release>, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let body = fetch.get(&url, CHECK_SECS, MAX_TEXT)?;
    let release = parse_release(&body).ok_or("the release data was not understood")?;
    Ok(is_newer(&release.tag, current).then_some(release))
}

/// Runs [`check_now`] in a background thread.
pub fn spawn_check_now() -> Receiver<Result<Option<Release>, String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(check_now(&http::Https, current_version()));
    });
    rx
}

/// Runs [`check`] in a background thread; None when the setting is off or
/// the build never checks on its own.
pub fn spawn_check(enabled: bool) -> Option<Receiver<Option<Release>>> {
    if !enabled || !auto_check_allowed() {
        return None;
    }
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(check(true, &http::Https, current_version()));
    });
    Some(rx)
}

#[cfg(any(not(target_os = "android"), test))]
/// The bundle name on a release.
pub fn bundle_name(windows: bool) -> &'static str {
    if windows {
        "windows.zip"
    } else {
        "linux.tar"
    }
}

#[cfg(any(not(target_os = "android"), test))]
fn binary_name(windows: bool) -> &'static str {
    if windows {
        "c2-launcher.exe"
    } else {
        "c2-launcher"
    }
}

/// Refuses a bundle unless `got` (its SHA-256 in hex) is the one `sums` lists
/// for `name`.
fn check_hash(got: &str, sums: &str, name: &str) -> Result<(), String> {
    let want = sums
        .lines()
        .filter_map(|l| {
            let (hash, file) = l.split_once(char::is_whitespace)?;
            (file.trim().trim_start_matches('*') == name).then_some(hash)
        })
        .next()
        .ok_or_else(|| format!("{SUMS} has no entry for {name}"))?;
    if got.eq_ignore_ascii_case(want) {
        Ok(())
    } else {
        Err(format!("{name} does not match {SUMS}; not installed"))
    }
}

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
/// Refuses `data` unless its SHA-256 is the one `sums` lists for `name`.
pub fn verify_sha256(data: &[u8], sums: &str, name: &str) -> Result<(), String> {
    check_hash(&hex(&Sha256::digest(data)), sums, name)
}

/// As [`verify_sha256`], reading the file in chunks.
pub fn verify_file(path: &Path, sums: &str, name: &str) -> Result<(), String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    check_hash(&hex(&hasher.finalize()), sums, name)
}

#[cfg(any(not(target_os = "android"), test))]
/// The bytes of member `name` of a zip bundle.
fn zip_member<R: Read + Seek>(bundle: R, name: &str) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipArchive::new(bundle).map_err(|e| e.to_string())?;
    let file = zip.by_name(name).map_err(|e| format!("{name}: {e}"))?;
    let mut out = Vec::new();
    file.take(MAX_BYTES)
        .read_to_end(&mut out)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(any(not(target_os = "android"), test))]
/// The bytes of member `name` of a tar bundle, read as a stream (plain
/// headers; pax extension records are skipped).
fn tar_member<R: Read>(mut bundle: R, name: &str) -> Result<Vec<u8>, String> {
    let mut head = [0u8; 512];
    while bundle.read_exact(&mut head).is_ok() {
        if head.iter().all(|b| *b == 0) {
            break;
        }
        let field = |r: std::ops::Range<usize>| {
            let s = &head[r];
            let end = s.iter().position(|b| *b == 0).unwrap_or(s.len());
            String::from_utf8_lossy(&s[..end]).trim().to_string()
        };
        let size = u64::from_str_radix(&field(124..136), 8).map_err(|_| "bad tar header")?;
        let padded = size.div_ceil(512) * 512;
        if field(0..100) == name && !matches!(head[156], b'x' | b'g' | b'5') {
            if size > MAX_BYTES {
                return Err("the launcher in the bundle is too large".into());
            }
            let mut data = vec![0u8; size as usize];
            bundle.read_exact(&mut data).map_err(|_| "truncated tar")?;
            return Ok(data);
        }
        let skipped = std::io::copy(&mut (&mut bundle).take(padded), &mut std::io::sink())
            .map_err(|e| e.to_string())?;
        if skipped < padded {
            return Err("truncated tar".into());
        }
    }
    Err(format!("{name} is not in the bundle"))
}

#[cfg(any(not(target_os = "android"), test))]
/// Stages `new` beside `current`, then swaps it in. Windows renames the
/// running exe aside (`c2-launcher.old.exe`, removed on the next start);
/// elsewhere the rename over the old file is atomic. On a failure the old
/// launcher stays.
pub fn replace_binary(new: &[u8], current: &Path, rename_aside: bool) -> Result<(), String> {
    let staged = current.with_extension("new");
    let fail = |what: &str, e: std::io::Error| {
        let _ = std::fs::remove_file(&staged);
        format!("{what}: {e}")
    };
    std::fs::write(&staged, new).map_err(|e| fail("writing the new launcher", e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| fail("setting permissions", e))?;
    }
    if rename_aside {
        let old = old_copy(current);
        let _ = std::fs::remove_file(&old);
        std::fs::rename(current, &old).map_err(|e| fail("moving the old launcher aside", e))?;
        if let Err(e) = std::fs::rename(&staged, current) {
            let back = std::fs::rename(&old, current);
            let _ = std::fs::remove_file(&staged);
            return Err(format!(
                "installing the new launcher: {e}{}",
                if back.is_err() {
                    " (restoring the old one failed)"
                } else {
                    ""
                }
            ));
        }
        Ok(())
    } else {
        std::fs::rename(&staged, current).map_err(|e| fail("replacing the launcher", e))
    }
}

#[cfg(any(not(target_os = "android"), test))]
fn old_copy(current: &Path) -> PathBuf {
    current.with_extension("old.exe")
}

#[cfg(any(not(target_os = "android"), test))]
/// Deletes the previous launcher left aside by a Windows update.
pub fn remove_old_copy(current: &Path) {
    let _ = std::fs::remove_file(old_copy(current));
    let _ = std::fs::remove_file(current.with_extension("new"));
}

/// Downloads release asset `asset` to `dest` and checks it against the
/// release's `SHA256SUMS`; a mismatch removes it.
fn fetch_verified(
    fetch: &dyn Fetch,
    release: &Release,
    asset: &str,
    dest: &Path,
) -> Result<(), String> {
    let asset = release.asset(asset)?;
    let sums = fetch.get(&release.asset(SUMS)?.url, CHECK_SECS * 4, MAX_TEXT)?;
    let sums = String::from_utf8_lossy(&sums);
    let result = fetch
        .download(&asset.url, DOWNLOAD_SECS, MAX_BYTES, dest)
        .and_then(|()| verify_file(dest, &sums, &asset.name));
    if result.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    result
}

#[cfg(any(target_os = "android", test))]
/// The release's APK asset (`c2rs-<tag>-arm64.apk`).
pub fn apk_name(release: &Release) -> Result<&str, String> {
    release
        .assets
        .iter()
        .map(|a| a.name.as_str())
        .find(|n| {
            // A plain file name: it is joined to the download folder.
            n.starts_with("c2rs-")
                && n.ends_with(".apk")
                && !n.contains("..")
                && n.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
        .ok_or_else(|| "the release has no APK".to_string())
}

#[cfg(any(target_os = "android", test))]
/// Downloads the release's APK into `dir` (emptied first) after checking it
/// against `SHA256SUMS`; returns its path. Installing it is a separate step.
pub fn download_apk(fetch: &dyn Fetch, release: &Release, dir: &Path) -> Result<PathBuf, String> {
    let name = apk_name(release)?;
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(name);
    fetch_verified(fetch, release, name, &path)?;
    Ok(path)
}

#[cfg(any(not(target_os = "android"), test))]
/// Downloads and verifies this platform's bundle, extracts only the launcher
/// into `scratch` (the launcher's own data folder, emptied first) and swaps it
/// in for `current`.
pub fn install(
    fetch: &dyn Fetch,
    release: &Release,
    windows: bool,
    scratch: &Path,
    current: &Path,
) -> Result<(), String> {
    let name = binary_name(windows);
    let result = (|| {
        let _ = std::fs::remove_dir_all(scratch);
        std::fs::create_dir_all(scratch).map_err(|e| e.to_string())?;
        let bundle = scratch.join("bundle");
        fetch_verified(fetch, release, bundle_name(windows), &bundle)?;
        let file = std::fs::File::open(&bundle).map_err(|e| e.to_string())?;
        let binary = if windows {
            zip_member(file, name)?
        } else {
            tar_member(std::io::BufReader::new(file), name)?
        };
        if binary.is_empty() {
            return Err("the bundle's launcher is empty".into());
        }
        // Kept in the scratch folder first so a short write never reaches the launcher.
        let tmp = scratch.join(name);
        std::fs::write(&tmp, &binary).map_err(|e| e.to_string())?;
        let data = std::fs::read(&tmp).map_err(|e| e.to_string())?;
        replace_binary(&data, current, windows)
    })();
    let _ = std::fs::remove_dir_all(scratch);
    result
}

#[cfg(any(target_os = "android", test))]
pub mod apk_check;
#[cfg(target_os = "android")]
pub mod apk_install;
mod http;
pub use http::Https;

#[cfg(test)]
mod tests;
