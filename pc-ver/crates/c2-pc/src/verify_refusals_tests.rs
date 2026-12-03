//! `recipe verify` refuses what `recipe build` refuses: both stop at the same
//! recipe, with the same reason. Synthetic data only.

use crate::overlay_accept_tests::Fixture;

/// The recipe `body` (after `[recipe]`) through `verify` and `build`: both
/// must fail, and the reason must contain `reason`.
fn both_refuse(name: &str, body: &str, reason: &str) {
    let f = Fixture::new(name);
    let recipe = f.path("r.toml");
    std::fs::write(&recipe, format!("[recipe]\nid = \"r\"\n{body}")).expect("recipe");
    for sub in ["verify", "build"] {
        let why = f.run(sub, &recipe, &[], &[]).expect_err(sub);
        assert!(why.contains(reason), "{sub}: {why}");
    }
}

#[test]
fn a_weapon_restriction_naming_no_weapon_is_refused_by_both() {
    both_refuse(
        "verify-weapon",
        "[[settings.weapon_restrictions]]\nname = \"Railgun\"\nallow_tranq = false\n",
        "no such weapon",
    );
}

#[test]
fn a_missing_patch_file_is_refused_by_both() {
    both_refuse(
        "verify-patch",
        "[[patches]]\ntarget = \"_RES.TXT\"\npatch = \"gone.patch\"\n",
        "gone.patch",
    );
}

#[test]
fn custom_rarity_that_does_not_total_100_is_refused_by_both() {
    both_refuse(
        "verify-rarity",
        "[[settings.species.rarity]]\nspecies = \"x\"\n[settings.species.rarity.weights]\na = 10\n",
        "must total 100",
    );
}

#[test]
fn a_recipe_build_accepts_is_accepted_by_verify() {
    let f = Fixture::new("verify-ok");
    let recipe = f.path("r.toml");
    let body = "[[settings.weapon_restrictions]]\nname = \"Pistol\"\nallow_tranq = false\n";
    std::fs::write(&recipe, format!("[recipe]\nid = \"r\"\n{body}")).expect("recipe");
    for sub in ["verify", "build"] {
        f.run(sub, &recipe, &[], &[]).expect(sub);
    }
}
