//! The collections [`crate::Books`] holds its vouchers, postings and stock movements in (round
//! s31). A copy of either shares every part with the original; a change afterwards copies only the
//! part it touches, at most [`CHUNK`] times two items. So handing the books of a large company to
//! a screen costs next to nothing, and a save made while a screen still holds them copies a few
//! hundred items, not the books.
//!
//! Neither offers indexing with `[]`, which would panic on a missing item: use `get`.
//!
//! Both keep their items in order in parts ("chunks") of at most `2 * CHUNK` items, none empty.
//! Where the parts begin is not part of what they hold: two collections with the same items in
//! the same order are equal however they are split.

use std::collections::BTreeMap;
use std::fmt;
use std::iter::FusedIterator;
use std::ops::{Bound, RangeBounds};
use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Items per part when a collection is built; a part that grows past twice this is split.
pub const CHUNK: usize = 512;

/// Splits `items` into parts of [`CHUNK`] items, the last part holding the rest.
///
/// The parts are cut from the end, and the list they are cut from gives back its room as it
/// shrinks, so the items are not held twice over while they are split (round s60: memory at
/// 1,000,000 vouchers). Each part holds no spare room.
fn chunked<T>(mut items: Vec<T>) -> Vec<Arc<Vec<T>>> {
    let mut parts = Vec::with_capacity(items.len().div_ceil(CHUNK));
    while !items.is_empty() {
        let rest = items.len() % CHUNK;
        let size = if rest == 0 { CHUNK } else { rest };
        let at = items.len().saturating_sub(size);
        parts.push(Arc::new(items.split_off(at)));
        // Give the room back once a quarter of it is unused: each item is moved at most a few
        // times where the allocator copies on shrinking, and none where it does not.
        if items.capacity().saturating_sub(items.len()) >= items.capacity() / 4 {
            items.shrink_to_fit();
        }
    }
    parts.reverse();
    parts
}

/// Parts of [`CHUNK`] items taken from `items` as they come, the last part holding the rest.
/// Nothing beyond the part being filled is held, so a collection is never held twice over.
fn chunked_from<T>(items: impl IntoIterator<Item = T>) -> Vec<Arc<Vec<T>>> {
    let mut items = items.into_iter();
    let mut parts = Vec::new();
    loop {
        let mut part: Vec<T> = items.by_ref().take(CHUNK).collect();
        if part.is_empty() {
            break;
        }
        let full = part.len() == CHUNK;
        part.shrink_to_fit();
        parts.push(Arc::new(part));
        if !full {
            break;
        }
    }
    parts
}

/// Where each part begins: `starts[i]` items come before part `i`.
fn starts_of<T>(parts: &[Arc<Vec<T>>]) -> Vec<usize> {
    let mut at = 0_usize;
    parts
        .iter()
        .map(|p| {
            let start = at;
            at = at.saturating_add(p.len());
            start
        })
        .collect()
}

/// The items of `parts`, in order, by reference.
pub struct Iter<'a, T> {
    parts: std::slice::Iter<'a, Arc<Vec<T>>>,
    front: std::slice::Iter<'a, T>,
    back: std::slice::Iter<'a, T>,
    left: usize,
}

impl<'a, T> Iter<'a, T> {
    fn new(parts: &'a [Arc<Vec<T>>], len: usize) -> Self {
        Iter {
            parts: parts.iter(),
            front: [].iter(),
            back: [].iter(),
            left: len,
        }
    }
}

impl<T> Clone for Iter<'_, T> {
    fn clone(&self) -> Self {
        Iter {
            parts: self.parts.clone(),
            front: self.front.clone(),
            back: self.back.clone(),
            left: self.left,
        }
    }
}

impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<&'a T> {
        loop {
            if let Some(item) = self.front.next() {
                self.left = self.left.saturating_sub(1);
                return Some(item);
            }
            if let Some(part) = self.parts.next() {
                self.front = part.iter();
            } else {
                let item = self.back.next();
                if item.is_some() {
                    self.left = self.left.saturating_sub(1);
                }
                return item;
            }
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.left, Some(self.left))
    }
}

impl<'a, T> DoubleEndedIterator for Iter<'a, T> {
    fn next_back(&mut self) -> Option<&'a T> {
        loop {
            if let Some(item) = self.back.next_back() {
                self.left = self.left.saturating_sub(1);
                return Some(item);
            }
            if let Some(part) = self.parts.next_back() {
                self.back = part.iter();
            } else {
                let item = self.front.next_back();
                if item.is_some() {
                    self.left = self.left.saturating_sub(1);
                }
                return item;
            }
        }
    }
}

