//! Where in the log each voucher's records are, and the names of deleted ledgers (round s31).
//!
//! The voucher view and the day book name who entered a voucher and who changed it, read from
//! that voucher's own records; a refusal names a deleted ledger as it was when deleted. Reading
//! every record of the log for that grows with the company. The trail is worked out while the
//! log is read at open and kept current at every commit, so those screens read only the records
//! they show.

use std::collections::BTreeMap;

use ledgerly_core::{EventSeq, LedgerId, VoucherId};
use ledgerly_model::MasterSnapshot;
use ledgerly_model::shared_rows::Rows;

use crate::{AuditRecord, Event};

/// The sequence numbers of every record about each voucher, and the last name each deleted ledger
/// had.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trail {
    /// `(voucher, record)` for every record that posts, alters, cancels or deletes the voucher,
    /// sorted.
    records: Rows<(VoucherId, EventSeq)>,
    /// The name each ledger had when it was last deleted.
    deleted_ledgers: BTreeMap<LedgerId, String>,
}

impl Trail {
    /// The trail of `records`, read in sequence order.
    pub fn of_records<'a>(records: impl IntoIterator<Item = &'a AuditRecord>) -> Self {
        let mut builder = TrailBuilder::default();
        for record in records {
            builder.see(record.seq, &record.event);
        }
        builder.finish()
    }

    /// Adds the record `seq`, which holds `event`. Records are noted in sequence order.
    pub fn note(&mut self, seq: EventSeq, event: &Event) {
        let (ids, deleted) = facts(event);
        for id in ids.into_iter().flatten() {
            let at = self.records.partition_point(|&entry| entry < (id, seq));
            if self.records.get(at) != Some(&(id, seq)) {
                self.records.insert_at(at, [(id, seq)]);
            }
        }
        if let Some((ledger, name)) = deleted {
            self.deleted_ledgers.insert(ledger, name.to_owned());
        }
    }

    /// The records about `voucher`, oldest first.
    pub fn of(&self, voucher: VoucherId) -> impl Iterator<Item = EventSeq> + '_ {
        let start = self.records.partition_point(|&(id, _)| id < voucher);
        self.records
            .iter_from(start)
            .take_while(move |&&(id, _)| id == voucher)
            .map(|&(_, seq)| seq)
    }

    /// The name `ledger` had when it was last deleted, if the log records its deletion.
    #[must_use]
    pub fn deleted_ledger(&self, ledger: LedgerId) -> Option<&str> {
        self.deleted_ledgers.get(&ledger).map(String::as_str)
    }

    /// The highest id of a ledger the log records as deleted.
    #[must_use]
    pub fn highest_deleted_ledger(&self) -> Option<LedgerId> {
        self.deleted_ledgers.keys().next_back().copied()
    }

    /// The highest id of a voucher the log has a record of, in the books or deleted.
    #[must_use]
    pub fn highest_voucher(&self) -> Option<VoucherId> {
        self.records.last().map(|&(id, _)| id)
    }
}

/// Collects a [`Trail`] while the log is read in sequence order, sorting once at the end.
#[derive(Debug, Default)]
pub struct TrailBuilder {
    /// `(voucher, record)` in the order seen.
    records: Vec<(VoucherId, EventSeq)>,
    /// As [`Trail`]'s.
    deleted_ledgers: BTreeMap<LedgerId, String>,
}

impl TrailBuilder {
    /// Takes in the record `seq`, which holds `event`.
    pub fn see(&mut self, seq: EventSeq, event: &Event) {
        let (ids, deleted) = facts(event);
        for id in ids.into_iter().flatten() {
            self.records.push((id, seq));
        }
        if let Some((ledger, name)) = deleted {
            self.deleted_ledgers.insert(ledger, name.to_owned());
        }
    }

    /// The trail of the records seen.
    #[must_use]
    pub fn finish(mut self) -> Trail {
        self.records.sort_unstable();
        self.records.dedup();
        Trail {
            records: Rows::from(self.records),
            deleted_ledgers: self.deleted_ledgers,
        }
    }
}

/// The vouchers `event` is about (an alteration names the voucher before and after; both are
/// kept when they differ), and the ledger it deletes with its name.
fn facts(event: &Event) -> ([Option<VoucherId>; 2], Option<(LedgerId, &str)>) {
    match event {
        Event::VoucherPosted(v)
        | Event::VoucherCancelled { before: v }
        | Event::VoucherDeleted { before: v } => ([Some(v.id), None], None),
        Event::VoucherAltered { before, after } => {
            let second = (before.id != after.id).then_some(before.id);
            ([Some(after.id), second], None)
        }
        Event::MasterDeleted(MasterSnapshot::Ledger(ledger)) => {
            ([None, None], Some((ledger.id, ledger.name.as_str())))
        }
        Event::MasterDeleted(
            MasterSnapshot::Group(_)
            | MasterSnapshot::VoucherType(_)
            | MasterSnapshot::Unit(_)
            | MasterSnapshot::StockGroup(_)
            | MasterSnapshot::StockItem(_)
            | MasterSnapshot::Godown(_)
            | MasterSnapshot::Batch(_)
            | MasterSnapshot::CostCategory(_)
            | MasterSnapshot::CostCentre(_)
            | MasterSnapshot::Currency(_)
            | MasterSnapshot::LedgerCurrency(_)
            | MasterSnapshot::OpeningBills(_)
            | MasterSnapshot::VoucherClasses(_)
            | MasterSnapshot::CreditTerms(_),
        )
        | Event::MasterCreated(_)
        | Event::MasterAltered { .. }
        | Event::MatchConfirmed(_)
        | Event::MatchRemoved(_)
        | Event::SettingChanged { .. }
        | Event::PeriodLocked { .. }
        | Event::StatementImported(_)
        | Event::BankStatementStored { .. }
        | Event::Gstr2bImported { .. }
        | Event::ImsActionRecorded { .. }
        | Event::Gstr3bFiled { .. }
        | Event::DuplicateDismissed { .. }
        | Event::AiActivityRecorded(_)
        | Event::EDocRecorded(_)
        | Event::AiProposalRecorded(_) => ([None, None], None),
    }
}
