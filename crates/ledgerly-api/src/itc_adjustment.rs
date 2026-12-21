//! Input credit reversed or reclaimed by a journal (round s93): the draft journal, the room left
//! to reclaim, and the refusal of a reclaim that is too large.
//!
//! The engine side is [`ledgerly_gst::itc_adjustment`]: a Journal marked with
//! [`ITC_ADJUSTMENT_KEY`] and [`ITC_ADJUSTMENT_REASON_KEY`] puts its tax-ledger amounts in
//! GSTR-3B table 4(B)(2) (a reversal) or tables 4(A)(5) and 4(D)(1) (a reclaim), by the voucher
//! date. The sources are in that module. A reversal credits the tax ledgers and debits the
//! ledger the user names (the credit leaves the books); a reclaim debits the tax ledgers and
//! credits it.
//!
//! * [`Api::itc_adjustment_draft`] builds the journal; the user saves it like any journal.
//! * [`Api::itc_adjustment_room`] says what can still be reclaimed on a date, per tax head.
//! * Saving a reclaim above that room is refused, with the amount left. A reversal altered or
//!   deleted afterwards is not refused here: GSTR-3B is `Unsupported`, naming the reclaim, until
//!   the books agree again.

use ledgerly_core::{Date, DrCr, LedgerId, Outcome, Paise, Unsupported, VoucherId};
use ledgerly_gst::GstError;
use ledgerly_gst::gstr3b::Gstr3bTaxAmounts;
use ledgerly_gst::itc_adjustment::{
    AdjustmentKind, AdjustmentReason, ITC_ADJUSTMENT_KEY, ITC_ADJUSTMENT_REASON_KEY, adjustment_of,
    adjustments, first_over_reclaim, room_at,
};
use ledgerly_gst::registration::several_gstins;
use ledgerly_model::{Books, LedgerLine, Voucher};

use crate::error::ApiError;
use crate::facade::Api;
use crate::rcm_journal::{Chosen, HEADS, HeadLedgers, draft_voucher, get, ledger_of, line};
use crate::registration::same_registration;

fn invalid(reason: String) -> GstError {
    GstError::Invalid {
        field: "input credit reclaim".to_owned(),
        reason,
    }
}

