//! Stable keys for items that share a name: the first "Revolver" is
//! `Revolver`, the second `Revolver #2`. The balance editor and the
//! recipe's weapon restrictions both resolve names through this module so
//! they agree on which entry a key means.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// One unique key per name, in order. A generated `Name #k` skips any
/// number that another entry already uses as its raw name or key.
pub fn unique_keys<S: AsRef<str>>(names: &[S]) -> Vec<String> {
    let mut keys: Vec<String> = Vec::with_capacity(names.len());
    let taken = |keys: &[String], cand: &str| {
        keys.iter().any(|k| k.eq_ignore_ascii_case(cand))
            || names.iter().any(|n| n.as_ref().eq_ignore_ascii_case(cand))
    };
    for (i, name) in names.iter().enumerate() {
        let name = name.as_ref();
        let earlier = names[..i]
            .iter()
            .any(|p| p.as_ref().eq_ignore_ascii_case(name));
        if !earlier {
            keys.push(name.to_string());
            continue;
        }
        let mut k = 2;
        let key = loop {
            let cand = format!("{name} #{k}");
            if !taken(&keys, &cand) {
                break cand;
            }
            k += 1;
        };
        keys.push(key);
    }
    keys
}

/// The key of entry `i` alone, the same as `unique_keys(names)[i]` without
/// building every key (the menus ask per item, per frame).
pub fn key_at<S: AsRef<str>>(names: &[S], i: usize) -> String {
    let Some(name) = names.get(i).map(|n| n.as_ref()) else {
        return String::new();
    };
    let earlier = names[..i]
        .iter()
        .filter(|p| p.as_ref().eq_ignore_ascii_case(name))
        .count();
    if earlier == 0 {
        return name.to_string();
    }
    // The `earlier`-th number from 2 up that no entry already uses.
    let mut left = earlier;
    let mut k = 2;
    loop {
        let cand = format!("{name} #{k}");
        if !names.iter().any(|n| n.as_ref().eq_ignore_ascii_case(&cand)) {
            left -= 1;
            if left == 0 {
                return cand;
            }
        }
        k += 1;
    }
}

/// The index of the entry `key` names, or `None` when it names no entry.
pub fn resolve<S: AsRef<str>>(names: &[S], key: &str) -> Option<usize> {
    let key = key.trim();
    unique_keys(names)
        .iter()
        .position(|k| k.eq_ignore_ascii_case(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicates_number_in_order_and_uniques_stay_plain() {
        let n = ["Pistol", "Revolver", "Shotgun", "Revolver", "Revolver"];
        assert_eq!(
            unique_keys(&n),
            [
                "Pistol",
                "Revolver",
                "Shotgun",
                "Revolver #2",
                "Revolver #3"
            ]
        );
        assert_eq!(resolve(&n, "revolver #3"), Some(4));
        assert_eq!(resolve(&n, "Revolver"), Some(1));
        assert_eq!(resolve(&n, "Pistol"), Some(0));
    }

    #[test]
    fn invalid_occurrences_resolve_to_nothing() {
        let n = ["Revolver", "Revolver", "Pistol"];
        for k in [
            "Revolver #0",
            "Revolver #3",
            "Pistol #2",
            "Revolver #x",
            "Nope",
        ] {
            assert_eq!(resolve(&n, k), None, "{k}");
        }
    }

    #[test]
    fn natural_suffixes_do_not_collide() {
        let n = ["Raptor", "Raptor", "Raptor #2"];
        assert_eq!(unique_keys(&n), ["Raptor", "Raptor #3", "Raptor #2"]);
        assert_eq!(resolve(&n, "Raptor #2"), Some(2));
        assert_eq!(resolve(&n, "Raptor #3"), Some(1));
    }

    #[test]
    fn key_at_agrees_with_unique_keys() {
        let n = [
            "Raptor",
            "Rifle",
            "Raptor",
            "Raptor #2",
            "rifle",
            "Raptor",
            "RAPTOR",
        ];
        let all = unique_keys(&n);
        for (i, k) in all.iter().enumerate() {
            assert_eq!(&key_at(&n, i), k, "{i}");
        }
    }
}
