//! The settings each instance has for itself: the DHC OS colour theme, the
//! touch buttons' colour and the DHC OS terminal's switch. They are kept in
//! `instance.cfg` beside the instance's saves (`c2_core::user_data`), laid
//! over the global `c2rs.cfg`. A key the file lacks reads the global value,
//! and only a value that differs from it is added, so an instance follows
//! the global setting until the player chooses otherwise there.

use std::path::PathBuf;

use crate::settings::{write_file, PcSettings};

type Field = fn(&mut PcSettings) -> &mut i32;

const KEYS: [(&str, Field); 3] = [
    ("dhc_theme", |s| &mut s.dhc_theme),
    ("touch_colour", |s| &mut s.touch.colour),
    ("dhc_terminal", |s| &mut s.dhc_terminal),
];

/// This run's instance file; none in a launch with no instance.
fn path() -> Option<PathBuf> {
    crate::save::instance_dir().map(|d| d.join(c2_core::user_data::INSTANCE_SETTINGS))
}

/// `global` with this run's instance's own values, if it is one.
pub fn load(global: PcSettings) -> PcSettings {
    match path() {
        Some(p) => overlay(global, &std::fs::read_to_string(p).unwrap_or_default()),
        None => global,
    }
}

/// Saves the instance's values in `s` to its file. What is left for
/// `c2rs.cfg`: `s` with `global`'s values of them.
pub fn store(s: PcSettings, global: &PcSettings) -> PcSettings {
    let Some(p) = path() else {
        return s;
    };
    let old = std::fs::read_to_string(&p).unwrap_or_default();
    let (rest, text) = split(s, *global, &old);
    if text == old {
        // As the file has it: an earlier write still waiting is out of date.
        crate::save::pending::lock(crate::save::pending::queue()).settings_written(&p);
    } else {
        write_file(&p, text);
    }
    rest
}

/// Whether `line` sets `key` to a number.
fn sets(line: &str, key: &str) -> bool {
    line.split_once('=')
        .is_some_and(|(k, v)| k.trim() == key && v.trim().parse::<i32>().is_ok())
}

/// `global` with the values the instance file's `text` names; its other
/// keys are ignored.
fn overlay(global: PcSettings, text: &str) -> PcSettings {
    let mut s = global;
    // Read as `c2rs.cfg` is, for the same limits.
    let mut own = PcSettings::parse(text);
    for (key, field) in KEYS {
        if text.lines().any(|l| sets(l, key)) {
            *field(&mut s) = *field(&mut own);
        }
    }
    s
}

/// `s` divided between the two files: the settings for `c2rs.cfg`, and the
/// instance file's `text` with the instance's values set (its other lines
/// are kept).
fn split(mut s: PcSettings, mut global: PcSettings, text: &str) -> (PcSettings, String) {
    let mut text = text.to_owned();
    for (key, field) in KEYS {
        let (v, g) = (*field(&mut s), *field(&mut global));
        if v != g || text.lines().any(|l| sets(l, key)) {
            text = with_value(&text, key, v);
        }
        *field(&mut s) = g;
    }
    (s, text)
}

