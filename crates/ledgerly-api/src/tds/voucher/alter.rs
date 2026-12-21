//! Altering a saved voucher that carries TDS or TCS (round s33).
//!
//! The product works the tax out on a bill when it is saved
//! (help.tallysolutions.com/tally/record-tds-on-expenses/ and /tcs-transactions-tally/, read
//! 2026-11-29) and opens a saved voucher in alteration mode
//! (help.tallysolutions.com/edit-log-for-masters-transactions/, read 2026-12-06). So a voucher
//! being altered opens as it was typed: the duty lines saving added are taken out and the party
//! (or, on a receipt, the cash or bank line) is back at the amount typed. Saving works the tax out
//! again with [`Api::apply_tax_at_source`]; the voucher keeps its id, so its own saved amount is
//! not one of the year's earlier sums (`earlier_credits`, `earlier_receipts`).
//!
//! Two guards keep a figure from changing that the user did not touch:
//! - A voucher whose tax a stat payment covers is refused: the payment and its challan hold the
//!   tax as it was.
//! - A voucher a later voucher to the same party was worked from is refused: that voucher's TDS
//!   (or TCS at receipt) counted this one's sum in the year's total and its catch-up.
//!
//! An optional voucher is in no total and no payment, so neither guard holds it (round s110).
//!
//! The draft must also give the stored voucher back exactly when saved untouched; otherwise the
//! masters, roles or rules changed since it was saved, and it is refused with that reason.

use std::collections::BTreeSet;

use ledgerly_core::{Date, DrCr, FinancialYear, LedgerId, Outcome, Unsupported, VoucherId};
use ledgerly_model::{Books, Voucher};

use super::cover::{advance_in_use_reason, bills_using};
use super::{
    Stripped, TCS_WORKING_KEY, TDS_WORKING_KEY, books_or, counts, is_receipt, readable_workings,
    shape_of, stored_advance_tds, stored_tcs_working, stored_tds_workings, strip_duty_lines,
    tcs_shape, voucher_ref,
};
use crate::command::Command;
use crate::error::ApiError;
use crate::facade::Api;
use crate::tds::masters::{TcsLedgerRole, TdsLedgerRole};
use crate::tds::payment::stored_challan;

/// What the refusals are for.
const WHAT: &str = "altering a voucher with TDS or TCS";

