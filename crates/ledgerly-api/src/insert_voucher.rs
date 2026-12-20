//! Inserting, adding and duplicating a voucher in a list (round s102).
//!
//! The Day Book page: with automatic numbering an inserted voucher "takes the position and
//! number you're inserting at" and the later vouchers of the type are renumbered; a duplicate
//! keeps the original's voucher type and, on the same date, takes the next available number
//! (<https://help.tallysolutions.com/day-book-tally/>, read 2026-12-20). The keys are Alt+I "To
//! insert a voucher in a report", Alt+2 "To create an entry in the report, by duplicating a
//! voucher" and Alt+A "To add a voucher in a report"
//! (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-12-20).
//!
//! The engine does the numbering ([`ledgerly_engine::vouchers::insert_voucher_indexed`]). This
//! module adds what only the facade can see: the audit log. A voucher that would be renumbered
//! is held back, and the insertion refused with that voucher named, when
//!
//! * an e-invoice or e-way bill record was kept for it (the number is on the portal's record);
//! * it is dated in a month a return was marked filed for (the books record the month, not which
//!   vouchers the return took, so every voucher of the month counts);
//! * another voucher of the same party names it by number in its reference (a credit or debit
//!   note against an invoice).
//!
//! Bill names, advances, bank matches, reverse-charge documents and e-invoice records name a
//! voucher by its id or by a name stored with the bill, never by the number text, so a renumbered
//! voucher is still the one they mean. Deleting a voucher under Renumber Vouchers
//! ([`ledgerly_engine::vouchers::delete_voucher_with_lock`]) checks the period lock and the
//! number's form only: it does not look at the three things above.

use std::collections::BTreeSet;

use ledgerly_core::{Date, LedgerId, Outcome, VoucherId};
use ledgerly_model::{Books, ThinVec, Voucher, VoucherStatus};
use ledgerly_store::Event;

use crate::command::{Command, CommandResult};
use crate::error::ApiError;
use crate::facade::Api;
use crate::gst_filing::GstFiling;

/// What lies outside the books about the vouchers an insertion would renumber.
pub(crate) struct Holds {
    /// Vouchers an e-invoice or e-way bill record was kept for.
    edoc: BTreeSet<VoucherId>,
    /// The first days of the return periods marked filed.
    filed: Vec<Date>,
    /// How many months a return period covers.
    span: i32,
    /// The (party, reference) pairs other vouchers carry.
    cited: BTreeSet<(LedgerId, String)>,
}

/// A date's month as one number.
fn month_index(date: Date) -> i32 {
    date.year()
        .saturating_mul(12)
        .saturating_add(i32::from(u8::from(date.month())))
}

impl Holds {
    /// Reads the audit log and the books.
    pub(crate) fn read(api: &Api, books: &Books) -> Result<Self, ApiError> {
        let mut edoc = BTreeSet::new();
        let mut filed = Vec::new();
        for record in api.journal()?.iter() {
            if let Event::EDocRecorded(event) = &record.event {
                edoc.insert(event.voucher());
            } else if let Event::Gstr3bFiled { period_start, .. } = &record.event {
                filed.push(*period_start);
            }
        }
        let span = match api.gst_filing()? {
            Some(GstFiling::Quarterly) => 3,
            Some(GstFiling::Monthly) | None => 1,
        };
        let mut cited = BTreeSet::new();
        for other in books.vouchers.values() {
            if let (Some(party), Some(reference)) = (other.party, other.reference.as_deref()) {
                cited.insert((party, reference.trim().to_owned()));
            }
        }
        Ok(Holds {
            edoc,
            filed,
            span,
            cited,
        })
    }

    /// Why voucher `v`'s number is not the books' to change, if it is not.
    pub(crate) fn why(&self, v: &Voucher) -> Option<String> {
        if self.edoc.contains(&v.id) {
            return Some("has an e-invoice or e-way bill record".to_owned());
        }
        let month = month_index(v.date);
        if self.filed.iter().any(|start| {
            let gap = month.saturating_sub(month_index(*start));
            (0..self.span).contains(&gap)
        }) {
            return Some("is in a return marked filed".to_owned());
        }
        let named = match (v.party, v.number.as_deref()) {
            (Some(party), Some(number)) => self.cited.contains(&(party, number.trim().to_owned())),
            (Some(_) | None, Some(_) | None) => false,
        };
        if named {
            Some("is named by its number on another voucher".to_owned())
        } else {
            None
        }
    }
}

