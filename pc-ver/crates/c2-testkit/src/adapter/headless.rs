//! The isolated session the original engine runs in (RT-D7;
//! docs/REGRESSION.md, "Isolated headless session"): a headless gamescope
//! compositor with its own X display, a private home and runtime folder and
//! no network. It opens no window, sends no input to this desktop and never
//! reads its screen.

use std::path::{Path, PathBuf};

use super::{Context, Step};
use crate::run::process::{End, Spec};

/// The text settings a desktop session gives X programs. Without them Wine
/// draws GDI text unsmoothed and captures differ from desktop ones.
pub const XRESOURCES: &str = "\
Xft.antialias:\t1
Xft.dpi:\t96
Xft.hinting:\t1
Xft.hintstyle:\thintslight
Xft.rgba:\trgb
";

/// The file [`XRESOURCES`] is written to, in the test's work folder.
pub const XRESOURCES_FILE: &str = "xresources";

/// Variables that lead to the host's desktop.
const HOST_DESKTOP: [&str; 5] = [
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "GAMESCOPE_WAYLAND_DISPLAY",
    "XAUTHORITY",
    "DBUS_SESSION_BUS_ADDRESS",
];

/// Merges the text settings (before the network goes, which `xrdb` needs),
/// runs the program without a network and writes down how it ended:
/// gamescope's own exit status does not say.
const SCRIPT: &str = r#"status=$1 resources=$2; shift 2
xrdb -nocpp -merge "$resources" || exit 125
unshare -cn "$@"
echo $? > "$status""#;

#[derive(Debug, Clone)]
pub struct Headless {
    /// The home folder of the session's tests. One for the session, because a
    /// Wine prefix shared between tests links into it.
    pub home: PathBuf,
    /// A runtime folder of the test's own, which also hides the host's
    /// display, audio and input sockets. Short: socket paths are limited.
    pub runtime: PathBuf,
}

/// Puts `step` inside the session; its real ending goes to `status`.
pub(super) fn wrap(step: &mut Step, headless: &Headless, context: &Context, status: PathBuf) {
    let text = |p: &Path| p.to_string_lossy().into_owned();
    let inner = std::mem::take(&mut step.spec);
    let mut args: Vec<String> = [
        "--backend",
        "headless",
        "-W",
        "800",
        "-H",
        "600",
        "--",
        "sh",
        "-c",
    ]
    .map(String::from)
    .to_vec();
    args.extend([
        SCRIPT.to_string(),
        "sh".to_string(),
        text(&status),
        text(&context.work.join(XRESOURCES_FILE)),
        text(&inner.program),
    ]);
    args.extend(inner.args);
    let mut env = inner.env;
    for (name, folder) in [
        ("HOME", ""),
        ("XDG_CONFIG_HOME", ".config"),
        ("XDG_DATA_HOME", ".local/share"),
        ("XDG_CACHE_HOME", ".cache"),
    ] {
        env.insert(name.to_string(), text(&headless.home.join(folder)));
    }
    env.insert("XDG_RUNTIME_DIR".into(), text(&headless.runtime));
    // Python's own packages stay where they are installed.
    if let Some(base) = &context.python_user_base {
        env.entry("PYTHONUSERBASE".into())
            .or_insert_with(|| text(base));
    }
    let mut unset = inner.unset;
    unset.extend(HOST_DESKTOP.map(String::from));
    step.spec = Spec {
        program: "gamescope".into(),
        args,
        dir: inner.dir,
        env,
        unset,
    };
    step.status = Some(status);
}

/// How the program inside the session ended, from what the script wrote.
pub fn inner_end(session: End, status: &Path) -> End {
    if matches!(session, End::TimedOut | End::Cancelled | End::NotStarted(_)) {
        return session;
    }
    let code = std::fs::read_to_string(status)
        .ok()
        .and_then(|s| s.trim().parse::<i32>().ok());
    match code {
        // A shell reports a signal as 128 more than its number.
        Some(c) if (129..192).contains(&c) => End::Signalled(c - 128),
        Some(c) => End::Exited(c),
        None => End::NotStarted(format!(
            "the headless session ended without the program's status ({session:?}): see the log"
        )),
    }
}
