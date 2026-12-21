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
//! day of a purchase's credit; it adds the later day of s.16(6) once a cancelled registration is
//! restored ([`crate::revoked_cancellation`]). That day is for a return "for the period from the
//! date of cancellation ... till the date of order of revocation", so it counts for a tax period
//! that lies wholly within those days and not for one outside them. For a tax period only partly
//! within them the words do not say, and the purchase is refused where the answer depends on it.
//!
//! # Which day is compared with it
//!
//! The credit is taken, and a credit note declared, in a return. The Ministry of Finance's release of 4 October 2022
//! (<https://gstcouncil.gov.in/sites/default/files/2024-02/pib1865179.pdf>, read 2026-12-21) was
//! asked whether the limit runs to the return "for the month of November 2022" or to a return
//! "filed/ furnished upto 30th November 2022", and answers that both "can be carried out in
//! the relevant return or the statement filed/ furnished upto 30th November of the next financial
//! year, or the date of furnishing annual return for the said financial year, which ever is
//! earlier". So the day the return is furnished decides:
//!
//! * the purchase entered in the books (or the note dated) after the last day: past it, whatever
//!   the return;
//! * the return marked as filed, with its day: that day decides;
//! * the return's period ends on or after the last day: past it. The return is furnished in "the
//!   month succeeding such tax period" (Rule 61(6),
//!   <https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-21);
//! * the return's due date is on or before the last day: in time, on the footing that it is
//!   furnished when due. The due date is the 20th of the next month for a monthly filer and the
//!   22nd or 24th for a quarterly one (GSTR-3B help, FAQ 4,
//!   <https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm>, read 2026-12-21); the 24th is
//!   used for all. A return whose due date fell while the registration was cancelled is furnished,
//!   once it is restored, "within a period of thirty days from the date of order of revocation"
//!   (Rule 23(1) provisos, the same copy of the Rules, read 2026-12-21): that is its due date;
//! * otherwise the books do not settle it, and the purchase or note is refused by name.
//!
//! With no filing frequency recorded, the return of the month and of the quarter are both tried,
//! and the purchase is refused when they differ.

use std::collections::BTreeMap;

use ledgerly_core::{Date, FinancialYear, Outcome, Period};
use ledgerly_model::RegistrationCancellation;
use time::Duration;

use crate::itc_conditions::{ReturnCycle, credit_note_time_limit, tax_period_containing};
use crate::revoked_cancellation::{REVOCATION_DAYS, credit_limit};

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
    /// The cancellations of the registration, with the orders that revoked them.
    pub cancellations: Vec<RegistrationCancellation>,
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

/// The last day to file the return that takes the credit of a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastCreditDay {
    /// The day the Act gives for certain: s.16(4) or (5), or the later day of s.16(6).
    pub day: Date,
    /// A later day s.16(6) may allow, with why that is not settled.
    pub unsettled: Option<(Date, String)>,
}

/// How a tax period lies against the days of a cancellation.
enum Within {
    Wholly,
    Partly,
    Outside,
}

fn within(period: Period, from: Date, to: Date) -> Within {
    if from <= period.from() && period.to() <= to {
        Within::Wholly
    } else if period.to() < from || to < period.from() {
        Within::Outside
    } else {
        Within::Partly
    }
}

/// The last day to take the input tax credit of a document dated `document_date`, in the return
/// for `return_period`: s.16(4) with the annual return recorded in `facts`, s.16(5), and the
/// later day s.16(6) allows the returns of the days a registration was cancelled.
///
/// This is the only place that decides that day for a purchase in GSTR-3B.
pub fn last_credit_day(
    document_date: Date,
    return_period: Period,
    facts: &ReturnFacts,
) -> Outcome<LastCreditDay> {
    let annual_return = facts.annual_return_for(document_date);
    let ordinary = match credit_limit(document_date, annual_return, &[]) {
        Outcome::Value(limit) => limit.ordinary,
        Outcome::Unsupported(u) => return Outcome::Unsupported(u),
    };
    let mut last = LastCreditDay {
        day: ordinary,
        unsettled: None,
    };
    // One at a time: each cancellation gives its day to the returns of its own period only.
    for c in &facts.cancellations {
        let Some(revoked) = c.revoked_on else {
            continue;
        };
        let place = within(return_period, c.effective_from, revoked);
        let extended = match credit_limit(document_date, annual_return, std::slice::from_ref(c)) {
            Outcome::Value(limit) => limit.after_revocation,
            Outcome::Unsupported(u) => return Outcome::Unsupported(u),
        };
        let (until, unsettled) = match (place, extended) {
            (Within::Outside, _) | (_, Outcome::Value(None)) => continue,
            (Within::Wholly, Outcome::Value(Some(more))) => (more.until, None),
            (Within::Partly, Outcome::Value(Some(more))) => (
                more.until,
                Some(format!(
                    "s.16(6) allows it until {} in a return for the period from the cancellation of the registration on {} to its revocation on {revoked}, and the Act does not say whether the return for {} to {}, which is only partly within those days, is one",
                    more.until,
                    more.period_from,
                    return_period.from(),
                    return_period.to()
                )),
            ),
            (Within::Wholly | Within::Partly, Outcome::Unsupported(u)) => {
                match revoked.checked_add(Duration::days(REVOCATION_DAYS)) {
                    Some(until) => (until, Some(u.reason)),
                    None => return Outcome::Unsupported(u),
                }
            }
        };
        match unsettled {
            None => last.day = last.day.max(until),
            Some(why) => {
                if last.unsettled.as_ref().is_none_or(|(day, _)| until > *day) {
                    last.unsettled = Some((until, why));
                }
            }
        }
    }
    let day = last.day;
    last.unsettled = last.unsettled.filter(|(until, _)| *until > day);
    Outcome::Value(last)
}

