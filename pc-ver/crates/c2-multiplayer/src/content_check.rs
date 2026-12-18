//! Whether a client's game has the host's content.
//!
//! Host and client must run the same recipe: species are found by content id,
//! but weapons are picked by their place in the id table, so a different
//! weapon list silently gives the wrong gun. The check compares the host's id
//! table with the client's own before the hunt and names what differs.

use hnet_proto::msg::{IdKind, IdTable};

/// The most differences listed.
const MAX_LISTED: usize = 4;

fn ids_of(table: &IdTable, kind: IdKind) -> Vec<&str> {
    table
        .entries
        .iter()
        .filter(|e| e.kind == kind)
        .map(|e| e.id.as_str())
        .collect()
}

/// What the client's `local` table lacks of the `host`'s: species it has no id
/// for, and weapons that sit in a different place.
pub fn mismatches(host: &IdTable, local: &IdTable) -> Vec<String> {
    let mut out = Vec::new();
    let local_species = ids_of(local, IdKind::Species);
    for id in ids_of(host, IdKind::Species) {
        if !local_species.contains(&id) {
            out.push(format!("dinosaur {id}"));
        }
    }
    let local_weapons = ids_of(local, IdKind::Weapon);
    for (i, id) in ids_of(host, IdKind::Weapon).into_iter().enumerate() {
        match local_weapons.get(i) {
            Some(&mine) if mine == id => {}
            Some(&mine) => out.push(format!("weapon {id} (yours: {mine})")),
            None => out.push(format!("weapon {id}")),
        }
    }
    out
}

/// A line for the player: what differs and what to do.
pub fn explain(differences: &[String]) -> Option<String> {
    if differences.is_empty() {
        return None;
    }
    let shown = differences
        .iter()
        .take(MAX_LISTED)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let more = differences.len().saturating_sub(MAX_LISTED);
    let more = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    Some(format!(
        "Different recipe from the host: {shown}{more}. Use the host's recipe to join."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hnet_proto::msg::{IdEntry, BASE_GAME_MOD};
    use hnet_proto::types::ContentId;

    fn table(species: &[&str], weapons: &[&str]) -> IdTable {
        let entry = |kind, id: &str| IdEntry {
            kind,
            mod_index: BASE_GAME_MOD,
            id: ContentId::new(id).expect("id"),
            species: None,
        };
        let mut entries: Vec<IdEntry> = species.iter().map(|s| entry(IdKind::Species, s)).collect();
        entries.extend(weapons.iter().map(|w| entry(IdKind::Weapon, w)));
        IdTable { entries }
    }

    #[test]
    fn the_same_recipe_matches_and_extra_local_content_is_fine() {
        let host = table(&["c2:rex", "c2:para"], &["c2:rifle", "c2:bow"]);
        assert!(mismatches(&host, &host).is_empty());
        let mine = table(
            &["c2:rex", "c2:para", "c2:raptor"],
            &["c2:rifle", "c2:bow", "c2:gun"],
        );
        assert!(mismatches(&host, &mine).is_empty());
        assert_eq!(explain(&[]), None);
    }

    #[test]
    fn a_missing_dinosaur_or_a_moved_weapon_is_named() {
        let host = table(&["c2:rex", "c2:modsaur"], &["c2:rifle", "c2:bow"]);
        let mine = table(&["c2:rex"], &["c2:bow", "c2:rifle"]);
        let d = mismatches(&host, &mine);
        assert_eq!(
            d,
            vec![
                "dinosaur c2:modsaur".to_owned(),
                "weapon c2:rifle (yours: c2:bow)".to_owned(),
                "weapon c2:bow (yours: c2:rifle)".to_owned(),
            ]
        );
        let line = explain(&d).expect("a message");
        assert!(line.contains("c2:modsaur") && line.contains("host's recipe"));
    }

    #[test]
    fn a_short_local_weapon_list_and_a_long_difference_list_are_handled() {
        let host = table(&[], &["a:1", "a:2", "a:3", "a:4", "a:5", "a:6"]);
        let d = mismatches(&host, &table(&[], &[]));
        assert_eq!(d.len(), 6);
        assert!(explain(&d).expect("message").contains("and 2 more"));
    }

    #[test]
    fn a_joined_client_compares_the_hosts_table_it_received() {
        use crate::host::tests::{connect_virtual_hunter, pump_host_and_clients, test_id_table};
        use crate::host::{HostAdapter, HostAdapterConfig};
        use crate::sim::{SimClock, VirtualNet};
        use crate::synthetic::{SyntheticBase, SYNTHETIC_SPECIES};
        use hnet_proto::types::{Engine, Ref};

        let clock = SimClock::new();
        let net = VirtualNet::new();
        let host_addr = "127.0.0.1:29260".parse().expect("addr");
        let host_sock = net.bind(host_addr).expect("bind");
        let mut base = SyntheticBase::new().expect("base");
        let host_ids = test_id_table(&SYNTHETIC_SPECIES, &["c2:area1"], &["c2:rifle", "c2:bow"]);
        let cfg = HostAdapterConfig::classic("Rec", "Host", "0.11.0", [7u8; 32], host_ids.clone());
        let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open");
        host.set_ground(Box::new(base.terrain.clone()));
        let mut client = connect_virtual_hunter(
            &net,
            &clock,
            host_addr,
            "127.0.0.1:40260".parse().expect("addr"),
            "Rec",
            Engine::Classic,
            "c2",
            [7u8; 32],
        );
        let mut herd = c2_core::dino::Herd::default();
        let ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(s, _)| *s).collect();
        pump_host_and_clients(
            &mut host,
            &mut [(&mut client, &mut herd)],
            &mut base.hunt,
            &base.area,
            &base.terrain,
            &ids,
            &[Ref(0)],
            &clock,
            40,
        );
        let received = client.client().ids().expect("the host's table").clone();
        assert!(mismatches(&received, &host_ids).is_empty());
        let other = test_id_table(&SYNTHETIC_SPECIES, &["c2:area1"], &["c2:bow"]);
        let d = mismatches(&received, &other);
        assert!(d.iter().any(|l| l.contains("c2:rifle")), "{d:?}");
    }
}
