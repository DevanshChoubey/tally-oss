//! The bills of many ledgers from one reading of the vouchers (round s111).

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, LedgerId};
use ledgerly_model::{Books, Voucher, VoucherStatus};

use super::{
    ForexBill, LedgerBills, OpenBill, effect_of, forex_among, has_forex_bills, histories,
    list_forex, list_open, read_from,
};
use crate::EngineError;

/// The vouchers of the books by party ledger, read once, for a report that asks for the bills of
/// many ledgers: each question is then answered from the ledger's own vouchers instead of all of
/// them (round s111: a company of 1,000,000 vouchers and 1,000 parties).
///
/// The answers, errors included, are those of the functions of the same names.
#[derive(Debug)]
pub struct BillIndex<'a> {
    books: &'a Books,
    /// The vouchers with a line on each ledger, in the order of their ids. `None` when a voucher's
    /// type is unknown or cannot carry its bills: such a voucher is an error for every ledger, on
    /// the dates it counts, so each question reads the whole books and says so.
    own: Option<BTreeMap<LedgerId, Vec<&'a Voucher>>>,
    /// The ledgers with a bill allocation in a foreign currency.
    forex: BTreeSet<LedgerId>,
}

impl<'a> BillIndex<'a> {
    /// Reads the vouchers of `ledgers`. A question about another ledger is answered too, from the
    /// whole books.
    #[must_use]
    pub fn of(books: &'a Books, ledgers: &BTreeSet<LedgerId>) -> Self {
        let mut own: BTreeMap<LedgerId, Vec<&Voucher>> =
            ledgers.iter().map(|id| (*id, Vec::new())).collect();
        let mut readable = true;
        if ledgers.is_empty() {
            return BillIndex {
                books,
                own: Some(own),
                forex: BTreeSet::new(),
            };
        }
        for v in books.vouchers.values() {
            readable = readable
                && match v.status {
                    VoucherStatus::Regular | VoucherStatus::PostDated => {
                        effect_of(books, v).is_ok()
                    }
                    // Never asked its kind.
                    VoucherStatus::Optional | VoucherStatus::Cancelled => true,
                };
            for line in &v.ledger_lines {
                if let Some(list) = own.get_mut(&line.ledger)
                    && list.last().is_none_or(|last| last.id != v.id)
                {
                    list.push(v);
                }
            }
        }
        let forex = own
            .iter()
            .filter(|(id, list)| forex_among(books, **id, list.iter().copied()))
            .map(|(id, _)| *id)
            .collect();
        BillIndex {
            books,
            own: readable.then_some(own),
            forex,
        }
    }

    fn among(&self, ledger: LedgerId) -> Option<&[&'a Voucher]> {
        self.own.as_ref()?.get(&ledger).map(Vec::as_slice)
    }

    /// The vouchers to read for something on `ledger`: those with a line on it, or every voucher
    /// when they were not picked, so the caller still looks at the lines.
    pub fn vouchers(&self, ledger: LedgerId) -> impl Iterator<Item = &'a Voucher> {
        read_from(self.books, self.among(ledger))
    }

    /// As [`super::open_bills`].
    ///
    /// # Errors
    /// As [`super::open_bills`].
    pub fn open_bills(&self, ledger: LedgerId, as_of: Date) -> Result<Vec<OpenBill>, EngineError> {
        list_open(self.books, ledger, as_of, None, self.among(ledger))
    }

    /// As [`super::bill_histories`].
    ///
    /// # Errors
    /// As [`super::open_bills`].
    pub fn histories(&self, ledger: LedgerId, as_of: Date) -> Result<LedgerBills, EngineError> {
        histories(self.books, ledger, as_of, self.among(ledger))
    }

    /// As [`super::forex_bills`].
    ///
    /// # Errors
    /// As [`super::open_bills`].
    pub fn forex_bills(
        &self,
        ledger: LedgerId,
        as_of: Date,
    ) -> Result<Vec<ForexBill>, EngineError> {
        list_forex(self.books, ledger, as_of, self.among(ledger))
    }

    /// As [`has_forex_bills`].
    #[must_use]
    pub fn has_forex_bills(&self, ledger: LedgerId) -> bool {
        match &self.own {
            Some(own) if own.contains_key(&ledger) => self.forex.contains(&ledger),
            Some(_) | None => has_forex_bills(self.books, ledger),
        }
    }
}
