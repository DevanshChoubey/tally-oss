//! Round s31: the collections the books are held in behave as `Vec` and `BTreeMap` do, and a copy
//! shares what it holds instead of copying it.
//!
//! Provenance: every expected value is what `std`'s `Vec` or `BTreeMap` gives for the same steps
//! (the documented behaviour of those types), worked out by running the same steps on them in
//! the test; nothing is taken from the code under test.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests may unwrap")]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use ledgerly_model::shared_rows::{CHUNK, Rows, SharedMap};
use proptest::prelude::*;

/// A value that counts how often it is copied.
#[derive(Debug, PartialEq, Eq)]
struct Counted(u32);

static COPIES: AtomicUsize = AtomicUsize::new(0);

impl Clone for Counted {
    fn clone(&self) -> Self {
        COPIES.fetch_add(1, Ordering::SeqCst);
        Counted(self.0)
    }
}

#[test]
fn a_copy_shares_and_a_change_copies_one_part() {
    let n = 50 * CHUNK;
    let map: SharedMap<u64, Counted> = (0..n as u64).map(|k| (k, Counted(1))).collect();
    let rows: Rows<Counted> = (0..n).map(|_| Counted(2)).collect();
    COPIES.store(0, Ordering::SeqCst);

    let mut map_copy = map.clone();
    let mut rows_copy = rows.clone();
    assert_eq!(COPIES.load(Ordering::SeqCst), 0, "a copy copies no value");

    *map_copy.get_mut(&7).unwrap() = Counted(9);
    rows_copy.insert_at(3, [Counted(8)]);
    let copied = COPIES.load(Ordering::SeqCst);
    assert!(
        copied <= 4 * CHUNK,
        "{copied} values copied for two changes"
    );
    // The originals are as they were.
    assert_eq!(map.get(&7), Some(&Counted(1)));
    assert_eq!(rows.len(), n);
    assert_eq!(rows_copy.get(3), Some(&Counted(8)));
    assert_eq!(map_copy.get(&7), Some(&Counted(9)));
}

#[test]
fn equal_whatever_the_parts() {
    let whole: Rows<u32> = (0..3_000).collect();
    let mut built = Rows::new();
    for i in (0..3_000).rev() {
        built.insert_at(0, [i]);
    }
    assert_eq!(whole, built);
    let a: SharedMap<u32, u32> = (0..3_000).map(|k| (k, k)).collect();
    let mut b = SharedMap::new();
    for k in (0..3_000).rev() {
        b.insert(k, k);
    }
    assert_eq!(a, b);
}

#[derive(Debug, Clone)]
enum RowStep {
    Push(u16),
    Insert(usize, Vec<u16>),
    Take(usize, usize),
    Remove(usize),
    Copy,
}

fn row_step() -> impl Strategy<Value = RowStep> {
    prop_oneof![
        any::<u16>().prop_map(RowStep::Push),
        (
            any::<usize>(),
            prop::collection::vec(any::<u16>(), 0..1_200)
        )
            .prop_map(|(at, v)| RowStep::Insert(at, v)),
        (any::<usize>(), 0_usize..1_500).prop_map(|(at, n)| RowStep::Take(at, n)),
        any::<usize>().prop_map(RowStep::Remove),
        Just(RowStep::Copy),
    ]
}

#[derive(Debug, Clone)]
enum MapStep {
    Insert(u16, u32),
    Remove(u16),
    Change(u16, u32),
    Retain(u16),
    Copy,
}

