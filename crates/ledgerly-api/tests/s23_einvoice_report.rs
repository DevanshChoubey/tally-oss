//! S23: the e-invoice status report and the "e-invoicing applicable from" setting.
//!
//! provenance: derived. The sections are the accounting product's e-Invoice report, in its
//! order (<https://help.tallysolutions.com/how-to-view-e-invoice-report/>, read 2026-11-27):
//! "Missing/Invalid Information", "Pending for Exchange with e-Invoice System", "Voucher
//! Information Mismatch with QR Code", "IRN Generated", "IRN Cancelled". A supply to an
//! unregistered buyer is outside e-invoicing (Notification 13/2020-Central Tax as amended), so it
//! is not listed. Invoices dated before the applicable-from date are not listed.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Command, EInvoiceSection};
use ledgerly_core::{LedgerId, Outcome};
use ledgerly_model::{Address, BaseVoucherKind, PartyDetails, RegistrationType, ReservedGroup};
use s23_fixture::{KA_BUYER, MH_BUYER, company_file, note_of, ok, party, plain, save_note};
use time::macros::{date, datetime};

const IRN: &str = "11f8ef701fe294d4a14aad0b12457e62775d0fdc41a0acf05b74fbb2ddc47acb";

#[test]
fn the_report_needs_the_applicable_from_date() {
    let (_dir, api) = company_file();
    match api.einvoice_report(date!(2026 - 10 - 01), date!(2026 - 10 - 31)) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("applicable from"), "{u:?}"),
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

#[test]
fn the_applicable_from_date_is_kept_as_a_setting() {
    let (_dir, mut api) = company_file();
    assert_eq!(api.einvoice_applicable_from().unwrap(), None);
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 04 - 01))));
    assert_eq!(
        api.einvoice_applicable_from().unwrap(),
        Some(date!(2026 - 04 - 01))
    );
}

#[test]
fn each_invoice_is_listed_under_its_section() {
    let (_dir, mut api) = company_file();
    // A registered buyer with one address line: the schema needs Addr1 and Loc.
    let mut short = party(
        LedgerId(13),
        "Short Address",
        ReservedGroup::SundryDebtors,
        "29QRSTU1234V1Z",
        29,
    );
    if let Some(p) = short.party.as_mut() {
        p.address.lines = vec!["Only line".to_owned()];
    }
    ok(api.execute(Command::CreateLedger(short)));
    // An unregistered buyer: not an e-invoice.
    let walk_in = ledgerly_model::Ledger {
        party: Some(PartyDetails {
            registration: RegistrationType::Consumer,
            gstin: None,
            pan: None,
            state: Some(s23_fixture::state(29)),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..plain(LedgerId(14), "Walk In", ReservedGroup::SundryDebtors)
    };
    ok(api.execute(Command::CreateLedger(walk_in)));
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 10 - 01))));

    let mut early = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 1, 100_000);
    early.date = date!(2026 - 09 - 30);
    early.id = ledgerly_core::VoucherId(1);
    save_note(&mut api, "SI/0000", early);
    let next = |n: u64, party, pos| {
        let mut v = note_of(BaseVoucherKind::Sales, party, Some(pos), 10, 1_000_000);
        v.id = ledgerly_core::VoucherId(n);
        v
    };
    let generated = next(2, KA_BUYER, 29);
    let pending = next(3, MH_BUYER, 27);
    let missing = next(4, LedgerId(13), 29);
    let b2c = next(5, LedgerId(14), 29);
    let generated = save_note(&mut api, "SI/0001", generated);
    save_note(&mut api, "SI/0002", pending);
    save_note(&mut api, "SI/0003", missing);
    save_note(&mut api, "SI/0004", b2c);
    ok(api.record_irn_manual(
        generated,
        IRN,
        112_610_000_002_315,
        datetime!(2026-10-05 15:18:00 +05:30),
    ));

    let report = ok(api.einvoice_report(date!(2026 - 09 - 01), date!(2026 - 10 - 31)));
    let listed: Vec<(&str, EInvoiceSection)> = report
        .rows
        .iter()
        .map(|r| (r.number.as_str(), r.section))
        .collect();
    assert_eq!(
        listed,
        vec![
            ("SI/0003", EInvoiceSection::MissingInformation),
            ("SI/0002", EInvoiceSection::Pending),
            ("SI/0001", EInvoiceSection::IrnGenerated),
        ]
    );
    assert!(
        report.rows[0].detail.contains("address"),
        "{:?}",
        report.rows[0]
    );
    assert_eq!(report.rows[2].detail, IRN);
    assert_eq!(
        EInvoiceSection::Mismatch.label(),
        "Voucher Information Mismatch with QR Code"
    );
}
