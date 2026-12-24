//! What this version does not understand in settings.json. A newer version may
//! have written it, so it stays in the file.
use serde_json::{Map, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kept {
    /// An unknown entry, or a value that does not fit.
    Whole(Value),
    /// Entries of an object that is otherwise in use.
    Parts(Entries),
    /// Items of a list that is otherwise in use.
    Items(Vec<Value>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entries(pub BTreeMap<String, Kept>);

impl Entries {
    /// Take out what does not fit, as little as possible.
    pub fn split(
        entries: &mut Map<String, Value>,
        fits: &dyn Fn(Map<String, Value>) -> bool,
    ) -> Self {
        let mut kept = BTreeMap::new();
        for (key, mut value) in std::mem::take(entries) {
            let one = |value: Value| fits(Map::from_iter([(key.clone(), value)]));
            if one(value.clone()) {
                entries.insert(key, value);
                continue;
            }
            let whole = value.clone();
            let part = match &mut value {
                Value::Object(inner) => {
                    Some(Kept::Parts(Self::split(inner, &|part| one(part.into()))))
                }
                Value::Array(items) => Some(Kept::Items(
                    items
                        .extract_if(.., |item| !one(vec![item.clone()].into()))
                        .collect(),
                )),
                _ => None,
            };
            match part {
                Some(part) if one(value.clone()) => {
                    kept.insert(key.clone(), part);
                    entries.insert(key, value);
                }
                _ => {
                    kept.insert(key, Kept::Whole(whole));
                }
            }
        }
        Self(kept)
    }

    /// Put everything back. A setting that no longer has its fallback was
    /// changed and wins.
    pub fn put_back(&self, entries: &mut Map<String, Value>, fallback: &Value) {
        for (key, kept) in &self.0 {
            if let Kept::Whole(value) = kept {
                if entries.get(key).is_none_or(|now| *now == fallback[key]) {
                    entries.insert(key.clone(), value.clone());
                }
                continue;
            }
            match (kept, entries.get_mut(key)) {
                (Kept::Parts(parts), Some(Value::Object(inner))) => {
                    parts.put_back(inner, &fallback[key]);
                }
                (Kept::Items(items), Some(Value::Array(list))) => {
                    list.extend(items.iter().cloned());
                }
                _ => {}
            }
        }
    }

    /// What was not there before.
    pub fn since(&self, old: &Self) -> Self {
        let new = self.0.iter().filter_map(|(key, kept)| {
            let new = match (kept, old.0.get(key)) {
                (Kept::Parts(now), Some(Kept::Parts(old))) => {
                    let new = now.since(old);
                    (!new.0.is_empty()).then_some(Kept::Parts(new))
                }
                (Kept::Items(now), Some(Kept::Items(old))) => {
                    let mut new = now.clone();
                    new.retain(|item| !old.contains(item));
                    (!new.is_empty()).then_some(Kept::Items(new))
                }
                (now, old) => (old != Some(now)).then(|| now.clone()),
            };
            Some((key.clone(), new?))
        });
        Self(new.collect())
    }

    pub fn names(&self) -> Vec<String> {
        let names = self.0.iter().flat_map(|(key, kept)| match kept {
            Kept::Parts(parts) => {
                let parts = parts.names().into_iter();
                parts
                    .map(|part| format!("{key}.{part}"))
                    .collect::<Vec<_>>()
            }
            _ => vec![key.clone()],
        });
        names.collect()
    }
}
