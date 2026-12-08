//! A voucher's unknown imported fields (rule A9), held behind one pointer, and no pointer while
//! there are none (round s64, memory at 1,000,000 vouchers). Almost every voucher has none; a
//! `BTreeMap` costs three words in the voucher even when empty, this costs one.
//!
//! The stored form is the same as a `BTreeMap`'s: a map of name to value, `{}` when there are
//! none. Two sets of fields are equal when their maps are, so no fields is one value however it
//! was made, and a stored `{}` reads back as no pointer at all.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Deref;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The map every empty [`ExtraFields`] reads as.
static EMPTY: BTreeMap<String, String> = BTreeMap::new();

/// Unknown imported fields, name to value, kept unchanged. Read them as a map; change them with
/// [`ExtraFields::insert`], [`ExtraFields::remove`] and [`ExtraFields::with_map`].
#[allow(
    clippy::box_collection,
    reason = "the point: one pointer in the voucher, where a map would take three words"
)]
#[derive(Clone, Default)]
pub struct ExtraFields(Option<Box<BTreeMap<String, String>>>);

impl ExtraFields {
    /// No fields, which holds no memory.
    #[must_use]
    pub const fn new() -> Self {
        ExtraFields(None)
    }

    /// The fields as a map.
    #[must_use]
    pub fn as_map(&self) -> &BTreeMap<String, String> {
        self.0.as_deref().unwrap_or(&EMPTY)
    }

    /// Sets a field, returning its earlier value.
    pub fn insert(&mut self, name: String, value: String) -> Option<String> {
        self.with_map(|m| m.insert(name, value))
    }

    /// Removes a field, returning its value.
    pub fn remove(&mut self, name: &str) -> Option<String> {
        self.with_map(|m| m.remove(name))
    }

    /// Changes the fields through the map; no fields left means no pointer again.
    pub fn with_map<R>(&mut self, change: impl FnOnce(&mut BTreeMap<String, String>) -> R) -> R {
        let mut map = self.0.take().map_or_else(BTreeMap::new, |b| *b);
        let out = change(&mut map);
        *self = ExtraFields::from(map);
        out
    }

    /// The fields as a map, taken out.
    #[must_use]
    pub fn into_map(self) -> BTreeMap<String, String> {
        self.0.map_or_else(BTreeMap::new, |b| *b)
    }
}

impl Deref for ExtraFields {
    type Target = BTreeMap<String, String>;
    fn deref(&self) -> &Self::Target {
        self.as_map()
    }
}

impl From<BTreeMap<String, String>> for ExtraFields {
    fn from(map: BTreeMap<String, String>) -> Self {
        if map.is_empty() {
            ExtraFields(None)
        } else {
            ExtraFields(Some(Box::new(map)))
        }
    }
}

impl FromIterator<(String, String)> for ExtraFields {
    fn from_iter<I: IntoIterator<Item = (String, String)>>(iter: I) -> Self {
        ExtraFields::from(iter.into_iter().collect::<BTreeMap<_, _>>())
    }
}

impl Extend<(String, String)> for ExtraFields {
    fn extend<I: IntoIterator<Item = (String, String)>>(&mut self, iter: I) {
        self.with_map(|m| m.extend(iter));
    }
}

impl<'a> IntoIterator for &'a ExtraFields {
    type Item = (&'a String, &'a String);
    type IntoIter = std::collections::btree_map::Iter<'a, String, String>;
    fn into_iter(self) -> Self::IntoIter {
        self.as_map().iter()
    }
}

impl fmt::Debug for ExtraFields {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_map().fmt(f)
    }
}

impl PartialEq for ExtraFields {
    fn eq(&self, other: &Self) -> bool {
        self.as_map() == other.as_map()
    }
}

impl Eq for ExtraFields {}

impl PartialEq<BTreeMap<String, String>> for ExtraFields {
    fn eq(&self, other: &BTreeMap<String, String>) -> bool {
        self.as_map() == other
    }
}

impl Serialize for ExtraFields {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.as_map().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ExtraFields {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        BTreeMap::<String, String>::deserialize(deserializer).map(ExtraFields::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_fields_hold_no_pointer_however_made() {
        let mut f = ExtraFields::from(BTreeMap::new());
        assert!(f.0.is_none());
        f.insert("A".to_owned(), "1".to_owned());
        assert!(f.0.is_some());
        assert_eq!(f.remove("A"), Some("1".to_owned()));
        assert!(f.0.is_none());
        assert_eq!(f, ExtraFields::new());
    }
}
