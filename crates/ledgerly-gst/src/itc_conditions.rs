//! Conditions on input tax credit that GSTR-3B carries (round s23): the time limit of CGST Act
//! s.16(4) and (5), the 180-day rule of s.16(2) with Rule 37, and the attribution of common
//! credit under Rules 42 and 43.
//!
//! # The law
//!
//! Read on CBIC's tax information portal (taxinformation.cbic.gov.in) on 2026-11-27:
//!
//! * s.16(4), as substituted w.e.f. 1.10.2022 (Notification 18/2022-CT; s.100 Finance Act 2022):
//!   no credit "after the thirtieth day of November following the end of financial year to which
//!   such invoice or debit note pertains or furnishing of the relevant annual return, whichever
//!   is earlier". The financial year of FY 2021-22 documents ended under the old text on the
//!   September 2022 return's due date, after 1.10.2022, so the substituted text governs them too.
//! * s.34(2), the time limit of a credit note (round s84). The CBIC copy of the Act
//!   (cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf, p.63, read 2026-12-20) says a credit
//!   note's details are declared "in the return for the month during which such credit note has
//!   been issued but not later than September following the end of the financial year in which
//!   such supply was made, or the date of furnishing of the relevant annual return, whichever is
//!   earlier". Finance Act 2022 s.102 (gstcouncil.gov.in/sites/default/files/2024-04/finance_act_of_2022.pdf,
//!   read 2026-12-20) substitutes "the thirtieth day of November" for "September"; s.102 is in
//!   the group of sections 100 to 114 brought into force on a notified date, which secondary
//!   pages (EY alert of September 2022; taxguru) give as 1 October 2022 by Notification
//!   18/2022-CT. The Finance Act 2025 s.126 substitutes the proviso (reduction of the supplier's
//!   output tax only when the registered recipient has reversed the credit, or the incidence of
//!   tax has not been passed on), in force 1 October 2025 by Notification 16/2025-CT (taxguru
//!   page, read 2026-12-20; the Gazette text was not read). The Finance Act 2026 s.154 (in
//!   force 1 November 2026, Notification 03/2026-CT) only adds discounts to s.34(1) (Gazette
//!   extract on cloudfront.net read 2026-12-20); it leaves sub-section (2) alone.
//! * s.16(5) (inserted by s.118 of the Finance (No. 2) Act 2024): "notwithstanding" (4), for
//!   documents of 2017-18 to 2020-21, credit in any return filed up to 30 November 2021.
//! * s.16(6) (same insertion), the extended limit after a revoked cancellation of registration,
//!   is in [`crate::revoked_cancellation`], over the limit worked out here.
//! * s.16(2) second proviso (as substituted w.e.f. 1.10.2023, Notification 28/2023-CT) and Rule
//!   37(1) (substituted w.e.f. 01.10.2022 by Notification 19/2022-CT; "whether wholly or partly",
//!   "or reverse" and "proportionate to the amount not paid" inserted w.e.f. the same day by
//!   Notification 26/2022-CT): when the value with tax is not paid "within a period of one hundred
//!   and eighty days from the date of issue of invoice", other than under reverse charge, the
//!   credit "proportionate to the amount not paid" is reversed "in FORM GSTR-3B for the tax period
//!   immediately following the period of one hundred and eighty days". Schedule I supplies
//!   without consideration and s.15(2)(b) amounts are deemed paid (the provisos).
//! * Rule 42(1): C1 = T - (T1+T2+T3), C2 = C1 - T4, D1 = (E/F) x C2, D2 = five per cent of C2
//!   when common inputs are used partly for non-business purposes, C3 = C2 - (D1+D2); D1 and D2
//!   are reversed; every amount is worked out for each tax head (clause (l)).
//! * Rule 43(1)(e): Tm = Tc / 60. Rule 43(1)(g): Te = (E/F) x Tr, but clause (f), which defined
//!   Tr, was omitted w.e.f. 01.04.2020 (Notification 16/2020-CT).
//!
//! * **How the 180 days are counted.** "From the date of issue" excludes the invoice day
//!   (General Clauses Act 1897 s.9(1), indiacode.gov.in, read 2026-12-06): the 180th day is the
//!   invoice date plus 180 days, and a payment on it is in time. The rule is the CGST Act's
//!   s.16(2) second proviso, a Central Act; the State GST Acts repeat it for the SGST head, and
//!   the same count is used there (each State's General Clauses Act was not read).
//!
//! * **Rule 37(2), re-availing** (CGST Rules 2017 r.37, taxinformation.cbic.gov.in, read
//!   2026-12-18, text as substituted w.e.f. 1.10.2022 by 19/2022-CT and 26/2022-CT): "Where the
//!   said registered person subsequently makes the payment of the amount towards the value of
//!   such supply along with tax payable thereon to the supplier thereof, he shall be entitled
//!   to re-avail the input tax credit referred to in sub-rule (1)." Sub-rule (4): the s.16(4)
//!   time limit "shall not apply to a claim for re-availing". The text names no return or
//!   period for the claim, and sub-rule (2) has no "wholly or partly" (sub-rule (1) has).
//!   [`rule37_reavail`] re-avails in the proportion sub-rule (1) reverses (credit x payment /
//!   value with tax), never more than was reversed, and names the earliest return that can
//!   carry each claim, not the only one.
//! * **Rule 42(2)** (CGST Rules 2017 r.42, taxinformation.cbic.gov.in, read 2026-12-18; amended
//!   w.e.f. 1.4.2019 by Notification 16/2019-CT from "added
//!   to the output tax liability" to "reversed ... in FORM GSTR-3B or through FORM GST DRC-03"):
//!   the credit determined under sub-rule (1) "shall be calculated finally for the financial
//!   year before the due date for furnishing of the return for the month of September following
//!   the end of the financial year". If the final D1 + D2 exceeds the total of the monthly ones,
//!   the excess is reversed "in the month not later than the month of September following the
//!   end of the financial year" with interest "at the rate specified in sub-section (1) of
//!   section 50 for the period starting from the first day of April of the succeeding financial
//!   year till the date of payment"; if the monthly total is the larger, the excess "shall be
//!   claimed as credit ... in his return for a month not later than the month of September".
//!   The rule does not apply to services of para 5(b) of Schedule II (Rule 42(3)). Only years
//!   from 2019-20 are worked out (the text before 1.4.2019 was not read). The due date of the
//!   September return is set by Rule 61 and notifications, not by Rule 42, and was not read, so
//!   only the return period is given. The rate for s.50(1) is 18 per cent (Notification
//!   13/2017-CT), but no day count or rounding is given, so the interest is `Unsupported`.
//!
//! # What is not decided
//!
//! * **Rounding.** Rules 37 and 42 give proportions but no rounding; a share that is not a whole
//!   number of paise is `Unsupported` rather than rounded by a guess.
//! * **Rule 42(1)(i) second proviso** (no turnover: E/F of the last tax period with turnover,
//!   read 2026-12-08) is worked out only when that period's E and F are given
//!   ([`CommonCreditInputs::last_period_turnover`]). The real-estate formulas of Rules 42(3)-(6)
//!   and 43(2)-(5) are in [`crate::real_estate_credit`]. Rule 43's Te (Tr is undefined in the
//!   text read) is `Unsupported`.
//! * **Re-availing** under Rule 37(2) ([`rule37_reavail`]): the rule gives the entitlement but no
//!   return or period for taking it and no word on part payments; see the Rule 37(2) item above.
//! * **Interest** under Rule 42(2)(a): the rate is a notified one and the rule gives no day
//!   count or rounding; see the Rule 42(2) item above.
//! * **Rule 37 before 1.10.2022** (read 2026-12-07 in the GST Council's consolidated CGST Rules as
//!   amended up to 1.6.2021): the details went "in FORM GSTR-2 for the month immediately
//!   following the period of one hundred and eighty days", and r.37(2) added the credit to the
//!   output tax liability "for the month in which the details are furnished". That month is a
//!   filing the books do not record, so the reversal is `Unsupported`.

