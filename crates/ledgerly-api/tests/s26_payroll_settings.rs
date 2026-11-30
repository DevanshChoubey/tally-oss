//! S26 cp2: the company's payroll settings with the identifying numbers of the help's statutory
//! sections.
//!
//! provenance: derived from <https://help.tallysolutions.com/enabling-payroll-in-tallyprime-tally/>
//! (read 2026-11-30): Provident Fund has a company code, a company account group code and a
//! company security code; Employee State Insurance a company code and the name of the ESI branch
//! office; National Pension Scheme a corporate registration number and a corporate branch office
//! number. The PF rate is 10%, or 12% for notified establishments (Code on Social Security 2020
//! s.16(1)(a)); the refusal's words are `Api::set_payroll_config`'s, written out here from that
//! section so the app's test can quote them.
//!
//! Test first: with `PayrollConfig::registrations` added without `#[serde(default)]`, the run
//! of `cargo nextest run -p ledgerly-api --test s26_payroll_settings` failed
//! `settings_stored_before_the_registrations_still_read` on its assertion ("a record without
//! the registrations did not read"; serde said "missing field `registrations`"),
//! `$TMPDIR/cp2-fail-1.log`. The other two passed on the stub: they pin what the API already
//! did (storage, and the refusal's words) for the app's tests.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_payroll_fixture;

use ledgerly_api::payroll::masters::{PayrollConfig, PayrollRegistrations};
use ledgerly_core::{Decimal, Outcome, Rate};
use s26_payroll_fixture::*;

fn sample_like(rate: u8) -> PayrollConfig {
    PayrollConfig {
        pf_rate: Rate(Decimal::from(rate)),
        pf_establishment: "MHSTA0045678000".to_owned(),
        esi_employer_code: "31000456780001001".to_owned(),
        pt_registration: "27987654321P".to_owned(),
        registrations: PayrollRegistrations {
            pf_account_group_code: "MHSTA".to_owned(),
            pf_security_code: "0045678".to_owned(),
            esi_branch_office: "Satara".to_owned(),
            nps_registration: "4000123".to_owned(),
            nps_branch_office: "4000123001".to_owned(),
        },
    }
}

#[test]
fn settings_stored_before_the_registrations_still_read() {
    // provenance: derived. The record as the build before cp2 stored it (four fields; a Decimal
    // is written as a string under rust_decimal's `serde-str`).
    let old = r#"{"pf_rate":"12","pf_establishment":"MHSTA0045678000","esi_employer_code":"31000456780001001","pt_registration":"27987654321P"}"#;
    let read: Result<PayrollConfig, _> = serde_json::from_str(old);
    assert!(
        read.is_ok(),
        "a record without the registrations did not read: {read:?}"
    );
    let c = read.unwrap();
    assert_eq!(c.pf_rate, Rate(Decimal::from(12_u8)));
    assert_eq!(c.pf_establishment, "MHSTA0045678000");
    assert_eq!(c.registrations, PayrollRegistrations::default());
}

#[test]
fn the_registrations_are_stored_and_read_back() {
    let (_dir, mut api) = bare_file();
    let c = sample_like(12);
    ok(api.set_payroll_config(&c).unwrap());
    assert_eq!(api.payroll_masters().unwrap().config, Some(c));
}

#[test]
fn a_pf_rate_of_eleven_percent_is_refused_with_the_section() {
    let (_dir, mut api) = bare_file();
    match api.set_payroll_config(&sample_like(11)).unwrap() {
        Outcome::Unsupported(u) => {
            assert_eq!(u.what, "PF rate");
            assert_eq!(
                u.reason,
                "the Code on Social Security 2020 s.16(1)(a) sets 10%, or 12% for notified establishments"
            );
        }
        Outcome::Value(()) => panic!("11% was accepted"),
    }
    assert_eq!(api.payroll_masters().unwrap().config, None);
}
