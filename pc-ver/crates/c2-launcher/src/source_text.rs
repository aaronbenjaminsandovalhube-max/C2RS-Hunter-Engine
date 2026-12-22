//! Every user-visible string of the first-run screens (welcome, confirm,
//! repair, what's new, Other), as English constants in one place so a later
//! translation pass changes only this module. The UI code holds no literals
//! for these screens; wording that takes a value is a function here.

use std::path::Path;

use crate::apk_repair::Difference;
use crate::config::Imported;

pub const WELCOME_TITLE: &str = "Welcome";
pub const WELCOME_INTRO: &str =
    "To get started, tell the launcher where your own copies of the games are. \
     It only reads them to recognise them and remembers the paths; nothing is copied.";
/// The same page, opened again from Settings.
pub const SOURCES_TITLE: &str = "Game source folders";
pub const SOURCES_INTRO: &str =
    "The paths saved for your games. A chosen APK is saved at once, and Clear forgets a saved \
     path. No instance is made or built unless you press Continue and confirm.";
pub const SAVED: &str = "Saved in Settings.";
pub const SAVED_FILE_GONE: &str = "Saved in Settings, but the file is no longer there.";
pub const SAVED_FOLDER_GONE: &str = "Saved in Settings, but the folder is no longer there.";
pub const TILE_CHOOSE: &str = "Choose a path";
pub const TILE_NOT_SET: &str = "Not set";
pub const TILE_CLEAR: &str = "Clear";
pub const SOURCE_HEADING: &str = "Or scan one source folder";
pub const SOURCE_HELP: &str =
    "Choose one folder that holds your games; the launcher looks a few folders deep \
     for the four games above and for stand-alone mods.";
pub const SOURCE_CHOOSE: &str = "Choose a source folder";
pub const OTHER_HEADING: &str = "Other";
pub const OTHER_HELP: &str = "Other games can be Carnivores stand-alone mods that have their own executable, since they can also be used as a base game.";
pub const CONTINUE: &str = "Continue";
pub const SKIP: &str = "Skip for now";
pub const SCANNING: &str = "Looking through your folders. Large APKs are checked in the background, which can take a minute.";

pub const CONFIRM_TITLE: &str = "Found games";
pub const CONFIRM_HELP: &str =
    "Switch each game Yes or No. Only the ones switched Yes get an instance made; \
     nothing is created until you press the button below.";
pub const CONFIRM_NOTHING: &str = "No games were recognised in what you chose.";
pub const CONFIRM_OTHERS: &str = "Stand-alone games (added to Play)";
pub const YES: &str = "Yes";
pub const NO: &str = "No";
pub const BACK: &str = "Back";
pub const HAS_INSTANCE: &str = "An instance already uses this folder.";
pub const SKIPPED_HEADING: &str = "Not used:";

pub const REPAIR_TITLE: &str = "A game folder needs attention";
pub const REPAIR_CHOOSE: &str = "Choose a new path";
pub const REPAIR_REMOVE: &str = "Remove";
pub const REPAIR_LATER: &str = "Ask me later";

pub const WHATS_NEW_TITLE: &str = "What's new";
pub const WHATS_NEW_TEXT: &str = "Hey, there's been a ton of updates. Check out what's new?";
pub const WHATS_NEW_OPEN: &str = "Check out what's new";
pub const WHATS_NEW_CLOSE: &str = "Close";
pub const WHATS_NEW_DISMISS: &str = "Not now";

pub const USE_REMEMBERED_APK: &str = "Use my remembered APK";
pub const USE_REMEMBERED_APK_HELP: &str = "Uses the Android APK remembered on the first-run screen for this Android build only. It is not used for any other build.";

pub const SETTINGS_BUTTON: &str = "Game source folders...";

pub const APK_REPAIR_NEEDED: &str =
    "An Android APK is needed, but the extracted files were not found. Either set the folder \
     path manually, or approve a rebuild from the Android APK assigned in Settings.";
pub const APK_REPAIR_NONE: &str =
    "Missing APK file. Either remove it from the instance, or update the file path in Settings.";
pub const APK_REPAIR_DIFFERENT: &str =
    "The Android APK assigned in Settings is not the version this instance was built from. It \
     was not used.";