use crate::GstError;
use crate::gstr3b::{Gstr3bTaxAmounts, has_negative, sub_amounts};
use crate::rule37_settled::CreditedNote;
use crate::voucher_label::voucher_label;
use ledgerly_core::{Date, DrCr, FinancialYear, LedgerId, Outcome, Paise, Period};
use ledgerly_model::{BaseVoucherKind, BillAllocation, BillRefKind, Voucher, VoucherStatus};
use time::macros::date;
use time::{Duration, Month};

/// The day the CGST Act came into force.
const GST_FROM: Date = date!(2017 - 07 - 01);

/// The last day of the financial years s.16(5) covers (2017-18 to 2020-21).
const SECTION_16_5_LAST_DOCUMENT: Date = date!(2021 - 03 - 31);

/// The s.16(5) limit.
const SECTION_16_5_LIMIT: Date = date!(2021 - 11 - 30);

/// The day the substituted Rule 37(1) comes into force.
pub(crate) const RULE_37_FROM: Date = date!(2022 - 10 - 01);

/// The days of the s.16(2) second proviso.
pub(crate) const RULE_37_DAYS: i64 = 180;

/// The months over which Rule 43(1)(e) spreads common capital credit.
const RULE_43_MONTHS: i64 = 60;

/// D2 is five per cent of C2 (Rule 42(1)(j)).
const RULE_42_D2: (i64, i64) = (5, 100);

/// How often GSTR-3B is furnished.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReturnCycle {
    /// Every month.
    Monthly,
    /// Every quarter.
    Quarterly,
}

/// One inward invoice for the 180-day rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnpaidInvoice {
    /// Date of issue of the supplier's invoice.
    pub invoice_date: Date,
    /// Value of the supply with the tax payable on it.
    pub payable: Paise,
    /// Part deemed paid (Schedule I value, s.15(2)(b) amounts).
    pub deemed_paid: Paise,
    /// Payments to the supplier, with their dates.
    pub payments: Vec<(Date, Paise)>,
    /// Credit availed on the invoice.
    pub itc: Gstr3bTaxAmounts,
    /// Tax on the supply is payable on reverse charge.
    pub reverse_charge: bool,
}

/// A reversal under the 180-day rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnpaidReversal {
    /// The tax period whose GSTR-3B carries the reversal.
    pub tax_period: Period,
    /// The amount not paid at the end of the 180 days.
    pub unpaid: Paise,
    /// The credit reversed.
    pub reversal: Gstr3bTaxAmounts,
}

/// Inputs to Rule 42(1) for one tax period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommonCreditInputs {
    /// T.
    pub total: Gstr3bTaxAmounts,
    /// T1.
    pub non_business: Gstr3bTaxAmounts,
    /// T2.
    pub exempt: Gstr3bTaxAmounts,
    /// T3.
    pub blocked: Gstr3bTaxAmounts,
    /// T4.
    pub taxable_only: Gstr3bTaxAmounts,
    /// E.
    pub exempt_turnover: Paise,
    /// F.
    pub total_turnover: Paise,
    /// Common credit partly used for non-business purposes.
    pub common_partly_non_business: bool,
    /// E and F of the last tax period with turnover before this one, for the Rule 42(1)(i)
    /// second proviso; `None` when not given.
    pub last_period_turnover: Option<PeriodTurnover>,
}

/// E and F of one tax period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeriodTurnover {
    /// E, the aggregate value of exempt supplies.
    pub exempt_turnover: Paise,
    /// F, the total turnover.
    pub total_turnover: Paise,
}

/// Rule 42(1) results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommonCredit {
    /// C1.
    pub c1: Gstr3bTaxAmounts,
    /// C2.
    pub c2: Gstr3bTaxAmounts,
    /// D1.
    pub d1: Gstr3bTaxAmounts,
    /// D2.
    pub d2: Gstr3bTaxAmounts,
    /// C3.
    pub c3: Gstr3bTaxAmounts,
    /// D1 + D2.
    pub reversal: Gstr3bTaxAmounts,
}