impl Api {
    /// Saved voucher `id` as it was typed, to open for alteration: its TDS and TCS duty lines
    /// are taken out, the party (or the receipt's cash or bank line) is back at the amount typed,
    /// and the stored workings are dropped. A voucher with neither comes back as stored.
    ///
    /// `Unsupported` when the voucher is not in the books, its tax was paid, a later voucher to
    /// the party was worked from it, or the draft saved untouched would not give it back exactly.
    ///
    /// # Errors
    /// As [`Api::apply_tax_at_source`].
    pub fn tax_at_source_alteration(&self, id: VoucherId) -> Result<Outcome<Voucher>, ApiError> {
        let books = match books_or(self)? {
            Ok(b) => b,
            Err(o) => return Ok(o),
        };
        let Some(stored) = books.vouchers.get(&id).cloned() else {
            return Ok(Outcome::unsupported(
                WHAT,
                format!("voucher {} is not in the books", id.0),
            ));
        };
        if let Some(why) = self.used_by_others(&books, &stored, &stored)? {
            return Ok(Outcome::unsupported(WHAT, why));
        }
        let draft = match self.as_typed(&books, stored.clone())? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if !counts(&stored) {
            // Optional: its tax is in no total, and is worked out anew when it is saved.
            return Ok(Outcome::Value(draft));
        }
        match self.apply_tax_at_source(draft.clone())? {
            Outcome::Value(again) if again == stored => Ok(Outcome::Value(draft)),
            Outcome::Value(_) => Ok(Outcome::unsupported(
                WHAT,
                "the tax the engine works out today for this voucher as typed is not the tax \
                 saved on it (the TDS or TCS roles, the party's details or the rules changed \
                 since it was saved); altering it here would change figures nobody touched",
            )),
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }

    /// `voucher`, an altered saved voucher, with its TDS and TCS worked out again as a save does
    /// ([`Api::apply_tax_at_source`]); its own saved amount is not one of the year's earlier
    /// sums. A voucher with neither comes back unchanged.
    ///
    /// `Unsupported` when the stored voucher's tax was paid, or a later voucher to its party or
    /// the altered voucher's party was worked from it.
    ///
    /// # Errors
    /// As [`Api::apply_tax_at_source`].
    pub fn apply_tax_at_source_altered(
        &self,
        voucher: Voucher,
    ) -> Result<Outcome<Voucher>, ApiError> {
        let books = match books_or(self)? {
            Ok(b) => b,
            Err(o) => return Ok(o),
        };
        if let Some(stored) = books.vouchers.get(&voucher.id)
            && let Some(why) = self.used_by_others(&books, stored, &voucher)?
        {
            return Ok(Outcome::unsupported(WHAT, why));
        }
        self.apply_tax_at_source(voucher)
    }

    /// `v` with its TDS and then its TCS duty lines taken out, as [`Api::apply_tds`] and
    /// [`Api::apply_tcs`] take them out before working the tax again, and its workings dropped.
    fn as_typed(&self, books: &Books, mut v: Voucher) -> Result<Outcome<Voucher>, ApiError> {
        let tds = self.tds_ledger_roles()?;
        match shape_of(self, &v, &tds)? {
            Outcome::Value(Some(shape)) => {
                let is_duty = |l: LedgerId| matches!(tds.get(&l), Some(TdsLedgerRole::Duty { .. }));
                // An advance payment's tax came off its cash or bank line, a bill's off the party.
                let raised = shape.bank.map_or(shape.party_index, |bank| bank.0);
                match strip_duty_lines(&mut v, &is_duty, raised, DrCr::Cr)? {
                    Stripped::Done => {}
                    Stripped::CannotRework => {
                        return Ok(Outcome::unsupported(
                            WHAT,
                            "the TDS line cannot be taken back off the party's credit",
                        ));
                    }
                    Stripped::ForeignOnDutyLine => {
                        return Ok(Outcome::unsupported(
                            WHAT,
                            "the TDS line holds an amount in a foreign currency",
                        ));
                    }
                }
            }
            Outcome::Value(None) => {}
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
        v.rare.extra.remove(TDS_WORKING_KEY);
        let tcs = self.tcs_ledger_roles()?;
        match tcs_shape(&v, &tcs, books)? {
            Outcome::Value(Some(shape)) => {
                let is_duty = |l: LedgerId| matches!(tcs.get(&l), Some(TcsLedgerRole::Duty { .. }));
                let (raised, _) = shape.bank.unwrap_or((shape.party_index, shape.party));
                match strip_duty_lines(&mut v, &is_duty, raised, DrCr::Dr)? {
                    Stripped::Done => {}
                    Stripped::CannotRework => {
                        return Ok(Outcome::unsupported(
                            WHAT,
                            "the TCS line cannot be taken back off the debit it was added to",
                        ));
                    }
                    Stripped::ForeignOnDutyLine => {
                        return Ok(Outcome::unsupported(
                            WHAT,
                            "the TCS line holds an amount in a foreign currency",
                        ));
                    }
                }
            }
            Outcome::Value(None) => {}
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
        v.rare.extra.remove(TCS_WORKING_KEY);
        Ok(Outcome::Value(v))
    }

    /// Why `stored`, altered to `altered`, cannot be: a stat payment covers its tax, or a later
    /// voucher to a party of either was worked from it. `None` when nothing was.
    fn used_by_others(
        &self,
        books: &Books,
        stored: &Voucher,
        altered: &Voucher,
    ) -> Result<Option<String>, ApiError> {
        // No sum of the year and no payment holds an optional voucher's figures: made regular, it
        // comes in as a new voucher of its date does.
        if !counts(stored) {
            return Ok(None);
        }
        let users = bills_using(books, stored);
        if !users.is_empty() {
            return Ok(Some(advance_in_use_reason(stored, &users)));
        }
        let tds = self.tds_ledger_roles()?;
        let tcs = self.tcs_ledger_roles()?;
        // Only a voucher that deducted or collected tax can have been paid for, and only one
        // whose sums count towards a year's total can have been counted by a later voucher; any
        // other voucher to the party is altered as any voucher is.
        let carries = |v: &Voucher| {
            stored_tds_workings(v).is_some()
                || stored_tcs_working(v).is_some()
                || v.ledger_lines.iter().any(|l| {
                    matches!(tds.get(&l.ledger), Some(TdsLedgerRole::Duty { .. }))
                        || matches!(tcs.get(&l.ledger), Some(TcsLedgerRole::Duty { .. }))
                })
        };
        let feeds = |v: &Voucher| {
            stored_advance_tds(v).is_some()
                || v.ledger_lines.iter().any(|l| {
                    matches!(tds.get(&l.ledger), Some(TdsLedgerRole::Expense { .. }))
                        || (is_receipt(books, v)
                            && matches!(tcs.get(&l.ledger), Some(TcsLedgerRole::Buyer { .. })))
                })
        };
        if !carries(stored) && !feeds(stored) && !feeds(altered) {
            return Ok(None);
        }
        if carries(stored)
            && let Some(why) = paid_by(books, stored)
        {
            return Ok(Some(why));
        }
        if !feeds(stored) && !feeds(altered) {
            return Ok(None);
        }
        let parties: BTreeSet<LedgerId> = stored
            .ledger_lines
            .iter()
            .chain(altered.ledger_lines.iter())
            .map(|l| l.ledger)
            .filter(|l| {
                matches!(tds.get(l), Some(TdsLedgerRole::Deductee { .. }))
                    || matches!(tcs.get(l), Some(TcsLedgerRole::Buyer { .. }))
            })
            .collect();
        if parties.is_empty() {
            return Ok(None);
        }
        let from: Date = stored.date.min(altered.date);
        let year = FinancialYear::containing(from)
            .and_then(FinancialYear::period)
            .map_err(ledgerly_tds::TdsError::from)?;
        let later: Vec<String> = books
            .vouchers
            .values()
            .filter(|v| counts(v) && v.id != stored.id && v.date >= from && year.contains(v.date))
            .filter(|v| v.ledger_lines.iter().any(|l| parties.contains(&l.ledger)))
            .filter(|v| {
                // A TDS working counts the year's earlier sums; a TCS working only at receipt.
                stored_tds_workings(v).is_some()
                    || (stored_tcs_working(v).is_some() && is_receipt(books, v))
            })
            .map(name_of)
            .collect();
        if later.is_empty() {
            return Ok(None);
        }
        Ok(Some(format!(
            "the later vouchers {} to the same party counted this voucher's sum in the year's \
             total when their tax was worked out; alter or cancel them first, or the tax they \
             hold would no longer agree with it",
            later.join(", ")
        )))
    }
}

/// The refusal for cancelling or deleting a voucher whose sum a later voucher taxed when the
/// year's limit was crossed (its catch-up line), naming that voucher: the later voucher and the
/// quarter's statement would go on holding tax on a sum the books no longer have. `None` for any
/// other command or a voucher nothing caught up. A payment does not stand in the way by itself:
/// the tax was deposited whether or not the voucher stays.
pub(crate) fn caught_up_guard(cmd: &Command, books: &Books) -> Option<Unsupported> {
    let (id, doing) = if let Command::CancelVoucher(id) = cmd {
        (*id, "cancelling")
    } else if let Command::DeleteVoucher(id) | Command::DeleteVoucherKeepingNumbers(id) = cmd {
        (*id, "deleting")
    } else {
        return None;
    };
    let stored = books.vouchers.get(&id).filter(|v| counts(v))?;
    let own = voucher_ref(id);
    let by: Vec<String> = books
        .vouchers
        .values()
        .filter(|v| counts(v) && v.id != id)
        .filter(|v| {
            readable_workings(v)
                .iter()
                .any(|w| w.catch_up.iter().any(|c| c.id == own))
        })
        .map(name_of)
        .collect();
    (!by.is_empty()).then(|| Unsupported {
        what: format!("{doing} a voucher whose TDS a later voucher deducted"),
        reason: format!(
            "the tax on voucher {} was deducted on voucher {}, which took the sums past the \
             limit; alter or cancel that one first, or it would keep tax on a sum that is no \
             longer in the books",
            name_of(stored),
            by.join(", ")
        ),
    })
}

/// Why `stored` cannot be altered, or cancelled by an import, because a stat payment's challan covers its tax, or a challan
/// cannot be read; `None` when no payment covers it.
pub(crate) fn paid_by(books: &Books, stored: &Voucher) -> Option<String> {
    let mut paid = Vec::new();
    for v in books.vouchers.values().filter(|v| counts(v)) {
        match stored_challan(v) {
            Some(Ok(c)) if c.covers.iter().any(|d| d.voucher == stored.id) => {
                paid.push(name_of(v));
            }
            Some(Err(_)) => {
                return Some(format!(
                    "the challan stored on payment {} cannot be read, so whether it paid this \
                     voucher's tax is not known",
                    name_of(v)
                ));
            }
            Some(Ok(_)) | None => {}
        }
    }
    (!paid.is_empty()).then(|| {
        format!(
            "its tax was paid with the stat payment {}; the payment and its challan hold the tax \
             as it was, so cancel the payment first",
            paid.join(", ")
        )
    })
}

/// How a voucher is named in a refusal: its number, else its id.
fn name_of(v: &Voucher) -> String {
    v.number
        .as_deref()
        .map_or_else(|| format!("id {}", v.id.0), str::to_owned)
}
