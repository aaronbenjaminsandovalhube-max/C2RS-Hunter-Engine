//! The Android app's side of starting a game. The launcher and the game are
//! two activities of one app, each in a process of its own (a winit event
//! loop runs once per process), so the launcher cannot call the game: it asks
//! the host, `c2-android`, which writes the game's arguments where the game
//! process reads them and starts its activity.

use std::path::PathBuf;
use std::sync::OnceLock;

/// The call that starts the game activity (see [`PhoneHost::start_game`]).
pub type StartGame = Box<dyn Fn(Option<Vec<String>>) -> Result<(), String> + Send + Sync>;

/// What the app around the launcher provides.
pub struct PhoneHost {
    /// The app's files folder: the installed game (`game/`), add-ons and
    /// the saves' parent folder.
    pub files: PathBuf,
    /// Starts the game activity. `Some(args)`: a hunt with these `c2-pc`
    /// arguments (`play <game> --overlay .. --mod ..`). `None`: the installed
    /// game as it is, or the screen that gets one from the PC when none is.
    pub start_game: StartGame,
}

static HOST: OnceLock<PhoneHost> = OnceLock::new();

/// Registers the host; the first call wins.
#[cfg(any(target_os = "android", test))]
pub(crate) fn set_host(host: PhoneHost) {
    let _ = HOST.set(host);
}

/// The host, on the phone.
pub(crate) fn host() -> Option<&'static PhoneHost> {
    HOST.get()
}

/// Whether a game is installed in the app's files folder (`game/`).
pub(crate) fn installed_game() -> bool {
    host().is_some_and(|h| h.files.join("game").is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static SEEN: Mutex<Vec<Option<Vec<String>>>> = Mutex::new(Vec::new());

    /// The launcher hands the host the instance's arguments, or nothing for
    /// the installed game.
    #[test]
    fn the_host_is_asked_with_the_arguments_or_none() {
        set_host(PhoneHost {
            files: std::env::temp_dir().join("c2-no-such-files-folder"),
            start_game: Box::new(|a| {
                SEEN.lock().map_err(|e| e.to_string())?.push(a);
                Ok(())
            }),
        });
        let h = host().expect("host");
        (h.start_game)(Some(vec!["play".into()])).expect("start");
        (h.start_game)(None).expect("start");
        assert_eq!(
            *SEEN.lock().expect("seen"),
            [Some(vec!["play".to_string()]), None]
        );
        assert!(!installed_game());
    }
}