/// The last day on which credit on a document dated `document_date` may be taken (s.16(4),
/// s.16(5)). `annual_return` is the day the annual return of the document's financial year was
/// furnished, if it has been.
pub fn itc_time_limit(document_date: Date, annual_return: Option<Date>) -> Outcome<Date> {
    let what = || format!("the input tax credit time limit for a document of {document_date}");
    if document_date < GST_FROM {
        return Outcome::unsupported(
            what(),
            "the document is dated before GST began (1 July 2017)",
        );
    }
    if document_date <= SECTION_16_5_LAST_DOCUMENT {
        return Outcome::Value(SECTION_16_5_LIMIT);
    }
    let thirtieth_november = FinancialYear::containing(document_date)
        .ok()
        .and_then(|fy| fy.start.year().checked_add(1))
        .and_then(|y| Date::from_calendar_date(y, Month::November, 30).ok());
    let Some(limit) = thirtieth_november else {
        return Outcome::unsupported(what(), "the date is outside the supported calendar");
    };
    Outcome::Value(match annual_return {
        Some(furnished) if furnished < limit => furnished,
        Some(_) | None => limit,
    })
}

/// The day the s.34(2) limit reads "thirtieth day of November" (Finance Act 2022 s.102, in force
/// 1 October 2022 by Notification 18/2022-CT).
const SECTION_34_2_NOVEMBER_FROM: Date = date!(2022 - 10 - 01);

/// The last day on which a credit note dated `note_date` may be declared so that it reduces the
/// supplier's tax, for a supply made on `supply_date` (CGST Act s.34(2)): the thirtieth day of
/// November following the end of the financial year of the supply, or `annual_return`, the day the
/// annual return of that year was furnished, "whichever is earlier" (round s110). Whether the note is declared by
/// then is [`crate::return_facts::credit_note_timing`]. `Unsupported` for a
/// note dated before 1 October 2022, whose text said "September" and which is not decided.
pub fn credit_note_time_limit(
    supply_date: Date,
    note_date: Date,
    annual_return: Option<Date>,
) -> Outcome<Date> {
    let what = || {
        format!(
            "the CGST Act s.34(2) time limit of a credit note of {note_date} on a supply of {supply_date}"
        )
    };
    if note_date < SECTION_34_2_NOVEMBER_FROM {
        return Outcome::unsupported(
            what(),
            "before 1 October 2022 the limit was \"September following the end of the financial year\"; whether that is the end of September or the September return is not settled by the text read",
        );
    }
    let limit = FinancialYear::containing(supply_date)
        .ok()
        .and_then(|fy| fy.start.year().checked_add(1))
        .and_then(|y| Date::from_calendar_date(y, Month::November, 30).ok());
    match limit {
        Some(day) => Outcome::Value(match annual_return {
            Some(furnished) if furnished < day => furnished,
            Some(_) | None => day,
        }),
        None => Outcome::unsupported(what(), "the date is outside the supported calendar"),
    }
}

/// Whether credit taken on `taken_on` for a document dated `document_date` is within the
/// s.16(4)/(5) time limit.
pub fn itc_in_time(
    document_date: Date,
    taken_on: Date,
    annual_return: Option<Date>,
) -> Outcome<bool> {
    match itc_time_limit(document_date, annual_return) {
        Outcome::Value(limit) => Outcome::Value(taken_on <= limit),
        Outcome::Unsupported(u) => Outcome::Unsupported(u),
    }
}

