//! Session mod hashing (`hc1:`), role inference, and descriptors via [`hnet_mods`].
//!
//! Wraps `hnet-mods` for C2RS mod folders, recipes, and base installs so every
//! edition hashes and classifies mods identically.

use std::path::Path;

use hnet_mods::codes::{Kind, Role};
use hnet_mods::content::{hash_mod, hash_recipe, install_hash, HashError, HashOptions, ModHash};
use hnet_mods::decision::OwnMod;
use hnet_mods::entry::SessionModEntry;
use hnet_mods::role::{
    effective_role, EffectiveRole, FileMinimum, MultiplayerBlock, PresentationList,
};
use hnet_mods::tree::{DirTree, FileTree};

use crate::manifest::Manifest;

/// Computes the `hc1:` content hash and listing of a mod folder on disk.
pub fn hash_mod_dir(dir: &Path, loose_kind: Kind) -> Result<ModHash, HashError> {
    hash_mod(&DirTree::new(dir), &HashOptions::new(loose_kind))
}

/// Computes the `hc1:` content hash and listing of an abstract [`FileTree`].
pub fn hash_mod_tree(tree: &dyn FileTree, options: &HashOptions<'_>) -> Result<ModHash, HashError> {
    hash_mod(tree, options)
}

/// Computes the `hc1:` content hash of a C2RS recipe file on disk (`Kind::Recipe`).
pub fn hash_recipe_file(path: &Path) -> Result<ModHash, HashError> {
    let bytes = std::fs::read(path).map_err(|error| HashError::Io {
        path: path.display().to_string(),
        error,
    })?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("recipe.toml");
    hash_recipe(&bytes, name)
}

/// Computes the `hc1:` base hash of a PC game install folder (its `HUNTDAT` tree).
pub fn hash_install_dir(dir: &Path) -> Result<ModHash, HashError> {
    install_hash(&DirTree::new(dir))
}

/// Infers a C2RS mod's [`EffectiveRole`] from its `mod.toml` `[multiplayer]` block,
/// optional community-list block, presentation list, and counted file paths.
pub fn infer_mod_role(
    manifest: Option<&Manifest>,
    mod_hash: &ModHash,
    presentation: &PresentationList,
    listed: Option<&MultiplayerBlock>,
    has_scripts: bool,
) -> EffectiveRole {
    let (own_block, mut warnings) = manifest
        .map(Manifest::multiplayer_block)
        .unwrap_or_default();
    let mut min = FileMinimum::new(presentation);
    min.whole_game(mod_hash.listing.files().iter().map(|f| f.path.as_str()));
    let mut eff = effective_role(own_block.as_ref(), listed, min.minimum(), has_scripts);
    if !warnings.is_empty() {
        warnings.append(&mut eff.warnings);
        eff.warnings = warnings;
    }
    eff
}

