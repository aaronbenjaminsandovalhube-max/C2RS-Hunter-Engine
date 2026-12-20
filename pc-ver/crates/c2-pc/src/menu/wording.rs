//! The menus' button and heading wording, in one place.
//!
//! Translating the classic and phone-kit menus means editing this table
//! (and checking the font covers the script). The tests pin every string so
//! a change is deliberate.

pub(super) const HUNT: &str = "HUNT";
pub(super) const HARDCORE_HUNT: &str = "HARDCORE HUNT";
pub(super) const SURVIVAL: &str = "SURVIVAL";
pub(super) const SURVIVE: &str = "SURVIVE";
pub(super) const TROPHY: &str = "TROPHY";
pub(super) const MULTIPLAYER: &str = "MULTIPLAYER";
pub(super) const MORE: &str = "MORE";
pub(super) const OPTIONS: &str = "OPTIONS";
pub(super) const STATISTICS: &str = "STATISTICS";
pub(super) const CREDITS: &str = "CREDITS";
pub(super) const QUIT: &str = "QUIT";
pub(super) const MISSIONS: &str = "MISSIONS";
pub(super) const BACK: &str = "BACK";
pub(super) const GO_BACK: &str = "GO BACK";
/// Lettered on the Fallen Kings Dinopedia button where it cannot run.
pub(super) const INCOMPATIBLE: &str = "INCOMPATIBLE";

/// The survival mode picker.
pub(super) const CLASSIC: &str = "CLASSIC";
pub(super) const MODDED: &str = "MODDED";
pub(super) const HARDCORE: &str = "HARDCORE";

/// The phone kit's statistics and registration pages.
pub(super) const NAME: &str = "NAME";
pub(super) const POINTS: &str = "POINTS";
pub(super) const LAST_HUNT: &str = "LAST HUNT";
pub(super) const OVERALL: &str = "OVERALL";
pub(super) const PLEASE_REGISTER: &str = "PLEASE REGISTER";
pub(super) const DELETE: &str = "DELETE";
pub(super) const CANCEL: &str = "CANCEL";
pub(super) const WAIVER: &str = "WAIVER";
pub(super) const ACCEPT: &str = "ACCEPT";
pub(super) const DECLINE: &str = "DECLINE";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wording_table_is_pinned() {
        let table = [
            (HUNT, "HUNT"),
            (HARDCORE_HUNT, "HARDCORE HUNT"),
            (SURVIVAL, "SURVIVAL"),
            (SURVIVE, "SURVIVE"),
            (TROPHY, "TROPHY"),
            (MULTIPLAYER, "MULTIPLAYER"),
            (MORE, "MORE"),
            (OPTIONS, "OPTIONS"),
            (STATISTICS, "STATISTICS"),
            (CREDITS, "CREDITS"),
            (QUIT, "QUIT"),
            (MISSIONS, "MISSIONS"),
            (BACK, "BACK"),
            (GO_BACK, "GO BACK"),
            (INCOMPATIBLE, "INCOMPATIBLE"),
            (CLASSIC, "CLASSIC"),
            (MODDED, "MODDED"),
            (HARDCORE, "HARDCORE"),
            (NAME, "NAME"),
            (POINTS, "POINTS"),
            (LAST_HUNT, "LAST HUNT"),
            (OVERALL, "OVERALL"),
            (PLEASE_REGISTER, "PLEASE REGISTER"),
            (DELETE, "DELETE"),
            (CANCEL, "CANCEL"),
            (WAIVER, "WAIVER"),
            (ACCEPT, "ACCEPT"),
            (DECLINE, "DECLINE"),
        ];
        for (got, want) in table {
            assert_eq!(got, want);
        }
    }
}
