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
//! * **What was paid.** Read from the bill references (`itc_conditions::unpaid_invoice_net_of_notes`):
//!   payments against the purchase's new bill, dated on or before `today`, with the value and credit
//!   less the debit notes on it. A purchase with a payment on account, or on a ledger not kept bill
//!   by bill, is paid when nothing at all was left to pay the supplier on some day of the 180
//!   ([`crate::rule37_settled`], round s111). A bill whose payment
//!   cannot be told from the books is a row with its reason, never a guess.
//! * **While the 180 days run** (`today` on or before the later of the two possible 180th days),
//!   a bill with a balance is [`BillStatus::Running`]: the balance, the 180th day, and the tax
//!   period whose GSTR-3B would carry the reversal if nothing more is paid.
//! * **After they have run**, the reversal of [`crate::itc_conditions::rule37_reversal`]:
//!   [`BillStatus::Due`], or the bill is left out when it was paid within the 180 days.
//! * **The s.16(4) limit** of each bill's credit: 30 November after its financial year ends, or
//!   the day the annual return was furnished when that is recorded and comes first
//!   ([`UnpaidBill::credit_latest_by`]). A bill whose credit was taken too late carries no
//!   claimable credit ([`crate::return_facts`]), so it is not listed. The later day s.16(6) allows
//!   once a cancelled registration is restored is added from the cancellations of the GSTIN
//!   ([`UnpaidBillsWorking::apply_cancellations`]).
//!
//! # Not decided
//!
//! * The filing frequency is the user's choice in Setup. When none is recorded the tax period of
//!   a reversal is `Unsupported`, never taken as monthly.
//! * Whether the reversal was really made in a filed return: the books do not record it. The
//!   working says what the rule gives, not what was filed.
//!
//! # Credit re-availed (round s72)
//!
//! A bill with a payment dated after its 180th day is also listed in
//! [`UnpaidBillsWorking::reavailed`]: the reversal Rule 37(1) gives (as in [`BillStatus::Due`]),
//! and what Rule 37(2) gives back for each later payment, from
//! [`crate::itc_conditions::rule37_reavail`] with the payment date, the part that counts, the
//! credit per head and the earliest return that can carry it. A bill partly paid late is in both
//! lists: its row in `bills` keeps the reversal, as before, and the part in `reavailed` says what
//! came back and what stays reversed. A payment dated on or before the 180th day is in time and
//! is in neither. With no filing frequency recorded the part is `Unsupported`, as the return of
//! the reversal is.

use ledgerly_core::{Date, Gstin, LedgerId, Outcome, Paise, Period, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, Voucher, VoucherStatus};
use time::Duration;

use crate::GstError;
use crate::gstr3b::{Gstr3bTaxAmounts, check_registration, purchase_claimable_credit};
use crate::itc_conditions::{
    RULE_37_DAYS, ReturnCycle, Rule37Reavail, UnpaidInvoice, UnpaidReversal, itc_time_limit,
    next_tax_period, rule37_reavail, rule37_reversal, unpaid_invoice_net_of_notes,
};
use crate::own_supply::without_consideration;
use crate::pack::RulePack;
use crate::registration::registration_books;
use crate::registration_type::turned_composition_after;
use crate::return_facts::ReturnFacts;
use crate::revoked_cancellation::ExtendedCredit;
use crate::rule37_settled::{notes_on, settled_in_time};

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
    /// The last day the credit can be taken (s.16(4)). When no annual return is recorded for the
    /// bill's year, one furnished earlier would end the time earlier.
    pub credit_latest_by: Outcome<Date>,
    /// The later day s.16(6) allows after a cancelled registration was restored, counting the
    /// annual returns recorded: one not recorded, furnished before the cancellation, ends it. `None` when it allows none, and until
    /// [`UnpaidBillsWorking::apply_cancellations`] is given the cancellations.
    pub credit_after_revocation: Outcome<Option<ExtendedCredit>>,
    /// Where the bill stands, or why that is not known.
    pub status: Outcome<BillStatus>,
}

/// What Rule 37 gave back on one bill: the reversal and the credit re-availed after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reavailing {
    /// The reversal Rule 37(1) gives for the bill (the same as [`BillStatus::Due`] holds): the
    /// credit and the tax period whose GSTR-3B carries it. Whether it was made in a filed return
    /// is not in the books.
    pub reversal: UnpaidReversal,
    /// The credit Rule 37(2) gives back for the payments after the 180th day, and what stays
    /// reversed.
    pub claims: Rule37Reavail,
}

