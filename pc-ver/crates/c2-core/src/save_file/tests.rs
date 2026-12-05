use super::*;
use crate::record::Kill;
#[cfg(not(feature = "std"))]
use alloc::{string::ToString, vec};

/// An SD card in memory that, like the consoles', renames only onto a free
/// name, and that can lose power after a number of changes.
#[derive(Clone, Default)]
struct Card {
    files: Vec<(String, Vec<u8>)>,
    /// Changes still allowed (`None`: no limit).
    power: Option<usize>,
    /// Names that can't be read.
    unreadable: Vec<String>,
    /// Writes of a new file stop half way.
    full: bool,
}

impl Card {
    fn with(files: &[(&str, &[u8])]) -> Self {
        Card {
            files: files
                .iter()
                .map(|(n, b)| (n.to_string(), b.to_vec()))
                .collect(),
            ..Card::default()
        }
    }

    fn get(&self, path: &str) -> Option<&[u8]> {
        self.files
            .iter()
            .find(|(n, _)| n == path)
            .map(|(_, b)| b.as_slice())
    }

    fn names(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self.files.iter().map(|(n, _)| n.as_str()).collect();
        v.sort_unstable();
        v
    }

    fn change(&mut self) -> Result<(), String> {
        match &mut self.power {
            Some(0) => Err("power lost".to_string()),
            Some(n) => {
                *n -= 1;
                Ok(())
            }
            None => Ok(()),
        }
    }
}

impl Disk for Card {
    fn read(&mut self, path: &str) -> Result<Option<Vec<u8>>, String> {
        if self.unreadable.iter().any(|n| n == path) {
            return Err("read error".to_string());
        }
        Ok(self.get(path).map(<[u8]>::to_vec))
    }

    fn exists(&mut self, path: &str) -> Result<bool, String> {
        Ok(self.get(path).is_some())
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.change()?;
        self.files.retain(|(n, _)| n != path);
        let n = if self.full {
            bytes.len() / 2
        } else {
            bytes.len()
        };
        self.files.push((path.to_string(), bytes[..n].to_vec()));
        if self.full {
            return Err("card full".to_string());
        }
        Ok(())
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        self.change()?;
        if self.get(to).is_some() {
            return Err("name taken".to_string());
        }
        let file = self
            .files
            .iter_mut()
            .find(|(n, _)| n == from)
            .ok_or_else(|| "no such file".to_string())?;
        file.0 = to.to_string();
        Ok(())
    }

    fn remove(&mut self, path: &str) -> Result<(), String> {
        self.change()?;
        self.files.retain(|(n, _)| n != path);
        Ok(())
    }

