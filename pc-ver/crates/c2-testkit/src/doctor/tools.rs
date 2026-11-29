//! Whether each tool is installed, and its version.

use std::path::{Path, PathBuf};

use crate::catalog::Tool;
use crate::config::Config;
use crate::host::Host;

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or_default().trim().to_string()
}

/// `program --version`, from `PATH` or the configured file.
fn version(
    host: &dyn Host,
    name: &str,
    configured: Option<PathBuf>,
    candidates: &[&str],
) -> Result<(PathBuf, String), String> {
    let path = configured
        .or_else(|| candidates.iter().find_map(|c| host.find(c)))
        .ok_or_else(|| format!("{name} is not installed"))?;
    let text = host
        .output(&path, &["--version"])
        .ok_or_else(|| format!("{name}: {} --version failed", path.display()))?;
    Ok((path, first_line(&text)))
}

/// The configured Python, or one on `PATH`, if it is 3.11 or later.
fn python(config: &Config, repo: &Path, host: &dyn Host) -> Result<(PathBuf, String), String> {
    let configured = config.pc.python.as_ref().map(|p| config.resolve(p, repo));
    let (path, text) = version(host, "Python", configured, &["python3", "python"])?;
    let mut numbers = text
        .trim_start_matches("Python ")
        .split('.')
        .map(|n| n.parse::<u32>().unwrap_or(0));
    let found = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
    if found < (3, 11) {
        return Err(format!("{text} is older than Python 3.11"));
    }
    Ok((path, text))
}

pub(super) fn python_path(
    config: &Config,
    repo: &Path,
    host: &dyn Host,
) -> Result<PathBuf, String> {
    python(config, repo, host).map(|v| v.0)
}

pub(super) fn missing_python(
    modules: &[String],
    config: &Config,
    repo: &Path,
    host: &dyn Host,
) -> Vec<String> {
    // A missing Python is reported as a tool.
    let Ok((path, _)) = python(config, repo, host) else {
        return Vec::new();
    };
    modules
        .iter()
        .filter(|m| {
            host.output(&path, &["-c", &format!("import {m}")])
                .is_none()
        })
        .map(|m| format!("Python has no module {m}"))
        .collect()
}

/// A folder an environment variable or a usual place names.
fn folder(
    host: &dyn Host,
    name: &str,
    variables: &[&str],
    usual: Option<&str>,
) -> Result<String, String> {
    variables
        .iter()
        .filter_map(|v| host.env(v).map(PathBuf::from))
        .chain(usual.map(PathBuf::from))
        .find(|p| host.is_dir(p))
        .map(|p| p.display().to_string())
        .ok_or_else(|| format!("{name} not found (set {})", variables.join(" or ")))
}

/// gamescope's version, without its log's colours and prefix.
fn gamescope(host: &dyn Host) -> Result<String, String> {
    if host.env("XDG_RUNTIME_DIR").is_none() {
        return Err("the headless session needs XDG_RUNTIME_DIR".into());
    }
    let path = host
        .find("gamescope")
        .ok_or("gamescope is not installed (or run with --visible)")?;
    let text = host
        .output(&path, &["--version"])
        .ok_or_else(|| format!("gamescope: {} --version failed", path.display()))?;
    let line = text
        .lines()
        .find_map(|l| l.find("gamescope version").map(|at| &l[at..]))
        .map_or_else(|| first_line(&text), str::to_string);
    Ok(line)
}

/// `unshare`, tried: some systems refuse an unprivileged namespace.
fn unshare(host: &dyn Host) -> Result<String, String> {
    let (path, version) = version(host, "unshare", None, &["unshare"])?;
    host.output(&path, &["-cn", "true"])
        .ok_or("unshare: this system refuses a private network namespace")?;
    Ok(version)
}

pub(super) fn check(
    tool: Tool,
    config: &Config,
    repo: &Path,
    host: &dyn Host,
) -> Result<String, String> {
    let on_path = |name: &str| version(host, name, None, &[name]).map(|v| v.1);
    match tool {
        Tool::Cargo => on_path("cargo"),
        Tool::Cc => on_path("cc"),
        Tool::Node => on_path("node"),
        Tool::Clang => on_path("clang"),
        Tool::LldLink => on_path("lld-link"),
        Tool::Adb => on_path("adb"),
        Tool::Wine => {
            let configured = config.pc.wine.as_ref().map(|p| config.resolve(p, repo));
            version(host, "wine", configured, &["wine"]).map(|v| v.1)
        }
        Tool::Python => python(config, repo, host).map(|v| v.1),
        Tool::Nightly => host
            .find("rustup")
            .and_then(|p| host.output(&p, &["toolchain", "list"]))
            .and_then(|t| t.lines().find(|l| l.starts_with("nightly")).map(first_line))
            .ok_or_else(|| "no Rust nightly toolchain".to_string()),
        Tool::Devkitpro => folder(
            host,
            "devkitARM",
            &["DEVKITARM"],
            Some("/opt/devkitpro/devkitARM"),
        ),
        Tool::WineHeaders => folder(
            host,
            "Wine's headers",
            &["WINE_INCLUDE"],
            Some("/usr/include/wine"),
        ),
        Tool::AndroidSdk => folder(
            host,
            "the Android SDK",
            &["ANDROID_HOME", "ANDROID_SDK_ROOT"],
            None,
        ),
        Tool::AndroidNdk => folder(host, "the Android NDK", &["ANDROID_NDK_HOME"], None),
        Tool::Gamescope => gamescope(host),
        Tool::Xrdb => host
            .find("xrdb")
            .and_then(|p| host.output(&p, &["-version"]))
            .map(|t| first_line(&t))
            .ok_or_else(|| "xrdb is not installed".to_string()),
        Tool::Unshare => unshare(host),
    }
}
