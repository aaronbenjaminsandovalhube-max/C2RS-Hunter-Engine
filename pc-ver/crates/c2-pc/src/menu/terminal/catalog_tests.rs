//! The terminal's and the Advanced DHC OS UI's lists mean by `Name #2` what
//! the original menu's means: the second entry of that name in the game's
//! menu order. Made-up columns, so these need no game data or GPU.

use c2_core::dhc::{island_allows_at, island_hides_at, Dhc, Limits, Rules, Tab};

use super::*;

/// A column of `items` (name, price; menu order), rows cheapest first,
/// without those in `unlisted`.
fn column(items: &[(&str, i32)], unlisted: &[usize]) -> Column {
    let mut order: Vec<usize> = (0..items.len()).filter(|i| !unlisted.contains(i)).collect();
    order.sort_by_key(|&i| items[i].1);
    Column {
        rect: (0.0, 0.0, 100.0, 100.0),
        names: items.iter().map(|i| i.0.to_string()).collect(),
        prices: items.iter().map(|i| i.1).collect(),
        pics: Vec::new(),
        texts: Vec::new(),
        texts_us: Vec::new(),
        scroll: 0,
        order,
    }
}

/// Weapons priced out of menu order; animals whose first Raptor is left off
/// the rows, ahead of the two others.
fn columns() -> Vec<Column> {
    vec![
        column(&[("Fern Valley", 0), ("Ravan", 0)], &[]),
        column(
            &[("Raptor", 90), ("Raptor", 50), ("Dodo", 10), ("Raptor", 5)],
            &[0],
        ),
        column(&[("Rifle", 300), ("Pistol", 10), ("Rifle", 50)], &[]),
        column(&[("Radar", 30)], &[]),
    ]
}

#[test]
fn each_row_keeps_its_name_price_and_column_item() {
    let columns = columns();
    let areas = [PathBuf::from("AREA1.MAP"), PathBuf::from("AREA2.MAP")];
    let (cat, map) = catalog(&columns, &areas);
    assert_eq!(map[1], [3, 2, 1]);
    assert_eq!(map[2], [1, 2, 0]);
    for tab in Tab::ALL {
        let col = &columns[tab.index()];
        let got: Vec<_> = cat
            .list(tab)
            .iter()
            .map(|it| (it.name.clone(), it.price))
            .collect();
        let want: Vec<_> = map[tab.index()]
            .iter()
            .map(|&i| (col.names[i].clone(), col.prices[i]))
            .collect();
        assert_eq!(got, want, "{tab:?}");
    }
    assert_eq!(cat.areas[1].stem, "AREA2");
}

#[test]
fn the_catalog_hides_and_issues_what_the_original_menu_does() {
    let columns = columns();
    let areas = [PathBuf::from("AREA1.MAP"), PathBuf::from("AREA2.MAP")];
    let (cat, map) = catalog(&columns, &areas);
    let rules = Rules {
        dhc: Some(Dhc::parse(
            b"island AREA1\nhide animal Raptor #2\nhide weapon Rifle #2\n\
              island AREA2\nanimal Raptor #2\nweapon Rifle #2\n",
        )),
        limits: Limits::default(),
    };
    for area in 0..2 {
        let island = rules.island(&cat, area);
        for tab in [Tab::Targets, Tab::Arms] {
            let names = &columns[tab.index()].names;
            for (c, &i) in map[tab.index()].iter().enumerate() {
                assert_eq!(
                    rules.hides(&cat, area, tab, c),
                    island_hides_at(island, tab, names, i),
                    "hidden: area {area}, {tab:?}, item {i}"
                );
                assert_eq!(
                    rules.allows(&cat, area, tab, c),
                    island_allows_at(island, tab, names, i),
                    "issued: area {area}, {tab:?}, item {i}"
                );
            }
        }
    }
    // Menu item 1 is the second Raptor, menu item 2 the second Rifle.
    let shown = |tab: Tab| -> Vec<usize> {
        rules
            .listed(&cat, 0, tab)
            .into_iter()
            .map(|c| map[tab.index()][c])
            .collect()
    };
    assert_eq!(shown(Tab::Targets), [3, 2]);
    assert_eq!(shown(Tab::Arms), [1, 0]);
}
