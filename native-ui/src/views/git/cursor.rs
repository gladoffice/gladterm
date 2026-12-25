//! What the keyboard selected in a list of Git. It names the item instead of its
//! place, so that a refresh cannot put another item under Enter or Space.
use std::cmp::Ordering;

pub(in crate::views) struct Cursor<K>(Option<K>);

impl<K> Default for Cursor<K> {
    fn default() -> Self {
        Self(None)
    }
}

/// Where the selection is in the list as it is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    At(usize),
    /// The item is gone. The next one has this index.
    Gone(usize),
}

impl<K> Cursor<K> {
    pub fn new(item: Option<K>) -> Self {
        Self(item)
    }

    pub fn set(&mut self, item: K) {
        self.0 = Some(item);
    }

    pub fn get(&self) -> Option<&K> {
        self.0.as_ref()
    }

    pub fn is(&self, same: impl FnOnce(&K) -> bool) -> bool {
        self.0.as_ref().is_some_and(same)
    }

    /// Find the selection. `order` compares an item of the list with it. In a
    /// list without an order, each other item is `Greater`.
    pub(super) fn place(
        &self,
        count: usize,
        order: impl Fn(usize, &K) -> Ordering,
    ) -> Option<Place> {
        let selected = self.0.as_ref()?;
        let mut next = None;
        for index in 0..count {
            match order(index, selected) {
                Ordering::Equal => return Some(Place::At(index)),
                Ordering::Greater => _ = next.get_or_insert(index),
                Ordering::Less => {}
            }
        }
        Some(Place::Gone(next.unwrap_or(count)))
    }
}

/// The item that a movement key leads to.
pub(super) fn step(
    key: &str,
    place: Option<Place>,
    count: usize,
    page: impl FnOnce() -> usize,
) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let back = |n: usize| match place {
        None => last,
        Some(Place::At(i) | Place::Gone(i)) => i.saturating_sub(n).min(last),
    };
    let ahead = |n: usize| match place {
        None => 0,
        Some(Place::At(i)) => (i + n).min(last),
        Some(Place::Gone(i)) => (i + n - 1).min(last),
    };
    Some(match key {
        "up" => back(1),
        "down" => ahead(1),
        "pageup" => back(page()),
        "pagedown" => ahead(page()),
        "home" => 0,
        "end" => last,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(cursor: &Cursor<&str>, items: &[&str]) -> Option<Place> {
        cursor.place(items.len(), |i, selected| items[i].cmp(selected))
    }

    #[test]
    fn a_selection_follows_its_item_and_never_takes_another() {
        let cursor = Cursor::new(Some("c"));
        assert_eq!(place(&cursor, &["b", "c", "d"]), Some(Place::At(1)));
        assert_eq!(place(&cursor, &["a", "b", "c"]), Some(Place::At(2)));
        // An item that disappeared leaves nothing to act on.
        assert_eq!(place(&cursor, &["a", "b", "d"]), Some(Place::Gone(2)));
        assert_eq!(place(&cursor, &["a"]), Some(Place::Gone(1)));
        assert_eq!(place(&cursor, &[]), Some(Place::Gone(0)));
        assert_eq!(place(&Cursor::default(), &["a"]), None);
    }

    #[test]
    fn a_list_without_an_order_starts_again() {
        let commits = ["new", "old"];
        let order = |i: usize, id: &&str| {
            if commits[i] == *id {
                Ordering::Equal
            } else {
                Ordering::Greater
            }
        };
        assert_eq!(Cursor::new(Some("old")).place(2, order), Some(Place::At(1)));
        let gone = Cursor::new(Some("gone")).place(2, order);
        assert_eq!(step("down", gone, 2, || 1), Some(0));
    }

    #[test]
    fn keys_continue_beside_an_item_that_is_gone() {
        let go = |key, place, count| step(key, place, count, || 10);
        assert_eq!(go("down", None, 5), Some(0));
        assert_eq!(go("up", None, 5), Some(4));
        assert_eq!(go("down", Some(Place::At(4)), 5), Some(4));
        assert_eq!(go("up", Some(Place::At(0)), 5), Some(0));
        assert_eq!(go("down", Some(Place::Gone(2)), 5), Some(2));
        assert_eq!(go("up", Some(Place::Gone(2)), 5), Some(1));
        assert_eq!(go("down", Some(Place::Gone(5)), 5), Some(4));
        assert_eq!(go("up", Some(Place::Gone(9)), 5), Some(4));
        assert_eq!(go("pagedown", Some(Place::At(1)), 50), Some(11));
        assert_eq!(go("pageup", Some(Place::At(1)), 50), Some(0));
        assert_eq!(go("end", Some(Place::At(1)), 50), Some(49));
        assert_eq!(go("x", None, 5), None);
        assert_eq!(go("down", None, 0), None);
    }
}
