//! The setup pages' hexagon grids by item: a grid is laid out over the items
//! listed, but drawn, tapped and given pictures by item index, so a hidden
//! item takes no place and a tap never lands on another one.
//! Pure (no GPU, no pack), so `c2-cook` runs its tests on the host.

/// One cell of a hexagon grid: centre and radius.
pub type Cell = (f32, f32, f32);

/// The cell of an item that is not on the page shown (radius 0: not drawn,
/// never hit).
pub const OFF_PAGE: Cell = (-1000.0, -1000.0, 0.0);

/// A cell for each of `items` items: item `shown[k]` takes `cells[k]`, the
/// grid laid out over the `shown` ones; every other item takes none.
pub fn by_item(shown: &[usize], cells: &[Cell], items: usize) -> Vec<Cell> {
    let mut v = vec![OFF_PAGE; items];
    for (&i, &cell) in shown.iter().zip(cells) {
        if let Some(c) = v.get_mut(i) {
            *c = cell;
        }
    }
    v
}

/// The gear page's items listed, in its grid's order: the listed weapons
/// (of `weapons`), every one of the `equip` accessories, then extra ammo.
/// An item is its weapon index, `weapons` + its accessory index, or
/// `weapons + equip` for the ammo.
pub fn gear_items(listed: &[usize], weapons: usize, equip: usize) -> Vec<usize> {
    listed
        .iter()
        .copied()
        .chain(weapons..=weapons + equip)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(n: usize) -> Vec<Cell> {
        (0..n).map(|k| (k as f32 * 40.0, 20.0, 18.0)).collect()
    }

    #[test]
    fn the_listed_items_close_up_and_keep_their_indices() {
        // Item 1 of four is hidden: the others take the first three places.
        let places = cells(3);
        let v = by_item(&[0, 2, 3], &places, 4);
        assert_eq!(v, [places[0], OFF_PAGE, places[1], places[2]]);
    }

    #[test]
    fn items_past_the_page_and_an_empty_list_take_no_cell() {
        let mut places = cells(2);
        places.push(OFF_PAGE);
        let v = by_item(&[1, 2, 4], &places, 6);
        assert_eq!(v.iter().filter(|c| c.2 > 0.0).count(), 2);
        assert_eq!((v[1], v[2], v[4]), (places[0], places[1], OFF_PAGE));
        assert_eq!(by_item(&[], &[], 3), [OFF_PAGE; 3]);
    }

    #[test]
    fn gear_follows_the_listed_weapons() {
        // Three weapons, the second hidden, two accessories and the ammo.
        assert_eq!(gear_items(&[0, 2], 3, 2), [0, 2, 3, 4, 5]);
        // Every weapon hidden: the gear and the ammo stay.
        assert_eq!(gear_items(&[], 3, 2), [3, 4, 5]);
    }
}
