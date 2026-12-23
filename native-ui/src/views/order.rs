//! The order of the entries in a folder.
use super::{Entry, look::Order};
use std::{cmp::Ordering, ffi::OsString, path::Path, sync::Arc};

/// Compares names as people read them: without case, and numbers by value.
#[derive(PartialEq, Eq)]
pub(super) struct NameKey {
    folded: String,
    name: OsString,
}

impl NameKey {
    pub fn new(path: &Path) -> Self {
        let name = path.file_name().unwrap_or_default().to_owned();
        Self {
            folded: name.to_string_lossy().to_lowercase(),
            name,
        }
    }
}

impl Ord for NameKey {
    fn cmp(&self, other: &Self) -> Ordering {
        natural(&self.folded, &other.folded).then_with(|| self.name.cmp(&other.name))
    }
}

impl PartialOrd for NameKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// UTF-8 bytes sort like their characters.
fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.as_bytes(), b.as_bytes());
    loop {
        match (a, b) {
            ([x, ..], [y, ..]) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let (m, n);
                (m, a) = number(a);
                (n, b) = number(b);
                let order = m.len().cmp(&n.len()).then_with(|| m.cmp(n));
                if order.is_ne() {
                    return order;
                }
            }
            ([x, rest_a @ ..], [y, rest_b @ ..]) if x == y => (a, b) = (rest_a, rest_b),
            _ => return a.cmp(b),
        }
    }
}

/// The digits without leading zeros, and the text after them.
fn number(text: &[u8]) -> (&[u8], &[u8]) {
    let end = text
        .iter()
        .position(|c| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let (digits, rest) = text.split_at(end);
    let start = digits.iter().take_while(|c| **c == b'0').count();
    (&digits[start..], rest)
}

/// What one entry shows in the sorted column. A column never mixes kinds.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Value {
    Number(u64),
    Time(std::time::SystemTime),
    Text(String),
}

pub(super) fn is_hidden(name: &std::ffi::OsStr) -> bool {
    name.as_encoded_bytes().starts_with(b".")
}

/// Positions of the visible entries in display order. Entries without a value
/// come last in both directions, and equal ones stay in the order of their names.
pub(super) fn arrange(
    entries: &[Arc<Entry>],
    order: Order,
    value: impl Fn(usize) -> Option<Value>,
) -> Vec<u32> {
    // A number of items and a number of bytes cannot be compared.
    let group = order.folders_first || order.key == super::look::Column::Size;
    let direct = |o: Ordering| if order.descending { o.reverse() } else { o };
    let mut rows: Vec<_> = entries
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            (
                group && !entry.is_dir,
                value(i),
                NameKey::new(&entry.path),
                i,
            )
        })
        .filter(|(.., name, _)| order.hidden || !is_hidden(&name.name))
        .collect();
    rows.sort_unstable_by(|a, b| {
        a.0.cmp(&b.0).then_with(|| match (&a.1, &b.1) {
            (None, None) if order.key == super::look::Column::Name => direct(a.2.cmp(&b.2)),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (x, y) => direct(x.cmp(y)).then_with(|| a.2.cmp(&b.2)),
        })
    });
    rows.into_iter().map(|(.., i)| i as u32).collect()
}

#[cfg(test)]
mod tests {
    use super::super::look::{Column, Look};
    use super::*;

    fn entries(names: &[&str]) -> Vec<Arc<Entry>> {
        names
            .iter()
            .map(|name| {
                Arc::new(Entry {
                    inode: 1,
                    details: None,
                    path: Path::new("/x").join(name.trim_end_matches('/')),
                    is_dir: name.ends_with('/'),
                    link: false,
                })
            })
            .collect()
    }

    fn sorted<'a>(
        names: &[&'a str],
        order: Order,
        value: impl Fn(usize) -> Option<Value>,
    ) -> Vec<&'a str> {
        arrange(&entries(names), order, value)
            .into_iter()
            .map(|i| names[i as usize])
            .collect()
    }

    #[test]
    fn names_sort_without_case_and_by_the_value_of_numbers() {
        let names = [
            "file10",
            "File2",
            "file02",
            "b/",
            "file1.txt",
            ".git-blame",
            "A/",
            "图10",
            "图9",
        ];
        let mut order = Look::default().order();
        assert_eq!(
            sorted(&names, order, |_| None),
            [
                "A/",
                "b/",
                ".git-blame",
                "file1.txt",
                "File2",
                "file02",
                "file10",
                "图9",
                "图10"
            ]
        );
        order.descending = true;
        order.hidden = false;
        assert_eq!(
            sorted(&names, order, |_| None),
            [
                "b/",
                "A/",
                "图10",
                "图9",
                "file10",
                "file02",
                "File2",
                "file1.txt"
            ]
        );
        order.folders_first = false;
        assert_eq!(sorted(&names, order, |_| None).last(), Some(&"A/"));
    }

    #[test]
    fn missing_values_stay_last_and_ties_follow_the_name() {
        let names = ["c", "b", "a", "d"];
        let values = [Some(2), Some(1), Some(1), None];
        let mut order = Order {
            key: Column::HardLinks,
            ..Look::default().order()
        };
        let value = |i: usize| values[i].map(Value::Number);
        assert_eq!(sorted(&names, order, value), ["a", "b", "c", "d"]);
        order.descending = true;
        assert_eq!(sorted(&names, order, value), ["c", "a", "b", "d"]);
    }
}