impl<T> ExactSizeIterator for Iter<'_, T> {}
impl<T> FusedIterator for Iter<'_, T> {}

/// A list kept in order, shared by its copies (postings and stock movements).
pub struct Rows<T> {
    parts: Vec<Arc<Vec<T>>>,
    starts: Vec<usize>,
    len: usize,
}

impl<T> Rows<T> {
    /// An empty list.
    #[must_use]
    pub const fn new() -> Self {
        Rows {
            parts: Vec::new(),
            starts: Vec::new(),
            len: 0,
        }
    }

    /// How many items it holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether it holds none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The items in order.
    #[must_use]
    pub fn iter(&self) -> Iter<'_, T> {
        Iter::new(&self.parts, self.len)
    }

    /// The items from `index` on, in order, found without walking the items before it. Empty when
    /// `index` is past the end.
    #[must_use]
    pub fn iter_from(&self, index: usize) -> Iter<'_, T> {
        let Some((part, at)) = self.locate(index) else {
            return Iter::new(&[], 0);
        };
        Iter {
            parts: self
                .parts
                .get(part.saturating_add(1)..)
                .unwrap_or_default()
                .iter(),
            front: self
                .parts
                .get(part)
                .and_then(|p| p.get(at..))
                .unwrap_or_default()
                .iter(),
            back: [].iter(),
            left: self.len.saturating_sub(index),
        }
    }

    /// The part holding item `index`, and where in it.
    fn locate(&self, index: usize) -> Option<(usize, usize)> {
        if index >= self.len {
            return None;
        }
        let part = self
            .starts
            .partition_point(|s| *s <= index)
            .checked_sub(1)?;
        let start = self.starts.get(part)?;
        Some((part, index.checked_sub(*start)?))
    }

    /// Item `index`, if there is one.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&T> {
        let (part, at) = self.locate(index)?;
        self.parts.get(part)?.get(at)
    }

    /// The first item.
    #[must_use]
    pub fn first(&self) -> Option<&T> {
        self.parts.first().and_then(|p| p.first())
    }

    /// The last item.
    #[must_use]
    pub fn last(&self) -> Option<&T> {
        self.parts.last().and_then(|p| p.last())
    }

    /// The index of the first item for which `pred` is false, as [`slice::partition_point`]: the
    /// items must be those for which it is true, then those for which it is false.
    #[must_use]
    pub fn partition_point(&self, mut pred: impl FnMut(&T) -> bool) -> usize {
        let part = self
            .parts
            .partition_point(|p| p.last().is_some_and(&mut pred));
        match (self.parts.get(part), self.starts.get(part)) {
            (Some(p), Some(start)) => start.saturating_add(p.partition_point(pred)),
            _ => self.len,
        }
    }

    /// The items as one list.
    #[must_use]
    pub fn to_vec(&self) -> Vec<T>
    where
        T: Clone,
    {
        self.iter().cloned().collect()
    }

    fn reindex(&mut self) {
        self.parts.retain(|p| !p.is_empty());
        self.starts = starts_of(&self.parts);
        self.len = self.parts.iter().map(|p| p.len()).sum();
    }
}

impl<T: Clone> Rows<T> {
    /// Adds `item` at the end.
    pub fn push(&mut self, item: T) {
        match self.parts.last_mut() {
            Some(last) if last.len() < CHUNK => Arc::make_mut(last).push(item),
            Some(_) | None => {
                self.starts.push(self.len);
                let mut part = Vec::with_capacity(CHUNK);
                part.push(item);
                self.parts.push(Arc::new(part));
            }
        }
        self.len = self.len.saturating_add(1);
    }

    /// Takes the items in `range` out, as [`Vec::drain`] does, and returns them.
    ///
    /// A range that does not fit the list is cut to fit.
    pub fn take_range(&mut self, range: impl RangeBounds<usize>) -> Vec<T> {
        let start = match range.start_bound() {
            Bound::Included(s) => *s,
            Bound::Excluded(s) => s.saturating_add(1),
            Bound::Unbounded => 0,
        }
        .min(self.len);
        let end = match range.end_bound() {
            Bound::Included(e) => e.saturating_add(1),
            Bound::Excluded(e) => *e,
            Bound::Unbounded => self.len,
        }
        .min(self.len);
        if start >= end {
            return Vec::new();
        }
        let mut taken = Vec::with_capacity(end.saturating_sub(start));
        for (part, begins) in self.parts.iter_mut().zip(&self.starts) {
            let ends = begins.saturating_add(part.len());
            if ends <= start || *begins >= end {
                continue;
            }
            let from = start.saturating_sub(*begins);
            let to = end.min(ends).saturating_sub(*begins);
            taken.extend(Arc::make_mut(part).drain(from..to));
        }
        self.reindex();
        taken
    }

