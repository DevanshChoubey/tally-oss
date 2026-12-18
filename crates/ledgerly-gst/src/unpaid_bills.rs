//! The 180-day rule over the books (round s23): every purchase bill that carries claimable input
//! tax credit and is not paid in full, with the day its 180 days run out, the return that carries
//! the reversal, and the reversal once it is due. The law and what is not decided are in
//! [`crate::itc_conditions`]; this module reads the books for it.
//!
//! # What is worked out
//!
//! * **Which bills.** Purchase vouchers (regular or post-dated, dated on or before `today`) on
//!   the forward charge whose claimable credit, as the GSTR-3B working of their month adds it to
//!   4(A)(5), is not nil. A purchase under reverse charge is left out: s.16(2) second proviso and
//!   Rule 37(1) do not apply "to the supplies on which tax is payable under reverse charge".
//! * **What was paid.** Read from the bill references (`itc_conditions::unpaid_invoice_from_bills`):
//!   payments against the purchase's new bill, dated on or before `today`. A bill whose payment
//!   cannot be told from the books is a row with its reason, never a guess.
//! * **While the 180 days run** (`today` on or before the later of the two possible 180th days),
//!   a bill with a balance is [`BillStatus::Running`]: the balance, the 180th day, and the tax
//!   period whose GSTR-3B would carry the reversal if nothing more is paid.
//! * **After they have run**, the reversal of [`crate::itc_conditions::rule37_reversal`]:
//!   [`BillStatus::Due`], or the bill is left out when it was paid within the 180 days.
//! * **The s.16(4) limit** of each bill's credit: 30 November after its financial year ends. The
//!   books do not record when the annual return was furnished, which ends the time earlier when
//!   it comes first, so the limit is the latest day ([`UnpaidBill::credit_latest_by`]).
//!
//! # Not decided
//!
//! * The filing frequency is the user's choice in Setup. When none is recorded the tax period of
//!   a reversal is `Unsupported`, never taken as monthly.
//! * Re-availing under Rule 37(2) after a later payment is worked out by
//!   [`crate::itc_conditions::rule37_reavail`]; no row calls it yet.

use ledgerly_core::{Date, Gstin, LedgerId, Outcome, Paise, Period, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, Voucher, VoucherStatus};
use time::Duration;

use crate::GstError;
use crate::gstr3b::{Gstr3bTaxAmounts, check_registration, purchase_claimable_credit};
use crate::itc_conditions::{
    RULE_37_DAYS, ReturnCycle, UnpaidReversal, itc_time_limit, next_tax_period, rule37_reversal,
    unpaid_invoice_from_bills,
};
use crate::pack::RulePack;

/// Where one bill stands under the 180-day rule on `today`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BillStatus {
    /// The 180 days have not run out and a balance is unpaid.
    Running {
        /// The balance unpaid on `today`.
        unpaid: Paise,
        /// The 180th day counted without the invoice day (the invoice date plus 180 days). The
        /// day before it is the 180th when the invoice day counts; see
        /// [`crate::itc_conditions`].
        day_180: Date,
        /// The tax period whose GSTR-3B carries the reversal if the balance is still unpaid.
        reversal_in: Outcome<Period>,
    },
    /// The 180 days have run out with a balance unpaid: the reversal Rule 37(1) asks for.
    Due(UnpaidReversal),
}

/// One purchase bill under the 180-day rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnpaidBill {
    /// The purchase voucher.
    pub voucher: VoucherId,
    /// The supplier's ledger, when the purchase names one.
    pub supplier: Option<LedgerId>,
    /// The supplier's invoice number (the voucher's reference), when entered.
    pub invoice: Option<String>,
    /// The supplier's invoice date, when entered.
    pub invoice_date: Option<Date>,
    /// The value of the supply with tax: the bill.
    pub payable: Option<Paise>,
    /// The claimable credit taken on the bill.
    pub credit: Gstr3bTaxAmounts,
    /// The latest day the credit can be taken (s.16(4)), unless the annual return comes first.
    pub credit_latest_by: Outcome<Date>,
    /// Where the bill stands, or why that is not known.
    pub status: Outcome<BillStatus>,
}

