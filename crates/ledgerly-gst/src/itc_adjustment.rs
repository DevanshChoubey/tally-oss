//! Input credit reversed and reclaimed by a journal, for GSTR-3B tables 4(B)(2), 4(A)(5) and
//! 4(D)(1) (round s93).
//!
//! # Sources (read 2026-12-20)
//!
//! * CBIC Circular 170/02/2022-GST paras 4.3 B to E, read in full on 2026-12-20 from
//!   <https://www.gstcouncil.gov.in/sites/default/files/2024-06/cir-170-02-2022-cgst.pdf>. Para
//!   4.3 C:
//!   credit reversed that "can be reclaimed in future subject to fulfilment of specific
//!   conditions", such as under rule 37, section 16(2)(b) or section 16(2)(c), is reported in
//!   table 4(B)(2); such credit "may be reclaimed in Table 4(A)(5)" and "all such reclaimed ITC
//!   shall also be shown in Table 4(D)(1)"; it adds that 4(B)(2) "may also be used" to reverse any
//!   credit taken in earlier periods by an inadvertent mistake (the reason `other`). Para 4.3 B puts
//!   permanent reversals (rules 38, 42, 43, section 17(5)) in 4(B)(1). Para 4.3 D: 4(C) is
//!   4(A) - [4(B)(1) + 4(B)(2)]. Para 4.3 E: section 17(5) credit needs no 4(D)(1) entry.
//! * The accounting product's help page "GSTR-3B report"
//!   (<https://help.tallysolutions.com/gstr-3b-report/>): table 4(B)(2) is filled from journal
//!   entries with the nature "Reversal of Input Tax Credit" and an additional detail (rule 37(2)
//!   non-payment, ISD credit note, others); 4(D)(1) holds the credit reclaimed, "particularly for
//!   disclosure purposes only", which "helps the system track the movement of temporary
//!   reversals"; the reclaim is a journal with the nature "Increase of Input Tax Credit" and the
//!   detail "Re-claim of reversal ITC (on account of buyer payment)". Its page on journal
//!   adjustments (<https://help.tallysolutions.com/tally-prime/gst-adjustment-transactions/india-gst-adjustments-tally/>)
//!   says the voucher "gets included in the return for the period" and names no purchase to tie
//!   it to, no balance check and no date other than the voucher's.
//!
//! * **Rule 42** (round s95). The same help page lists, for a reversal in 4(B), the additional
//!   details "Exempt and non-business supplies – Rule 42(1)(m)" and "On account of claiming more –
//!   Rule 42 (2)(a)", and for the increase of credit "Re-claim of reversal ITC – Rule 42 (2)(b)"
//!   (read 2026-12-20). The accounting product takes the Rule 42 reversal as a journal, so it is
//!   built the same way here. Para 4.3 B of the circular puts rule 42 reversals in 4(B)(1) (not
//!   reclaimable, "absolute in nature"), so a reversal with either Rule 42 reason is in 4(B)(1),
//!   not 4(B)(2); a reclaim with the Rule 42 reason is in 4(A)(5) and 4(D)(1) like any other
//!   reclaim (the help puts the reclaimed credit in 4(D)(1) along with 4(A)(5); the circular
//!   names no other row for it).
//!
//! # What is built
//!
//! A Journal voucher carrying the mark [`ITC_ADJUSTMENT_KEY`] (`reversal` or `reclaim`) and a
//! reason mark [`ITC_ADJUSTMENT_REASON_KEY`] in its extra fields is an input credit adjustment.
//! The amount per tax head comes from its lines on the tax ledgers: a reversal **credits** the
//! tax ledgers, a reclaim **debits** them. That is ordinary double entry (input tax is an asset:
//! giving it up credits it, taking it again debits it), not a rule quoted from any page. A line on the other side
//! of the same head is taken off; a head that comes out negative, a voucher with no tax line, or
//! a voucher that is not a Journal makes the return `Unsupported`, naming the voucher.
//!
//! * The voucher date decides the return (the help page names no other date): a reversal dated
//!   in the period is in 4(B)(2); a reclaim dated in the period is in 4(A)(5) and 4(D)(1).
//! * No purchase is named: the pages read tie the entry to none, so a running balance is kept per
//!   tax head: reversals up to a date less reclaims up to that date.
//! * A reclaim above that balance at its date is `Unsupported` for every return that includes it,
//!   naming the voucher (the books can hold one after an import, or after the reversal was
//!   altered or deleted). The API refuses to save one ([`room_at`]).
//! * The reasons are s.16(2)(b) (not received), s.16(2)(c) (supplier has not paid the tax) and
//!   other. Rule 37A (the supplier has not furnished GSTR-3B by 30 September after the year; the
//!   credit is reversed by 30 November and re-availed when he does; Notification 26/2022-Central
//!   Tax para 6, <https://cbic-gst.gov.in/pdf/central-tax/ct26-2022.pdf>, read 2026-12-25) is a case
//!   of s.16(2)(c): what the supplier filed is not in the books, so the user enters both journals.
//!   The 180-day rule (Rule 37) is **not** a reason: [`crate::rule37_period`] works its
//!   reversals out from the unpaid bills, and the help does not say how an entered one is kept
//!   from counting twice, so none is offered.