    /// Puts `items` in at `index`, before the item there, as [`Vec::splice`] over an empty range.
    /// An index past the end adds them at the end.
    pub fn insert_at(&mut self, index: usize, items: impl IntoIterator<Item = T>) {
        let items: Vec<T> = items.into_iter().collect();
        if items.is_empty() {
            return;
        }
        let place = if index >= self.len {
            self.parts
                .len()
                .checked_sub(1)
                .and_then(|last| self.parts.get(last).map(|p| (last, p.len())))
        } else {
            self.locate(index)
        };
        let Some((part, at)) = place else {
            self.parts = chunked(items);
            self.reindex();
            return;
        };
        let Some(slot) = self.parts.get_mut(part) else {
            return;
        };
        let held = Arc::make_mut(slot);
        held.splice(at..at, items);
        if held.len() > 2 * CHUNK {
            let whole = std::mem::take(held);
            self.parts.splice(part..=part, chunked(whole));
        }
        self.reindex();
    }

    /// Takes item `index` out and returns it, as [`Vec::remove`]; `None` past the end.
    pub fn remove(&mut self, index: usize) -> Option<T> {
        self.take_range(index..index.saturating_add(1)).pop()
    }

    /// Sorts the items by `key`, keeping the order of equal ones, as [`slice::sort_by_key`].
    pub fn sort_by_key<K: Ord>(&mut self, key: impl FnMut(&T) -> K) {
        let mut all = self.to_vec();
        all.sort_by_key(key);
        *self = Rows::from(all);
    }

    /// Keeps only the items for which `keep` is true, in order.
    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        let all: Vec<T> = self.iter().filter(|t| keep(t)).cloned().collect();
        *self = Rows::from(all);
    }
}

impl<T> Default for Rows<T> {
    fn default() -> Self {
        Rows::new()
    }
}

impl<T> Clone for Rows<T> {
    /// Shares every part with `self`; nothing held is copied.
    fn clone(&self) -> Self {
        Rows {
            parts: self.parts.clone(),
            starts: self.starts.clone(),
            len: self.len,
        }
    }
}

impl<T> From<Vec<T>> for Rows<T> {
    fn from(items: Vec<T>) -> Self {
        let mut rows = Rows {
            parts: chunked(items),
            starts: Vec::new(),
            len: 0,
        };
        rows.reindex();
        rows
    }
}

impl<T> FromIterator<T> for Rows<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        let mut rows = Rows {
            parts: chunked_from(items),
            starts: Vec::new(),
            len: 0,
        };
        rows.reindex();
        rows
    }
}

impl<T: Clone> Extend<T> for Rows<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, items: I) {
        for item in items {
            self.push(item);
        }
    }
}

impl<'a, T> IntoIterator for &'a Rows<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Iter<'a, T> {
        self.iter()
    }
}

impl<T: PartialEq> PartialEq for Rows<T> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.iter().eq(other.iter())
    }
}

impl<T: Eq> Eq for Rows<T> {}

impl<T: PartialEq> PartialEq<[T]> for Rows<T> {
    fn eq(&self, other: &[T]) -> bool {
        self.len == other.len() && self.iter().eq(other.iter())
    }
}

impl<T: PartialEq, const N: usize> PartialEq<[T; N]> for Rows<T> {
    fn eq(&self, other: &[T; N]) -> bool {
        *self == other[..]
    }
}

impl<T: PartialEq> PartialEq<Vec<T>> for Rows<T> {
    fn eq(&self, other: &Vec<T>) -> bool {
        *self == other[..]
    }
}

impl<T: fmt::Debug> fmt::Debug for Rows<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<T: Serialize> Serialize for Rows<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter())
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Rows<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::<T>::deserialize(deserializer).map(Rows::from)
    }
}

/// A map kept in key order, shared by its copies (the vouchers by id).
pub struct SharedMap<K, V> {
    parts: Vec<Arc<Vec<(K, V)>>>,
    len: usize,
}

impl<K: Ord + Copy, V> SharedMap<K, V> {
    /// An empty map.
    #[must_use]
    pub const fn new() -> Self {
        SharedMap {
            parts: Vec::new(),
            len: 0,
        }
    }

    /// How many entries it holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether it holds none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The part where `key` is or would go: the first whose last key is not below it, or the
    /// last part for a key above them all.
    fn part_for(&self, key: &K) -> usize {
        let part = self
            .parts
            .partition_point(|p| p.last().is_some_and(|(k, _)| k < key));
        part.min(self.parts.len().saturating_sub(1))
    }