/// The 180-day rule over the books on one day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnpaidBillsWorking {
    /// The registration.
    pub gstin: Gstin,
    /// The day the working is for.
    pub today: Date,
    /// The filing frequency, when recorded.
    pub cycle: Option<ReturnCycle>,
    /// The bills with a balance or a reversal, in voucher id order.
    pub bills: Vec<UnpaidBill>,
    /// Bills with claimable credit paid in full: within the 180 days, or before `today` while
    /// they run.
    pub paid_in_time: usize,
}

/// Works out the 180-day rule for `gstin` on `today`.
///
/// # Errors
/// [`GstError::NotFound`] when the GSTIN is not the company's or a master is missing,
/// [`GstError::Invalid`] on a malformed voucher, [`GstError::Money`] on overflow.
pub fn build_unpaid_bills(
    books: &Books,
    gstin: &Gstin,
    today: Date,
    cycle: Option<ReturnCycle>,
    pack: &RulePack,
) -> Result<Outcome<UnpaidBillsWorking>, GstError> {
    let this_month = month_of(today)?;
    match check_registration(books, gstin, this_month)? {
        Outcome::Value(()) => {}
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    }
    let mut others: Vec<(BaseVoucherKind, &Voucher)> = Vec::new();
    let mut purchases = Vec::new();
    for v in books.vouchers.values() {
        if v.date > today {
            continue;
        }
        let kind = books
            .masters
            .voucher_types
            .get(&v.type_id)
            .ok_or_else(|| GstError::NotFound {
                what: format!("voucher type {}", v.type_id.0),
            })?
            .base;
        others.push((kind, v));
        let counted = match v.status {
            VoucherStatus::Regular | VoucherStatus::PostDated => true,
            VoucherStatus::Optional | VoucherStatus::Cancelled => false,
        };
        if kind == BaseVoucherKind::Purchase && counted {
            purchases.push(v);
        }
    }
    let mut bills = Vec::new();
    let mut paid_in_time = 0;
    for v in purchases {
        let credit = match purchase_claimable_credit(books, pack, v, month_of(v.date)?)? {
            Outcome::Value(Some(c)) => c,
            // Reverse charge: Rule 37 does not apply.
            Outcome::Value(None) => continue,
            Outcome::Unsupported(u) => {
                bills.push(row(
                    v,
                    None,
                    Gstr3bTaxAmounts::default(),
                    Outcome::Unsupported(u),
                ));
                continue;
            }
        };
        if credit == Gstr3bTaxAmounts::default() {
            continue;
        }
        let Some(supplier) = v.party else {
            bills.push(row(
                v,
                None,
                credit,
                Outcome::unsupported(
                    "the 180-day rule",
                    "the purchase names no supplier, so no payment can be tied to it",
                ),
            ));
            continue;
        };
        let inv = match unpaid_invoice_from_bills(v, supplier, others.iter().copied(), credit)? {
            Outcome::Value(inv) => inv,
            Outcome::Unsupported(u) => {
                bills.push(row(v, None, credit, Outcome::Unsupported(u)));
                continue;
            }
        };
        let payable = Some(inv.payable);
        match status(&inv, today, cycle)? {
            Some(s) => bills.push(row(v, payable, credit, s)),
            None => paid_in_time += 1,
        }
    }
    Ok(Outcome::Value(UnpaidBillsWorking {
        gstin: gstin.clone(),
        today,
        cycle,
        bills,
        paid_in_time,
    }))
}

