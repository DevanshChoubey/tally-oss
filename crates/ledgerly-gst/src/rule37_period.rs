//! What the 180-day rule (CGST Rule 37) puts in one GSTR-3B return (round s73): the reversal for
//! table 4(B)(2) and the credit that can be reclaimed from that return on.
//!
//! # The law
//!
//! CBIC Circular 170/02/2022-GST para 4.3 C (6 July 2022; read 2026-12-20 in the GST Council's
//! copy, gstcouncil.gov.in): the registered person "will report reversal of ITC, which are not
//! permanent in nature and can be reclaimed in future subject to fulfilment of specific
//! conditions, such as on account of rule 37 of CGST Rules (non-payment of consideration to
//! supplier within 180 days), section 16(2)(b) and section 16(2)(c) of the CGST Act in Table 4
//! (B) (2). Such ITC may be reclaimed in Table 4(A)(5) on fulfilment of necessary conditions.
//! Further, all such reclaimed ITC shall also be shown in Table 4(D)(1)."
//!
//! Rule 37(1) names the return that carries a reversal ("the tax period immediately following the
//! period of one hundred and eighty days"), so 4(B)(2) of a return is the sum of the reversals
//! whose return it is. Rule 37(2) names no return for the reclaim and the circular names none, so
//! the reclaim is not placed in 4(A)(5) or 4(D)(1) here: [`Rule37InPeriod::reclaimable`] is the
//! credit that may be reclaimed in the return or after it, as information.
//!
//! # What is worked out
//!
//! The sums are those of [`crate::unpaid_bills`] (`rule37_reversal`, `rule37_reavail`) as of the
//! period's last day; nothing is summed twice here.
//!
//! * [`Rule37InPeriod::reversed`]: the reversals of the bills in
//!   [`crate::unpaid_bills::BillStatus::Due`] whose `tax_period` is the period. A bill still
//!   [`crate::unpaid_bills::BillStatus::Running`] on the last day has its 180th day on or after
//!   that day, so its return is a later one: it is not in the sum.
//! * [`Rule37InPeriod::reclaimable`]: the claims of the re-availed credit whose earliest return
//!   is the period or an earlier one. The books do not record the return a claim was really made
//!   in, so a claim already taken in an earlier return is in it too.
//!
//! # Whole or nothing
//!
//! Each is `Unsupported` when no filing frequency is recorded, when the period is not a return
//! period of that frequency, when the 180-day working is, and when any bill that could belong to
//! it cannot be worked out; the reasons are listed. No partial sum is given as the total. A bill
//! that cannot be worked out is left out of the check only when it certainly does not belong:
//! its return is the period after the one holding its 180th day (the invoice date plus 180
//! days), so a bill whose return is another period is not the period's. A bill with no invoice
//! date cannot be placed and always blocks.

use ledgerly_core::{Date, Gstin, Outcome, Period, Unsupported, VoucherId};
use ledgerly_model::Books;
use time::Duration;

use crate::GstError;
use crate::gstr3b::{Gstr3bTaxAmounts, add_amounts};
use crate::itc_conditions::{RULE_37_DAYS, ReturnCycle, next_tax_period, tax_period_containing};
use crate::pack::RulePack;
use crate::return_facts::ReturnFacts;
use crate::unpaid_bills::{
    BillStatus, UnpaidBillsWorking, build_unpaid_bills_with_facts, no_cycle,
};
use crate::voucher_label::voucher_name;

/// The effect of Rule 37 on one GSTR-3B return.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule37InPeriod {
    /// Table 4(B)(2): the credit Rule 37(1) reverses in this return, per tax head.
    pub reversed: Outcome<Gstr3bTaxAmounts>,
    /// The credit Rule 37(2) lets the user reclaim in this return or after it (earliest return
    /// the period or earlier): information, not added to 4(A)(5) or 4(D)(1).
    pub reclaimable: Outcome<Gstr3bTaxAmounts>,
}

/// The effect of Rule 37 on the return for `period`, worked as of its last day.
///
/// With no filing `cycle` both parts are `Unsupported`.
///
/// # Errors
/// [`GstError::NotFound`], [`GstError::Invalid`] and [`GstError::Money`] as
/// [`crate::unpaid_bills::build_unpaid_bills`].
pub fn rule37_in_period(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    cycle: Option<ReturnCycle>,
    pack: &RulePack,
) -> Result<Rule37InPeriod, GstError> {
    rule37_in_period_with_facts(books, gstin, period, pack, &ReturnFacts::with_cycle(cycle))
}

/// As [`rule37_in_period`], with what the company records about its returns.
///
/// # Errors
/// As [`rule37_in_period`].
pub fn rule37_in_period_with_facts(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    pack: &RulePack,
    facts: &ReturnFacts,
) -> Result<Rule37InPeriod, GstError> {
    let Some(cycle) = facts.cycle else {
        return Ok(both(&no_cycle()));
    };
    if tax_period_containing(period.from(), cycle) != Some(period) {
        return Ok(both(&Outcome::unsupported(
            "Rule 37 in this return",
            "the period is not a return period of the filing frequency recorded for the company",
        )));
    }
    match build_unpaid_bills_with_facts(books, gstin, period.to(), pack, facts)? {
        Outcome::Value(w) => in_period(&w, period, &|id| voucher_name(books, id)),
        Outcome::Unsupported(u) => Ok(both(&Outcome::Unsupported(u))),
    }
}