pub const APK_REPAIR_OLDER: &str =
    "This game was built from your Android APK by an older version of the converter. It can \
     still be used. Either keep using it, or approve a rebuild from the Android APK assigned in \
     Settings.";
pub const APK_REPAIR_OLDER_NO_APK: &str =
    "This game was built from your Android APK by an older version of the converter. It can \
     still be used. To rebuild it, update the file path of that Android APK in Settings.";
pub const APK_REPAIR_OVERLAY: &str =
    "The phone menu overlay is not the one this instance expects. Either set the folder path \
     manually, or approve a rebuild from the Android APK assigned in Settings.";
pub const APK_REBUILD: &str = "Rebuild from APK";
pub const APK_CHOOSE_FOLDER: &str = "Choose a folder...";
pub const APK_OPEN_SETTINGS: &str = "Open Settings";
pub const APK_CANCEL: &str = "Cancel";
/// The folder an APK build would go into already has files.
pub const APK_FOLDER_TITLE: &str = "Folder isn't empty";
pub const APK_CHOOSE_OTHER_FOLDER: &str = "Choose another folder...";

pub fn apk_folder_taken(path: &Path) -> String {
    format!(
        "{} already has files in it, and building here would overwrite them. Pick a different \
         folder, or cancel.",
        path.display()
    )
}

/// The job log, for a build into the folder the player chose.
pub fn apk_building_into(path: &Path) -> String {
    format!("Building the game into {}.", path.display())
}
/// Fix missing's line for an APK-built base.
pub const FIX_APK_GONE: &str = "the files extracted from your Android APK were not found.";
/// The recipe page: no folder given, and no copy found.
pub const RECIPE_APK_NOT_FOUND: &str =
    "no game folder: the files extracted from your Android APK were not found; choose their \
     folder with Edit, Base game, or run Fix missing";
/// The recipe page: the player removed the instance's APK game.
pub const RECIPE_APK_REMOVED: &str =
    "no game folder: the APK game was removed from this instance; choose a game with Edit, \
     Base game";
/// The recipe page: the game chosen is not the one built from the APK.
pub const RECIPE_APK_OTHER_GAME: &str =
    "This game was not built from this instance's Android APK. Choose the folder that was, or \
     build it from that APK.";

pub const REMOVE_APK: &str = "Remove from instance";
pub const REMOVE_APK_TITLE: &str = "Remove the APK game from this instance?";
pub const REMOVE_APK_CONFIRM: &str = "Remove";

pub fn remove_apk_help(game: &Path) -> String {
    format!(
        "The instance forgets the game folder {}. Nothing is deleted: the files on disk and \
         your APK are kept. Save the instance to keep this change.",
        game.display()
    )
}

pub fn apk_repair_gone(path: &Path) -> String {
    format!(
        "The Android APK assigned in Settings is no longer at its path: {}. Update the file \
         path in Settings.",
        path.display()
    )
}

pub fn fix_overlay_gone(id: &str) -> String {
    format!("the phone menu overlay {id}, extracted from your Android APK, was not found.")
}

pub fn fix_overlay_differs(id: &str) -> String {
    format!(
        "the phone menu overlay {id}, extracted from your Android APK, is not the one this \
         instance expects."
    )
}

/// Fix missing's line for an imported add-on: gone, or `differs` from what
/// the recipe pins.
pub fn fix_addon(id: &str, from: Imported, differs: Option<&Difference>) -> String {
    let recorded = matches!(from, Imported::From(_));
    let from = match from {
        Imported::From(title) => format!("your {}", title.label()),
        Imported::Unrecorded => "an Android APK the launcher has no record of".into(),
    };
    match differs {
        None if recorded => format!("the add-on {id}, imported from {from}, was not found."),
        None => format!(
            "the add-on {id}, imported from {from}, was not found. It can't be rebuilt from \
             here: set its folder with Edit."
        ),
        Some(d) => format!(
            "the add-on {id}, imported from {from}, is not the one this instance expects, so it \
             was not used. {}. Set the folder of the right one with Edit.",
            difference(d)
        ),
    }
}

/// An APK chosen by hand for an instance: which instances use it.
pub const APK_USE_TITLE: &str = "Use this Android APK for every instance?";
pub const APK_USE_HELP: &str =
    "The path in Settings is used for every instance that needs this game's APK. If you use the \
     APK only for this instance, the path in Settings is not changed.";