    /// The value at `key`.
    #[must_use]
    pub fn get(&self, key: &K) -> Option<&V> {
        let part = self.parts.get(self.part_for(key))?;
        let at = part.binary_search_by(|(k, _)| k.cmp(key)).ok()?;
        part.get(at).map(|(_, v)| v)
    }

    /// Whether `key` is in the map.
    #[must_use]
    pub fn contains_key(&self, key: &K) -> bool {
        self.get(key).is_some()
    }

    /// The entries in key order.
    #[must_use]
    pub fn iter(&self) -> MapIter<'_, K, V> {
        MapIter {
            inner: Iter::new(&self.parts, self.len),
        }
    }

    /// The keys in order.
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &K> + ExactSizeIterator + Clone {
        Iter::new(&self.parts, self.len).map(|(k, _)| k)
    }

    /// The values in key order.
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &V> + ExactSizeIterator + Clone {
        Iter::new(&self.parts, self.len).map(|(_, v)| v)
    }

    /// The entry with the lowest key.
    #[must_use]
    pub fn first_key_value(&self) -> Option<(&K, &V)> {
        self.parts
            .first()
            .and_then(|p| p.first())
            .map(|(k, v)| (k, v))
    }

    /// The entry with the highest key.
    #[must_use]
    pub fn last_key_value(&self) -> Option<(&K, &V)> {
        self.parts
            .last()
            .and_then(|p| p.last())
            .map(|(k, v)| (k, v))
    }

    /// The entries as a [`BTreeMap`].
    #[must_use]
    pub fn to_btree(&self) -> BTreeMap<K, V>
    where
        V: Clone,
    {
        self.iter().map(|(k, v)| (*k, v.clone())).collect()
    }

    fn from_sorted(entries: Vec<(K, V)>) -> Self {
        let len = entries.len();
        SharedMap {
            parts: chunked(entries),
            len,
        }
    }
}

impl<K: Ord + Copy, V: Clone> SharedMap<K, V> {
    /// The value at `key`, to change. Only the part holding it is copied when a copy of the map
    /// shares it.
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        let part = self.part_for(key);
        let slot = self.parts.get_mut(part)?;
        let at = slot.binary_search_by(|(k, _)| k.cmp(key)).ok()?;
        Arc::make_mut(slot).get_mut(at).map(|(_, v)| v)
    }

    /// Puts `value` at `key`, returning the value it replaces, as [`BTreeMap::insert`].
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if self.parts.is_empty() {
            self.parts.push(Arc::new(vec![(key, value)]));
            self.len = 1;
            return None;
        }
        let part = self.part_for(&key);
        let slot = self.parts.get_mut(part)?;
        let held = Arc::make_mut(slot);
        match held.binary_search_by(|(k, _)| k.cmp(&key)) {
            Ok(at) => held
                .get_mut(at)
                .map(|entry| std::mem::replace(&mut entry.1, value)),
            Err(at) => {
                held.insert(at, (key, value));
                self.len = self.len.saturating_add(1);
                if held.len() > 2 * CHUNK {
                    let whole = std::mem::take(held);
                    self.parts.splice(part..=part, chunked(whole));
                }
                None
            }
        }
    }

    /// Takes the entry at `key` out and returns its value, as [`BTreeMap::remove`].
    pub fn remove(&mut self, key: &K) -> Option<V> {
        let part = self.part_for(key);
        let slot = self.parts.get_mut(part)?;
        let at = slot.binary_search_by(|(k, _)| k.cmp(key)).ok()?;
        let held = Arc::make_mut(slot);
        let (_, value) = held.remove(at);
        if held.is_empty() {
            self.parts.remove(part);
        }
        self.len = self.len.saturating_sub(1);
        Some(value)
    }

    /// The values in key order, to change. Every part a copy shares is copied.
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.parts
            .iter_mut()
            .flat_map(|p| Arc::make_mut(p).iter_mut().map(|(_, v)| v))
    }

    /// Keeps only the entries for which `keep` is true. Only a part that loses an entry is
    /// copied when a copy of the map shares it.
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &V) -> bool) {
        for part in &mut self.parts {
            let kept: Vec<bool> = part.iter().map(|(k, v)| keep(k, v)).collect();
            if kept.iter().all(|k| *k) {
                continue;
            }
            let mut decisions = kept.into_iter();
            Arc::make_mut(part).retain(|_| decisions.next().unwrap_or(true));
        }
        self.parts.retain(|p| !p.is_empty());
        self.len = self.parts.iter().map(|p| p.len()).sum();
    }

    /// Takes every entry out.
    pub fn clear(&mut self) {
        self.parts.clear();
        self.len = 0;
    }

    /// The values in key order, taken out of the map.
    pub fn into_values(self) -> impl Iterator<Item = V> {
        self.into_iter().map(|(_, v)| v)
    }
}