/// The reversal the 180-day rule requires for one invoice, or `None` when nothing is reversed.
///
/// # Errors
/// [`GstError::Invalid`] for a negative amount, [`GstError::Money`] on overflow.
pub fn rule37_reversal(
    inv: &UnpaidInvoice,
    cycle: ReturnCycle,
) -> Result<Outcome<Option<UnpaidReversal>>, GstError> {
    for (field, amount) in [("payable", inv.payable), ("deemed paid", inv.deemed_paid)]
        .into_iter()
        .chain(inv.payments.iter().map(|(_, p)| ("payment", *p)))
    {
        if amount.is_negative() {
            return Err(invalid(
                field,
                "an amount paid or payable cannot be negative",
            ));
        }
    }
    if inv.reverse_charge {
        return Ok(Outcome::Value(None));
    }
    let what = format!(
        "the 180-day reversal of the invoice of {}",
        inv.invoice_date
    );
    if inv.invoice_date < RULE_37_FROM {
        // The 180th day (see below) decides which text the reversal falls under.
        let ends_before = inv
            .invoice_date
            .checked_add(Duration::days(RULE_37_DAYS))
            .is_some_and(|end| end < RULE_37_FROM);
        return Ok(Outcome::unsupported(
            what,
            if ends_before {
                "before 1 October 2022, Rule 37(1) had the details furnished in FORM GSTR-2 and \
                 r.37(2) added the credit to the output tax liability of the month they were \
                 furnished; the books hold no GSTR-2 filing, so the month is not known"
            } else {
                "the invoice is before 1 October 2022 and its 180 days end after it; which text \
                 governs the reversal, Rule 37 before or after its substitution, is not settled \
                 by the texts read"
            },
        ));
    }
    // "Within a period of one hundred and eighty days from the date of issue of invoice"
    // (s.16(2) second proviso): "from" excludes the invoice day (General Clauses Act 1897
    // s.9(1), indiacode.gov.in, read 2026-12-06), so the 180th day is the invoice date plus 180.
    let Some(end) = inv.invoice_date.checked_add(Duration::days(RULE_37_DAYS)) else {
        return Ok(Outcome::unsupported(
            what,
            "the date is outside the supported calendar",
        ));
    };
    let Some(period) = next_tax_period(end, cycle) else {
        return Ok(Outcome::unsupported(
            what,
            "the date is outside the supported calendar",
        ));
    };
    let mut paid = inv.deemed_paid;
    for (d, p) in &inv.payments {
        if *d <= end {
            paid = paid.checked_add(*p)?;
        }
    }
    let unpaid = inv.payable.checked_sub(paid)?;
    if unpaid.get() <= 0 {
        return Ok(Outcome::Value(None));
    }
    let reversal = match share(inv.itc, unpaid.get(), inv.payable.get(), &what)? {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    Ok(Outcome::Value(Some(UnpaidReversal {
        tax_period: period,
        unpaid,
        reversal,
    })))
}

/// The Rule 42(1) attribution of credit on inputs and input services for one tax period.
///
/// # Errors
/// [`GstError::Invalid`] when the parts exceed the whole or the turnover is inconsistent,
/// [`GstError::Money`] on overflow.
pub fn rule42_common_credit(i: &CommonCreditInputs) -> Result<Outcome<CommonCredit>, GstError> {
    if i.exempt_turnover.is_negative() || i.total_turnover.is_negative() {
        return Err(invalid("turnover", "turnover cannot be negative"));
    }
    if i.exempt_turnover > i.total_turnover {
        return Err(invalid(
            "exempt turnover",
            "E is part of F and cannot exceed it",
        ));
    }
    let what = "the Rule 42 attribution of common credit".to_owned();
    let excluded = add(add(i.non_business, i.exempt)?, i.blocked)?;
    let c1 = sub(
        i.total,
        excluded,
        "T1 + T2 + T3 are parts of T and cannot exceed it",
    )?;
    let c2 = sub(c1, i.taxable_only, "T4 is part of C1 and cannot exceed it")?;
    // Nothing common to share: D1 and D2 are parts of C2, so they are nil whatever E/F is, and a
    // period without turnover needs no E/F.
    if c2 == Gstr3bTaxAmounts::default() {
        return Ok(Outcome::Value(CommonCredit {
            c1,
            c2,
            d1: c2,
            d2: c2,
            c3: c2,
            reversal: c2,
        }));
    }
    // Rule 42(1)(i) second proviso: with no turnover in the period, E/F is "of the last tax
    // period for which the details of such turnover are available, previous to the month".
    let (e, f) = if i.total_turnover.is_zero() {
        match i.last_period_turnover {
            Some(last) if !last.total_turnover.is_zero() => {
                if last.exempt_turnover.is_negative() || last.total_turnover.is_negative() {
                    return Err(invalid("turnover", "turnover cannot be negative"));
                }
                if last.exempt_turnover > last.total_turnover {
                    return Err(invalid(
                        "exempt turnover",
                        "E is part of F and cannot exceed it",
                    ));
                }
                (last.exempt_turnover, last.total_turnover)
            }
            Some(_) | None => {
                return Ok(Outcome::unsupported(
                    what,
                    "there is no turnover in the period; Rule 42(1)(i) then takes E and F of \
                     the last tax period with turnover before it, which was not given",
                ));
            }
        }
    } else {
        (i.exempt_turnover, i.total_turnover)
    };
    let d1 = match share(c2, e.get(), f.get(), &what)? {
        Outcome::Value(d) => d,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let d2 = if i.common_partly_non_business {
        match share(c2, RULE_42_D2.0, RULE_42_D2.1, &what)? {
            Outcome::Value(d) => d,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
    } else {
        Gstr3bTaxAmounts::default()
    };
    let reversal = add(d1, d2)?;
    let c3 = sub(c2, reversal, "D1 + D2 cannot exceed C2")?;
    Ok(Outcome::Value(CommonCredit {
        c1,
        c2,
        d1,
        d2,
        c3,
        reversal,
    }))
}

/// One claim to re-avail credit after a payment made once the reversal was due.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReavailedCredit {
    /// The day the payment was made.
    pub payment_date: Date,
    /// The part of the payment that counts: never more than the amount that was not paid at the
    /// end of the 180 days, over all payments together.
    pub payment_counted: Paise,
    /// The first tax period whose GSTR-3B can carry the claim: the one containing the payment,
    /// or the one carrying the reversal when that is later. Rule 37 names no period and (sub-rule
    /// (4)) no time limit, so a later return is not ruled out.
    pub earliest_period: Period,
    /// The credit that may be re-availed on this payment.
    pub credit: Gstr3bTaxAmounts,
}

/// What may be re-availed under Rule 37(2) after the reversal of [`rule37_reversal`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rule37Reavail {
    /// The claims, one per payment that counts, in date order.
    pub claims: Vec<ReavailedCredit>,
    /// All claims together.
    pub total: Gstr3bTaxAmounts,
    /// The reversal that stays reversed after the claims.
    pub still_reversed: Gstr3bTaxAmounts,
}

/// The credit Rule 37(2) lets a recipient re-avail after paying, once the 180 days have run out,
/// the part of an invoice the reversal of [`rule37_reversal`] covered.
///
/// Payments on or before the 180th day are already in the reversal; the later payments of
/// `inv.payments` count in date order, each up to what is still unpaid. A payment of `p` re-avails
/// credit x `p` / value with tax, in each tax head, so that all payments together re-avail at most
/// the reversal. Nothing is re-availed when nothing was reversed.
///
/// `Unsupported` when the reversal is, or a share is not a whole number of paise.
///
/// # Errors
/// [`GstError::Invalid`] for a negative amount, [`GstError::Money`] on overflow.
pub fn rule37_reavail(
    inv: &UnpaidInvoice,
    cycle: ReturnCycle,
) -> Result<Outcome<Rule37Reavail>, GstError> {
    let reversal = match rule37_reversal(inv, cycle)? {
        Outcome::Value(Some(r)) => r,
        Outcome::Value(None) => return Ok(Outcome::Value(Rule37Reavail::default())),
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let what = format!(
        "re-availing the credit of the invoice of {}",
        inv.invoice_date
    );
    let Some(end) = inv.invoice_date.checked_add(Duration::days(RULE_37_DAYS)) else {
        return Ok(Outcome::unsupported(
            what,
            "the date is outside the supported calendar",
        ));
    };
    let mut later: Vec<(Date, Paise)> = inv
        .payments
        .iter()
        .copied()
        .filter(|(d, p)| *d > end && !p.is_zero())
        .collect();
    later.sort_by_key(|(d, _)| *d);
    let mut remaining = reversal.unpaid;
    let mut counted_so_far = Paise::ZERO;
    let mut credit_so_far = Gstr3bTaxAmounts::default();
    let mut claims = Vec::new();
    for (payment_date, paid) in later {
        if remaining.is_zero() {
            break;
        }
        let counted = if paid < remaining { paid } else { remaining };
        remaining = remaining.checked_sub(counted)?;
        counted_so_far = counted_so_far.checked_add(counted)?;
        let credit_to_date = match share(inv.itc, counted_so_far.get(), inv.payable.get(), &what)? {
            Outcome::Value(c) => c,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let credit = sub_named(
            credit_to_date,
            credit_so_far,
            "re-availed credit",
            "credit re-availed cannot fall as more is paid",
        )?;
        credit_so_far = credit_to_date;
        let Some(paid_in) = tax_period_containing(payment_date, cycle) else {
            return Ok(Outcome::unsupported(
                what,
                "the date is outside the supported calendar",
            ));
        };
        let earliest_period = if paid_in.from() < reversal.tax_period.from() {
            reversal.tax_period
        } else {
            paid_in
        };
        claims.push(ReavailedCredit {
            payment_date,
            payment_counted: counted,
            earliest_period,
            credit,
        });
    }
    let still_reversed = sub_named(
        reversal.reversal,
        credit_so_far,
        "re-availed credit",
        "credit re-availed cannot exceed the credit reversed",
    )?;
    Ok(Outcome::Value(Rule37Reavail {
        claims,
        total: credit_so_far,
        still_reversed,
    }))
}

/// The first day Rule 42(2) is worked out for: the text read is the one in force from 1.4.2019
/// (Notification 16/2019-CT).
const RULE_42_2_FROM: Date = date!(2019 - 04 - 01);

/// Inputs to the annual recomputation of Rule 42(2) for one financial year.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnualCommonCreditInputs {
    /// The financial year (1 April start).
    pub financial_year: FinancialYear,
    /// T, T1-T4, E and F for the whole year, as Rule 42(1) takes them for a tax period.
    pub year: CommonCreditInputs,
    /// The total of D1 + D2 reversed through the year under Rule 42(1), in each tax head.
    pub monthly_reversals: Gstr3bTaxAmounts,
    /// The common credit is on services of para 5(b) of Schedule II (construction before
    /// completion): Rule 42(2) does not apply and Rule 42(3) does.
    pub construction_services_para_5b: bool,
    /// How often GSTR-3B is furnished, for the return that is the last to carry the result.
    pub cycle: ReturnCycle,
}

/// The result of Rule 42(2)'s annual recomputation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnualCommonCredit {
    /// Rule 42(1) worked out once for the whole year (D1, D2 and the rest, as finally calculated).
    pub final_credit: CommonCredit,
    /// The monthly reversals the year's figures are set against.
    pub monthly_reversals: Gstr3bTaxAmounts,
    /// Rule 42(2)(a): the excess of the final D1 + D2 over the monthly total, to reverse, per tax
    /// head (nil where the heads do not exceed).
    pub additional_reversal: Gstr3bTaxAmounts,
    /// Rule 42(2) second limb: the excess of the monthly total over the final D1 + D2, to claim
    /// as credit, per tax head.
    pub credit_to_reclaim: Gstr3bTaxAmounts,
    /// The last tax period whose GSTR-3B can carry the reversal or the claim: the one holding
    /// the month of September after the year ends.
    pub last_return_period: Period,
    /// The day interest on the additional reversal starts (1 April after the year), when there is
    /// one; it runs to the day of payment.
    pub interest_from: Option<Date>,
    /// The interest on the additional reversal: nil when there is none, otherwise `Unsupported`
    /// (the rate is notified, but the rule gives no day count or rounding).
    pub interest: Outcome<Gstr3bTaxAmounts>,
}

/// Rule 42(2): the year's common credit "calculated finally" against the total of the monthly
/// reversals, per tax head (clause (l) has each head worked out separately). Whether a head's
/// excess may be set against another head's shortfall is not said, so none is.
///
/// `Unsupported` for a year before 2019-20 (the text read starts 1.4.2019), for services of para
/// 5(b) of Schedule II, when Rule 42(1) is, and for the interest on an additional reversal.
///
/// # Errors
/// [`GstError::Invalid`] for a negative monthly total, a year not starting on 1 April, or
/// inconsistent figures (as in [`rule42_common_credit`]); [`GstError::Money`] on overflow.
pub fn rule42_annual_recomputation(
    i: &AnnualCommonCreditInputs,
) -> Result<Outcome<AnnualCommonCredit>, GstError> {
    let fy = i.financial_year;
    if fy.start.month() != Month::April || fy.start.day() != 1 {
        return Err(invalid(
            "financial year",
            "a financial year starts on 1 April",
        ));
    }
    let r = i.monthly_reversals;
    if [r.integrated, r.central, r.state_ut, r.cess]
        .iter()
        .any(|p| p.is_negative())
    {
        return Err(invalid(
            "monthly reversals",
            "the reversals cannot be negative",
        ));
    }
    let what = format!("the Rule 42(2) recomputation for {}", fy.label());
    if fy.start < RULE_42_2_FROM {
        return Ok(Outcome::unsupported(
            what,
            "the text of Rule 42(2) read is the one in force from 1 April 2019 \
             (Notification 16/2019-CT); before it the excess was added to the output tax \
             liability, and that text was not read",
        ));
    }
    if i.construction_services_para_5b {
        return Ok(Outcome::unsupported(
            what,
            "Rule 42(2) does not apply to services of para 5(b) of Schedule II; Rule 42(3) \
             does, project by project on carpet area, and is worked out on its own",
        ));
    }
    let final_credit = match rule42_common_credit(&i.year)? {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let (additional_reversal, credit_to_reclaim) = split_difference(final_credit.reversal, r)?;
    let next_year = fy.start.year().checked_add(1);
    let september = next_year
        .and_then(|y| Date::from_calendar_date(y, Month::September, 1).ok())
        .and_then(|d| tax_period_containing(d, i.cycle));
    let april = next_year.and_then(|y| Date::from_calendar_date(y, Month::April, 1).ok());
    let (Some(last_return_period), Some(april)) = (september, april) else {
        return Ok(Outcome::unsupported(
            what,
            "the date is outside the supported calendar",
        ));
    };
    let any_excess = additional_reversal != Gstr3bTaxAmounts::default();
    let interest = if any_excess {
        Outcome::unsupported(
            what,
            "Rule 42(2)(a) charges interest at the section 50(1) rate (18 per cent, Notification \
             13/2017-CT) from 1 April after the year to the day of payment, but gives no day \
             count or rounding, so the amount is not worked out",
        )
    } else {
        Outcome::Value(Gstr3bTaxAmounts::default())
    };
    Ok(Outcome::Value(AnnualCommonCredit {
        final_credit,
        monthly_reversals: r,
        additional_reversal,
        credit_to_reclaim,
        last_return_period,
        interest_from: any_excess.then_some(april),
        interest,
    }))
}

/// For each head, how far `a` is above `b` and how far below it.
pub(crate) fn split_difference(
    a: Gstr3bTaxAmounts,
    b: Gstr3bTaxAmounts,
) -> Result<(Gstr3bTaxAmounts, Gstr3bTaxAmounts), GstError> {
    let one = |x: Paise, y: Paise| -> Result<(Paise, Paise), GstError> {
        if x >= y {
            Ok((x.checked_sub(y)?, Paise::ZERO))
        } else {
            Ok((Paise::ZERO, y.checked_sub(x)?))
        }
    };
    let (i_up, i_down) = one(a.integrated, b.integrated)?;
    let (c_up, c_down) = one(a.central, b.central)?;
    let (s_up, s_down) = one(a.state_ut, b.state_ut)?;
    let (x_up, x_down) = one(a.cess, b.cess)?;
    Ok((
        Gstr3bTaxAmounts {
            integrated: i_up,
            central: c_up,
            state_ut: s_up,
            cess: x_up,
        },
        Gstr3bTaxAmounts {
            integrated: i_down,
            central: c_down,
            state_ut: s_down,
            cess: x_down,
        },
    ))
}

/// The tax period of `cycle` that contains `day`.
pub(crate) fn tax_period_containing(day: Date, cycle: ReturnCycle) -> Option<Period> {
    let months: u8 = match cycle {
        ReturnCycle::Monthly => 1,
        ReturnCycle::Quarterly => 3,
    };
    let index = u8::from(day.month()).checked_sub(1)?;
    let start0 = index.checked_sub(index % months)?;
    let from =
        Date::from_calendar_date(day.year(), Month::try_from(start0.checked_add(1)?).ok()?, 1)
            .ok()?;
    let next = next_tax_period(day, cycle)?;
    Period::new(from, next.from().previous_day()?).ok()
}

/// Tm, the credit on common capital goods attributable to one tax period (Rule 43(1)(e)).
///
/// # Errors
/// [`GstError::Money`] on overflow.
pub fn rule43_monthly_common_credit(
    tc: Gstr3bTaxAmounts,
) -> Result<Outcome<Gstr3bTaxAmounts>, GstError> {
    share(tc, 1, RULE_43_MONTHS, "the Rule 43 monthly common credit")
}

/// Te, the common capital credit attributable to exempt supplies (Rule 43(1)(g)): always
/// `Unsupported`, because the text read computes it from 'Tr', whose defining clause (f) was
/// omitted w.e.f. 01.04.2020.
pub fn rule43_exempt_share(
    _tm: Gstr3bTaxAmounts,
    _exempt_turnover: Paise,
    _total_turnover: Paise,
) -> Outcome<Gstr3bTaxAmounts> {
    Outcome::unsupported(
        "the Rule 43 share of common capital credit for exempt supplies (Te)",
        "Rule 43(1)(g) computes Te from 'Tr', defined by clause (f), which was omitted from \
         1 April 2020 (Notification 16/2020-CT); the text read defines Tr nowhere else",
    )
}

/// The tax period that immediately follows the one containing `day`.
pub(crate) fn next_tax_period(day: Date, cycle: ReturnCycle) -> Option<Period> {
    let months: u8 = match cycle {
        ReturnCycle::Monthly => 1,
        ReturnCycle::Quarterly => 3,
    };
    let day_month_index = u8::from(day.month()).checked_sub(1)?;
    let start0 = day_month_index
        .checked_sub(day_month_index % months)?
        .checked_add(months)?;
    let (year, start0) = if start0 >= 12 {
        (day.year().checked_add(1)?, start0.checked_sub(12)?)
    } else {
        (day.year(), start0)
    };
    let from =
        Date::from_calendar_date(year, Month::try_from(start0.checked_add(1)?).ok()?, 1).ok()?;
    let end0 = start0.checked_add(months)?;
    let next_start = if end0 >= 12 {
        Date::from_calendar_date(
            year.checked_add(1)?,
            Month::try_from(end0.checked_sub(11)?).ok()?,
            1,
        )
    } else {
        Date::from_calendar_date(year, Month::try_from(end0.checked_add(1)?).ok()?, 1)
    }
    .ok()?;
    Period::new(from, next_start.previous_day()?).ok()
}

/// Every head of `amounts` times `num / den`, when each is a whole number of paise.
fn share(
    amounts: Gstr3bTaxAmounts,
    num: i64,
    den: i64,
    what: &str,
) -> Result<Outcome<Gstr3bTaxAmounts>, GstError> {
    if den <= 0 {
        return Err(invalid(
            "proportion",
            "the whole of a proportion must be above zero",
        ));
    }
    let one = |p: Paise| -> Option<Option<Paise>> {
        let product = i128::from(p.get()).checked_mul(i128::from(num))?;
        if product % i128::from(den) != 0 {
            return Some(None);
        }
        i64::try_from(product / i128::from(den))
            .ok()
            .map(|v| Some(Paise::new(v)))
    };
    let heads = [
        amounts.integrated,
        amounts.central,
        amounts.state_ut,
        amounts.cess,
    ];
    let mut out = [Paise::ZERO; 4];
    for (slot, head) in out.iter_mut().zip(heads) {
        match one(head) {
            None => return Err(GstError::Money(ledgerly_core::MoneyError::Overflow)),
            Some(None) => {
                return Ok(Outcome::unsupported(
                    what,
                    format!(
                        "{num}/{den} of {} paise is not a whole number of paise, and the rule \
                         does not say how the share is rounded",
                        head.get()
                    ),
                ));
            }
            Some(Some(v)) => *slot = v,
        }
    }
    let [integrated, central, state_ut, cess] = out;
    Ok(Outcome::Value(Gstr3bTaxAmounts {
        integrated,
        central,
        state_ut,
        cess,
    }))
}

fn add(a: Gstr3bTaxAmounts, b: Gstr3bTaxAmounts) -> Result<Gstr3bTaxAmounts, GstError> {
    Ok(Gstr3bTaxAmounts {
        integrated: a.integrated.checked_add(b.integrated)?,
        central: a.central.checked_add(b.central)?,
        state_ut: a.state_ut.checked_add(b.state_ut)?,
        cess: a.cess.checked_add(b.cess)?,
    })
}

fn sub(
    a: Gstr3bTaxAmounts,
    b: Gstr3bTaxAmounts,
    reason: &str,
) -> Result<Gstr3bTaxAmounts, GstError> {
    sub_named(a, b, "Rule 42 amounts", reason)
}

fn sub_named(
    a: Gstr3bTaxAmounts,
    b: Gstr3bTaxAmounts,
    field: &str,
    reason: &str,
) -> Result<Gstr3bTaxAmounts, GstError> {
    let out = Gstr3bTaxAmounts {
        integrated: a.integrated.checked_sub(b.integrated)?,
        central: a.central.checked_sub(b.central)?,
        state_ut: a.state_ut.checked_sub(b.state_ut)?,
        cess: a.cess.checked_sub(b.cess)?,
    };
    if [out.integrated, out.central, out.state_ut, out.cess]
        .iter()
        .any(|p| p.is_negative())
    {
        return Err(invalid(field, reason));
    }
    Ok(out)
}

fn invalid(field: &str, reason: &str) -> GstError {
    GstError::Invalid {
        field: field.to_owned(),
        reason: reason.to_owned(),
    }
}

/// What an invoice whose payment state cannot be told is reported as.
const BILLS_RULE: &str = "the 180-day rule from bill references";

/// The 180-day rule's inputs for `purchase`, read from the books' bill references.
///
/// The invoice is the one `New` reference on the `supplier`'s line of `purchase`; its amount is
/// "the value of supply along with tax" (Rule 37(1)) and the invoice date is the supplier's date
/// (`reference_date`). Its payments are the debit `Against` and `Advance` references of the same
/// name on the supplier's ledger in payment vouchers among `others` (each voucher with its base
/// kind), dated by their vouchers. Optional and cancelled vouchers pay nothing. Nothing is deemed
/// paid: the books do not mark Schedule I or s.15(2)(b) amounts.
///
/// `Unsupported` when the amount not paid cannot be told from the books: no single `New`
/// reference on the supplier's line, no supplier's invoice date, the bill settled by a voucher
/// other than a payment, a reference that adds to the bill, or a debit to the supplier on
/// account or with no reference (tied to no bill).
///
/// # Errors
///
/// [`GstError::Invalid`] for a `New` reference on the debit side (a purchase bill is owed to the
/// supplier).
pub fn unpaid_invoice_from_bills<'a>(
    purchase: &Voucher,
    supplier: LedgerId,
    others: impl IntoIterator<Item = (BaseVoucherKind, &'a Voucher)>,
    itc: Gstr3bTaxAmounts,
) -> Result<Outcome<UnpaidInvoice>, GstError> {
    unpaid_invoice_net_of_notes(purchase, supplier, others, itc, &[])
}

/// As [`unpaid_invoice_from_bills`], with the value, tax and credit of the purchase less those of
/// `notes`, the debit notes [`crate::rule37_settled`] found to lower it. A note dated after the
/// 180th day changes nothing when the invoice was paid by then; when it was not, the invoice is
/// `Unsupported`: what the note does to a reversal already due was not read.
///
/// # Errors
/// As [`unpaid_invoice_from_bills`], and [`GstError::Money`] on overflow.
pub fn unpaid_invoice_net_of_notes<'a>(
    purchase: &Voucher,
    supplier: LedgerId,
    others: impl IntoIterator<Item = (BaseVoucherKind, &'a Voucher)>,
    itc: Gstr3bTaxAmounts,
    notes: &[CreditedNote],
) -> Result<Outcome<UnpaidInvoice>, GstError> {
    let refs: Vec<&BillAllocation> = purchase
        .ledger_lines
        .iter()
        .filter(|l| l.ledger == supplier)
        .flat_map(|l| l.bills.iter())
        .collect();
    let bill = match new_bill(&refs)? {
        Outcome::Value(bill) => bill,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let Some(invoice_date) = purchase.reference_date else {
        return Ok(Outcome::unsupported(
            BILLS_RULE,
            "the supplier's invoice date (the voucher's reference date) is not entered; Rule 37 \
             counts from the date of issue of the invoice",
        ));
    };
    let mut payments = Vec::new();
    for (kind, v) in others {
        if v.id == purchase.id || notes.iter().any(|n| n.voucher == v.id) {
            continue;
        }
        match v.status {
            VoucherStatus::Regular | VoucherStatus::PostDated => {}
            VoucherStatus::Optional | VoucherStatus::Cancelled => continue,
        }
        // A debit note raised on a customer is an outward document, not a return to a supplier, so
        // its reference names a sale. Its bill references still count below: one that settles this
        // bill leaves the amount paid unknown, as any voucher other than a payment does.
        if kind == BaseVoucherKind::DebitNote
            && !v.rare.customer_debit_note
            && v.party == Some(supplier)
            && names_invoice(v, purchase)
        {
            return Ok(Outcome::unsupported(
                BILLS_RULE,
                format!(
                    "{} is a debit note against this invoice, and it is not known to take its value and its credit off this bill (it has no GST that GSTR-3B takes off the credit, or its amount is not set against the bill), so the amount not paid is not known",
                    voucher_label(v)
                ),
            ));
        }
        let lines = || v.ledger_lines.iter().filter(|l| l.ledger == supplier);
        for line in lines() {
            // A debit no reference covers, entered before the supplier was kept bill by bill, is
            // tied to no bill, as one on account is (round s111).
            let mut without = line.amount.to_signed()?;
            for r in &line.bills {
                without = without.checked_sub(r.amount.to_signed()?)?;
            }
            if !without.is_zero() && !without.is_negative() {
                return Ok(Outcome::unsupported(BILLS_RULE, tied_to_no_bill(v)));
            }
        }
        for r in lines().flat_map(|l| l.bills.iter()) {
            match settlement(kind, v, r, &bill.name) {
                Ok(Some(paid)) => payments.push(paid),
                Ok(None) => {}
                Err(reason) => return Ok(Outcome::unsupported(BILLS_RULE, reason)),
            }
        }
    }
    net_of_notes(
        UnpaidInvoice {
            invoice_date,
            payable: bill.amount.amount,
            deemed_paid: Paise::ZERO,
            payments,
            itc,
            reverse_charge: purchase.reverse_charge,
        },
        notes,
    )
}

/// `inv` less the debit notes of its 180 days (see [`unpaid_invoice_net_of_notes`]).
fn net_of_notes(
    mut inv: UnpaidInvoice,
    notes: &[CreditedNote],
) -> Result<Outcome<UnpaidInvoice>, GstError> {
    let end = inv.invoice_date.checked_add(Duration::days(RULE_37_DAYS));
    let in_time = |d: Date| end.is_none_or(|e| d <= e);
    for note in notes.iter().filter(|n| in_time(n.date)) {
        inv.payable = inv.payable.checked_sub(note.value)?;
        inv.itc = sub_amounts(inv.itc, note.credit)?;
    }
    if inv.payable.is_negative() || has_negative(inv.itc) {
        return Ok(Outcome::unsupported(
            BILLS_RULE,
            "the debit notes on this invoice take off more than its value or its credit",
        ));
    }
    let Some(late) = notes.iter().find(|n| !in_time(n.date)) else {
        return Ok(Outcome::Value(inv));
    };
    let mut paid = Paise::ZERO;
    for (_, amount) in inv.payments.iter().filter(|(d, _)| in_time(*d)) {
        paid = paid.checked_add(*amount)?;
    }
    if paid >= inv.payable {
        return Ok(Outcome::Value(inv));
    }
    Ok(Outcome::unsupported(
        BILLS_RULE,
        format!(
            "a debit note of {} on this invoice is dated after its 180 days, when a part was \
             unpaid; what the note does to the reversal then due was not read",
            late.date
        ),
    ))
}

/// The one new bill among the references `refs` of a purchase's line on the supplier's ledger.
fn new_bill<'a>(refs: &[&'a BillAllocation]) -> Result<Outcome<&'a BillAllocation>, GstError> {
    let [bill] = refs else {
        return Ok(Outcome::unsupported(
            BILLS_RULE,
            format!(
                "the purchase has {} bill references on the supplier's line, not one new bill, \
                 so no payment can be tied to this invoice",
                refs.len()
            ),
        ));
    };
    match bill.kind {
        BillRefKind::New => {}
        BillRefKind::Against | BillRefKind::Advance | BillRefKind::OnAccount => {
            return Ok(Outcome::unsupported(
                BILLS_RULE,
                "the purchase's bill reference on the supplier's line is not a new bill",
            ));
        }
    }
    match bill.amount.side {
        DrCr::Cr => {}
        DrCr::Dr => {
            return Err(invalid(
                "bill",
                "a purchase's new bill is on the debit side",
            ));
        }
    }
    Ok(Outcome::Value(*bill))
}