pub const APK_USE_SETTINGS: &str = "Update the Android APK path in Settings";
pub const APK_USE_INSTANCE: &str = "Use it only for this instance";
pub const APK_OWN_DIFFERENT: &str =
    "The Android APK used only for this instance is not the version it was built from. It was \
     not used.";

pub fn apk_own_gone(path: &Path) -> String {
    format!(
        "The Android APK used only for this instance is no longer at its path: {}. Choose the \
         APK again with Edit, or update the file path in Settings.",
        path.display()
    )
}

/// Added to a question about a rebuild.
pub fn apk_own_used(path: &Path) -> String {
    format!(
        "\n\nThe Android APK used only for this instance will be read: {}",
        path.display()
    )
}

/// Fix missing's line when add-ons could be made again, but not yet.
pub const ADDONS_AFTER_BASE: &str =
    "The add-ons imported from an Android APK can be rebuilt once the base game and its overlays \
     are found: then run Fix missing again.";

pub fn apk_repair_addons(ids: &[&str]) -> String {
    format!(
        "An Android APK is needed: these add-ons were not found, or are not the ones this \
         instance expects: {}. Either set their folders with Edit, or approve a rebuild from the \
         Android APK assigned in Settings.",
        ids.join(", ")
    )
}

/// An add-on rebuilt from the right APK, and still not as pinned.
pub fn addon_still_differs(id: &str, d: &Difference) -> String {
    format!(
        "The add-on {id} was rebuilt from your Android APK, but it is still not the one this \
         instance expects, so it was not used. {}. Your files were not changed.",
        difference(d)
    )
}

pub fn addon_not_made(id: &str) -> String {
    format!(
        "The add-on {id} was not rebuilt: your Android APK gives no such add-on for this \
         instance's game."
    )
}

pub fn addon_rebuild_failed(ids: &[&str], why: &str) -> String {
    format!("Not rebuilt: {}. {why}", ids.join(", "))
}

/// `file` with the hash the recipe lists and the one found.
fn difference(d: &Difference) -> String {
    let found = d.found.as_deref().unwrap_or("no such file");
    let others = match d.others {
        0 => String::new(),
        n => format!(" ({n} more differ)"),
    };
    format!("{}: expected {}, found {found}{others}", d.file, d.expected)
}

pub fn overlay_still_differs(id: &str, dir: &Path, d: &Difference) -> String {
    format!(
        "The phone menu overlay {id} was rebuilt in {}, but it is still not the one this \
         instance expects. {}. Press Play to choose whether to use this folder anyway.",
        dir.display(),
        difference(d)
    )
}

pub fn saved_path(path: &Path) -> String {
    format!("Saved path: {}", path.display())
}

pub fn not_a_game_folder(path: &Path) -> String {
    format!(
        "{}: no HUNTDAT folder: that isn't a game folder.",
        path.display()
    )
}

pub fn create_button(n: usize) -> String {
    match n {
        0 => "Nothing to create".into(),
        1 => "Create 1 instance".into(),
        n => format!("Create {n} instances"),
    }
}

pub fn repair_missing(title: &str, path: &Path) -> String {
    format!("{title}: {} is not there any more.", path.display())
}

pub fn repair_changed(title: &str, path: &Path) -> String {
    format!(
        "{title}: {} has changed and no longer looks like that game.",
        path.display()
    )
}

pub fn recognised_as(found: &str, asked: &str) -> String {
    format!("Recognised as {found}, not {asked}.")
}

pub fn also_chosen_for(title: &str) -> String {
    format!("Also chosen for {title}; added once.")
}

pub const NOTE_DIFFERS: &str =
    "Its files differ from the original game (another version or edited); it is used as chosen.";
pub const NOTE_UNCHECKED: &str = "Not checked against the original's file list.";
pub const NOTE_APK_UNKNOWN: &str = "Not a version this launcher knows; it is used as chosen.";
pub const NOTE_NEEDS_APK: &str = "needs the APK file, not a folder.";
pub const NOTE_NOT_GAME: &str = "is not a game folder (no HUNTDAT) or an APK.";
pub const NOTE_PHONE_OVERLAY: &str =
    "was built from an APK or is the phone's menu overlay, not a base game.";
pub const NOTE_UNREADABLE: &str = "could not be read.";
