//! Round s110: a contractor's transporter's declaration, and the statement's rows with no tax.
//!
//! Provenance: `derived`. 1961 s.194C(6) (2025 s.393(4) Table Sl. 8), as ICAI's chapter 13 gives
//! it (resource.cdn.icai.org/94601bos-aps5939-ch13.pdf, read 2026-12-21): no deduction from a
//! contractor in the business of plying, hiring or leasing goods carriages who owns ten or fewer
//! at any time during the year and furnishes a declaration to that effect with its PAN. Without
//! it a firm's contracts are taxed at 2% (one sum above 30,000). The file: Form 26Q v7.8, general
//! note 11 and Annexure 6 (T, A), with the fields named in `ledgerly-tds/tests/statement_file.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{
    DeductorDetails, NatureCertificate, StatementContact, TdsLedgerRole,
};
use ledgerly_api::tds::rules::{DeductionStatus, LowerCertificate, TdsNature};
use ledgerly_api::tds::statement::StatementOptions;
use ledgerly_api::tds::voucher::stored_tds_working;
use ledgerly_core::{Clock, Decimal, Outcome, Pan, Rate, SignedAmount, StateCode};
use ledgerly_model::{Address, Company};
use s25_tds_fixture::*;
use time::macros::{date, datetime};

fn full_company() -> Company {
    let mut c = company();
    c.pan = Some(Pan::parse("AABCF1234E").unwrap());
    c.address = Address {
        lines: vec!["Plot 4, MIDC Bhosari".to_owned()],
        pincode: Some("411026".to_owned()),
        state: Some(StateCode::new(27).unwrap()),
        country: String::new(),
    };
    c
}

fn full_details() -> DeductorDetails {
    DeductorDetails {
        statement: Box::new(StatementContact {
            branch: "Pune works".to_owned(),
            email: "accounts@fictional.example".to_owned(),
            phone_country: "91".to_owned(),
            phone: "2027120000".to_owned(),
            responsible_pan: "ABCPK1234D".to_owned(),
            responsible_address: vec!["7 Lake View".to_owned()],
            responsible_state: Some(StateCode::new(27).unwrap()),
            responsible_pin: "411001".to_owned(),
            responsible_email: "asha@fictional.example".to_owned(),
            responsible_country: String::new(),
            responsible_phone_country: "91".to_owned(),
            responsible_mobile: "9800000001".to_owned(),
        }),
        ..deductor()
    }
}

fn file() -> (tempfile::TempDir, Api) {
    tds_file_with(&full_company(), &full_details())
}

