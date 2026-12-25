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

use ledgerly_core::{Date, DrCr, Gstin, LedgerId, Outcome, Paise, Unsupported, VoucherId};
use ledgerly_gst::GstError;
use ledgerly_gst::gstr3b::Gstr3bTaxAmounts;
use ledgerly_gst::itc_adjustment::{
    AdjustmentKind, AdjustmentReason, ITC_ADJUSTMENT_KEY, ITC_ADJUSTMENT_REASON_KEY, adjustment_of,
    adjustments, first_over_reclaim, room_at,
};
use ledgerly_model::{Books, LedgerLine, Voucher, registration_for};

use crate::error::ApiError;
use crate::facade::Api;
use crate::rcm_journal::{
    Chosen, HEADS, HeadLedgers, draft_voucher, get, ledger_of, line, recorded,
};
use crate::rcm_marks::chosen_gstin;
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

/// The input credit journal a caller wants drafted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItcAdjustmentDraft {
    /// The date of the journal, whose month's return reads it.
    pub date: Date,
    /// Whether credit is reversed or reclaimed.
    pub kind: AdjustmentKind,
    /// Why.
    pub reason: AdjustmentReason,
    /// How much, per tax head.
    pub amounts: Gstr3bTaxAmounts,
    /// The ledger on the other side.
    pub other: LedgerId,
    /// The tax ledger of each head, for a company with several.
    pub tax_ledgers: HeadLedgers,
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
        self.itc_adjustment_room_of(None, date, skip, rule_42)
    }

    /// As [`Api::itc_adjustment_room_for`], for the journals of `gstin` (round s111): the credit of
    /// each registration is its own (CGST Act s.25(4)). A company with one GSTIN need give none;
    /// with several and none given the answer is `Unsupported`.
    ///
    /// # Errors
    /// As [`Api::itc_adjustment_room_for`].
    pub fn itc_adjustment_room_of(
        &self,
        gstin: Option<&Gstin>,
        date: Date,
        skip: Option<VoucherId>,
        rule_42: bool,
    ) -> Result<Outcome<Gstr3bTaxAmounts>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let own = match chosen_gstin(&books.company, gstin) {
            Ok(own) => own,
            Err(reason) => return Ok(refused(&reason)),
        };
        match adjustments(books)? {
            Outcome::Value(mut all) => {
                all.retain(|a| a.reason.is_rule_42() == rule_42);
                if let Some(own) = own {
                    let mut its = Vec::new();
                    for a in all {
                        match gstin_of(books, a.voucher) {
                            Ok(of) if of == own => its.push(a),
                            Ok(_) => {}
                            Err(reason) => return Ok(refused(&reason)),
                        }
                    }
                    all = its;
                }
                Ok(Outcome::Value(room_at(&all, date, skip)?))
            }
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }

    /// The journal that reverses or reclaims `amounts` of input credit on `date` for `reason`:
    /// the tax ledgers on one side (credit for a reversal, debit for a reclaim) and `other` on the
    /// other, with the marks the return reads. `tax_ledgers` names the tax ledger of a head when
    /// the company has several. `Unsupported` when the amount is nil, a head has no tax ledger or
    /// several to choose from, the company has no journal type, or it has several GSTINs
    /// ([`Api::itc_adjustment_draft_of`]).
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
        let wanted = ItcAdjustmentDraft {
            date,
            kind,
            reason,
            amounts,
            other,
            tax_ledgers,
        };
        self.itc_adjustment_draft_of(None, &wanted)
    }

    /// [`Api::itc_adjustment_draft`] for the credit of `gstin` (round s111); the draft records it
    /// when the company has several.
    ///
    /// # Errors
    /// As [`Api::itc_adjustment_draft`].
    pub fn itc_adjustment_draft_of(
        &self,
        gstin: Option<&Gstin>,
        wanted: &ItcAdjustmentDraft,
    ) -> Result<Outcome<Voucher>, ApiError> {
        let ItcAdjustmentDraft {
            date, kind, reason, ..
        } = *wanted;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let own = match chosen_gstin(&books.company, gstin) {
            Ok(own) => own,
            Err(reason) => return Ok(refused(&reason)),
        };
        let (lines, narration) = match draft_lines(books, wanted)? {
            Ok(lines) => lines,
            Err(why) => return Ok(refused(&why)),
        };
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
            recorded(v, own)
        }))
    }
}

/// The lines of the journal `wanted` and its narration, or the words that say why there is none.
fn draft_lines(
    books: &Books,
    wanted: &ItcAdjustmentDraft,
) -> Result<Result<(Vec<LedgerLine>, String), String>, GstError> {
    let (tax_side, other_side) = match wanted.kind {
        AdjustmentKind::Reversal => (DrCr::Cr, DrCr::Dr),
        AdjustmentKind::Reclaim => (DrCr::Dr, DrCr::Cr),
    };
    let mut lines: Vec<LedgerLine> = Vec::new();
    let mut total = Paise::ZERO;
    for head in HEADS {
        let amount = get(&wanted.amounts, head);
        if amount.is_zero() {
            continue;
        }
        match ledger_of(books, head, wanted.tax_ledgers.of(head)) {
            Ok(Chosen::One(id)) => lines.push(line(id, tax_side, amount)),
            Ok(Chosen::Ask(_)) => {
                return Ok(Err(format!(
                    "the company has several {} tax ledgers; choose the one to post to",
                    head.label()
                )));
            }
            Err(why) => return Ok(Err(why)),
        }
        total = total.checked_add(amount).map_err(GstError::from)?;
    }
    if lines.is_empty() {
        return Ok(Err("enter an amount on at least one tax head".to_owned()));
    }
    lines.push(line(wanted.other, other_side, total));
    let narration = format!(
        "Input credit {} for GSTR-3B",
        match wanted.kind {
            AdjustmentKind::Reversal => "reversed",
            AdjustmentKind::Reclaim => "reclaimed",
        }
    );
    Ok(Ok((lines, narration)))
}

/// The GSTIN the adjustment `voucher` belongs to, or why it cannot be told.
fn gstin_of(books: &Books, voucher: VoucherId) -> Result<&Gstin, String> {
    let v = books
        .vouchers
        .get(&voucher)
        .ok_or_else(|| "an adjustment is not in the books".to_owned())?;
    registration_for(&books.company, v)
        .map(|r| &r.gstin)
        .map_err(|e| e.to_string())
}

fn refused<T>(reason: &str) -> Outcome<T> {
    Outcome::Unsupported(Unsupported {
        what: "input credit reversed or reclaimed by a journal".to_owned(),
        reason: reason.to_owned(),
    })
}