    fn make_dir(&mut self, _dir: &str) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn a_replaced_file_leaves_nothing_beside_it() {
    let mut card = Card::default();
    replace(&mut card, "a/t.sav", b"one").expect("first");
    replace(&mut card, "a/t.sav", b"two").expect("second");
    assert_eq!(card.names(), ["a/t.sav"]);
    assert_eq!(card.get("a/t.sav"), Some(&b"two"[..]));
}

#[test]
fn losing_power_at_any_step_keeps_a_whole_file() {
    // A stale kept file from an earlier cut-short write is there too.
    for stale in [false, true] {
        for steps in 0..6 {
            let mut card = Card::with(&[("t.sav", b"old")]);
            if stale {
                card.files
                    .push(("t.sav.old".to_string(), b"older".to_vec()));
            }
            card.power = Some(steps);
            let done = replace(&mut card, "t.sav", b"new").is_ok();
            // The card comes back and the file is read.
            card.power = None;
            let read = read(&mut card, "t.sav").expect("readable");
            let read = read.expect("a file under the name");
            if done {
                assert_eq!(read, b"new", "stale {stale}, steps {steps}");
            } else {
                assert!(
                    read == b"old" || read == b"new",
                    "stale {stale}, steps {steps}: {read:?}"
                );
            }
            // And the next write goes through.
            replace(&mut card, "t.sav", b"next").expect("again");
            assert_eq!(card.get("t.sav"), Some(&b"next"[..]));
        }
    }
}

#[test]
fn a_write_that_fails_leaves_the_old_file() {
    let mut card = Card {
        full: true,
        ..Card::with(&[("t.sav", b"old")])
    };
    assert!(replace(&mut card, "t.sav", b"newer").is_err());
    assert_eq!(card.names(), ["t.sav"]);
    assert_eq!(card.get("t.sav"), Some(&b"old"[..]));
}

#[test]
fn a_new_file_cut_short_is_not_taken_for_a_file() {
    let mut card = Card {
        full: true,
        power: Some(1),
        ..Card::default()
    };
    assert!(replace(&mut card, "t.sav", b"newer").is_err());
    card.power = None;
    assert_eq!(read(&mut card, "t.sav").expect("fine"), None);
}

fn hunter() -> Save {
    crate::profile::new_player("Hunter", 0, 100)
}

#[test]
fn a_save_is_written_over_a_save_only() {
    let mut card = Card::default();
    let mut save = hunter();
    store_save(&mut card, "sd/t.sav", &save).expect("new");
    save.score = 250;
    store_save(&mut card, "sd/t.sav", &save).expect("again");
    let bytes = card.get("sd/t.sav").expect("written");
    assert_eq!(sav::parse(bytes).expect("a save").score, 250);

    let mut card = Card::with(&[("sd/t.sav", b"not a save")]);
    let e = store_save(&mut card, "sd/t.sav", &save).expect_err("kept");
    assert!(e.starts_with("Could not write t.sav: "), "{e}");
    assert_eq!(card.get("sd/t.sav"), Some(&b"not a save"[..]));

    card.unreadable.push("sd/t.sav".to_string());
    let e = store_save(&mut card, "sd/t.sav", &save).expect_err("kept");
    assert_eq!(e, "Could not write t.sav: read error");
}

fn lines(animal: &str) -> HuntRecord {
    HuntRecord {
        kills: vec![Kill {
            animal: animal.to_string(),
            score: 5,
            ..Kill::default()
        }],
        ..HuntRecord::default()
    }
}

#[test]
fn record_lines_are_added_and_an_unreadable_record_is_kept() {
    let mut card = Card::default();
    add_record(&mut card, "t.rec", &lines("One")).expect("new");
    let r = add_record(&mut card, "t.rec", &lines("Two")).expect("added");
    assert_eq!(r.kills.len(), 2);
    let text = card.get("t.rec").expect("written");
    assert_eq!(Record::parse(core::str::from_utf8(text).expect("text")), r);
    assert_eq!(card.names(), ["t.rec"]);

    card.unreadable.push("t.rec".to_string());
    assert!(add_record(&mut card, "t.rec", &lines("Three")).is_err());
    assert!(store_record(&mut card, "t.rec", &Record::default()).is_err());
    card.unreadable.clear();
    assert_eq!(card.get("t.rec").map(<[u8]>::len), Some(r.write().len()));

    let mut card = Card::with(&[("t.rec", &[0xff, 0xfe, 0x00])]);
    assert!(add_record(&mut card, "t.rec", &lines("One")).is_err());
    assert_eq!(card.get("t.rec"), Some(&[0xff, 0xfe, 0x00][..]));
}

#[test]
fn a_record_cut_short_between_renames_is_added_to() {
    let mut card = Card::default();
    add_record(&mut card, "t.rec", &lines("One")).expect("new");
    card.rename("t.rec", "t.rec.old").expect("cut short");
    let r = add_record(&mut card, "t.rec", &lines("Two")).expect("added");
    assert_eq!(r.kills.len(), 2);
}

#[cfg(feature = "std")]
#[test]
fn the_standard_disk_replaces_and_recovers() {
    let dir = std::env::temp_dir().join(format!("c2-safe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch folder");
    let path = dir.join("t.sav").to_string_lossy().into_owned();
    let mut disk = StdDisk;
    assert_eq!(read(&mut disk, &path), Ok(None));
    replace(&mut disk, &path, b"one").expect("first");
    replace(&mut disk, &path, b"two").expect("second");
    assert_eq!(read(&mut disk, &path), Ok(Some(b"two".to_vec())));
    assert_eq!(std::fs::read_dir(&dir).expect("listing").count(), 1);
    disk.rename(&path, &format!("{path}.old")).expect("moved");
    assert_eq!(read(&mut disk, &path), Ok(Some(b"two".to_vec())));
    // A folder in the way of the new bytes fails the write.
    std::fs::create_dir(format!("{path}.new")).expect("in the way");
    assert!(replace(&mut disk, &path, b"three").is_err());
    assert_eq!(read(&mut disk, &path), Ok(Some(b"two".to_vec())));
    let _ = std::fs::remove_dir_all(&dir);
}

mod damaged_save {
    use super::*;
    use crate::save_file::damaged::{discard, is_damaged, Input, Outcome, Prompt};

    const PATH: &str = "sd/trophy00.sav";

    #[test]
    fn only_a_file_that_is_not_a_save_is_damaged() {
        let good = sav::write(&hunter());
        let mut card = Card::with(&[(PATH, &good)]);
        assert_eq!(is_damaged(&mut card, PATH), Ok(false));
        assert_eq!(is_damaged(&mut card, "sd/none.sav"), Ok(false));
        let mut card = Card::with(&[(PATH, b"junk")]);
        assert_eq!(is_damaged(&mut card, PATH), Ok(true));
        card.unreadable.push(PATH.to_string());
        assert!(is_damaged(&mut card, PATH).is_err());
    }

    #[test]
    fn discard_refuses_a_save_that_reads() {
        let good = sav::write(&hunter());
        let mut card = Card::with(&[(PATH, &good)]);
        assert!(discard(&mut card, PATH).is_err());
        assert_eq!(card.get(PATH), Some(&good[..]));
    }

    #[test]
    fn a_first_accept_asks_again_and_only_the_second_deletes() {
        let mut card = Card::with(&[(PATH, b"junk"), ("sd/trophy00.sav.new", b"half")]);
        let mut p = Prompt::new(PATH);
        assert_eq!(p.press(Input::Accept, &mut card, PATH), Outcome::Open);
        assert_eq!(card.get(PATH), Some(&b"junk"[..]));
        // Backing out of the question keeps the file and asks the first again.
        assert_eq!(p.press(Input::Back, &mut card, PATH), Outcome::Open);
        assert_eq!(p.lines().0, "Save file damaged");
        assert_eq!(p.press(Input::Accept, &mut card, PATH), Outcome::Open);
        assert_eq!(p.press(Input::Accept, &mut card, PATH), Outcome::Deleted);
        assert_eq!(card.names(), Vec::<&str>::new());
    }

    #[test]
    fn exit_leaves_the_file_alone() {
        let mut card = Card::with(&[(PATH, b"junk")]);
        let mut p = Prompt::new(PATH);
        assert_eq!(p.press(Input::Back, &mut card, PATH), Outcome::Exit);
        assert_eq!(card.get(PATH), Some(&b"junk"[..]));
        assert!(p.lines().1[0].starts_with("trophy00.sav "));
    }

    #[test]
    fn a_failed_delete_is_shown_and_keeps_the_file() {
        let mut card = Card::with(&[(PATH, b"junk")]);
        let mut p = Prompt::new(PATH);
        p.press(Input::Accept, &mut card, PATH);
        card.power = Some(0);
        assert_eq!(p.press(Input::Accept, &mut card, PATH), Outcome::Open);
        assert_eq!(p.lines().0, "Could not delete the save");
        // A can no longer delete; B exits.
        card.power = None;
        assert_eq!(p.press(Input::Accept, &mut card, PATH), Outcome::Open);
        assert_eq!(card.get(PATH), Some(&b"junk"[..]));
        assert_eq!(p.press(Input::Back, &mut card, PATH), Outcome::Exit);
    }
}
