//! Updating the app that is running: confirm, download, put it in place, or
//! say where the new one is if the console will not.

use alloc::{format, string::String, vec::Vec};

use c2_formats::net::app::{parse_version, AppForm};
use c2_formats::net::lan::Token;

use super::super::pairing::Address;
use super::super::remote::{mb, Build};
use super::super::target::Target;
use super::super::update::{self, RunningApp};
use super::super::view::View;
use super::super::{Kind, Platform};
use super::{ask, stopped, transfer, BACK};

const UPDATE: &str = "Update";

/// The app's line in the list of what the PC has.
pub(super) fn label(app: &RunningApp, build: &Build) -> String {
    let (mine, theirs) = (parse_version(&app.version), parse_version(&build.version));
    let what = if theirs > mine {
        "Update this app to"
    } else if theirs == mine {
        "Install this app again:"
    } else {
        "Go back to the older app"
    };
    format!("{what} {} ({})", build.version, mb(build.bytes))
}

/// `true`: the app was replaced and has to be closed.
pub(super) fn update<P: Platform>(
    p: &mut P,
    app: &RunningApp,
    token: Token,
    at: Address,
    build: &Build,
) -> bool {
    let mut lines = alloc::vec![
        format!("This app: {}", app.version),
        format!("On the PC: {} ({})", build.version, mb(build.bytes)),
    ];
    if parse_version(&build.version) < parse_version(&app.version) {
        lines.push("The PC's app is older than this one.".into());
    }
    lines.push("Only update from your own PC.".into());
    lines.push("Games, packs and saves are not touched.".into());
    if ask(p, "App update", &lines, &[UPDATE, BACK]).as_deref() != Some(UPDATE) {
        return false;
    }
    if !app.found(p.card()) {
        let lines = [format!("This app's file is not at {}.", app.path())];
        ask(p, "Not updated", &lines, &[BACK]);
        return false;
    }
    let target = Target::App(app.clone());
    loop {
        match transfer::install(p, &target, token, at, build, 1) {
            Ok(_) => break,
            Err(e) => {
                if !stopped(p, &e) {
                    return false;
                }
            }
        }
    }
    let view = View::new("App update")
        .line("Installing the new app...")
        .line("Do not turn the console off.");
    p.working(&view);
    let done = match app.form {
        AppForm::Cia => {
            let staged = app.staged();
            p.install_title(&staged).inspect(|()| {
                // The system has its own copy now.
                let _ = p.card().remove(&staged);
            })
        }
        _ => update::swap(p.card(), app, &build.version),
    };
    match done {
        Ok(()) => {
            let lines = [
                format!("Version {} is installed.", build.version),
                "Start the app again to use it.".into(),
            ];
            ask(p, "Updated", &lines, &["Close"]);
            true
        }
        Err(why) => {
            let lines = by_hand(p, app, why);
            ask(p, "Not replaced", &lines, &[BACK]);
            false
        }
    }
}

/// What to tell the player when the console would not take the new app.
fn by_hand<P: Platform>(p: &mut P, app: &RunningApp, why: String) -> Vec<String> {
    let mut lines = alloc::vec![format!("The console did not take the new app: {why}")];
    if app.form == AppForm::Cia {
        lines.push("The app you have is unchanged.".into());
        lines.push(format!("To finish, install {} with FBI.", app.staged()));
        return lines;
    }
    if matches!(p.card().kind(&app.path()), Ok(Kind::File(_))) {
        lines.push("The app you have is unchanged.".into());
    } else {
        lines.push(format!("Your app is now {}.", app.previous_path()));
    }
    lines.push(format!("The new one is {}.", app.staged()));
    lines.push(format!(
        "To finish, put the SD card in a PC and copy it over {}.",
        app.path()
    ));
    lines
}