/// What an insertion would change, worked out and not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsertionPreview {
    /// The number the new voucher takes.
    pub number: String,
    /// How many vouchers change number.
    pub moved: usize,
    /// The lowest number that changes, as (old, new).
    pub first: Option<(String, String)>,
    /// The highest number that changes, as (old, new).
    pub last: Option<(String, String)>,
}

fn number_text(v: &Voucher) -> String {
    v.number.as_deref().unwrap_or_default().to_owned()
}

impl Api {
    /// What inserting `voucher` before the stored voucher `before` would do: the number it takes
    /// and how many other vouchers change number, with the first and last change. Nothing is
    /// written. `Unsupported` names the voucher that stops the insertion.
    ///
    /// # Errors
    /// [`ApiError::Engine`] when the engine refuses the voucher; [`ApiError::Stale`] or
    /// [`ApiError::Store`] when the books cannot be read.
    pub fn insertion_preview(
        &self,
        voucher: Voucher,
        before: VoucherId,
    ) -> Result<Outcome<InsertionPreview>, ApiError> {
        let events = match self.plan(Command::InsertVoucher { voucher, before })? {
            Outcome::Value(events) => events,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut changes: Vec<(String, String)> = Vec::new();
        let mut number = String::new();
        for event in &events {
            if let Event::VoucherAltered { before, after } = event {
                changes.push((number_text(before), number_text(after)));
            } else if let Event::VoucherPosted(posted) = event {
                number = number_text(posted);
            }
        }
        Ok(Outcome::Value(InsertionPreview {
            number,
            moved: changes.len(),
            first: changes.last().cloned(),
            last: changes.first().cloned(),
        }))
    }

    /// Inserts `voucher` before the stored voucher `before`: one change, in the audit trail as
    /// the moved vouchers' alterations and the posting.
    ///
    /// `expected` is what the user was shown ([`Api::insertion_preview`]); when it is given and
    /// the books now give another answer (somebody saved in between), nothing is saved and the
    /// outcome is `Unsupported`, so the user is never given other numbers than the ones asked
    /// about.
    ///
    /// # Errors
    /// As [`Api::execute`].
    pub fn insert_voucher(
        &mut self,
        voucher: Voucher,
        before: VoucherId,
        expected: Option<&InsertionPreview>,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        if let Some(asked) = expected {
            match self.insertion_preview(voucher.clone(), before)? {
                Outcome::Value(now) if now == *asked => {}
                Outcome::Value(_) => {
                    return Ok(Outcome::unsupported(
                        "inserting a voucher",
                        "the numbers changed since you were asked; save again to see which \
                         vouchers change now",
                    ));
                }
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            }
        }
        self.execute(Command::InsertVoucher { voucher, before })
    }

    /// A new voucher made from stored voucher `id`, dated `date` (the original's date when
    /// `None`): its type, party, narration, lines and GST block are kept; its number, its id, its
    /// import identity, the bank date of its bank lines and the bill references of its lines (a
    /// new reference named after the first voucher, a settlement of a bill) are not. An e-invoice
    /// or e-way bill record belongs to the first voucher's id, so the copy has none. Post it as
    /// any new voucher: it takes the next number of its type, on its date. `Unsupported` for a
    /// cancelled voucher, which has no lines.
    ///
    /// # Errors
    /// [`ApiError::UnknownVoucher`] when `id` is not stored; [`ApiError::Stale`] or
    /// [`ApiError::Store`] when the books cannot be read.
    pub fn duplicate_voucher(
        &self,
        id: VoucherId,
        date: Option<Date>,
    ) -> Result<Outcome<Voucher>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let stored = books
            .vouchers
            .get(&id)
            .ok_or(ApiError::UnknownVoucher { id: id.0 })?;
        Ok(match stored.status {
            VoucherStatus::Cancelled => Outcome::unsupported(
                "duplicating a voucher",
                "a cancelled voucher has no lines to copy",
            ),
            VoucherStatus::Regular | VoucherStatus::Optional | VoucherStatus::PostDated => {
                Outcome::Value(duplicate_of(stored, date))
            }
        })
    }
}

/// The copy of `stored` a duplicate starts from: no id, number or import identity, the bank date
/// and bill references of its lines dropped, and `date` in place of its date when given.
#[must_use]
pub fn duplicate_of(stored: &Voucher, date: Option<Date>) -> Voucher {
    let mut copy = stored.clone();
    copy.id = VoucherId(0);
    copy.number = None;
    copy.tally = None;
    if let Some(day) = date {
        copy.date = day;
    }
    for line in &mut copy.ledger_lines {
        line.bills = ThinVec::new();
        if let Some(bank) = line.rare.bank_mut() {
            bank.bank_date = None;
        }
    }
    copy
}
