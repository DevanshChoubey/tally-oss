//! S166: the cancellations of a GSTIN kept in the company file, and the s.16(6) limit they give in
//! the unpaid bills working.
//!
//! Provenance: `derived` by hand from CGST Act s.16(4) and (6) (see
//! `ledgerly_gst::revoked_cancellation`). The sample's bill KP/2231 is of 8 Nov 2026 (FY 2026-27),
//! so its s.16(4) limit is 30 Nov 2027. The registration is cancelled by an order of 15 Sep 2027
//! with effect from 1 Sep 2027 and restored by an order of 10 Jan 2028: thirty days are 21 to
//! 31 Jan and 9 more, 9 Feb 2028.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, ExtendedCredit, RegistrationCancellation};
use ledgerly_core::{Clock, Date, FinancialYear, Gstin, Outcome};
use time::OffsetDateTime;
use time::macros::{date, datetime};

/// The sample's GSTIN (godavari.toml [company]).
fn gstin() -> Gstin {
    Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap()
}

fn restored() -> RegistrationCancellation {
    RegistrationCancellation {
        ordered_on: date!(2027 - 09 - 15),
        effective_from: date!(2027 - 09 - 01),
        revoked_on: Some(date!(2028 - 01 - 10)),
    }
}

fn sample(path: &std::path::Path) -> Api {
    ledgerly_sample::create(path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

fn kp_2231(api: &Api, on: Date) -> (Outcome<Date>, Outcome<Option<ExtendedCredit>>) {
    match api.unpaid_bills(&gstin(), on).unwrap() {
        Outcome::Value(w) => {
            let b = w
                .bills
                .into_iter()
                .find(|b| b.invoice.as_deref() == Some("KP/2231"))
                .unwrap();
            (b.credit_latest_by, b.credit_after_revocation)
        }
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn a_file_with_no_cancellation_reads_as_none() {
    let dir = tempfile::tempdir().unwrap();
    let api = sample(&dir.path().join("s.ledgerly"));
    assert_eq!(api.registration_cancellations(&gstin()).unwrap(), []);
    assert_eq!(
        kp_2231(&api, date!(2028 - 01 - 15)),
        (Outcome::Value(date!(2027 - 11 - 30)), Outcome::Value(None))
    );
}

#[test]
fn a_recorded_revocation_is_kept_and_extends_the_bills_limit_from_its_day() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.ledgerly");
    let mut api = sample(&path);
    assert_eq!(
        api.set_registration_cancellations(&gstin(), &[restored()])
            .unwrap(),
        Outcome::Value(())
    );
    drop(api);
    let api = Api::open(&path).unwrap();
    assert_eq!(
        api.registration_cancellations(&gstin()).unwrap(),
        [restored()]
    );
    // The day before the revocation order, nothing is extended.
    assert_eq!(kp_2231(&api, date!(2028 - 01 - 09)).1, Outcome::Value(None));
    assert_eq!(
        kp_2231(&api, date!(2028 - 01 - 10)),
        (
            Outcome::Value(date!(2027 - 11 - 30)),
            Outcome::Value(Some(ExtendedCredit {
                until: date!(2028 - 02 - 09),
                period_from: date!(2027 - 09 - 01),
                period_to: date!(2028 - 01 - 10),
            }))
        )
    );
}

#[test]
fn dates_that_contradict_each_other_are_not_saved() {
    // A revocation revokes an order already made; a cancelled registration is cancelled again only
    // after it was restored; and the facts are of a GSTIN of the company.
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(&dir.path().join("s.ledgerly"));
    let before = RegistrationCancellation {
        revoked_on: Some(date!(2027 - 09 - 14)),
        ..restored()
    };
    let standing = RegistrationCancellation {
        ordered_on: date!(2027 - 05 - 01),
        effective_from: date!(2027 - 05 - 01),
        revoked_on: None,
    };
    for bad in [vec![before], vec![restored(), standing]] {
        assert!(
            api.set_registration_cancellations(&gstin(), &bad).is_err(),
            "{bad:?}"
        );
    }
    let other = Gstin::parse("27ABCDE1234F1Z0").unwrap();
    assert!(
        api.set_registration_cancellations(&other, &[restored()])
            .is_err()
    );
    assert_eq!(api.registration_cancellations(&gstin()).unwrap(), []);
}

#[test]
fn the_recorded_annual_return_ends_the_time_before_the_cancellation() {
    // The annual return of 2026-27 was furnished on 1 Sep 2027, before the order of 15 Sep 2027:
    // the credit was "restricted under sub-section (4)" by then, so s.16(6) adds nothing. The
    // limit asked for without a day takes the recorded one.
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(datetime!(2028 - 01 - 15 12:00 UTC));
    let mut api = ledgerly_sample::create(&dir.path().join("s.ledgerly"), clock).unwrap();
    let furnished = date!(2027 - 09 - 01);
    let year = FinancialYear::april(2026).unwrap();
    assert_eq!(
        api.set_registration_cancellations(&gstin(), &[restored()])
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.set_annual_return(&gstin(), year, Some(furnished))
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        kp_2231(&api, date!(2028 - 01 - 15)),
        (Outcome::Value(furnished), Outcome::Value(None))
    );
    match api
        .input_credit_limit(&gstin(), date!(2026 - 11 - 08), None)
        .unwrap()
    {
        Outcome::Value(limit) => {
            assert_eq!(limit.ordinary, furnished);
            assert_eq!(limit.after_revocation, Outcome::Value(None));
        }
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}