/// Builds a [`SessionModEntry`] for a host's session mod list from a hashed C2RS mod.
///
/// Returns `None` if the effective role is [`Role::Solo`], which never enters a session.
pub fn build_session_mod_entry(
    session_id: &str,
    manifest: Option<&Manifest>,
    mod_hash: &ModHash,
    role: &EffectiveRole,
    has_scripts: bool,
) -> Option<SessionModEntry> {
    if role.role == Role::Solo {
        return None;
    }
    let name = manifest
        .map(|m| m.info.name.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(session_id);
    let version = manifest.map(|m| m.info.version.as_str()).unwrap_or("");
    let mut entry = SessionModEntry::new(
        session_id,
        name,
        version,
        mod_hash.hash,
        mod_hash.layout.kind,
        role.role,
    );
    entry.size = mod_hash.size();
    entry.role_from = role.from;
    entry.scripts = role.scripts;
    entry.has_scripts = has_scripts;
    entry.advantage = role.advantage;
    if let Some(m) = manifest {
        entry.authors = m.info.authors.clone();
        entry.features = m.engine.features.clone();
        entry.requires = m.deps.requires.clone();
        entry.conflicts = m.deps.conflicts.clone();
        if m.info.source_url.starts_with("http://") || m.info.source_url.starts_with("https://") {
            entry.homepage = m.info.source_url.clone();
        }
        let (block, _) = m.multiplayer_block();
        if let Some(b) = block {
            entry.player_settings = b.player_settings;
        }
    }
    Some(entry)
}

/// Builds an [`OwnMod`] descriptor for a joining player's local mod.
pub fn build_own_mod(
    id: &str,
    manifest: Option<&Manifest>,
    mod_hash: &ModHash,
    role: &EffectiveRole,
    enabled: bool,
    has_scripts: bool,
) -> OwnMod {
    let name = manifest
        .map(|m| m.info.name.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(id);
    let version = manifest.map(|m| m.info.version.as_str()).unwrap_or("");
    let mut own = OwnMod::new(
        id,
        name,
        version,
        mod_hash.hash,
        mod_hash.layout.kind,
        role.role,
    );
    own.advantage = role.advantage;
    own.has_scripts = has_scripts;
    own.enabled = enabled;
    if let Some(m) = manifest {
        own.requires = m.deps.requires.clone();
        own.conflicts = m.deps.conflicts.clone();
    }
    own
}

#[cfg(test)]
mod tests {
    use super::*;
    use hnet_mods::codes::{RoleFrom, Scripts};
    use hnet_mods::tree::MemTree;

    // Test vector from MULTIPLAYER-MODS 4.6.
    const VECTOR_MANIFEST: &str = r#"{"format": 1, "id": "example-raptors", "version": "1.0.0"}"#;
    const VECTOR_MAIN_LUA: &str = r#"print("hello")"#;
    const VECTOR_PNG: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    const VECTOR_HASH: &str =
        "hc1:76e24f72721de3286e92b5bd33546af3731b1b5a8b398d8257fbcc2d5c103b45";

    #[test]
    fn hc1_spec_test_vector_matches_across_line_endings_and_case() {
        let copy_a = MemTree::new()
            .with_file(
                "example-raptors/herbivores.json",
                format!("{VECTOR_MANIFEST}\n"),
            )
            .with_file(
                "example-raptors/scripts/main.lua",
                format!("{VECTOR_MAIN_LUA}\n"),
            )
            .with_file("example-raptors/assets/raptor.png", VECTOR_PNG);
        let copy_b = MemTree::new()
            .with_file(
                "Example Raptors 1.0/herbivores.json",
                format!("{VECTOR_MANIFEST}\r\n"),
            )
            .with_file(
                "Example Raptors 1.0/Scripts/main.lua",
                format!("{VECTOR_MAIN_LUA}\r\n"),
            )
            .with_file("Example Raptors 1.0/Assets/Raptor.PNG", VECTOR_PNG)
            .with_file("Example Raptors 1.0/.DS_Store", "junk");

        let Ok(a) = hash_mod_tree(&copy_a, &HashOptions::new(Kind::Hd)) else {
            panic!("copy_a should hash");
        };
        let Ok(b) = hash_mod_tree(&copy_b, &HashOptions::new(Kind::Hd)) else {
            panic!("copy_b should hash");
        };
        assert_eq!(a.layout.kind, Kind::Package);
        assert_eq!(a.hash.to_string(), VECTOR_HASH);
        assert_eq!(b.hash, a.hash);
    }

    #[test]
    fn hc1_recipe_and_install_hash_on_disk() {
        let dir = std::env::temp_dir().join(format!("c2-mods-hc1-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let huntdat = dir.join("install/HUNTDAT");
        let Ok(()) = std::fs::create_dir_all(&huntdat) else {
            panic!("create huntdat");
        };
        let Ok(()) = std::fs::write(huntdat.join("_RES.TXT"), "weapons {}\r\n") else {
            panic!("write _RES.TXT");
        };
        let Ok(install) = hash_install_dir(&dir.join("install")) else {
            panic!("hash_install_dir");
        };
        assert_eq!(install.layout.kind, Kind::C2);
        assert!(install.hash.to_string().starts_with("hc1:"));

        let recipe_path = dir.join("night.toml");
        let Ok(()) = std::fs::write(&recipe_path, "mods = []\n[recipe]\nid = \"night\"\n") else {
            panic!("write recipe");
        };
        let Ok(recipe) = hash_recipe_file(&recipe_path) else {
            panic!("hash_recipe_file");
        };
        assert_eq!(recipe.layout.kind, Kind::Recipe);
        assert_ne!(recipe.hash, install.hash);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manifest_multiplayer_block_and_role_inference() {
        let Ok(manifest) = Manifest::parse(
            r#"
[mod]
id = "hud-tweak"
name = "HUD Tweak"
version = "1.0"

[multiplayer]
role = "client"
advantage = false
player_settings = ["scale"]
"#,
        ) else {
            panic!("parse manifest");
        };
        let (block, warnings) = manifest.multiplayer_block();
        assert!(warnings.is_empty());
        let Some(block) = block else {
            panic!("expected multiplayer block");
        };
        assert_eq!(block.role, Some(Role::Client));
        assert_eq!(block.advantage, Some(false));
        assert_eq!(block.player_settings, vec!["scale".to_owned()]);

        // Presentation-only file keeps role as client.
        let menu_tree = MemTree::new().with_file("HUNTDAT/MENU/MENUM.TGA", [1u8, 2, 3]);
        let Ok(menu_hash) = hash_mod_tree(&menu_tree, &HashOptions::new(Kind::Classic)) else {
            panic!("hash menu_tree");
        };
        let role = infer_mod_role(
            Some(&manifest),
            &menu_hash,
            &PresentationList::c2_start(),
            None,
            false,
        );
        assert_eq!(role.role, Role::Client);
        assert_eq!(role.from, RoleFrom::Declared);

        // Gameplay file raises declared client role to world.
        let dino_tree = MemTree::new().with_file("HUNTDAT/DINO/RAPTOR.CAR", [1u8, 2, 3]);
        let Ok(dino_hash) = hash_mod_tree(&dino_tree, &HashOptions::new(Kind::Classic)) else {
            panic!("hash dino_tree");
        };
        let raised = infer_mod_role(
            Some(&manifest),
            &dino_hash,
            &PresentationList::c2_start(),
            None,
            false,
        );
        assert_eq!(raised.role, Role::World);
        assert_eq!(raised.scripts, Some(Scripts::Every));
        assert!(!raised.warnings.is_empty());

        let Some(entry) =
            build_session_mod_entry("hud-tweak", Some(&manifest), &dino_hash, &raised, false)
        else {
            panic!("world mod should produce SessionModEntry");
        };
        assert_eq!(entry.role, Role::World);
        assert_eq!(entry.player_settings, vec!["scale".to_owned()]);

        let own = build_own_mod("hud-tweak", Some(&manifest), &menu_hash, &role, true, false);
        assert_eq!(own.role, Role::Client);
        assert_eq!(own.advantage, Some(false));
    }
}
