//! The console apps the launcher puts in installs, and which version each one
//! is, so a console can be updated over the network (`docs/LAN.md`).
//!
//! The apps are built separately and are not part of the desktop bundle, so a
//! newer launcher does not bring newer apps with it. The launcher reads the
//! version stamp in the app a build uses, writes it beside what it built, and
//! says when the apps in the tools folder are not its own version.

use std::io::Read;
use std::path::{Path, PathBuf};

use c2_formats::net::app::{find_stamp, parse_version, AppForm, APP_VERSION, MAX_VERSION};

use crate::jobs::Step;

/// More than any console app, unpacked.
const MAX_APP: u64 = 64 << 20;
/// A `.rpx` section stored compressed.
const SHF_RPL_ZLIB: u32 = 0x0800_0000;

/// The version in a console app (`.3dsx`, `.elf` or `.rpx`) for `platform`.
pub fn version_of(app: &Path, platform: &str) -> Option<String> {
    let meta = std::fs::metadata(app).ok()?;
    if !meta.is_file() || meta.len() > MAX_APP {
        return None;
    }
    let data = std::fs::read(app).ok()?;
    find_stamp(&data, platform)
        .map(str::to_owned)
        .or_else(|| packed_version(&data, platform))
}

/// A `.rpx` is a big-endian ELF with most sections compressed.
fn packed_version(data: &[u8], platform: &str) -> Option<String> {
    if data.get(..6)? != b"\x7fELF\x01\x02" {
        return None;
    }
    let word = |at: usize| Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?));
    let half = |at: usize| Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?));
    let table = word(0x20)? as usize;
    let (size, count) = (usize::from(half(0x2e)?), usize::from(half(0x30)?));
    let mut unpacked = 0;
    for i in 0..count {
        let header = table.checked_add(i.checked_mul(size)?)?;
        let flags = word(header.checked_add(8)?)?;
        if flags & SHF_RPL_ZLIB == 0 {
            continue;
        }
        let at = word(header + 0x10)? as usize;
        let len = word(header + 0x14)? as usize;
        // Four bytes of unpacked size, then a zlib stream.
        let packed = data.get(at.checked_add(4)?..at.checked_add(len)?)?;
        let mut section = Vec::new();
        flate2::read::ZlibDecoder::new(packed)
            .take(MAX_APP - unpacked)
            .read_to_end(&mut section)
            .ok()?;
        unpacked += section.len() as u64;
        if let Some(version) = find_stamp(&section, platform) {
            return Some(version.into());
        }
    }
    None
}

/// `makerom`'s arguments giving a `.cia` built from `elf` the app's version,
/// which installers such as FBI show; none for an app without one. A title
/// version holds at most 63.63.15, so a larger part is capped.
pub fn title_version_args(elf: &Path) -> Vec<String> {
    let version = version_of(elf, AppForm::Cia.platform());
    let Some((major, minor, patch)) = version.as_deref().and_then(parse_version) else {
        return Vec::new();
    };
    [
        ("-major", major.min(63)),
        ("-minor", minor.min(63)),
        ("-micro", patch.min(15)),
    ]
    .into_iter()
    .flat_map(|(flag, n)| [flag.to_owned(), n.to_string()])
    .collect()
}

/// Where a built app's version is written: beside it.
fn record_file(built: &Path) -> PathBuf {
    let mut name = built.as_os_str().to_owned();
    name.push(".version");
    name.into()
}

/// After a build made `built` out of the app `source`: writes its version
/// beside it. A `.wuhb` or `.cia` holds the app compressed, so it cannot be
/// read back from the result.
pub fn record_step(source: PathBuf, built: PathBuf, form: AppForm) -> Step {
    Step::Task(Box::new(move |job| {
        let record = record_file(&built);
        match version_of(&source, form.platform()) {
            Some(version) => {
                let size = std::fs::metadata(&built)
                    .map_err(|e| format!("{}: {e}", built.display()))?
                    .len();
                std::fs::write(&record, format!("app = {version}\nsize = {size}\n"))
                    .map_err(|e| format!("{}: {e}", record.display()))?;
                job.log(format!("Console app version {version}"));
            }
            None => {
                let _ = std::fs::remove_file(&record);
                job.log(format!(
                    "{} has no version: this install cannot be updated over the network",
                    source.display()
                ));
            }
        }
        Ok(())
    }))
}

/// The version a build wrote for `built`, if `built` is still that file.
pub fn recorded(built: &Path) -> Option<String> {
    let record = record_file(built);
    let meta = std::fs::symlink_metadata(&record).ok()?;
    if !meta.is_file() || meta.len() > 256 {
        return None;
    }
    let text = std::fs::read_to_string(record).ok()?;
    let value = |key: &str| {
        text.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == key).then(|| v.trim())
        })
    };
    let size: u64 = value("size")?.parse().ok()?;
    let version = value("app").filter(|v| v.len() <= MAX_VERSION)?;
    parse_version(version)?;
    (std::fs::symlink_metadata(built).ok()?.len() == size).then(|| version.into())
}

/// A console app in the tools folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolApp {
    pub file: &'static str,
    pub platform: &'static str,
    /// `None`: it has no version stamp.
    pub version: Option<String>,
}

/// The console apps builds are made with, among those present.
pub fn tool_apps(find: impl Fn(&str) -> Option<PathBuf>) -> Vec<ToolApp> {
    [
        ("c2-3ds.3dsx", "3ds"),
        ("c2-3ds.elf", "3ds"),
        (crate::wiiu::APP, "wiiu"),
    ]
    .into_iter()
    .filter_map(|(file, platform)| {
        let path = find(file)?;
        Some(ToolApp {
            file,
            platform,
            version: version_of(&path, platform),
        })
    })
    .collect()
}

fn name(platform: &str) -> &'static str {
    if platform == "wiiu" {
        "Wii U"
    } else {
        "3DS"
    }
}

/// What to tell the user about the console apps: the tools folder's against
/// this launcher, and installs built with an older one than the tools folder
/// now has. `installs` is `(platform, install name, version)`.
pub fn advice(tools: &[ToolApp], installs: &[(&str, &str, &str)]) -> Vec<String> {
    let mine = parse_version(APP_VERSION);
    let mut out = Vec::new();
    for app in tools {
        let what = format!("The {} app {}", name(app.platform), app.file);
        match &app.version {
            None => out.push(format!(
                "{what} has no version: it is too old for updating consoles over the network. \
                 Replace it with the {APP_VERSION} app and build your installs again."
            )),
            Some(v) if parse_version(v) < mine => out.push(format!(
                "{what} is version {v}, older than this launcher ({APP_VERSION}). A new launcher \
                 does not bring new console apps: put the {APP_VERSION} app in the tools folder \
                 and build your installs again."
            )),
            Some(v) if parse_version(v) > mine => out.push(format!(
                "{what} is version {v}, newer than this launcher ({APP_VERSION}). Update the \
                 launcher."
            )),
            Some(_) => {}
        }
    }
    for (platform, install, version) in installs {
        let newest = tools
            .iter()
            .filter(|a| a.platform == *platform)
            .filter_map(|a| a.version.as_deref())
            .filter_map(|v| Some((parse_version(v)?, v)))
            .max();
        if let Some((newest, text)) = newest {
            if parse_version(version) < Some(newest) {
                out.push(format!(
                    "{install} was built with the {} app {version}: build it again to send {text}.",
                    name(platform)
                ));
            }
        }
    }
    out.dedup();
    out
}

#[cfg(test)]
mod tests;
