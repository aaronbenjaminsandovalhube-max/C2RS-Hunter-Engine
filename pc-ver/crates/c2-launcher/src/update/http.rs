//! The update check's HTTPS client (ureq with rustls): https URLs only,
//! redirects followed by hand and refused when they leave https, bounded
//! timeouts and body sizes. No cookies, credentials or identifiers are sent
//! beyond the User-Agent.

use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use super::{Fetch, USER_AGENT};

const MAX_HOPS: usize = 5;
const CONNECT_SECS: u64 = 5;

/// The real network.
pub struct Https;

/// Refuses anything but an `https://` URL.
pub(super) fn require_https(url: &str) -> Result<(), String> {
    match url.get(..8) {
        Some(p) if p.eq_ignore_ascii_case("https://") => Ok(()),
        _ => Err(format!("refusing a non-https URL: {url}")),
    }
}

/// Where a response leads: None when it is final (2xx), the next URL for a
/// redirect (which must be https), an error otherwise.
pub(super) fn next_hop(status: u16, location: Option<&str>) -> Result<Option<String>, String> {
    match status {
        200..=299 => Ok(None),
        301 | 302 | 303 | 307 | 308 => {
            let to = location.ok_or("a redirect without a location")?;
            require_https(to)?;
            Ok(Some(to.to_string()))
        }
        s => Err(format!("download failed (HTTP {s})")),
    }
}

/// Copies `from` to `to`; refuses a stream longer than `max` bytes.
pub(super) fn copy_capped(
    from: &mut dyn Read,
    to: &mut dyn Write,
    max: u64,
) -> Result<u64, String> {
    let n = std::io::copy(&mut from.take(max + 1), to).map_err(|e| e.to_string())?;
    if n > max {
        return Err(format!("the download is larger than {max} bytes"));
    }
    Ok(n)
}

fn open(url: &str, secs: u64) -> Result<Box<dyn Read + Send + Sync>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(CONNECT_SECS)))
        .timeout_global(Some(Duration::from_secs(secs)))
        .user_agent(USER_AGENT)
        .build()
        .into();
    let mut url = url.to_string();
    for _ in 0..=MAX_HOPS {
        require_https(&url)?;
        let resp = agent.get(&url).call().map_err(|e| e.to_string())?;
        let location = resp
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        match next_hop(resp.status().as_u16(), location.as_deref())? {
            None => return Ok(Box::new(resp.into_body().into_reader())),
            Some(next) => url = next,
        }
    }
    Err("too many redirects".into())
}

impl Fetch for Https {
    fn get(&self, url: &str, secs: u64, max: u64) -> Result<Vec<u8>, String> {
        let mut body = open(url, secs)?;
        let mut out = Vec::new();
        copy_capped(&mut body, &mut out, max)?;
        Ok(out)
    }

    fn download(&self, url: &str, secs: u64, max: u64, dest: &Path) -> Result<(), String> {
        let mut body = open(url, secs)?;
        let mut file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
        copy_capped(&mut body, &mut file, max)?;
        file.flush().map_err(|e| e.to_string())
    }
}