use ledgerly_core::{Date, DrCr, Outcome, Paise, Period, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, TaxLedgerKind, Voucher, VoucherStatus};

use crate::GstError;
use crate::gstr3b::{Gstr3bTaxAmounts, add_amounts, sub_amounts};
use crate::voucher_label::voucher_label as label;

/// The `what` of every refusal this module makes, so a caller can tell an adjustment that
/// cannot be read from another reason a table is `Unsupported`.
pub const ADJUSTMENT_WHAT: &str = "input credit reversed or reclaimed by a journal";

/// The extra field that makes a Journal an input credit adjustment: `reversal` or `reclaim`.
pub const ITC_ADJUSTMENT_KEY: &str = "gst.itc_adjustment";

/// The extra field with the reason of the adjustment: `not_received`, `supplier_unpaid` or
/// `other`.
pub const ITC_ADJUSTMENT_REASON_KEY: &str = "gst.itc_adjustment_reason";

/// What an adjustment does to the credit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdjustmentKind {
    /// Credit held back or given up for now (table 4(B)(2)).
    Reversal,
    /// Credit taken again (tables 4(A)(5) and 4(D)(1)).
    Reclaim,
}

impl AdjustmentKind {
    /// The value of the mark [`ITC_ADJUSTMENT_KEY`].
    #[must_use]
    pub const fn mark(self) -> &'static str {
        match self {
            AdjustmentKind::Reversal => "reversal",
            AdjustmentKind::Reclaim => "reclaim",
        }
    }

    fn from_mark(text: &str) -> Option<Self> {
        [AdjustmentKind::Reversal, AdjustmentKind::Reclaim]
            .into_iter()
            .find(|k| k.mark() == text)
    }

    /// The side of the tax ledgers that carries the amount.
    const fn side(self) -> DrCr {
        match self {
            AdjustmentKind::Reversal => DrCr::Cr,
            AdjustmentKind::Reclaim => DrCr::Dr,
        }
    }
}

/// Why the credit was reversed, or which condition is now met.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdjustmentReason {
    /// CGST Act s.16(2)(b): the goods or services are not received yet.
    NotReceived,
    /// CGST Act s.16(2)(c): the supplier has not paid the tax to the government.
    SupplierUnpaid,
    /// Another reason for which the credit can be reclaimed later.
    Other,
    /// Rule 42(1)(m): credit reversed for exempt and non-business supplies, month by month.
    /// A reversal only; it is in 4(B)(1).
    Rule42Monthly,
    /// Rule 42(2)(a): credit reversed because the year's final figure is above the months'. A
    /// reversal only; it is in 4(B)(1).
    Rule42Excess,
    /// Rule 42(2)(b): credit claimed again because the months' reversals are above the year's
    /// final figure. A reclaim only; it is in 4(A)(5) and 4(D)(1).
    Rule42Reclaim,
}

impl AdjustmentReason {
    /// Every reason offered, in the order a screen lists them.
    pub const ALL: [AdjustmentReason; 6] = [
        AdjustmentReason::NotReceived,
        AdjustmentReason::SupplierUnpaid,
        AdjustmentReason::Other,
        AdjustmentReason::Rule42Monthly,
        AdjustmentReason::Rule42Excess,
        AdjustmentReason::Rule42Reclaim,
    ];

    /// The reasons a screen offers for `kind`, in order.
    #[must_use]
    pub fn offered(kind: AdjustmentKind) -> Vec<AdjustmentReason> {
        AdjustmentReason::ALL
            .into_iter()
            .filter(|r| r.fits(kind))
            .collect()
    }