/// `text` with `key` set to `v` where it stands, or else at the end.
fn with_value(text: &str, key: &str, v: i32) -> String {
    let line = format!("{key} = {v}\n");
    let mut out = String::new();
    let mut found = false;
    for l in text.lines() {
        if l.split_once('=').is_some_and(|(k, _)| k.trim() == key) {
            if !found {
                out.push_str(&line);
            }
            found = true;
        } else {
            out.push_str(l);
            out.push('\n');
        }
    }
    if !found {
        out.push_str(&line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::{isolate_thread, set_thread_instance};
    use crate::test_support::Scratch;

    /// The hue, the touch colour and the terminal's switch.
    fn own(s: &PcSettings) -> (i32, i32, i32) {
        (s.dhc_theme, s.touch.colour, s.dhc_terminal)
    }

    /// This test's own data folder, with `global` as its `c2rs.cfg`.
    fn data(global: &str) -> Scratch {
        let dir = Scratch::new("instance-settings");
        isolate_thread(dir.path().to_path_buf());
        std::fs::write(dir.path().join("c2rs.cfg"), global).unwrap();
        dir
    }

    fn global(dir: &Scratch) -> PcSettings {
        PcSettings::parse(&std::fs::read_to_string(dir.path().join("c2rs.cfg")).unwrap())
    }

    const GLOBAL: &str = "dhc_theme = 1\ntouch_colour = 2\ndhc_terminal = 1\n";

    #[test]
    fn two_instances_keep_their_own_values() {
        let dir = data(GLOBAL);
        for (id, theme, colour, terminal) in [("a", 3, 0, 0), ("b", 4, 5, 1)] {
            set_thread_instance(Some(id));
            let mut s = PcSettings::load();
            s.dhc_theme = theme;
            s.touch.colour = colour;
            s.dhc_terminal = terminal;
            s.blood = 0;
            s.store();
        }
        set_thread_instance(Some("a"));
        assert_eq!(own(&PcSettings::load()), (3, 0, 0));
        set_thread_instance(Some("b"));
        assert_eq!(own(&PcSettings::load()), (4, 5, 1));
        // The global values are as they were; the other settings are shared.
        assert_eq!(own(&global(&dir)), (1, 2, 1));
        assert_eq!(global(&dir).blood, 0);
        set_thread_instance(Some("c"));
        assert_eq!(own(&PcSettings::load()), (1, 2, 1), "no file");
    }

    #[test]
    fn an_instance_follows_the_global_until_something_is_chosen() {
        let dir = data(GLOBAL);
        set_thread_instance(Some("a"));
        let file = path().unwrap();
        assert_eq!(file, dir.path().join("instances/61/instance.cfg"));
        // Another setting saved in the instance chooses nothing here.
        let mut s = PcSettings::load();
        s.hide_hud = 1;
        s.store();
        assert!(!file.exists());
        s.dhc_theme = 2;
        s.store();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "dhc_theme = 2\n");
        // Back at the global's hue, it is still the instance's choice.
        s.dhc_theme = 1;
        s.store();
        std::fs::write(
            dir.path().join("c2rs.cfg"),
            "dhc_theme = 4\ntouch_colour = 3\n",
        )
        .unwrap();
        assert_eq!(own(&PcSettings::load()), (1, 3, 0));
    }

    #[test]
    fn no_instance_reads_and_writes_the_global_only() {
        let dir = data(GLOBAL);
        let mut s = PcSettings::load();
        assert_eq!(own(&s), (1, 2, 1));
        (s.dhc_theme, s.touch.colour, s.dhc_terminal) = (3, 4, 0);
        s.store();
        assert_eq!(own(&global(&dir)), (3, 4, 0));
        assert!(!dir.path().join("instances").exists());
        assert!(!dir.path().join("instance.cfg").exists());
    }

    #[test]
    fn unknown_and_bad_lines_are_ignored_and_kept() {
        let g = PcSettings::parse(GLOBAL);
        let text = "# mine\nfuture = 9\nblood = 0\ndhc_theme = 99\ntouch_colour = x\n";
        let s = overlay(g, text);
        assert_eq!(own(&s), (4, 2, 1), "clamped; a bad number is the global's");
        assert_eq!(s.blood, g.blood, "not one of the instance's settings");
        let (rest, out) = split(PcSettings { dhc_theme: 2, ..s }, g, text);
        assert_eq!(rest, g);
        assert_eq!(
            out,
            "# mine\nfuture = 9\nblood = 0\ndhc_theme = 2\ntouch_colour = x\n"
        );
    }

    #[test]
    fn the_touch_buttons_follow_the_instances_hue() {
        let g = PcSettings::parse("dhc_theme = 1\n");
        let s = overlay(g, "dhc_theme = 3\n");
        assert_eq!(s.touch.theme(s.dhc_theme), 3);
        let s = overlay(g, "dhc_theme = 3\ntouch_colour = 5\n");
        assert_eq!(s.touch.theme(s.dhc_theme), 4, "its own colour");
        // A global colour is the default here too, until 0 is chosen.
        let g = PcSettings::parse("touch_colour = 2\n");
        let s = overlay(g, "dhc_theme = 3\ntouch_colour = 0\n");
        assert_eq!(s.touch.theme(s.dhc_theme), 3);
    }

    #[test]
    fn a_failed_write_of_each_file_waits_on_its_own() {
        let mut pending = crate::save::pending::Pending::default();
        let dir = Scratch::new("instance-pending");
        let files = [dir.path().join("c2rs.cfg"), dir.path().join("instance.cfg")];
        for f in &files {
            pending.keep_settings(f.clone(), format!("{}\n", f.display()));
        }
        pending.settings_written(&files[0]);
        assert!(pending.failing());
        pending.flush(false).unwrap();
        assert!(!files[0].exists() && files[1].exists());
        assert!(!pending.failing());
    }
}