impl<K, V> Default for SharedMap<K, V> {
    fn default() -> Self {
        SharedMap {
            parts: Vec::new(),
            len: 0,
        }
    }
}

impl<K, V> Clone for SharedMap<K, V> {
    /// Shares every part with `self`; nothing held is copied.
    fn clone(&self) -> Self {
        SharedMap {
            parts: self.parts.clone(),
            len: self.len,
        }
    }
}

impl<K: Ord + Copy, V> From<BTreeMap<K, V>> for SharedMap<K, V> {
    fn from(map: BTreeMap<K, V>) -> Self {
        SharedMap::from_sorted(map.into_iter().collect())
    }
}

impl<K: Ord + Copy, V> FromIterator<(K, V)> for SharedMap<K, V> {
    /// As collecting into a [`BTreeMap`]: in key order, a later entry for a key replacing an
    /// earlier one.
    fn from_iter<I: IntoIterator<Item = (K, V)>>(entries: I) -> Self {
        SharedMap::from(entries.into_iter().collect::<BTreeMap<K, V>>())
    }
}

impl<K: Ord + Copy, V: Clone> Extend<(K, V)> for SharedMap<K, V> {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, entries: I) {
        for (k, v) in entries {
            self.insert(k, v);
        }
    }
}

/// The entries of a [`SharedMap`] in key order, by reference.
pub struct MapIter<'a, K, V> {
    inner: Iter<'a, (K, V)>,
}

impl<K, V> Clone for MapIter<'_, K, V> {
    fn clone(&self) -> Self {
        MapIter {
            inner: self.inner.clone(),
        }
    }
}

impl<'a, K, V> Iterator for MapIter<'a, K, V> {
    type Item = (&'a K, &'a V);

    fn next(&mut self) -> Option<(&'a K, &'a V)> {
        self.inner.next().map(|(k, v)| (k, v))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<'a, K, V> DoubleEndedIterator for MapIter<'a, K, V> {
    fn next_back(&mut self) -> Option<(&'a K, &'a V)> {
        self.inner.next_back().map(|(k, v)| (k, v))
    }
}

impl<K, V> ExactSizeIterator for MapIter<'_, K, V> {}
impl<K, V> FusedIterator for MapIter<'_, K, V> {}

impl<'a, K: Ord + Copy, V> IntoIterator for &'a SharedMap<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = MapIter<'a, K, V>;

    fn into_iter(self) -> MapIter<'a, K, V> {
        self.iter()
    }
}

impl<K: Clone, V: Clone> IntoIterator for SharedMap<K, V> {
    type Item = (K, V);
    type IntoIter = std::iter::Flatten<std::vec::IntoIter<Vec<(K, V)>>>;

    /// The entries in key order. A part a copy still shares is copied.
    fn into_iter(self) -> Self::IntoIter {
        self.parts
            .into_iter()
            .map(|p| Arc::try_unwrap(p).unwrap_or_else(|shared| (*shared).clone()))
            .collect::<Vec<_>>()
            .into_iter()
            .flatten()
    }
}

impl<K: PartialEq, V: PartialEq> PartialEq for SharedMap<K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len
            && Iter::new(&self.parts, self.len).eq(Iter::new(&other.parts, other.len))
    }
}

impl<K: Eq, V: Eq> Eq for SharedMap<K, V> {}

impl<K: PartialEq, V: PartialEq> PartialEq<BTreeMap<K, V>> for SharedMap<K, V> {
    fn eq(&self, other: &BTreeMap<K, V>) -> bool {
        self.len == other.len()
            && Iter::new(&self.parts, self.len)
                .map(|(k, v)| (k, v))
                .eq(other.iter())
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for SharedMap<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map()
            .entries(Iter::new(&self.parts, self.len).map(|(k, v)| (k, v)))
            .finish()
    }
}

impl<K: Serialize, V: Serialize> Serialize for SharedMap<K, V> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(Iter::new(&self.parts, self.len).map(|(k, v)| (k, v)))
    }
}

impl<'de, K: Ord + Copy + Deserialize<'de>, V: Deserialize<'de>> Deserialize<'de>
    for SharedMap<K, V>
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        BTreeMap::<K, V>::deserialize(deserializer).map(SharedMap::from)
    }
}
