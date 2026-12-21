//! The time limit of input tax credit after a cancelled registration is restored: CGST Act
//! s.16(6) (s166).
//!
//! # The law
//!
//! s.16(6), inserted with s.16(5) by s.118 of the Finance (No. 2) Act 2024 with effect from
//! 1 July 2017. Where a registration "is cancelled under section 29 and subsequently the
//! cancellation of registration is revoked by any order, either under section 30 or pursuant to
//! any order made by the Appellate Authority or the Appellate Tribunal or court", and the credit
//! of an invoice or debit note "was not restricted under sub-section (4) on the date of order of
//! cancellation of registration", the credit may be taken in a return under section 39:
//!
//! * (i) "filed upto thirtieth day of November following the financial year to which such
//!   invoice or debit note pertains or furnishing of the relevant annual return, whichever is
//!   earlier"; or
//! * (ii) "for the period from the date of cancellation of registration or the effective date of
//!   cancellation of registration, as the case may be, till the date of order of revocation of
//!   cancellation of registration, where such return is filed within thirty days from the date of
//!   order of revocation of cancellation of registration",
//!
//! "whichever is later".
//!
//! Source: CBIC Circular 237/31/2024-GST of 15 October 2024, para 1.2, which reproduces
//! sub-sections (4), (5) and (6), and para 1.1 for the commencement
//! (cbic-gst.gov.in/pdf/circular-237-31-2024-GST.pdf, read 2026-12-21).
//!
//! # What is worked out
//!
//! * Clause (i) is [`crate::itc_conditions::itc_time_limit`], unchanged.
//! * Clause (ii) ends thirty days after the revocation order. "From the date of order" leaves the
//!   day of the order out (General Clauses Act 1897 s.9(1), as for the 180 days in
//!   [`crate::itc_conditions`]). Its credit goes only in a return for a period from the
//!   cancellation to the revocation, so [`ExtendedCredit`] carries that period with the day.
//!   GSTR-3B uses it through [`crate::return_facts::last_credit_day`].
//! * The condition: the order of cancellation is dated on or before the s.16(4) limit.
//!
//! # Not decided
//!
//! * Documents dated before 1 April 2021. Their s.16(4) limit was "the due date of furnishing of
//!   the return under section 39 for the month of September following" the year (CBIC copy of the
//!   Act, cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf, read 2026-12-21), which
//!   notifications moved and this app does not hold. An order of cancellation dated
//!   on or before that 30 September is certainly within it; after that day the extension is
//!   `Unsupported`. The s.16(5) day (30 November 2021) stands either way.
//! * A debit note before 1 January 2021 was tied to the year of its invoice ("invoice relating to
//!   such" was omitted by the Finance Act 2020 from that day, same copy, footnote 39): give the
//!   invoice's date for it.
//! * When the annual return was furnished, if the company has not recorded it
//!   ([`ReturnFacts::annual_returns`]): one furnished before the order of cancellation would have
//!   ended the time, and there is then no extension.
//! * s.150 of the Finance (No. 2) Act 2024 (no refund of tax paid or credit reversed that s.118
//!   would have saved) concerns past payments and is not worked out.

use ledgerly_core::{Date, FinancialYear, Outcome};
use ledgerly_model::RegistrationCancellation;
use time::macros::date;
use time::{Duration, Month};

use crate::itc_conditions::itc_time_limit;
use crate::return_facts::ReturnFacts;
use crate::unpaid_bills::UnpaidBillsWorking;

/// The days of s.16(6)(ii).
pub(crate) const REVOCATION_DAYS: i64 = 30;

/// The first document date whose s.16(4) limit is read as 30 November (see
/// [`crate::itc_conditions`]).
const NOVEMBER_LIMIT_FROM: Date = date!(2021 - 04 - 01);

/// The credit s.16(6)(ii) allows after the s.16(4) limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtendedCredit {
    /// The last day to file the return that takes the credit: thirty days after the revocation.
    pub until: Date,
    /// The return is for a period from this day (the cancellation takes effect) ...
    pub period_from: Date,
    /// ... to this day (the date of the revocation order).
    pub period_to: Date,
}

