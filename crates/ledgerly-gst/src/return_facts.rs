//! What the company records about its returns that the vouchers cannot say (round s110): the
//! filing frequency, the days returns were furnished, and whether the company is itself an
//! e-commerce operator that pays tax under CGST Act s.9(5). And what follows from the days: the
//! last day to take the credit of a document, and whether a purchase's return can still take it.
//!
//! The engine does not read settings, so the caller passes these in.
//!
//! # The last day (CGST Act s.16(4), s.34(2))
//!
//! Both limits end on "the thirtieth day of November following the end of financial year ... or
//! furnishing of the relevant annual return, whichever is earlier" (texts and sources in
//! [`crate::itc_conditions`]). The day the annual return was furnished is
//! [`ReturnFacts::annual_returns`]. [`last_credit_day`] is the one place that decides the last
//! day of a purchase's credit.
//!
//! # Which day is compared with it
//!
//! The credit is taken in a return. The Ministry of Finance's release of 4 October 2022
//! (<https://gstcouncil.gov.in/sites/default/files/2024-02/pib1865179.pdf>, read 2026-12-21) was
//! asked whether the limit runs to the return "for the month of November 2022" or to a return
//! "filed/ furnished upto 30th November 2022", and answers that the credit "can be carried out in
//! the relevant return or the statement filed/ furnished upto 30th November of the next financial
//! year, or the date of furnishing annual return for the said financial year, which ever is
//! earlier". So the day the return is furnished decides:
//!
//! * the purchase entered in the books after the last day: past it, whatever the return;
//! * the return marked as filed, with its day: that day decides;
//! * the return's period ends on or after the last day: past it. The return is furnished in "the
//!   month succeeding such tax period" (Rule 61(6),
//!   <https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-21);
//! * the return's due date is on or before the last day: in time, on the footing that it is
//!   furnished when due. The due date is the 20th of the next month for a monthly filer and the
//!   22nd or 24th for a quarterly one (GSTR-3B help, FAQ 4,
//!   <https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm>, read 2026-12-21); the 24th is
//!   used for all;
//! * otherwise the books do not settle it, and the purchase is refused by name.
//!
//! With no filing frequency recorded, the return of the month and of the quarter are both tried,
//! and the purchase is refused when they differ.

use std::collections::BTreeMap;

use ledgerly_core::{Date, FinancialYear, Outcome, Period};
use time::Duration;

use crate::itc_conditions::{ReturnCycle, itc_time_limit, tax_period_containing};

/// The latest day of the next month on which a GSTR-3B is due (module docs).
const LATEST_DUE_DAY: i64 = 24;

/// What the company records about the returns of one GSTIN. The default is nothing recorded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReturnFacts {
    /// How often GSTR-3B is furnished.
    pub cycle: Option<ReturnCycle>,
    /// The day the annual return was furnished, by the calendar year its financial year starts
    /// in (2025 for 2025-26).
    pub annual_returns: BTreeMap<i32, Date>,
    /// The day GSTR-3B was filed, by the first day of its period.
    pub gstr3b_filed: BTreeMap<Date, Date>,
    /// Whether the company is an e-commerce operator that pays the tax on supplies made through
    /// it under CGST Act s.9(5). `None` when never answered.
    pub pays_as_operator: Option<bool>,
}

impl ReturnFacts {
    /// The facts with only a filing frequency.
    #[must_use]
    pub fn with_cycle(cycle: Option<ReturnCycle>) -> ReturnFacts {
        ReturnFacts {
            cycle,
            ..ReturnFacts::default()
        }
    }

    /// The day the annual return of the financial year holding `day` was furnished, if recorded.
    #[must_use]
    pub fn annual_return_for(&self, day: Date) -> Option<Date> {
        let year = FinancialYear::containing(day).ok()?.start.year();
        self.annual_returns.get(&year).copied()
    }
}