    /// Whether a journal of `kind` may carry this reason: the Rule 42 reasons go with one kind
    /// each.
    #[must_use]
    pub const fn fits(self, kind: AdjustmentKind) -> bool {
        match self {
            AdjustmentReason::NotReceived
            | AdjustmentReason::SupplierUnpaid
            | AdjustmentReason::Other => true,
            AdjustmentReason::Rule42Monthly | AdjustmentReason::Rule42Excess => {
                matches!(kind, AdjustmentKind::Reversal)
            }
            AdjustmentReason::Rule42Reclaim => matches!(kind, AdjustmentKind::Reclaim),
        }
    }

    /// Whether the reason is one of Rule 42 (its credit is permanent: 4(B)(1), and its reclaim is
    /// set against the Rule 42 reversals, not the temporary ones of 4(B)(2)).
    #[must_use]
    pub const fn is_rule_42(self) -> bool {
        match self {
            AdjustmentReason::NotReceived
            | AdjustmentReason::SupplierUnpaid
            | AdjustmentReason::Other => false,
            AdjustmentReason::Rule42Monthly
            | AdjustmentReason::Rule42Excess
            | AdjustmentReason::Rule42Reclaim => true,
        }
    }

    /// The value of the mark [`ITC_ADJUSTMENT_REASON_KEY`].
    #[must_use]
    pub const fn mark(self) -> &'static str {
        match self {
            AdjustmentReason::NotReceived => "not_received",
            AdjustmentReason::SupplierUnpaid => "supplier_unpaid",
            AdjustmentReason::Other => "other",
            AdjustmentReason::Rule42Monthly => "rule42_monthly",
            AdjustmentReason::Rule42Excess => "rule42_excess",
            AdjustmentReason::Rule42Reclaim => "rule42_reclaim",
        }
    }

    fn from_mark(text: &str) -> Option<Self> {
        AdjustmentReason::ALL.into_iter().find(|r| r.mark() == text)
    }
}

/// One input credit adjustment read from a journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItcAdjustment {
    /// The journal.
    pub voucher: VoucherId,
    /// The voucher as a short label for messages.
    pub label: String,
    /// The voucher date, which decides the return.
    pub date: Date,
    /// Reversal or reclaim.
    pub kind: AdjustmentKind,
    /// The reason.
    pub reason: AdjustmentReason,
    /// The amount per tax head.
    pub amounts: Gstr3bTaxAmounts,
}

/// What the adjustments dated in a return period add to table 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AdjustmentsInPeriod {
    /// Table 4(B)(2): reversals dated in the period, other than Rule 42.
    pub reversed: Gstr3bTaxAmounts,
    /// Table 4(B)(1): reversals under Rule 42 dated in the period.
    pub reversed_rule_42: Gstr3bTaxAmounts,
    /// Tables 4(A)(5) and 4(D)(1): reclaims dated in the period, Rule 42 ones included.
    pub reclaimed: Gstr3bTaxAmounts,
}

