//! S166: the time limit of input credit after a revoked cancellation of registration.
//!
//! Provenance: `derived` by hand from CGST Act s.16(6) (Finance (No. 2) Act 2024 s.118; the words
//! and how they were read are in `ledgerly_gst::revoked_cancellation`): credit "not restricted
//! under sub-section (4) on the date of order of cancellation" may be taken (i) up to 30 November
//! after the year, or (ii) in a return for the period from the cancellation to the revocation
//! order filed "within thirty days from the date of order of revocation", "whichever is later".
//!
//! The document of most tests is of 10 June 2024: FY 2024-25, s.16(4) limit 30 November 2025.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Date, Outcome};
use ledgerly_gst::revoked_cancellation::{ExtendedCredit, credit_limit};
use ledgerly_model::RegistrationCancellation;
use time::macros::date;

const DOCUMENT: Date = date!(2024 - 06 - 10);
const LIMIT: Date = date!(2025 - 11 - 30);

fn cancelled(ordered: Date, effective: Date, revoked: Option<Date>) -> RegistrationCancellation {
    RegistrationCancellation {
        ordered_on: ordered,
        effective_from: effective,
        revoked_on: revoked,
    }
}

/// The s.16(6) part, after checking the ordinary limit.
fn extra(
    document: Date,
    annual_return: Option<Date>,
    ordinary: Date,
    history: &[RegistrationCancellation],
) -> Outcome<Option<ExtendedCredit>> {
    match credit_limit(document, annual_return, history) {
        Outcome::Value(l) => {
            assert_eq!(l.ordinary, ordinary);
            l.after_revocation
        }
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn a_revocation_after_the_limit_gives_thirty_days_for_the_returns_of_the_gap() {
    // Ordered 15 Sep 2025 (in time), effective 1 Aug 2025, revoked 10 Jan 2026. Thirty days from
    // 10 Jan: 21 to 31 Jan, 9 more = 9 Feb 2026, after 30 Nov 2025.
    let history = [cancelled(
        date!(2025 - 09 - 15),
        date!(2025 - 08 - 01),
        Some(date!(2026 - 01 - 10)),
    )];
    assert_eq!(
        extra(DOCUMENT, None, LIMIT, &history),
        Outcome::Value(Some(ExtendedCredit {
            until: date!(2026 - 02 - 09),
            period_from: date!(2025 - 08 - 01),
            period_to: date!(2026 - 01 - 10),
        }))
    );
}

#[test]
fn whichever_is_later_leaves_the_ordinary_limit_when_the_thirty_days_end_first() {
    // Revoked 31 Oct 2025: thirty days end on 30 Nov 2025, the same day: nothing is added.
    // Revoked 1 Nov 2025: 29 days to 30 Nov, 1 more = 1 Dec 2025, one day later.
    let on = |revoked| {
        [cancelled(
            date!(2025 - 09 - 15),
            date!(2025 - 09 - 15),
            Some(revoked),
        )]
    };
    assert_eq!(
        extra(DOCUMENT, None, LIMIT, &on(date!(2025 - 10 - 31))),
        Outcome::Value(None)
    );
    let Outcome::Value(Some(more)) = extra(DOCUMENT, None, LIMIT, &on(date!(2025 - 11 - 01)))
    else {
        panic!("one more day");
    };
    assert_eq!(more.until, date!(2025 - 12 - 01));
}

#[test]
fn credit_already_out_of_time_at_the_cancellation_is_not_brought_back() {
    // The credit may be taken on 30 Nov 2025 and not after it, so an order of that day finds it in
    // time and an order of 1 Dec 2025 does not. The effective date does not count: only "the date
    // of order of cancellation" does.
    let on = |ordered| {
        [cancelled(
            ordered,
            date!(2025 - 08 - 01),
            Some(date!(2026 - 03 - 01)),
        )]
    };
    assert_eq!(
        extra(DOCUMENT, None, LIMIT, &on(date!(2025 - 12 - 01))),
        Outcome::Value(None)
    );
    // 1 Mar 2026 + 30 = 31 Mar 2026.
    let Outcome::Value(Some(more)) = extra(DOCUMENT, None, LIMIT, &on(LIMIT)) else {
        panic!("in time on 30 November");
    };
    assert_eq!(more.until, date!(2026 - 03 - 31));
}

#[test]
fn an_annual_return_before_the_cancellation_had_ended_the_time() {
    // Annual return furnished 1 Sep 2025, before the order of 15 Sep 2025: restricted then.
    let history = [cancelled(
        date!(2025 - 09 - 15),
        date!(2025 - 09 - 15),
        Some(date!(2026 - 01 - 10)),
    )];
    assert_eq!(
        extra(
            DOCUMENT,
            Some(date!(2025 - 09 - 01)),
            date!(2025 - 09 - 01),
            &history
        ),
        Outcome::Value(None)
    );
}

#[test]
fn a_cancellation_that_stands_and_no_cancellation_add_nothing() {
    let standing = [cancelled(
        date!(2025 - 09 - 15),
        date!(2025 - 09 - 15),
        None,
    )];
    assert_eq!(
        extra(DOCUMENT, None, LIMIT, &standing),
        Outcome::Value(None)
    );
    assert_eq!(extra(DOCUMENT, None, LIMIT, &[]), Outcome::Value(None));
}

#[test]
fn before_april_2021_only_an_order_by_30_september_is_known_to_be_in_time() {
    // 1 Aug 2019 is FY 2019-20. Its s.16(4) limit was the due date of the September 2020 return,
    // which is after September ends. s.16(5) gives 30 Nov 2021. Revoked 1 Feb 2022: 27 days to
    // 28 Feb, 3 more = 3 Mar 2022.
    let on = |ordered| [cancelled(ordered, ordered, Some(date!(2022 - 02 - 01)))];
    let ordinary = date!(2021 - 11 - 30);
    let document = date!(2019 - 08 - 01);
    let Outcome::Value(Some(more)) = extra(document, None, ordinary, &on(date!(2020 - 09 - 30)))
    else {
        panic!("in time on 30 September 2020");
    };
    assert_eq!(more.until, date!(2022 - 03 - 03));
    let Outcome::Unsupported(u) = extra(document, None, ordinary, &on(date!(2020 - 10 - 01)))
    else {
        panic!("the due date of the September return is not held");
    };
    assert!(u.reason.contains("September return"), "{}", u.reason);
}