/// Why `furnished` cannot be the day the annual return of `year` was furnished, as seen on
/// `today`; `None` when it can.
#[must_use]
pub fn annual_return_fault(year: FinancialYear, furnished: Date, today: Date) -> Option<String> {
    let Ok(end) = year.end() else {
        return Some("the year is outside the supported calendar".to_owned());
    };
    if year.start.year() < 2017 {
        return Some("GST began on 1 July 2017, so the first annual return is for 2017-18".into());
    }
    if furnished <= end {
        return Some(format!(
            "the annual return for {} covers the year to {end}, so it is furnished after that day",
            year.label()
        ));
    }
    if furnished > today {
        return Some(format!(
            "{furnished} is after today; record the annual return once it is furnished"
        ));
    }
    None
}

/// The last day to take the input tax credit of a document dated `document_date`, in the return
/// for `return_period`: s.16(4) with the annual return recorded in `facts`, and s.16(5).
///
/// This is the only place that decides that day for a purchase in GSTR-3B. The later day s.16(6)
/// allows after a revoked cancellation of registration applies to the returns of certain periods
/// only, which is why `return_period` is given; it is not used by s.16(4) and (5), and s.16(6) is
/// to be joined here.
pub fn last_credit_day(
    document_date: Date,
    return_period: Period,
    facts: &ReturnFacts,
) -> Outcome<Date> {
    let _ = return_period;
    itc_time_limit(document_date, facts.annual_return_for(document_date))
}

/// Whether the credit of a purchase is taken in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreditTiming {
    /// On or before the last day.
    InTime,
    /// After the last day: the credit is not available (s.16(4)).
    Late,
}

/// Whether the credit of a document dated `document_date`, entered in the books on `booked`, is
/// taken in time in the return that holds `booked` (module docs). `Unsupported` when the recorded
/// dates do not settle it, saying what to record.
#[must_use]
pub fn credit_timing(
    document_date: Date,
    booked: Date,
    facts: &ReturnFacts,
) -> Outcome<CreditTiming> {
    if let Some(cycle) = facts.cycle {
        return timing_in_cycle(document_date, booked, cycle, facts);
    }
    let monthly = timing_in_cycle(document_date, booked, ReturnCycle::Monthly, facts);
    let quarterly = timing_in_cycle(document_date, booked, ReturnCycle::Quarterly, facts);
    match (monthly, quarterly) {
        (Outcome::Value(m), Outcome::Value(q)) if m != q => Outcome::unsupported(
            WHAT,
            format!(
                "the invoice of {document_date} is in time in a monthly return and too late in a quarterly one, and the filing frequency is not recorded; choose it in Setup"
            ),
        ),
        (Outcome::Value(_), other @ Outcome::Unsupported(_)) | (other, _) => other,
    }
}

const WHAT: &str = "the time limit of input tax credit (CGST Act s.16(4))";

fn timing_in_cycle(
    document_date: Date,
    booked: Date,
    cycle: ReturnCycle,
    facts: &ReturnFacts,
) -> Outcome<CreditTiming> {
    let Some(period) = tax_period_containing(booked, cycle) else {
        return Outcome::unsupported(WHAT, "the date is outside the supported calendar");
    };
    let last = match last_credit_day(document_date, period, facts) {
        Outcome::Value(day) => day,
        Outcome::Unsupported(u) => return Outcome::Unsupported(u),
    };
    if booked > last {
        return Outcome::Value(CreditTiming::Late);
    }
    // A day inside the period is a slip of the pen: a return is furnished after it.
    if let Some(filed) = facts
        .gstr3b_filed
        .get(&period.from())
        .filter(|filed| **filed > period.to())
    {
        return Outcome::Value(if *filed <= last {
            CreditTiming::InTime
        } else {
            CreditTiming::Late
        });
    }
    if period.to() >= last {
        return Outcome::Value(CreditTiming::Late);
    }
    match period.to().checked_add(Duration::days(LATEST_DUE_DAY)) {
        Some(due) if due <= last => Outcome::Value(CreditTiming::InTime),
        Some(_) | None => Outcome::unsupported(
            WHAT,
            format!(
                "credit on the invoice of {document_date} could be taken until {last}, and the return for the period to {} is furnished before or after that day; mark that GSTR-3B as filed, with its date",
                period.to()
            ),
        ),
    }
}