/// Returns the value of an `Outcome`, or leaves the function with the `Unsupported`.
macro_rules! supported {
    ($e:expr) => {
        match $e {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
    };
}

fn refuse<T>(v: &Voucher, reason: &str) -> Outcome<T> {
    Outcome::unsupported(ADJUSTMENT_WHAT, format!("{}: {reason}", label(v)))
}

/// `amounts` with `value` added to the head of a tax ledger kind; `None` for a kind that is not
/// a GST head.
fn add_to_head(
    amounts: Gstr3bTaxAmounts,
    kind: TaxLedgerKind,
    value: Paise,
) -> Result<Option<Gstr3bTaxAmounts>, GstError> {
    let mut more = Gstr3bTaxAmounts::default();
    match kind {
        TaxLedgerKind::Igst => more.integrated = value,
        TaxLedgerKind::Cgst => more.central = value,
        TaxLedgerKind::Sgst | TaxLedgerKind::Utgst => more.state_ut = value,
        TaxLedgerKind::Cess => more.cess = value,
        TaxLedgerKind::Tds | TaxLedgerKind::Tcs | TaxLedgerKind::Other => return Ok(None),
    }
    Ok(Some(add_amounts(amounts, more)?))
}

fn floored(a: Gstr3bTaxAmounts) -> Gstr3bTaxAmounts {
    let floor = |p: Paise| if p.is_negative() { Paise::ZERO } else { p };
    Gstr3bTaxAmounts {
        integrated: floor(a.integrated),
        central: floor(a.central),
        state_ut: floor(a.state_ut),
        cess: floor(a.cess),
    }
}

fn has_negative(a: Gstr3bTaxAmounts) -> bool {
    [a.integrated, a.central, a.state_ut, a.cess]
        .iter()
        .any(|p| p.is_negative())
}

/// The tax amounts of a journal's lines: `(on the kind's side, on the other side)`.
fn line_sums(
    books: &Books,
    v: &Voucher,
    kind: AdjustmentKind,
) -> Result<(Gstr3bTaxAmounts, Gstr3bTaxAmounts), GstError> {
    let mut wanted = Gstr3bTaxAmounts::default();
    let mut other = Gstr3bTaxAmounts::default();
    for line in &v.ledger_lines {
        let Some(tax) = books.masters.ledgers.get(&line.ledger).and_then(|l| l.tax) else {
            continue;
        };
        let target = if line.amount.side == kind.side() {
            &mut wanted
        } else {
            &mut other
        };
        if let Some(sum) = add_to_head(*target, tax.kind, line.amount.amount)? {
            *target = sum;
        }
    }
    Ok((wanted, other))
}

/// Reads one marked voucher.
fn read_one(
    books: &Books,
    v: &Voucher,
    kind_text: &str,
) -> Result<Outcome<ItcAdjustment>, GstError> {
    let Some(kind) = AdjustmentKind::from_mark(kind_text) else {
        return Ok(refuse(
            v,
            "its input credit mark is not a reversal or a reclaim; correct the voucher",
        ));
    };
    let reason = v
        .rare
        .extra
        .as_map()
        .get(ITC_ADJUSTMENT_REASON_KEY)
        .map(String::as_str)
        .and_then(AdjustmentReason::from_mark);
    let Some(reason) = reason else {
        return Ok(refuse(v, "it has no known reason; set the reason again"));
    };
    if !reason.fits(kind) {
        return Ok(refuse(
            v,
            "its reason does not go with a reversal or a reclaim of this kind; set the reason again",
        ));
    }
    let is_journal = books
        .masters
        .voucher_types
        .get(&v.type_id)
        .is_some_and(|t| t.base == BaseVoucherKind::Journal);
    if !is_journal {
        return Ok(refuse(v, "an input credit adjustment must be a journal"));
    }
    let (wanted, other) = line_sums(books, v, kind)?;
    let amounts = sub_amounts(wanted, other)?;
    if has_negative(amounts) {
        return Ok(refuse(
            v,
            "it posts to a tax ledger on the wrong side for a reversal (credit) or a reclaim (debit)",
        ));
    }
    if amounts == Gstr3bTaxAmounts::default() {
        return Ok(refuse(v, "it has no amount on a GST ledger"));
    }
    Ok(Outcome::Value(ItcAdjustment {
        voucher: v.id,
        label: label(v),
        date: v.date,
        kind,
        reason,
        amounts,
    }))
}

/// The adjustment `v` is, `None` when it carries no mark. Its status is not looked at: a draft
/// about to be saved is read the same way.
///
/// # Errors
/// [`GstError::Money`] on overflow.
pub fn adjustment_of(
    books: &Books,
    v: &Voucher,
) -> Result<Option<Outcome<ItcAdjustment>>, GstError> {
    match v.rare.extra.as_map().get(ITC_ADJUSTMENT_KEY) {
        Some(kind_text) => Ok(Some(read_one(books, v, kind_text)?)),
        None => Ok(None),
    }
}

/// Every input credit adjustment in the books, in order of date then voucher id. Cancelled and
/// optional vouchers are not in the books. `Unsupported` when a marked voucher cannot be read.
///
/// # Errors
/// [`GstError::Money`] on overflow.
pub fn adjustments(books: &Books) -> Result<Outcome<Vec<ItcAdjustment>>, GstError> {
    let mut out = Vec::new();
    for v in books.vouchers.values() {
        let Some(kind_text) = v.rare.extra.as_map().get(ITC_ADJUSTMENT_KEY) else {
            continue;
        };
        match v.status {
            VoucherStatus::Regular | VoucherStatus::PostDated => {}
            VoucherStatus::Optional | VoucherStatus::Cancelled => continue,
        }
        out.push(supported!(read_one(books, v, kind_text)?));
    }
    out.sort_by_key(|a| (a.date, a.voucher));
    Ok(Outcome::Value(out))
}

/// Reversals less reclaims, per head, of the adjustments dated on or before `date`, leaving out
/// the voucher `skip`.
fn balance(
    records: &[ItcAdjustment],
    date: Date,
    skip: Option<VoucherId>,
) -> Result<Gstr3bTaxAmounts, GstError> {
    let mut reversed = Gstr3bTaxAmounts::default();
    let mut reclaimed = Gstr3bTaxAmounts::default();
    for r in records
        .iter()
        .filter(|r| r.date <= date && Some(r.voucher) != skip)
    {
        match r.kind {
            AdjustmentKind::Reversal => reversed = add_amounts(reversed, r.amounts)?,
            AdjustmentKind::Reclaim => reclaimed = add_amounts(reclaimed, r.amounts)?,
        }
    }
    sub_amounts(reversed, reclaimed)
}

/// What can still be reclaimed on `date`, per head: the reversals dated on or before it less the
/// reclaims dated on or before it, never below zero. `skip` leaves out the voucher being saved or
/// altered.
///
/// # Errors
/// [`GstError::Money`] on overflow.
pub fn room_at(
    records: &[ItcAdjustment],
    date: Date,
    skip: Option<VoucherId>,
) -> Result<Gstr3bTaxAmounts, GstError> {
    Ok(floored(balance(records, date, skip)?))
}

/// The first reclaim dated on or before `up_to` that is above what was reversed and not yet
/// reclaimed at its date, with the amount left for it (before it, per head, never below zero).
/// Reclaims are taken in order of date then voucher id.
///
/// # Errors
/// [`GstError::Money`] on overflow.
pub fn first_over_reclaim(
    records: &[ItcAdjustment],
    up_to: Date,
) -> Result<Option<(VoucherId, String, Gstr3bTaxAmounts)>, GstError> {
    let mut reclaimed = Gstr3bTaxAmounts::default();
    for r in records
        .iter()
        .filter(|r| r.kind == AdjustmentKind::Reclaim && r.date <= up_to)
    {
        let reversed = reversed_to(records, r.date)?;
        let before = reclaimed;
        reclaimed = add_amounts(reclaimed, r.amounts)?;
        if has_negative(sub_amounts(reversed, reclaimed)?) {
            let left = floored(sub_amounts(reversed, before)?);
            return Ok(Some((r.voucher, r.label.clone(), left)));
        }
    }
    Ok(None)
}

fn reversed_to(records: &[ItcAdjustment], date: Date) -> Result<Gstr3bTaxAmounts, GstError> {
    let mut total = Gstr3bTaxAmounts::default();
    for r in records
        .iter()
        .filter(|r| r.kind == AdjustmentKind::Reversal && r.date <= date)
    {
        total = add_amounts(total, r.amounts)?;
    }
    Ok(total)
}

/// The adjustments dated in `period`, after checking that no reclaim dated on or before the
/// period's last day is above what was reversed and not yet reclaimed. `Unsupported` naming the
/// voucher when a marked voucher cannot be read or a reclaim is too large.
///
/// # Errors
/// [`GstError::Money`] on overflow.
pub fn adjustments_in_period(
    books: &Books,
    period: Period,
) -> Result<Outcome<AdjustmentsInPeriod>, GstError> {
    let records = supported!(adjustments(books)?);
    // The Rule 42 credit is permanent and has its own balance: its reclaims are set against its
    // own reversals, and the others against theirs.
    let (rule_42, temporary): (Vec<ItcAdjustment>, Vec<ItcAdjustment>) =
        records.iter().cloned().partition(|a| a.reason.is_rule_42());
    for group in [&temporary, &rule_42] {
        if let Some((_, name, _)) = first_over_reclaim(group, period.to())? {
            return Ok(Outcome::unsupported(
                ADJUSTMENT_WHAT,
                format!(
                    "{name} reclaims more input credit than was reversed and not yet reclaimed up to its date; \
                     a reversal may have been altered, deleted or imported; correct the reversal or the reclaim"
                ),
            ));
        }
    }
    let mut sums = AdjustmentsInPeriod::default();
    for r in records
        .iter()
        .filter(|r| period.from() <= r.date && r.date <= period.to())
    {
        match (r.kind, r.reason.is_rule_42()) {
            (AdjustmentKind::Reversal, false) => {
                sums.reversed = add_amounts(sums.reversed, r.amounts)?;
            }
            (AdjustmentKind::Reversal, true) => {
                sums.reversed_rule_42 = add_amounts(sums.reversed_rule_42, r.amounts)?;
            }
            (AdjustmentKind::Reclaim, true | false) => {
                sums.reclaimed = add_amounts(sums.reclaimed, r.amounts)?;
            }
        }
    }
    Ok(Outcome::Value(sums))
}