/// The time limit of the credit of one document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditLimit {
    /// The last day under s.16(4), or s.16(5) for the years it covers: any return.
    pub ordinary: Date,
    /// The later day s.16(6) allows, in the returns it names; `None` when it allows none.
    pub after_revocation: Outcome<Option<ExtendedCredit>>,
}

/// The time limit of the credit of a document dated `document_date`, for a registration with
/// these `cancellations`. `annual_return` is the day the annual return of the document's
/// financial year was furnished, if it has been.
pub fn credit_limit(
    document_date: Date,
    annual_return: Option<Date>,
    cancellations: &[RegistrationCancellation],
) -> Outcome<CreditLimit> {
    itc_time_limit(document_date, annual_return).map(|ordinary| CreditLimit {
        ordinary,
        after_revocation: extension(document_date, annual_return, ordinary, cancellations),
    })
}

/// The latest day any of the `cancellations` gives beyond `ordinary`.
fn extension(
    document_date: Date,
    annual_return: Option<Date>,
    ordinary: Date,
    cancellations: &[RegistrationCancellation],
) -> Outcome<Option<ExtendedCredit>> {
    let what = || format!("the CGST Act s.16(6) time limit for a document of {document_date}");
    let mut best: Option<ExtendedCredit> = None;
    for c in cancellations {
        let Some(revoked) = c.revoked_on else {
            continue;
        };
        if revoked < c.ordered_on || revoked < c.effective_from {
            return Outcome::unsupported(
                what(),
                "a revocation is recorded before the cancellation it revokes; correct the dates",
            );
        }
        let Some(until) = revoked.checked_add(Duration::days(REVOCATION_DAYS)) else {
            return Outcome::unsupported(what(), "the date is outside the supported calendar");
        };
        // "Whichever is later": clause (ii) adds nothing on or before the ordinary limit.
        if until <= ordinary {
            continue;
        }
        match in_time_when_cancelled(document_date, annual_return, ordinary, c.ordered_on) {
            Some(true) => {}
            Some(false) => continue,
            None => {
                return Outcome::unsupported(
                    what(),
                    format!(
                        "for a document before 1 April 2021 the s.16(4) limit was the due date of \
                         the September return, which is not held here, so whether the credit was \
                         in time when the registration was cancelled on {} is not known",
                        c.ordered_on
                    ),
                );
            }
        }
        if best.is_none_or(|b| until > b.until) {
            best = Some(ExtendedCredit {
                until,
                period_from: c.effective_from,
                period_to: revoked,
            });
        }
    }
    Outcome::Value(best)
}

/// Whether the credit was "not restricted under sub-section (4)" on `ordered_on`; `None` when
/// that is not known.
fn in_time_when_cancelled(
    document_date: Date,
    annual_return: Option<Date>,
    ordinary: Date,
    ordered_on: Date,
) -> Option<bool> {
    if document_date >= NOVEMBER_LIMIT_FROM {
        return Some(ordered_on <= ordinary);
    }
    if annual_return.is_some_and(|furnished| furnished < ordered_on) {
        return Some(false);
    }
    let september_ends = FinancialYear::containing(document_date)
        .ok()
        .and_then(|fy| fy.start.year().checked_add(1))
        .and_then(|y| Date::from_calendar_date(y, Month::September, 30).ok())?;
    (ordered_on <= september_ends).then_some(true)
}

impl UnpaidBillsWorking {
    /// Works out [`credit_after_revocation`](crate::unpaid_bills::UnpaidBill::credit_after_revocation)
    /// of each bill from the cancellations and the annual returns recorded in `facts`, those of
    /// the working's registration. A revocation ordered after `today` is not counted.
    pub fn apply_cancellations(&mut self, facts: &ReturnFacts) {
        let known: Vec<RegistrationCancellation> = facts
            .cancellations
            .iter()
            .filter(|c| c.revoked_on.is_some_and(|r| r <= self.today))
            .copied()
            .collect();
        for bill in &mut self.bills {
            // With no invoice date, `credit_latest_by` already says the limit is not known.
            let Some(invoice_date) = bill.invoice_date else {
                continue;
            };
            let annual_return = facts.annual_return_for(invoice_date);
            bill.credit_after_revocation = match credit_limit(invoice_date, annual_return, &known) {
                Outcome::Value(limit) => limit.after_revocation,
                Outcome::Unsupported(u) => Outcome::Unsupported(u),
            };
        }
    }
}
