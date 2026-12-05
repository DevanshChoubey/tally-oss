//! Books kept current with `ledgerly_store::follow` equal the books replayed from the log.
//!
//! Provenance: derived. Both sides come from the same events; `load_books` is the rule the follower
//! must agree with (spec section 2, "every figure is replayed from the log").

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Clock, EventSeq, VoucherId};
use ledgerly_model::{Books, Voucher, VoucherStatus};
use ledgerly_store::follow::{Followed, follow};
use ledgerly_store::{AuditMeta, AuditRecord, Event, SqliteStore, Store};
use time::{Duration, OffsetDateTime};

const CLOCK: Clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);

struct Pair {
    store: SqliteStore,
    held: Books,
    meta: AuditMeta,
    reloads: usize,
}

impl Pair {
    /// Commits `events` and brings the held books up to date, loading them again when told to.
    fn commit(&mut self, events: &[Event]) {
        self.store.commit(events, &self.meta).unwrap();
        if follow(&mut self.held, events).unwrap() == Followed::Reload {
            self.reloads += 1;
            self.held = self.store.load_books(None).unwrap();
        }
    }

    fn check(&self, what: &str) {
        assert!(
            self.held == self.store.load_books(None).unwrap(),
            "the held books differ from the log after {what}"
        );
    }
}

/// A company file with the sample company's log written again up to its masters and settings, and
/// the events that follow them.
fn sample(dir: &std::path::Path) -> (Pair, Vec<Event>) {
    let path = dir.join("sample.ledgerly");
    drop(ledgerly_sample::create(&path, CLOCK).unwrap());
    let from = SqliteStore::open(&path).unwrap();
    let records: Vec<AuditRecord> = from.events(EventSeq(1), 1_000_000).unwrap();
    let meta = AuditMeta {
        actor: records.first().unwrap().meta.actor.clone(),
        at: OffsetDateTime::UNIX_EPOCH,
        reason: None,
        app_version: "test".to_owned(),
    };
    let first = records
        .iter()
        .position(|r| matches!(r.event, Event::VoucherPosted(_)))
        .unwrap();
    let mut events: Vec<Event> = records.into_iter().map(|r| r.event).collect();
    let rest = events.split_off(first);
    let mut store =
        SqliteStore::create(&dir.join("copy.ledgerly"), &from.company().unwrap(), CLOCK).unwrap();
    store.enable_projections().unwrap();
    store.commit(&events, &meta).unwrap();
    let held = store.load_books(None).unwrap();
    let pair = Pair {
        store,
        held,
        meta,
        reloads: 0,
    };
    (pair, rest)
}

/// The vouchers of the books that are regular, with or without stock lines.
fn regular(books: &Books, stock: bool) -> Vec<Voucher> {
    books
        .vouchers
        .values()
        .filter(|v| v.status == VoucherStatus::Regular)
        .filter(|v| v.inventory_lines.is_empty() != stock)
        .cloned()
        .collect()
}

#[test]
fn the_held_books_equal_the_log_after_each_kind_of_change() {
    let dir = tempfile::tempdir().unwrap();
    let (mut pair, rest) = sample(dir.path());
    let posted = rest.len();
    for chunk in rest.chunks(7) {
        pair.commit(chunk);
    }
    pair.check("posting the sample company's vouchers");
    assert!(
        pair.reloads < posted / 7,
        "the books were loaded again for every commit"
    );

    for stock in [false, true] {
        let vouchers = regular(&pair.held, stock);
        let [first, second, third, ..] = vouchers.as_slice() else {
            panic!("the sample company has such vouchers");
        };
        let mut moved = first.clone();
        moved.date = moved.date.saturating_add(Duration::days(40));
        pair.commit(&[Event::VoucherAltered {
            before: first.clone(),
            after: moved,
        }]);
        pair.check("a voucher moved to another date");
        pair.commit(&[Event::VoucherCancelled {
            before: second.clone(),
        }]);
        pair.check("a cancelled voucher");
        pair.commit(&[Event::VoucherDeleted {
            before: third.clone(),
        }]);
        pair.check("a deleted voucher");
        // Posted and deleted in one commit: nothing is left of it.
        let last = *pair.held.vouchers.keys().next_back().unwrap();
        let mut again = first.clone();
        again.id = VoucherId(last.0 + 1);
        again.number = None;
        pair.commit(&[
            Event::VoucherPosted(again.clone()),
            Event::VoucherDeleted { before: again },
        ]);
        pair.check("a voucher posted and deleted in one commit");
    }
}