/// The room left, as words: each head with its amount.
fn room_words(room: Gstr3bTaxAmounts) -> String {
    HEADS
        .iter()
        .map(|h| format!("{} {}", h.label(), get(&room, *h).to_rupees()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Refuses a reclaim above what was reversed and not yet reclaimed up to its date. `v` is the
/// voucher about to be saved. A voucher with no input credit mark, and books whose other
/// adjustments cannot be read (GSTR-3B refuses those itself), pass.
///
/// # Errors
/// [`GstError::Invalid`] naming the amount left; [`GstError::Money`] on overflow.
pub(crate) fn refuse_over_reclaim(books: &Books, v: &Voucher) -> Result<(), GstError> {
    let this = match adjustment_of(books, v)? {
        None => return Ok(()),
        Some(Outcome::Value(this)) => this,
        Some(Outcome::Unsupported(u)) => return Err(invalid(u.reason)),
    };
    if this.kind == AdjustmentKind::Reversal {
        return Ok(());
    }
    let mut others = match adjustments(books)? {
        Outcome::Value(all) => all,
        Outcome::Unsupported(_) => return Ok(()),
    };
    // A Rule 42 reclaim is set against the Rule 42 reversals only, and the others against theirs.
    // Nor is one registration's credit reclaimed against another's reversal (round s110).
    others.retain(|a| {
        a.voucher != v.id
            && a.reason.is_rule_42() == this.reason.is_rule_42()
            && books
                .vouchers
                .get(&a.voucher)
                .is_none_or(|w| same_registration(&books.company, w, v))
    });
    let room = room_at(&others, this.date, None)?;
    let too_much = HEADS
        .iter()
        .any(|h| get(&this.amounts, *h) > get(&room, *h));
    if too_much {
        return Err(invalid(format!(
            "This reclaim is more than the credit reversed and not yet reclaimed up to {}. Left to reclaim: {}. Lower the amount, or enter the reversal first.",
            this.date,
            room_words(room)
        )));
    }
    others.push(this);
    others.sort_by_key(|a| (a.date, a.voucher));
    if let Some((_, name, left)) = first_over_reclaim(&others, Date::MAX)? {
        return Err(invalid(format!(
            "Saving this would leave {name} above the credit reversed before it. Left for it: {}.",
            room_words(left)
        )));
    }
    Ok(())
}

impl Api {
    /// What can still be reclaimed on `date`, per tax head: the reversals dated on or before it
    /// less the reclaims dated on or before it. `skip` leaves out the journal being altered.
    /// `Unsupported` when a marked journal cannot be read.
    ///
    /// # Errors
    /// [`ApiError::Gst`] on overflow; [`ApiError::Stale`] after a saved change whose reload
    /// failed.
    pub fn itc_adjustment_room(
        &self,
        date: Date,
        skip: Option<VoucherId>,
    ) -> Result<Outcome<Gstr3bTaxAmounts>, ApiError> {
        self.itc_adjustment_room_for(date, skip, false)
    }

    /// As [`Api::itc_adjustment_room`], for the Rule 42 reversals (`rule_42` true) or for the
    /// others (false): each group is reclaimed against its own reversals.
    ///
    /// # Errors
    /// [`ApiError::Gst`] on overflow; [`ApiError::Stale`] after a saved change whose reload
    /// failed.
    pub fn itc_adjustment_room_for(
        &self,
        date: Date,
        skip: Option<VoucherId>,
        rule_42: bool,
    ) -> Result<Outcome<Gstr3bTaxAmounts>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Some(reason) = several_gstins(&books.company, NOT_APART) {
            return Ok(refused(&reason));
        }
        match adjustments(books)? {
            Outcome::Value(mut all) => {
                all.retain(|a| a.reason.is_rule_42() == rule_42);
                Ok(Outcome::Value(room_at(&all, date, skip)?))
            }
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }

    /// The journal that reverses or reclaims `amounts` of input credit on `date` for `reason`:
    /// the tax ledgers on one side (credit for a reversal, debit for a reclaim) and `other` on the
    /// other, with the marks the return reads. `tax_ledgers` names the tax ledger of a head when
    /// the company has several. `Unsupported` when the amount is nil, a head has no tax ledger or
    /// several to choose from, or the company has no journal type.
    ///
    /// # Errors
    /// [`ApiError::Gst`] on overflow; [`ApiError::Stale`] after a saved change whose reload
    /// failed.
    pub fn itc_adjustment_draft(
        &self,
        date: Date,
        kind: AdjustmentKind,
        reason: AdjustmentReason,
        amounts: Gstr3bTaxAmounts,
        other: LedgerId,
        tax_ledgers: HeadLedgers,
    ) -> Result<Outcome<Voucher>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Some(reason) = several_gstins(&books.company, NOT_APART) {
            return Ok(refused(&reason));
        }
        let (tax_side, other_side) = match kind {
            AdjustmentKind::Reversal => (DrCr::Cr, DrCr::Dr),
            AdjustmentKind::Reclaim => (DrCr::Dr, DrCr::Cr),
        };
        let mut lines: Vec<LedgerLine> = Vec::new();
        let mut total = Paise::ZERO;
        for head in HEADS {
            let amount = get(&amounts, head);
            if amount.is_zero() {
                continue;
            }
            match ledger_of(books, head, tax_ledgers.of(head)) {
                Ok(Chosen::One(id)) => lines.push(line(id, tax_side, amount)),
                Ok(Chosen::Ask(_)) => {
                    return Ok(refused(&format!(
                        "the company has several {} tax ledgers; choose the one to post to",
                        head.label()
                    )));
                }
                Err(why) => return Ok(refused(&why)),
            }
            total = total.checked_add(amount).map_err(GstError::from)?;
        }
        if lines.is_empty() {
            return Ok(refused("enter an amount on at least one tax head"));
        }
        lines.push(line(other, other_side, total));
        let narration = format!(
            "Input credit {} for GSTR-3B",
            match kind {
                AdjustmentKind::Reversal => "reversed",
                AdjustmentKind::Reclaim => "reclaimed",
            }
        );
        let drafted = draft_voucher(
            books,
            ledgerly_model::BaseVoucherKind::Journal,
            date,
            lines,
            (ITC_ADJUSTMENT_KEY, kind.mark().to_owned()),
            narration,
        );
        Ok(drafted.map(|mut v| {
            v.rare.extra.insert(
                ITC_ADJUSTMENT_REASON_KEY.to_owned(),
                reason.mark().to_owned(),
            );
            v
        }))
    }
}

/// Why the journal is not drafted for a company with several GSTINs (round s110).
const NOT_APART: &str = "this journal is not worked out for each of them yet";

fn refused<T>(reason: &str) -> Outcome<T> {
    Outcome::Unsupported(Unsupported {
        what: "input credit reversed or reclaimed by a journal".to_owned(),
        reason: reason.to_owned(),
    })
}
