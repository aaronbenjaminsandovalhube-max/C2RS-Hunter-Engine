//! Which entry `Name #2` means in a hunt menu: the second one of that name
//! in the game's menu order, the entries added after the menu's own (roaming
//! add-ons) following it. A key ([`c2_formats::item_keys`]) is made from
//! that whole list, before a front end sorts it, leaves entries out or cuts
//! it short, and the catalog item carries it ([`Item::key`]).

use alloc::borrow::Cow;

use c2_formats::item_keys::key_at;

use super::{Catalog, Item, Tab};

impl Item {
    /// Entry `i` of `menu` (a whole list in the game's menu order), priced
    /// and carrying its key: for a front end that lists entries in another
    /// order or leaves some out.
    pub fn of_menu<S: AsRef<str>>(menu: &[S], i: usize, price: i32) -> Item {
        Item {
            key: key_at(menu, i),
            ..Item::new(menu.get(i).map_or("", AsRef::as_ref), price)
        }
    }
}

impl Catalog {
    /// The key the rules know item `i` of `tab` by: the one it carries,
    /// else the one its place gives it (a list in the game's menu order).
    /// Empty past the list's end.
    pub fn key(&self, tab: Tab, i: usize) -> Cow<'_, str> {
        let list = self.list(tab);
        match list.get(i) {
            Some(it) if !it.key.is_empty() => Cow::Borrowed(&it.key),
            _ => Cow::Owned(key_at(list, i)),
        }
    }
}