/// The effect of Rule 37 on the return for `period`, from the 180-day working `w` made as of the
/// period's last day (`w.today` is `period.to()`), with `period` a return period of `w.cycle`.
/// The working holds no voucher number, so a refusal made here names a bill by its id;
/// [`rule37_in_period`], which has the books, names it by its number.
///
/// # Errors
/// [`GstError::Money`] on overflow.
pub fn rule37_in_period_of(
    w: &UnpaidBillsWorking,
    period: Period,
) -> Result<Rule37InPeriod, GstError> {
    in_period(w, period, &|id| format!("voucher {}", id.0))
}

/// How a refusal names the purchase voucher of a bill.
type Named<'a> = &'a dyn Fn(VoucherId) -> String;

fn in_period(
    w: &UnpaidBillsWorking,
    period: Period,
    named: Named<'_>,
) -> Result<Rule37InPeriod, GstError> {
    let Some(cycle) = w.cycle else {
        return Ok(both(&no_cycle()));
    };
    Ok(Rule37InPeriod {
        reversed: reversed(w, period, cycle, named)?,
        reclaimable: reclaimable(w, period, named)?,
    })
}

/// Both parts refused for one reason.
fn both(why: &Outcome<()>) -> Rule37InPeriod {
    let copy = || match why {
        Outcome::Unsupported(u) => Outcome::Unsupported(u.clone()),
        Outcome::Value(()) => Outcome::unsupported("Rule 37 in this return", "not worked out"),
    };
    Rule37InPeriod {
        reversed: copy(),
        reclaimable: copy(),
    }
}

/// The bills that cannot be worked out and could belong, as one refusal; `None` when none.
fn blocked(what: &str, reasons: &[String]) -> Option<Unsupported> {
    if reasons.is_empty() {
        return None;
    }
    Some(Unsupported {
        what: what.to_owned(),
        reason: format!(
            "a bill that could belong to it cannot be worked out, so no total is given: {}",
            reasons.join("; ")
        ),
    })
}

/// 4(B)(2): the reversals whose return is `period`.
fn reversed(
    w: &UnpaidBillsWorking,
    period: Period,
    cycle: ReturnCycle,
    named: Named<'_>,
) -> Result<Outcome<Gstr3bTaxAmounts>, GstError> {
    let mut total = Gstr3bTaxAmounts::default();
    let mut reasons = Vec::new();
    for b in &w.bills {
        match &b.status {
            // The 180th day is on or after the period's last day: the return is a later one.
            Outcome::Value(BillStatus::Running { .. }) => {}
            Outcome::Value(BillStatus::Due(r)) => {
                if r.tax_period == period {
                    total = add_amounts(total, r.reversal)?;
                }
            }
            Outcome::Unsupported(u) => {
                if return_may_be(b.invoice_date, period, cycle) {
                    reasons.push(format!("{}: {}", named(b.voucher), u.reason));
                }
            }
        }
    }
    Ok(match blocked("GSTR-3B table 4(B)(2)", &reasons) {
        Some(u) => Outcome::Unsupported(u),
        None => Outcome::Value(total),
    })
}

/// The credit that may be reclaimed in `period` or later.
fn reclaimable(
    w: &UnpaidBillsWorking,
    period: Period,
    named: Named<'_>,
) -> Result<Outcome<Gstr3bTaxAmounts>, GstError> {
    let mut total = Gstr3bTaxAmounts::default();
    let mut reasons = Vec::new();
    for b in &w.reavailed {
        match &b.reavailing {
            Outcome::Value(r) => {
                for c in &r.claims.claims {
                    if c.earliest_period.to() <= period.to() {
                        total = add_amounts(total, c.credit)?;
                    }
                }
            }
            Outcome::Unsupported(u) => {
                reasons.push(format!("{}: {}", named(b.voucher), u.reason));
            }
        }
    }
    for b in &w.bills {
        if let Outcome::Unsupported(u) = &b.status
            && paid_after_may_be(b.invoice_date, period)
        {
            reasons.push(format!("{}: {}", named(b.voucher), u.reason));
        }
    }
    Ok(match blocked("Credit that can be reclaimed", &reasons) {
        Some(u) => Outcome::Unsupported(u),
        None => Outcome::Value(total),
    })
}

/// Whether a bill with this invoice date may have its return in `period`: its return is the
/// period after the one holding the 180th day. A bill with no date, or a date outside the
/// calendar, cannot be placed.
fn return_may_be(invoice: Option<Date>, period: Period, cycle: ReturnCycle) -> bool {
    let Some(day_180) = invoice.and_then(|d| d.checked_add(Duration::days(RULE_37_DAYS))) else {
        return true;
    };
    next_tax_period(day_180, cycle).is_none_or(|p| p == period)
}

/// Whether a bill with this invoice date may have a payment after its 180th day and on or before
/// the period's last day, which is what a reclaim needs.
fn paid_after_may_be(invoice: Option<Date>, period: Period) -> bool {
    let Some(day_180) = invoice.and_then(|d| d.checked_add(Duration::days(RULE_37_DAYS))) else {
        return true;
    };
    day_180 < period.to()
}