/// Whether the credit of a purchase is taken, or a credit note declared, in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreditTiming {
    /// On or before the last day.
    InTime,
    /// After the last day: the credit is not available (s.16(4)), or the note does not reduce the
    /// tax (s.34(2)).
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
    in_the_return_of(booked, facts, CREDIT, |period| {
        let last = match last_credit_day(document_date, period, facts) {
            Outcome::Value(last) => last,
            Outcome::Unsupported(u) => return Outcome::Unsupported(u),
        };
        let certain = furnished_by(last.day, booked, period, facts);
        if let (Some(CreditTiming::Late) | None, Some((until, why))) = (certain, last.unsettled) {
            // A later day that the return misses as well changes nothing.
            if furnished_by(until, booked, period, facts) != Some(CreditTiming::Late) {
                return Outcome::unsupported(
                    CREDIT,
                    format!(
                        "credit on the invoice of {document_date} could be taken until {}; after that day, {why}",
                        last.day
                    ),
                );
            }
        }
        settled(
            certain,
            CREDIT,
            &format!("credit on the invoice of {document_date} could be taken"),
            last.day,
            period,
        )
    })
}

/// Whether a credit note dated `note_date` on a supply of `supply_date` is declared in time to
/// reduce tax (CGST Act s.34(2)): "in the return for the month during which such credit note has
/// been issued", furnished by the last day of [`credit_note_time_limit`]. The day the return is
/// furnished decides, as for input credit (module docs): a note of November is declared in
/// December, after 30 November. `Unsupported` when the recorded dates do not settle it.
#[must_use]
pub fn credit_note_timing(
    supply_date: Date,
    note_date: Date,
    facts: &ReturnFacts,
) -> Outcome<CreditTiming> {
    let annual_return = facts.annual_return_for(supply_date);
    let last = match credit_note_time_limit(supply_date, note_date, annual_return) {
        Outcome::Value(day) => day,
        Outcome::Unsupported(u) => return Outcome::Unsupported(u),
    };
    in_the_return_of(note_date, facts, NOTE, |period| {
        settled(
            furnished_by(last, note_date, period, facts),
            NOTE,
            &format!("a note on the invoice of {supply_date} reduces tax when declared"),
            last,
            period,
        )
    })
}

const CREDIT: &str = "the time limit of input tax credit (CGST Act s.16(4))";
const NOTE: &str = "the time limit of a credit note (CGST Act s.34(2))";

/// The answer of `decide` for the return that holds `day`. With no filing frequency recorded the
/// monthly and the quarterly return must agree.
fn in_the_return_of(
    day: Date,
    facts: &ReturnFacts,
    what: &str,
    decide: impl Fn(Period) -> Outcome<CreditTiming>,
) -> Outcome<CreditTiming> {
    let decide = |cycle| match tax_period_containing(day, cycle) {
        Some(period) => decide(period),
        None => Outcome::unsupported(what, "the date is outside the supported calendar"),
    };
    if let Some(cycle) = facts.cycle {
        return decide(cycle);
    }
    match (decide(ReturnCycle::Monthly), decide(ReturnCycle::Quarterly)) {
        (Outcome::Value(m), Outcome::Value(q)) if m != q => Outcome::unsupported(
            what,
            format!(
                "an entry of {day} is in time in a monthly return and too late in a quarterly one, or the other way, and the filing frequency is not recorded; choose it in Setup"
            ),
        ),
        (Outcome::Value(_), other @ Outcome::Unsupported(_)) | (other, _) => other,
    }
}

/// `timing`, or that the return for `period` could be furnished on either side of `last`.
fn settled(
    timing: Option<CreditTiming>,
    what: &str,
    subject: &str,
    last: Date,
    period: Period,
) -> Outcome<CreditTiming> {
    match timing {
        Some(timing) => Outcome::Value(timing),
        None => Outcome::unsupported(
            what,
            format!(
                "{subject} until {last}, and the return for the period to {} is furnished before or after that day; mark that GSTR-3B as filed, with its date",
                period.to()
            ),
        ),
    }
}

/// Whether the return for `period`, holding an entry of `entered`, is furnished on or before
/// `last` (module docs); `None` when the recorded dates do not settle it.
fn furnished_by(
    last: Date,
    entered: Date,
    period: Period,
    facts: &ReturnFacts,
) -> Option<CreditTiming> {
    if entered > last {
        return Some(CreditTiming::Late);
    }
    // A day inside the period is a slip of the pen: a return is furnished after it.
    if let Some(filed) = facts
        .gstr3b_filed
        .get(&period.from())
        .filter(|filed| **filed > period.to())
    {
        return Some(if *filed <= last {
            CreditTiming::InTime
        } else {
            CreditTiming::Late
        });
    }
    if period.to() >= last {
        return Some(CreditTiming::Late);
    }
    due_day(period, facts)
        .filter(|due| *due <= last)
        .map(|_| CreditTiming::InTime)
}

/// The latest day the GSTR-3B for `period` is due (module docs).
fn due_day(period: Period, facts: &ReturnFacts) -> Option<Date> {
    let due = period.to().checked_add(Duration::days(LATEST_DUE_DAY))?;
    facts
        .cancellations
        .iter()
        .filter(|c| c.ordered_on <= due)
        .filter_map(|c| c.revoked_on)
        .find(|revoked| due <= *revoked)
        .map_or(Some(due), |revoked| {
            revoked.checked_add(Duration::days(REVOCATION_DAYS))
        })
}