/// `true` when the note's reference is the supplier's invoice number of `purchase`.
pub(crate) fn names_invoice(note: &Voucher, purchase: &Voucher) -> bool {
    let wanted = note.reference.as_deref().map_or_default(str::trim);
    !wanted.is_empty()
        && purchase
            .reference
            .as_deref()
            .is_some_and(|n| n.trim().eq_ignore_ascii_case(wanted))
}

/// Why a debit of `v` that names no bill leaves the amount not paid unknown.
fn tied_to_no_bill(v: &Voucher) -> String {
    format!(
        "{} debits the supplier on account, tied to no bill, so it may or may not pay this invoice",
        voucher_label(v)
    )
}

/// What reference `r` on the supplier's ledger in voucher `v` (of base `kind`) does to the bill
/// named `bill`: a payment of it (`Some`), nothing (`None`), or a reason the amount not paid is
/// unknown (`Err`).
fn settlement(
    kind: BaseVoucherKind,
    v: &Voucher,
    r: &BillAllocation,
    bill: &str,
) -> Result<Option<(Date, Paise)>, String> {
    let settles = match (r.kind, r.amount.side) {
        (BillRefKind::OnAccount, DrCr::Dr) => {
            return Err(tied_to_no_bill(v));
        }
        (BillRefKind::OnAccount, DrCr::Cr) => return Ok(None),
        (BillRefKind::New | BillRefKind::Against | BillRefKind::Advance, DrCr::Dr | DrCr::Cr)
            if r.name != bill =>
        {
            return Ok(None);
        }
        (BillRefKind::Against | BillRefKind::Advance, DrCr::Dr) => true,
        (BillRefKind::New, DrCr::Dr | DrCr::Cr)
        | (BillRefKind::Against | BillRefKind::Advance, DrCr::Cr) => false,
    };
    if !settles {
        return Err(format!(
            "{} adds to bill {bill}, so the invoice's value with tax is not the bill's",
            voucher_label(v)
        ));
    }
    match kind {
        BaseVoucherKind::Payment => Ok(Some((v.date, r.amount.amount))),
        BaseVoucherKind::Contra
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => Err(format!(
            "bill {bill} is settled by {}, a {kind:?} voucher; whether that is payment \
             under Rule 37 was not read",
            voucher_label(v)
        )),
    }
}
