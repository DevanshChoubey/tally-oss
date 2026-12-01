//! S27: a ledger's TDS or TCS role altered from its role form, as the product's ledger master
//! alters it (help.tallysolutions.com/create-tds-masters/, read 2026-11-30: a party ledger is
//! "Is TDS Deductable" with its Deductee type; an expense ledger "Is TDS Applicable" with its
//! Nature of payment; a duty ledger has the type of duty TDS and its Nature of payment, or Any).
//!
//! Altering the role keeps what the form does not show: a deductee's lower-deduction
//! certificates, and a buyer's declaration and lower-collection certificates. Nothing here is a
//! figure; the expected roles are the ones the form chose, with the kept parts unchanged.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::masters::{
    GoodsCertificate, NatureCertificate, ReceiptCollection, TcsLedgerRole, TcsRoleChoice,
    TdsLedgerRole, TdsRoleChoice,
};
use ledgerly_api::tds::rules::{DeducteeType, LowerCertificate, PayeeAge, TcsNature, TdsNature};
use ledgerly_core::{Decimal, Outcome, Rate};
use s25_tds_fixture::*;
use time::macros::date;

fn certificate() -> LowerCertificate {
    LowerCertificate {
        number: "LDC0042".to_owned(),
        rate: Rate(Decimal::ONE),
        from: date!(2025 - 04 - 01),
        to: date!(2026 - 03 - 31),
    }
}

#[test]
fn a_new_deductee_type_keeps_the_certificates() {
    let (_dir, mut api) = tds_file();
    let with_cert = TdsLedgerRole::Deductee {
        deductee: DeducteeType::Firm,
        certificates: vec![NatureCertificate {
            nature: TdsNature::Contractor,
            certificate: certificate(),
        }],
        age: PayeeAge::NotRecorded,
        non_filer_years: std::collections::BTreeMap::new(),
        non_resident: ledgerly_api::tds::rules::NonResidentAnswers::default(),
    };
    api.set_tds_ledger_role(BUILDER, Some(&with_cert)).unwrap();
    assert_eq!(
        api.alter_tds_ledger_role(BUILDER, TdsRoleChoice::Deductee(DeducteeType::Company))
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.tds_ledger_roles().unwrap().get(&BUILDER),
        Some(&TdsLedgerRole::Deductee {
            deductee: DeducteeType::Company,
            certificates: vec![NatureCertificate {
                nature: TdsNature::Contractor,
                certificate: certificate(),
            }],
            age: PayeeAge::NotRecorded,
            non_filer_years: std::collections::BTreeMap::new(),
            non_resident: ledgerly_api::tds::rules::NonResidentAnswers::default(),
        })
    );
}

#[test]
fn a_new_buyer_type_keeps_the_declaration_and_the_certificates() {
    let (_dir, mut api) = tds_file();
    let buyer = TcsLedgerRole::Buyer {
        buyer: DeducteeType::Company,
        manufacturing_declaration: true,
        certificates: vec![GoodsCertificate {
            nature: TcsNature::Scrap,
            certificate: certificate(),
        }],
        sale_of_goods: ReceiptCollection::NotApplicable,
        non_filer_years: std::collections::BTreeMap::new(),
    };
    api.set_tcs_ledger_role(SCRAP_BUYER, Some(&buyer)).unwrap();
    assert_eq!(
        api.alter_tcs_ledger_role(SCRAP_BUYER, TcsRoleChoice::Buyer(DeducteeType::Firm))
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.tcs_ledger_roles().unwrap().get(&SCRAP_BUYER),
        Some(&TcsLedgerRole::Buyer {
            buyer: DeducteeType::Firm,
            manufacturing_declaration: true,
            certificates: vec![GoodsCertificate {
                nature: TcsNature::Scrap,
                certificate: certificate(),
            }],
            sale_of_goods: ReceiptCollection::NotApplicable,
            non_filer_years: std::collections::BTreeMap::new(),
        })
    );
}

#[test]
fn a_new_deductee_starts_with_no_certificates_and_not_applicable_clears() {
    let (_dir, mut api) = tds_file();
    // The bank had no role.
    assert_eq!(
        api.alter_tds_ledger_role(BANK, TdsRoleChoice::Deductee(DeducteeType::IndividualHuf))
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.tds_ledger_roles().unwrap().get(&BANK),
        Some(&TdsLedgerRole::Deductee {
            deductee: DeducteeType::IndividualHuf,
            certificates: Vec::new(),
            age: PayeeAge::NotRecorded,
            non_filer_years: std::collections::BTreeMap::new(),
            non_resident: ledgerly_api::tds::rules::NonResidentAnswers::default(),
        })
    );
    assert_eq!(
        api.alter_tds_ledger_role(PROFESSIONAL, TdsRoleChoice::Expense(TdsNature::Commission))
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.tds_ledger_roles().unwrap().get(&PROFESSIONAL),
        Some(&TdsLedgerRole::Expense {
            nature: TdsNature::Commission
        })
    );
    assert_eq!(
        api.alter_tds_ledger_role(BANK, TdsRoleChoice::NotApplicable)
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(api.tds_ledger_roles().unwrap().get(&BANK), None);
}

#[test]
fn a_duty_role_on_a_ledger_without_tds_duty_is_refused() {
    let (_dir, mut api) = tds_file();
    assert!(
        api.alter_tds_ledger_role(CONTRACT, TdsRoleChoice::Duty(None))
            .unwrap()
            .is_unsupported()
    );
    assert_eq!(
        api.tds_ledger_roles().unwrap().get(&CONTRACT),
        Some(&TdsLedgerRole::Expense {
            nature: TdsNature::Contractor
        })
    );
    assert_eq!(
        api.alter_tcs_ledger_role(TCS_ANY, TcsRoleChoice::Duty(Some(TcsNature::Scrap)))
            .unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.tcs_ledger_roles().unwrap().get(&TCS_ANY),
        Some(&TcsLedgerRole::Duty {
            nature: Some(TcsNature::Scrap)
        })
    );
}
