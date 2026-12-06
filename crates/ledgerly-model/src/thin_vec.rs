//! A list that takes one pointer's room in its owner, and nothing more while it is empty (round
//! s32, memory at 1,000,000 vouchers). Most vouchers carry no bill or cost allocation on a line,
//! no inventory line, no additional cost and no foreign-currency amount; a `Vec` costs three
//! words for each of those even when empty, this costs one.
//!
//! The stored form is the same as a `Vec`'s: a sequence of its items, empty or not. Two lists are
//! equal when their items are, so an empty list is one value however it was made.

use std::fmt;
use std::ops::{Deref, DerefMut};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A list of `T` held behind a pointer, or no pointer while it is empty. Read it as a slice;
/// change it with [`ThinVec::push`], [`ThinVec::retain`] and the other methods below.
#[allow(
    clippy::box_collection,
    reason = "the point: one pointer in the owner, where a Vec would take three words"
)]
pub struct ThinVec<T>(Option<Box<Vec<T>>>);

impl<T> ThinVec<T> {
    /// An empty list, which holds no memory.
    #[must_use]
    pub const fn new() -> Self {
        ThinVec(None)
    }

    /// `true` when the list holds no item.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.as_ref().is_none_or(|v| v.is_empty())
    }

    /// How many items the list holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.as_ref().map_or(0, |v| v.len())
    }

    /// The items, in order.
    #[must_use]
    pub fn as_slice(&self) -> &[T] {
        self.0.as_deref().map_or(&[][..], Vec::as_slice)
    }

    /// The items, in order, to change in place.
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        self.0.as_deref_mut().map_or(&mut [][..], Vec::as_mut_slice)
    }

    /// Adds `item` at the end.
    pub fn push(&mut self, item: T) {
        self.0.get_or_insert_with(Box::default).push(item);
    }

    /// Inserts `item` at `index`, as [`Vec::insert`].
    ///
    /// # Panics
    /// As [`Vec::insert`], when `index` is past the end.
    pub fn insert(&mut self, index: usize, item: T) {
        self.0.get_or_insert_with(Box::default).insert(index, item);
    }

    /// Removes and returns the last item, if any.
    pub fn pop(&mut self) -> Option<T> {
        let v = self.0.as_deref_mut()?;
        let last = v.pop();
        self.drop_if_empty();
        last
    }

    /// Keeps only the items for which `keep` is `true`.
    pub fn retain(&mut self, keep: impl FnMut(&T) -> bool) {
        if let Some(v) = self.0.as_deref_mut() {
            v.retain(keep);
        }
        self.drop_if_empty();
    }

    /// Removes and returns the item at `index`, as [`Vec::remove`].
    ///
    /// # Panics
    /// As [`Vec::remove`], when `index` is past the end.
    pub fn remove(&mut self, index: usize) -> T {
        let item = self.0.get_or_insert_with(Box::default).remove(index);
        self.drop_if_empty();
        item
    }

    /// Adds clones of `items` at the end.
    pub fn extend_from_slice(&mut self, items: &[T])
    where
        T: Clone,
    {
        if !items.is_empty() {
            self.0
                .get_or_insert_with(Box::default)
                .extend_from_slice(items);
        }
    }

    /// Removes every item, and the memory that held them.
    pub fn clear(&mut self) {
        self.0 = None;
    }

    /// Shortens the list to `len` items, as [`Vec::truncate`].
    pub fn truncate(&mut self, len: usize) {
        if let Some(v) = self.0.as_deref_mut() {
            v.truncate(len);
        }
        self.drop_if_empty();
    }

    /// The items, as a `Vec`.
    #[must_use]
    pub fn into_vec(self) -> Vec<T> {
        self.0.map_or_else(Vec::new, |v| *v)
    }

    /// The items, mutably as a `Vec`, for the changes a slice cannot make. An empty list is left
    /// holding no memory afterwards.
    pub fn with_vec<R>(&mut self, change: impl FnOnce(&mut Vec<T>) -> R) -> R {
        let mut v = std::mem::take(self).into_vec();
        let out = change(&mut v);
        *self = ThinVec::from(v);
        out
    }

    fn drop_if_empty(&mut self) {
        if self.0.as_ref().is_some_and(|v| v.is_empty()) {
            self.0 = None;
        }
    }
}

impl<T> Default for ThinVec<T> {
    fn default() -> Self {
        ThinVec::new()
    }
}

impl<T: Clone> Clone for ThinVec<T> {
    fn clone(&self) -> Self {
        ThinVec(self.0.clone())
    }
}

impl<T: fmt::Debug> fmt::Debug for ThinVec<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.as_slice()).finish()
    }
}

impl<T: PartialEq> PartialEq for ThinVec<T> {
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<T: Eq> Eq for ThinVec<T> {}

impl<T: PartialEq> PartialEq<Vec<T>> for ThinVec<T> {
    fn eq(&self, other: &Vec<T>) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<T: PartialEq> PartialEq<ThinVec<T>> for Vec<T> {
    fn eq(&self, other: &ThinVec<T>) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<T: PartialEq, const N: usize> PartialEq<[T; N]> for ThinVec<T> {
    fn eq(&self, other: &[T; N]) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<T: PartialEq> PartialEq<[T]> for ThinVec<T> {
    fn eq(&self, other: &[T]) -> bool {
        self.as_slice() == other
    }
}

impl<T: PartialEq> PartialEq<&[T]> for ThinVec<T> {
    fn eq(&self, other: &&[T]) -> bool {
        self.as_slice() == *other
    }
}

impl<T: std::hash::Hash> std::hash::Hash for ThinVec<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.as_slice().hash(state);
    }
}

impl<T> Deref for ThinVec<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T> DerefMut for ThinVec<T> {
    fn deref_mut(&mut self) -> &mut [T] {
        self.as_mut_slice()
    }
}

impl<T> From<Vec<T>> for ThinVec<T> {
    fn from(v: Vec<T>) -> Self {
        if v.is_empty() {
            ThinVec(None)
        } else {
            ThinVec(Some(Box::new(v)))
        }
    }
}

impl<T> From<ThinVec<T>> for Vec<T> {
    fn from(v: ThinVec<T>) -> Self {
        v.into_vec()
    }
}

impl<T> FromIterator<T> for ThinVec<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        ThinVec::from(items.into_iter().collect::<Vec<T>>())
    }
}

impl<T> Extend<T> for ThinVec<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, items: I) {
        let mut items = items.into_iter().peekable();
        if items.peek().is_some() {
            self.0.get_or_insert_with(Box::default).extend(items);
        }
    }
}

impl<T> IntoIterator for ThinVec<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.into_vec().into_iter()
    }
}

impl<'a, T> IntoIterator for &'a ThinVec<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

impl<'a, T> IntoIterator for &'a mut ThinVec<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.as_mut_slice().iter_mut()
    }
}

impl<T: Serialize> Serialize for ThinVec<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.as_slice().serialize(serializer)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for ThinVec<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::<T>::deserialize(deserializer).map(ThinVec::from)
    }
}
