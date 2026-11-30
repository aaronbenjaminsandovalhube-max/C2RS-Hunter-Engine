//! The terminal's lists, made from the original menu's columns: each tab in
//! its column's row order, with the column item behind every catalog index.
//! An item keeps the `Name #2` key of its place in the column's menu order.

use std::path::PathBuf;

use c2_core::dhc::{Catalog, Item};

use super::Column;

/// The catalog of `columns` (areas, animals, weapons, equipment; `areas`
/// the maps' files), and per tab: catalog index to the column's item index.
pub(super) fn catalog(columns: &[Column], areas: &[PathBuf]) -> (Catalog, [Vec<usize>; 4]) {
    let mut map: [Vec<usize>; 4] = Default::default();
    let mut lists: [Vec<Item>; 4] = Default::default();
    for (ci, col) in columns.iter().enumerate().take(4) {
        for &i in &col.order {
            // The names are in menu order; the rows are not, and leave
            // entries out.
            let mut it = Item::of_menu(&col.names, i, col.prices[i]);
            if ci == 0 {
                it.stem = areas
                    .get(i)
                    .and_then(|p| p.file_stem())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
            }
            lists[ci].push(it);
            map[ci].push(i);
        }
    }
    let [areas, animals, weapons, equipment] = lists;
    let cat = Catalog {
        areas,
        animals,
        weapons,
        equipment,
    };
    (cat, map)
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;
