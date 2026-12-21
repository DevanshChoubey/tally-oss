//! A ledger's balance now and after a draft voucher is saved (the "balance now ... after saving"
//! lines of the invoice, payment and receipt screens).
//!
//! Both figures are the trial balance's: the first over the books as they are, the second over a
//! copy of the books with the draft added. A screen never adds a voucher's amount to a balance
//! itself (rule C4). A nil balance (the trial balance leaves its row out) is the engine's own
//! [`LedgerClosing::Nil`], worked out by the trial balance's computation, never a zero assumed from
//! a missing row; only a ledger that is not in the books gives `Unsupported`.

use ledgerly_core::{Date, LedgerId, Outcome, Period, Unsupported, VoucherId};
use ledgerly_model::{Books, Posting, Scenario, Voucher};
use ledgerly_reports::trial_balance::{LedgerClosing, ledger_closing_with_stock};
use ledgerly_reports::{ColumnSpec, Detail, ReportError, ReportFilter, ReportKind, ReportParams};

use crate::error::ApiError;
use crate::facade::Api;

/// A ledger's balance before and after a draft voucher, as the trial balance gives them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BalanceChange {
    /// The balance on the voucher's date, over the books as they are.
    pub now: LedgerClosing,
    /// The balance on the voucher's date once the voucher is saved.
    pub after: LedgerClosing,
}

impl Api {
    /// `ledger`'s balance on `voucher`'s date now, and after `voucher` is saved.
    ///
    /// The draft must carry its ledger lines (an invoice gets them from [`Api::invoice_gst`]).
    ///
    /// # Errors
    /// [`ApiError::Report`] when the trial balance rejects the date; [`ApiError::Stale`] after a
    /// saved change whose reload failed.
    pub fn balance_change(
        &self,
        ledger: LedgerId,
        voucher: &Voucher,
    ) -> Result<Outcome<BalanceChange>, ApiError> {
        self.change(ledger, voucher, None)
    }

    /// As [`Api::balance_change`] for `voucher` opened for alteration as the stored voucher
    /// `altering`: `after` is the balance once `voucher` takes the stored one's place, so the
    /// stored voucher is not counted twice. `now` is over the books as they are, the stored
    /// voucher included.
    ///
    /// # Errors
    /// As [`Api::balance_change`].
    pub fn balance_change_without(
        &self,
        ledger: LedgerId,
        voucher: &Voucher,
        altering: VoucherId,
    ) -> Result<Outcome<BalanceChange>, ApiError> {
        self.change(ledger, voucher, Some(altering))
    }

    /// `ledger`'s balance on `on` over the books as they are: the trial balance's, as
    /// [`BalanceChange::now`] gives it for a voucher of that date. For a screen whose voucher does
    /// not build yet (a line whose cost centres are still open), so the account's "balance now"
    /// does not wait on the voucher (round s54).
    ///
    /// # Errors
    /// As [`Api::balance_change`].
    pub fn balance_on(
        &self,
        ledger: LedgerId,
        on: Date,
    ) -> Result<Outcome<LedgerClosing>, ApiError> {
        match self.cached_books()? {
            Outcome::Value(books) => ledger_balance(books, ledger, on),
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }

    /// The balance of `ledger` on `voucher`'s date now, and once `voucher` is saved: added as a
    /// new voucher, or in the place of the stored voucher `altering`.
    fn change(
        &self,
        ledger: LedgerId,
        voucher: &Voucher,
        altering: Option<VoucherId>,
    ) -> Result<Outcome<BalanceChange>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let on = voucher.date;
        let now = match ledger_balance(books, ledger, on)? {
            Outcome::Value(amount) => amount,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut with = books.clone();
        let mut draft = voucher.clone();
        if let Some(stored) = altering {
            if with.vouchers.remove(&stored).is_none() {
                return Ok(Outcome::Unsupported(Unsupported {
                    what: "the balance after saving an alteration".to_owned(),
                    reason: format!("voucher {} is not in the books", stored.0),
                }));
            }
            // The stored voucher's postings go, so only the draft in its place is counted.
            let kept: Vec<Posting> = with
                .postings
                .take_range(..)
                .into_iter()
                .filter(|p| p.voucher != stored)
                .collect();
            with.postings.insert_at(0, kept);
            draft.id = stored;
        } else {
            draft.id = VoucherId(
                with.vouchers
                    .keys()
                    .map(|id| id.0)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1),
            );
        }
        for line in &draft.ledger_lines {
            with.postings.push(Posting {
                voucher: draft.id,
                date: draft.date,
                ledger: line.ledger,
                amount: line.amount,
                status: draft.status,
                type_id: draft.type_id,
            });
        }
        with.postings.sort_by_key(|p| (p.date, p.voucher));
        with.vouchers.insert(draft.id, draft);
        let after = match ledger_balance(&with, ledger, on)? {
            Outcome::Value(amount) => amount,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(Outcome::Value(BalanceChange { now, after }))
    }
}

/// The trial balance's closing balance of `ledger` on `on`.
fn ledger_balance(
    books: &Books,
    ledger: LedgerId,
    on: Date,
) -> Result<Outcome<LedgerClosing>, ApiError> {
    let period = Period::new(on, on).map_err(|e| ReportError::Invalid {
        field: "date".to_owned(),
        reason: e.to_string(),
    })?;
    let params = ReportParams {
        kind: ReportKind::TrialBalance,
        period,
        as_of: on,
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    };
    Ok(ledger_closing_with_stock(
        books,
        &params,
        ledger,
        &mut |day| crate::report::valuations_at(books, day),
    )?)
}
