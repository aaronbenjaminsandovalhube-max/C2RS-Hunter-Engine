//! The player's weapon hand rules (`hands.txt`, written by `c2-pc hands`)
//! carried into packages built for another device: an Android phone or
//! headset, or a Windows package, has no copy of the player's data folder,
//! so the rules go into the packaged game's `HUNTDAT/_HANDS.TXT`.

use std::io;
use std::path::Path;

use c2_formats::hands::{Hands, PATH, USER_FILE};

/// The player's rules (none: no file).
pub fn player() -> Hands {
    std::fs::read(crate::config::data_dir().join(USER_FILE))
        .map(|b| Hands::parse(&b))
        .unwrap_or_default()
}

/// Writes `user`'s rules into `game`'s `_HANDS.TXT` over the game's own: a
/// model the player named takes the player's rules (as `c2-pc` reads the
/// two files). Leaves the game alone when the player has no rules. Returns
/// how many models the player's rules name.
pub fn bake(game: &Path, user: &Hands) -> io::Result<usize> {
    if user.models.is_empty() {
        return Ok(0);
    }
    let existing = c2_mods::pack::find_path(game, PATH);
    let own = match &existing {
        Some(p) => Hands::parse(&std::fs::read(p)?),
        None => Hands::default(),
    };
    let path = match existing {
        Some(p) => p,
        None => c2_mods::pack::find_path(game, "HUNTDAT")
            .unwrap_or_else(|| game.join("HUNTDAT"))
            .join(PATH.trim_start_matches("HUNTDAT/")),
    };
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let text = own.with_user(user).write(
        "Weapon hands: the game's rules, with the player's own (c2-pc hands)\n\
         over them, written by the launcher for this package.",
    );
    std::fs::write(&path, text)?;
    Ok(user.models.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_formats::hands::{Part, Rule};
    use std::fs;

    #[test]
    fn the_players_rules_go_over_the_packaged_games() {
        let t = crate::publish::tests::Temp::new();
        let game = t.0.join("game");
        fs::create_dir_all(game.join("huntdat")).unwrap();
        // Nothing of the player's: the game is left as it is.
        assert_eq!(bake(&game, &Hands::default()).unwrap(), 0);
        assert!(c2_mods::pack::find_path(&game, PATH).is_none());
        let mut user = Hands::default();
        user.set("sha256:aa", Some("RIFLE.CAR"), vec![Rule::KeepAll]);
        // No file yet: made in the game's own HUNTDAT, whatever its case.
        assert_eq!(bake(&game, &user).unwrap(), 1);
        let made = game.join("huntdat/_HANDS.TXT");
        let h = Hands::parse(&fs::read(&made).unwrap());
        assert_eq!(h.rules_for("sha256:aa").count(), 1);
        // A mod's file: its other models kept, the player's model replaced.
        fs::write(
            &made,
            "model sha256:aa\ndrop piece 1\nmodel sha256:bb ; mod gun\ndrop owner 3\n",
        )
        .unwrap();
        bake(&game, &user).unwrap();
        let h = Hands::parse(&fs::read(&made).unwrap());
        let aa: Vec<Rule> = h.rules_for("sha256:aa").copied().collect();
        assert_eq!(aa, vec![Rule::KeepAll]);
        let bb: Vec<Rule> = h.rules_for("sha256:bb").copied().collect();
        assert_eq!(bb, vec![Rule::Drop(Part::Owner(3))]);
    }

    #[test]
    fn the_players_rules_do_not_replace_the_instances_in_a_package() {
        let t = crate::publish::tests::Temp::new();
        let game = t.0.join("game");
        fs::create_dir_all(game.join("HUNTDAT")).unwrap();
        // What a build of the instance wrote: its entry is marked.
        let made = game.join("HUNTDAT/_HANDS.TXT");
        fs::write(
            &made,
            "model sha256:aa\nscope instance\ndrop piece 1\nmodel sha256:bb\ndrop owner 3\n",
        )
        .unwrap();
        let mut user = Hands::default();
        user.set("sha256:aa", None, vec![Rule::KeepAll]);
        user.set("sha256:bb", None, vec![Rule::KeepAll]);
        bake(&game, &user).unwrap();
        let h = Hands::parse(&fs::read(&made).unwrap());
        let aa: Vec<Rule> = h.rules_for("sha256:aa").copied().collect();
        assert_eq!(aa, vec![Rule::Drop(Part::Piece(1))]);
        assert!(h.from_instance("sha256:aa"), "the mark is kept");
        let bb: Vec<Rule> = h.rules_for("sha256:bb").copied().collect();
        assert_eq!(bb, vec![Rule::KeepAll], "the player's over the mods'");
    }
}