/// A bill whose credit was reversed under Rule 37(1) and that was then paid, in part or in full,
/// after its 180th day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReavailedBill {
    /// The purchase voucher.
    pub voucher: VoucherId,
    /// The supplier's ledger, when the purchase names one.
    pub supplier: Option<LedgerId>,
    /// The supplier's invoice number (the voucher's reference), when entered.
    pub invoice: Option<String>,
    /// The supplier's invoice date.
    pub invoice_date: Option<Date>,
    /// The value of the supply with tax: the bill.
    pub payable: Option<Paise>,
    /// The claimable credit taken on the bill.
    pub credit: Gstr3bTaxAmounts,
    /// What was reversed and re-availed, or why that is not known.
    pub reavailing: Outcome<Reavailing>,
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
    /// The bills whose credit was reversed and that were paid, in part or in full, after the
    /// 180th day, in voucher id order. A bill partly paid late is here and in `bills`.
    pub reavailed: Vec<ReavailedBill>,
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
    build_unpaid_bills_with_facts(books, gstin, today, pack, &ReturnFacts::with_cycle(cycle))
}

/// As [`build_unpaid_bills`], with what the company records about its returns: the annual returns
/// and filed returns decide whether a bill's credit was taken in time (CGST Act s.16(4)).
///
/// # Errors
/// As [`build_unpaid_bills`].
pub fn build_unpaid_bills_with_facts(
    books: &Books,
    gstin: &Gstin,
    today: Date,
    pack: &RulePack,
    facts: &ReturnFacts,
) -> Result<Outcome<UnpaidBillsWorking>, GstError> {
    let cycle = facts.cycle;
    let view = match registration_books(books, gstin)? {
        Outcome::Value(view) => view,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let books = view.as_ref();
    let this_month = month_of(today)?;
    match check_registration(books, gstin, this_month)? {
        Outcome::Value(()) => {}
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    }
    let VouchersTo { others, purchases } = vouchers_to(books, today)?;
    let mut bills = Vec::new();
    let mut reavailed = Vec::new();
    let mut paid_in_time = 0;
    for v in purchases {
        let credit = match purchase_claimable_credit(books, pack, v, month_of(v.date)?, facts)? {
            Outcome::Value(Some(c)) => c,
            // Reverse charge: Rule 37 does not apply.
            Outcome::Value(None) => continue,
            Outcome::Unsupported(u) => {
                bills.push(row(
                    v,
                    None,
                    Gstr3bTaxAmounts::default(),
                    Outcome::Unsupported(u),
                    facts,
                ));
                continue;
            }
        };
        if credit == Gstr3bTaxAmounts::default() {
            continue;
        }
        // Rule 37(1), first proviso: a supply made without consideration as in Schedule I, here one
        // from another registration of the same person that owes nothing, is deemed paid. A priced
        // one is not (`crate::own_supply`).
        if without_consideration(v, &books.masters, &books.company) {
            paid_in_time += 1;
            continue;
        }
        if let Some(refused) = after_turning_composition(books, v, today) {
            bills.push(row(v, None, credit, refused, facts));
            continue;
        }
        let Some(read) = bill_of(books, pack, facts, v, (&others, today), credit)? else {
            paid_in_time += 1;
            continue;
        };
        let inv = match read {
            Outcome::Value(inv) => inv,
            Outcome::Unsupported(u) => {
                bills.push(row(v, None, credit, Outcome::Unsupported(u), facts));
                continue;
            }
        };
        let payable = Some(inv.payable);
        if let Some(reavailing) = reavailing_of(&inv, cycle)? {
            reavailed.push(reavailed_row(v, payable, credit, reavailing));
        }
        match status(&inv, today, cycle)? {
            Some(s) => bills.push(row(v, payable, credit, s, facts)),
            None => paid_in_time += 1,
        }
    }
    Ok(Outcome::Value(UnpaidBillsWorking {
        gstin: gstin.clone(),
        today,
        cycle,
        bills,
        reavailed,
        paid_in_time,
    }))
}

/// The bill of purchase `v` with its payments, net of the debit notes that lower it. `None` when no
/// payment is tied to it but nothing at all was left to pay the supplier.
fn bill_of(
    books: &Books,
    pack: &RulePack,
    facts: &ReturnFacts,
    v: &Voucher,
    (others, today): (&[(BaseVoucherKind, &Voucher)], Date),
    credit: Gstr3bTaxAmounts,
) -> Result<Option<Outcome<UnpaidInvoice>>, GstError> {
    let Some(supplier) = v.party else {
        return Ok(Some(Outcome::unsupported(
            "the 180-day rule",
            "the purchase names no supplier, so no payment can be tied to it",
        )));
    };
    let notes = notes_on(books, pack, facts, (v, supplier), others)?;
    let read = unpaid_invoice_net_of_notes(v, supplier, others.iter().copied(), credit, &notes)?;
    let settled = matches!(read, Outcome::Unsupported(_))
        && settled_in_time(books, (v, supplier), others, today)?;
    Ok((!settled).then_some(read))
}

/// Why what the 180-day rule reverses of purchase `v` is not worked out, when the registration
/// turned to composition after it; `None` when it did not.
fn after_turning_composition(
    books: &Books,
    v: &Voucher,
    today: Date,
) -> Option<Outcome<BillStatus>> {
    let on = turned_composition_after(&books.company, v.date, today)?;
    Some(Outcome::unsupported(
        "the 180-day rule",
        format!(
            "the registration turned to composition on {on}, after this purchase, and CGST Act \
             s.18(4) takes back the credit held that day; what the 180-day rule then reverses is \
             not worked out"
        ),
    ))
}

/// The input tax credit claimable on the purchase `v`, over all heads, as the GSTR-3B working of
/// its month adds it to 4(A)(5) (round s110): nil when it is taken past its s.16(4) limit under
/// `facts`, what is recorded about the company's returns. `Unsupported` for a purchase under
/// reverse charge, whose tax the supplier is not owed, and where that working is.
///
/// # Errors
/// As [`build_unpaid_bills`].
pub fn claimable_credit(
    books: &Books,
    pack: &RulePack,
    v: &Voucher,
    facts: &ReturnFacts,
) -> Result<Outcome<Paise>, GstError> {
    Ok(
        match purchase_claimable_credit(books, pack, v, month_of(v.date)?, facts)? {
            Outcome::Value(Some(c)) => Outcome::Value(
                c.integrated
                    .checked_add(c.central)?
                    .checked_add(c.state_ut)?
                    .checked_add(c.cess)?,
            ),
            Outcome::Value(None) => Outcome::unsupported(
                "the input credit of the purchase",
                "it is under reverse charge",
            ),
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
        },
    )
}

/// The reversal of `inv` and the credit re-availed after it, or `None` when no payment is dated
/// after the 180th day or nothing was reversed or re-availed.
///
/// Reads the reversal from [`rule37_reversal`] and the claims from [`rule37_reavail`]; the sums
/// are theirs. With no filing `cycle` the reversal's return is not known, so a bill with a later
/// payment is `Unsupported` (whether anything was reversed does not depend on the frequency).
///
/// # Errors
/// [`GstError::Invalid`] for a negative amount, [`GstError::Money`] on overflow.
pub fn reavailing_of(
    inv: &UnpaidInvoice,
    cycle: Option<ReturnCycle>,
) -> Result<Option<Outcome<Reavailing>>, GstError> {
    // A date outside the calendar is already a row of `bills` with its reason.
    let Some(end) = inv.invoice_date.checked_add(Duration::days(RULE_37_DAYS)) else {
        return Ok(None);
    };
    if !inv.payments.iter().any(|(d, p)| *d > end && !p.is_zero()) {
        return Ok(None);
    }
    let Some(cycle) = cycle else {
        return Ok(match rule37_reversal(inv, ReturnCycle::Monthly)? {
            Outcome::Value(None) => None,
            Outcome::Value(Some(_)) => Some(no_cycle()),
            Outcome::Unsupported(u) => Some(Outcome::Unsupported(u)),
        });
    };
    let reversal = match rule37_reversal(inv, cycle)? {
        Outcome::Value(Some(r)) => r,
        Outcome::Value(None) => return Ok(None),
        Outcome::Unsupported(u) => return Ok(Some(Outcome::Unsupported(u))),
    };
    Ok(match rule37_reavail(inv, cycle)? {
        Outcome::Value(claims) if claims.claims.is_empty() => None,
        Outcome::Value(claims) => Some(Outcome::Value(Reavailing { reversal, claims })),
        Outcome::Unsupported(u) => Some(Outcome::Unsupported(u)),
    })
}

/// The vouchers of the books up to a day.
struct VouchersTo<'a> {
    /// Every voucher, with its base kind.
    others: Vec<(BaseVoucherKind, &'a Voucher)>,
    /// The purchases that count (regular or post-dated).
    purchases: Vec<&'a Voucher>,
}

/// The vouchers dated on or before `today`.
fn vouchers_to(books: &Books, today: Date) -> Result<VouchersTo<'_>, GstError> {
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
    Ok(VouchersTo { others, purchases })
}

/// Where one invoice stands on `today`, or `None` when it was paid in time.
fn status(
    inv: &UnpaidInvoice,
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

fn reavailed_row(
    v: &Voucher,
    payable: Option<Paise>,
    credit: Gstr3bTaxAmounts,
    reavailing: Outcome<Reavailing>,
) -> ReavailedBill {
    ReavailedBill {
        voucher: v.id,
        supplier: v.party,
        invoice: v.reference.as_deref().map(str::to_owned),
        invoice_date: v.reference_date,
        payable,
        credit,
        reavailing,
    }
}

pub(crate) fn no_cycle<T>() -> Outcome<T> {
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
    facts: &ReturnFacts,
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
            Some(d) => itc_time_limit(d, facts.annual_return_for(d)),
            None => Outcome::unsupported(
                "the input tax credit time limit",
                "the supplier's invoice date is not entered",
            ),
        },
        credit_after_revocation: Outcome::Value(None),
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
