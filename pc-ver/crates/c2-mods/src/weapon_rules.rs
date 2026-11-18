//! Recipe restrictions baked into weapon definitions, so all hunt loaders agree.
use crate::ModError;
use c2_formats::res_txt::{Block, Entry, ResTxt};
use c2_vfs::{MemBackend, Vfs};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WeaponRule {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_tranq: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_trophy: Option<bool>,
}

fn set(block: &mut Block, key: &str, enabled: bool) {
    block.entries.retain(|e| !e.key.eq_ignore_ascii_case(key));
    block.entries.push(Entry {
        key: key.into(),
        value: u8::from(enabled).to_string(),
    });
    // Conditional weapon variants must keep the instance restriction too.
    for sub in &mut block.subs {
        set(&mut sub.block, key, enabled);
    }
}

pub fn push(vfs: &mut Vfs, rules: &[WeaponRule]) -> Result<(), ModError> {
    if rules.is_empty() {
        return Ok(());
    }
    const PATH: &str = "HUNTDAT/_RES.TXT";
    let mut res = ResTxt::parse(&String::from_utf8_lossy(&vfs.read(PATH)?))?;
    let blocks = res
        .sections
        .iter_mut()
        .find(|s| s.name.eq_ignore_ascii_case("weapons"))
        .ok_or_else(|| ModError::Recipe("weapon restrictions: no weapons section".into()))?;
    let names: Vec<String> = blocks
        .blocks
        .iter()
        .map(|b| {
            b.get(&["name"]).map_or(String::new(), |n| {
                n.trim().trim_matches(['\'', '"']).to_string()
            })
        })
        .collect();
    for rule in rules {
        let Some(i) = crate::item_keys::resolve(&names, &rule.name) else {
            return Err(ModError::Recipe(format!(
                "weapon restriction {:?}: no such weapon (use \"Name #2\" for the second of a shared name)",
                rule.name
            )));
        };
        let block = &mut blocks.blocks[i];
        if let Some(v) = rule.allow_tranq {
            set(block, "c2rs_allow_tranq", v);
        }
        if let Some(v) = rule.allow_trophy {
            set(block, "c2rs_allow_trophy", v);
        }
    }
    let mut layer = MemBackend::new();
    layer.insert(PATH, res.write().into_bytes());
    vfs.push("weapon restrictions", Box::new(layer));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn named_rules_survive_resolution_and_unknown_names_fail() {
        let mut vfs = Vfs::new();
        let mut base = MemBackend::new();
        base.insert("HUNTDAT/_RES.TXT", b"weapons {\n{\n name = 'Shotgun'\n overwrite area1 {\n shots = 9\n }\n}\n{\n name = 'Rifle'\n}\n}\n".to_vec());
        vfs.push("base", Box::new(base));
        let mut rule = WeaponRule {
            name: "shotgun".into(),
            allow_tranq: Some(false),
            allow_trophy: Some(false),
        };
        push(&mut vfs, &[rule.clone()]).unwrap();
        let res = ResTxt::parse(&String::from_utf8_lossy(
            &vfs.read("HUNTDAT/_RES.TXT").unwrap(),
        ))
        .unwrap();
        let blocks = &res.sections[0].blocks;
        assert_eq!(blocks[0].get(&["c2rs_allow_tranq"]), Some("0"));
        assert_eq!(
            blocks[0].subs[0].block.get(&["c2rs_allow_trophy"]),
            Some("0")
        );
        assert_eq!(blocks[1].get(&["c2rs_allow_tranq"]), None);
        rule.name = "misspelled gun".into();
        assert!(push(&mut vfs, &[rule]).is_err());
    }

    fn dup_vfs() -> Vfs {
        let mut vfs = Vfs::new();
        let mut base = MemBackend::new();
        base.insert("HUNTDAT/_RES.TXT", b"weapons {\n{\n name = 'Revolver'\n}\n{\n name = 'Pistol'\n}\n{\n name = 'Revolver'\n}\n}\n".to_vec());
        vfs.push("base", Box::new(base));
        vfs
    }

    fn rule(name: &str) -> WeaponRule {
        WeaponRule {
            name: name.into(),
            allow_tranq: Some(false),
            ..Default::default()
        }
    }

    fn flags(vfs: &Vfs) -> Vec<Option<String>> {
        let res = ResTxt::parse(&String::from_utf8_lossy(
            &vfs.read("HUNTDAT/_RES.TXT").unwrap(),
        ))
        .unwrap();
        res.sections[0]
            .blocks
            .iter()
            .map(|b| b.get(&["c2rs_allow_tranq"]).map(String::from))
            .collect()
    }

    #[test]
    fn numbered_rule_hits_only_that_occurrence() {
        let mut vfs = dup_vfs();
        push(&mut vfs, &[rule("Revolver #2")]).unwrap();
        assert_eq!(flags(&vfs), [None, None, Some("0".into())]);
        let mut vfs = dup_vfs();
        push(&mut vfs, &[rule("Revolver")]).unwrap();
        assert_eq!(flags(&vfs), [Some("0".into()), None, None]);
        assert!(push(&mut dup_vfs(), &[rule("Revolver #3")]).is_err());
        assert!(push(&mut dup_vfs(), &[rule("Revolver #0")]).is_err());
    }

    #[test]
    fn rules_round_trip_through_toml() {
        let r = crate::recipe::Recipe::parse(
            "[settings]\nmenu = \"mod\"\n[[settings.weapon_restrictions]]\nname = \"Revolver #2\"\nallow_tranq = false\n",
        )
        .unwrap();
        let back = crate::recipe::Recipe::parse(&r.to_toml()).unwrap();
        assert_eq!(
            back.settings.weapon_restrictions,
            r.settings.weapon_restrictions
        );
        assert_eq!(back.settings.weapon_restrictions[0].name, "Revolver #2");
    }
}