/// Where one invoice stands on `today`, or `None` when it was paid in time.
fn status(
    inv: &crate::itc_conditions::UnpaidInvoice,
    today: Date,
    cycle: Option<ReturnCycle>,
) -> Result<Option<Outcome<BillStatus>>, GstError> {
    let Some(day_180) = inv.invoice_date.checked_add(Duration::days(RULE_37_DAYS)) else {
        return Ok(Some(Outcome::unsupported(
            "the 180-day rule",
            "the date is outside the supported calendar",
        )));
    };
    if today <= day_180 {
        let mut paid = inv.deemed_paid;
        for (_, p) in &inv.payments {
            paid = paid.checked_add(*p)?;
        }
        let unpaid = inv.payable.checked_sub(paid)?;
        if unpaid.get() <= 0 {
            return Ok(None);
        }
        let reversal_in = match cycle {
            None => no_cycle(),
            Some(c) => {
                let early = day_180.previous_day();
                match (
                    next_tax_period(day_180, c),
                    early.and_then(|d| next_tax_period(d, c)),
                ) {
                    (Some(a), Some(b)) if a == b => Outcome::Value(a),
                    (Some(_), Some(_)) => Outcome::unsupported(
                        "the return that carries the reversal",
                        format!(
                            "the 180 days end on {} or {day_180} depending on whether the \
                             invoice day is counted, and the tax period immediately following \
                             differs",
                            early.map_or_else(String::new, |d| d.to_string())
                        ),
                    ),
                    (None, _) | (_, None) => Outcome::unsupported(
                        "the return that carries the reversal",
                        "the date is outside the supported calendar",
                    ),
                }
            }
        };
        return Ok(Some(Outcome::Value(BillStatus::Running {
            unpaid,
            day_180,
            reversal_in,
        })));
    }
    let Some(cycle) = cycle else {
        // Whether anything is reversed does not depend on the frequency; only the return that
        // carries it does. Paid in time on both counts means paid in time.
        let monthly = rule37_reversal(inv, ReturnCycle::Monthly)?;
        let quarterly = rule37_reversal(inv, ReturnCycle::Quarterly)?;
        return Ok(match (monthly, quarterly) {
            (Outcome::Value(None), Outcome::Value(None)) => None,
            (Outcome::Value(_) | Outcome::Unsupported(_), _) => Some(no_cycle()),
        });
    };
    Ok(match rule37_reversal(inv, cycle)? {
        Outcome::Value(Some(r)) => Some(Outcome::Value(BillStatus::Due(r))),
        Outcome::Value(None) => None,
        Outcome::Unsupported(u) => Some(Outcome::Unsupported(u)),
    })
}

fn no_cycle<T>() -> Outcome<T> {
    Outcome::unsupported(
        "the return that carries the reversal",
        "the filing frequency (monthly or quarterly) is not recorded for the company; choose it \
         in Setup",
    )
}

fn row(
    v: &Voucher,
    payable: Option<Paise>,
    credit: Gstr3bTaxAmounts,
    status: Outcome<BillStatus>,
) -> UnpaidBill {
    let invoice_date = v.reference_date;
    UnpaidBill {
        voucher: v.id,
        supplier: v.party,
        invoice: v.reference.as_deref().map(str::to_owned),
        invoice_date,
        payable,
        credit,
        credit_latest_by: match invoice_date {
            Some(d) => itc_time_limit(d, None),
            None => Outcome::unsupported(
                "the input tax credit time limit",
                "the supplier's invoice date is not entered",
            ),
        },
        status,
    }
}

fn month_of(day: Date) -> Result<Period, GstError> {
    let first = day.replace_day(1).map_err(|e| invalid(&e.to_string()))?;
    let next = match first.month() {
        time::Month::December => first
            .replace_year(first.year() + 1)
            .and_then(|d| d.replace_month(time::Month::January)),
        m @ (time::Month::January
        | time::Month::February
        | time::Month::March
        | time::Month::April
        | time::Month::May
        | time::Month::June
        | time::Month::July
        | time::Month::August
        | time::Month::September
        | time::Month::October
        | time::Month::November) => first.replace_month(m.next()),
    }
    .map_err(|e| invalid(&e.to_string()))?;
    let last = next
        .previous_day()
        .ok_or_else(|| invalid("a month has no last day"))?;
    Ok(Period::new(first, last)?)
}

fn invalid(reason: &str) -> GstError {
    GstError::Invalid {
        field: "date".to_owned(),
        reason: reason.to_owned(),
    }
}