fn map_step() -> impl Strategy<Value = MapStep> {
    prop_oneof![
        4 => (any::<u16>(), any::<u32>()).prop_map(|(k, v)| MapStep::Insert(k, v)),
        2 => any::<u16>().prop_map(MapStep::Remove),
        2 => (any::<u16>(), any::<u32>()).prop_map(|(k, v)| MapStep::Change(k, v)),
        1 => (2_u16..9).prop_map(MapStep::Retain),
        1 => Just(MapStep::Copy),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn rows_do_what_a_vec_does(
        start in prop::collection::vec(any::<u16>(), 0..3_000),
        steps in prop::collection::vec(row_step(), 0..40),
    ) {
        let mut rows = Rows::from(start.clone());
        let mut vec = start;
        let mut copies = Vec::new();
        for step in steps {
            match step {
                RowStep::Push(x) => { rows.push(x); vec.push(x); }
                RowStep::Insert(at, items) => {
                    let at = at % (vec.len() + 1);
                    rows.insert_at(at, items.clone());
                    vec.splice(at..at, items);
                }
                RowStep::Take(at, n) => {
                    let at = at % (vec.len() + 1);
                    let end = (at + n).min(vec.len());
                    let taken = rows.take_range(at..end);
                    let expected: Vec<u16> = vec.drain(at..end).collect();
                    prop_assert_eq!(taken, expected);
                }
                RowStep::Remove(at) => {
                    if vec.is_empty() {
                        prop_assert_eq!(rows.remove(0), None);
                    } else {
                        let at = at % vec.len();
                        prop_assert_eq!(rows.remove(at), Some(vec.remove(at)));
                    }
                }
                RowStep::Copy => copies.push((rows.clone(), vec.clone())),
            }
            prop_assert_eq!(rows.len(), vec.len());
            prop_assert!(rows.iter().eq(vec.iter()));
            prop_assert!(rows.iter().rev().eq(vec.iter().rev()));
            prop_assert_eq!(rows.first(), vec.first());
            prop_assert_eq!(rows.last(), vec.last());
            for probe in [0, vec.len() / 2, vec.len().saturating_sub(1), vec.len(), vec.len() + 1] {
                prop_assert_eq!(rows.get(probe), vec.get(probe));
                let rest = vec.get(probe..).unwrap_or_default();
                prop_assert!(rows.iter_from(probe).eq(rest.iter()));
                prop_assert!(rows.iter_from(probe).rev().eq(rest.iter().rev()));
                prop_assert_eq!(rows.iter_from(probe).len(), rest.len());
            }
        }
        // A copy taken along the way still holds what it held then.
        for (copy, then) in copies {
            prop_assert!(copy.iter().eq(then.iter()));
        }
        let mut sorted = rows.clone();
        sorted.sort_by_key(|x| x / 7);
        let mut expected = vec.clone();
        expected.sort_by_key(|x| x / 7);
        prop_assert!(sorted.iter().eq(expected.iter()));
        for cut in [0_u16, 100, 30_000, u16::MAX] {
            prop_assert_eq!(
                sorted.partition_point(|x| x / 7 < cut / 7),
                expected.partition_point(|x| x / 7 < cut / 7)
            );
        }
    }

    #[test]
    fn a_shared_map_does_what_a_btree_map_does(
        start in prop::collection::vec((any::<u16>(), any::<u32>()), 0..3_000),
        steps in prop::collection::vec(map_step(), 0..200),
    ) {
        let mut map: SharedMap<u16, u32> = start.iter().copied().collect();
        let mut btree: BTreeMap<u16, u32> = start.into_iter().collect();
        let mut copies = Vec::new();
        for step in steps {
            match step {
                MapStep::Insert(k, v) => prop_assert_eq!(map.insert(k, v), btree.insert(k, v)),
                MapStep::Remove(k) => prop_assert_eq!(map.remove(&k), btree.remove(&k)),
                MapStep::Change(k, v) => {
                    if let (Some(a), Some(b)) = (map.get_mut(&k), btree.get_mut(&k)) {
                        *a = v;
                        *b = v;
                    } else {
                        prop_assert_eq!(map.get(&k), btree.get(&k));
                    }
                }
                MapStep::Retain(m) => {
                    map.retain(|k, _| k % m != 0);
                    btree.retain(|k, _| k % m != 0);
                }
                MapStep::Copy => copies.push((map.clone(), btree.clone())),
            }
            prop_assert_eq!(map.len(), btree.len());
            prop_assert_eq!(map.is_empty(), btree.is_empty());
            prop_assert!(map.iter().eq(btree.iter()));
            prop_assert!(map.keys().rev().eq(btree.keys().rev()));
            prop_assert_eq!(map.keys().next_back(), btree.keys().next_back());
            prop_assert_eq!(map.first_key_value(), btree.first_key_value());
            prop_assert_eq!(map.last_key_value(), btree.last_key_value());
            for probe in [0_u16, 1, 999, 40_000, u16::MAX] {
                prop_assert_eq!(map.get(&probe), btree.get(&probe));
                prop_assert_eq!(map.contains_key(&probe), btree.contains_key(&probe));
            }
        }
        for (copy, then) in copies {
            prop_assert!(copy.iter().eq(then.iter()));
        }
        prop_assert_eq!(map.to_btree(), btree.clone());
        prop_assert!(map.into_values().eq(btree.into_values()));
    }
}