/// The records of the Q2 2025-26 file, as fields.
fn records(api: &mut Api) -> Vec<Vec<String>> {
    api.set_clock(Clock::Fixed(datetime!(2025-10-10 10:00 UTC)));
    let options = StatementOptions {
        sequence: 1,
        ..StatementOptions::default()
    };
    match api.statement_file(TaxKind::Tds, 2025, 2, &options).unwrap() {
        Outcome::Value(f) => f
            .text
            .lines()
            .map(|l| l.split('^').map(str::to_owned).collect())
            .collect(),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn a_declared_transporter_is_paid_whole_in_the_year_declared_only() {
    // derived: 50,000 is above 30,000: 2% = 1,000 without the declaration. With it for 2025-26,
    // nothing. On 1-4-2026 no declaration is held for 2026-27: 1,000 again (2025 Act).
    let (_dir, mut api) = file();
    let bill = |id, on| journal(id, on, CONTRACT, BUILDER, 50_000);
    let taxed = applied(&api, bill(1, date!(2025 - 08 - 01)));
    assert_eq!(
        amount_on(&taxed, TDS_CONTRACT),
        Some(SignedAmount::cr(rs(1_000)))
    );
    assert_eq!(
        api.set_tds_transporter(BUILDER, 2025, true).unwrap(),
        Outcome::Value(())
    );
    let paid = applied(&api, bill(1, date!(2025 - 08 - 01)));
    assert_eq!(amount_on(&paid, TDS_CONTRACT), None);
    assert_eq!(
        amount_on(&paid, BUILDER),
        Some(SignedAmount::cr(rs(50_000)))
    );
    let w = stored_tds_working(&paid).unwrap().unwrap();
    assert_eq!(w.status, DeductionStatus::Transporter);
    let next_year = applied(&api, bill(2, date!(2026 - 04 - 01)));
    assert_eq!(
        amount_on(&next_year, TDS_CONTRACT),
        Some(SignedAmount::cr(rs(1_000)))
    );
    // Only its contracts: professional fees of 60,000 are still taxed at 10%.
    let fees = journal(3, date!(2025 - 08 - 02), PROFESSIONAL, BUILDER, 60_000);
    assert_eq!(
        amount_on(&applied(&api, fees), TDS_ANY),
        Some(SignedAmount::cr(rs(6_000)))
    );
    // Taken back, the bills of the year are taxed again.
    assert_eq!(
        api.set_tds_transporter(BUILDER, 2025, false).unwrap(),
        Outcome::Value(())
    );
    let again = applied(&api, bill(1, date!(2025 - 08 - 01)));
    assert_eq!(again, taxed);
}

#[test]
fn a_declaration_needs_the_pan() {
    // derived: "furnishes a declaration to that effect along with his PAN".
    let (_dir, mut api) = file();
    match api
        .set_tds_transporter(CONSULTANT_NO_PAN, 2025, true)
        .unwrap()
    {
        Outcome::Unsupported(u) => assert!(u.reason.contains("PAN"), "{}", u.reason),
        Outcome::Value(()) => panic!("recorded without a PAN"),
    }
    assert!(api.tds_transporters().unwrap().is_empty());
}

#[test]
fn the_statement_gives_the_sums_with_no_tax_under_a_nil_challan() {
    // derived: 50,000 to the transporter on 1 August and 60,000 of fees under a certificate at
    // nil on 2 August, no tax deposited in the quarter. FH, BH, one nil challan (CD 6 "Y", dated
    // 30-9-2025, 0.00) and two rows: T for section 94C, 50,000.00; A with the number for section
    // 4JB (s.194J(1)(a), professional fees), 60,000.00; each with tax 0.00 at 0.0000.
    let (_dir, mut api) = file();
    let Some(TdsLedgerRole::Deductee {
        deductee,
        age,
        non_filer_years,
        non_resident,
        ..
    }) = api.tds_ledger_roles().unwrap().remove(&BUILDER)
    else {
        panic!("not a deductee")
    };
    let role = TdsLedgerRole::Deductee {
        deductee,
        certificates: vec![NatureCertificate {
            nature: TdsNature::ProfessionalFees,
            certificate: LowerCertificate {
                number: "1234AB567C".to_owned(),
                rate: Rate(Decimal::ZERO),
                from: date!(2025 - 04 - 01),
                to: date!(2026 - 03 - 31),
            },
        }],
        age,
        non_filer_years,
        non_resident,
    };
    assert_eq!(
        api.set_tds_ledger_role(BUILDER, Some(&role)).unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.set_tds_transporter(BUILDER, 2025, true).unwrap(),
        Outcome::Value(())
    );
    for v in [
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 50_000),
        journal(2, date!(2025 - 08 - 02), PROFESSIONAL, BUILDER, 60_000),
    ] {
        let v = applied(&api, v);
        post(&mut api, v);
    }
    let r = records(&mut api);
    let at = |record: usize, field: usize| r[record][field - 1].as_str();
    assert_eq!(r.len(), 5);
    assert_eq!(
        (at(2, 2), at(2, 5), at(2, 6), at(2, 18), at(2, 27)),
        ("CD", "2", "Y", "30092025", "0.00")
    );
    for (row, amount, remark, section, certificate) in [
        (3, "50000.00", "T", "94C", ""),
        (4, "60000.00", "A", "4JB", "1234AB567C"),
    ] {
        assert_eq!(
            (at(row, 10), at(row, 17), at(row, 22), at(row, 24)),
            ("AAAFS1234K", "0.00", amount, "")
        );
        assert_eq!(
            (at(row, 26), at(row, 30), at(row, 33), at(row, 34)),
            ("0.0000", remark, section, certificate)
        );
    }
}
