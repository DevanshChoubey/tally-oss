//! Round s110: a customer who registers in the middle of a month is in Table 7 before and in
//! Table 4 after, and the earlier sales do not move when the change is recorded.
//!
//! Provenance: `derived`. An invoice and a note carry the recipient's GSTIN "if registered" (CGST
//! Rules 46(d) and 53(1)(f), <https://cbic-gst.gov.in/pdf/CGST-Rules-2017-Part-A-Rules.pdf>, read
//! 2026-12-21), which is a matter of the document's own date. Table 4 holds supplies to registered
//! persons and Table 7 those to consumers; an intra-State sale is never in Table 5. The customer
//! registers from 15 October 2026. Each sale is one Widget at 18 per cent, CGST 9 and SGST 9.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, ApiError, Command, Gstr1Return};
use ledgerly_core::{Date, Paise, Period, VoucherId};
use ledgerly_model::party_registration::PartyRegistration;
use ledgerly_model::{BaseVoucherKind, Ledger, RegistrationType, ReservedGroup};
use s23_fixture::{
    COMPANY, KA_BUYER, KA_BUYER_GSTIN, company_file, gstin_of, note_of, ok, party, save_note, state,
};
use time::macros::date;

fn october(api: &mut Api) -> Gstr1Return {
    let period = Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap();
    ok(api.gstr1(&gstin_of(COMPANY), period))
}

/// The Karnataka buyer, unregistered until 15 October 2026.
fn registers_mid_month() -> Ledger {
    let mut l = party(
        KA_BUYER,
        "Ka Buyer",
        ReservedGroup::SundryDebtors,
        KA_BUYER_GSTIN,
        29,
    );
    let p = l.party.as_mut().unwrap();
    p.registration = RegistrationType::Unregistered;
    p.gstin = None;
    p.registration_changes = vec![PartyRegistration {
        from: date!(2026 - 10 - 15),
        registration: RegistrationType::Regular,
        gstin: Some(gstin_of(KA_BUYER_GSTIN)),
        uin: None,
        state: Some(state(29)),
        address: None,
    }];
    l
}

fn sell(api: &mut Api, id: u64, number: &str, on: Date, paise: i64) {
    let mut sale = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 1, paise);
    sale.id = VoucherId(id);
    sale.date = on;
    let _ = save_note(api, number, sale);
}

// 14 October, 1,000.00: Table 7. 15 October, 2,000.00: Table 4, under the GSTIN.
#[test]
fn a_sale_goes_by_the_registration_of_its_own_day() {
    let (_dir, mut api) = company_file();
    ok(api.execute(Command::AlterLedger(registers_mid_month())));
    sell(&mut api, 1, "INV/0001", date!(2026 - 10 - 14), 100_000);
    sell(&mut api, 2, "INV/0002", date!(2026 - 10 - 15), 200_000);
    let ret = october(&mut api);
    assert!(ret.is_complete());
    assert_eq!(ret.gstr1.b2cs.len(), 1);
    assert_eq!(ret.gstr1.b2cs[0].line.taxable, Paise::new(100_000));
    assert_eq!(ret.gstr1.b2b.len(), 1);
    assert_eq!(ret.gstr1.b2b[0].ctin, gstin_of(KA_BUYER_GSTIN));
    assert_eq!(ret.gstr1.b2b[0].invoices.len(), 1);
}

// The sale of 14 October entered first, the change recorded after it: Table 7 is as it was.
#[test]
fn recording_the_change_does_not_move_the_earlier_sale() {
    let (_dir, mut api) = company_file();
    let dated = registers_mid_month();
    let mut before = dated.clone();
    before.party.as_mut().unwrap().registration_changes = Vec::new();
    ok(api.execute(Command::AlterLedger(before)));
    sell(&mut api, 1, "INV/0001", date!(2026 - 10 - 14), 100_000);
    let first = october(&mut api);
    ok(api.execute(Command::AlterLedger(dated)));
    let second = october(&mut api);
    assert_eq!(first.gstr1.b2cs, second.gstr1.b2cs);
    assert_eq!(second.gstr1.b2cs.len(), 1);
    assert_eq!(second.gstr1.b2b, Vec::new());
}

// A credit note of 20 October on the sale of 14 October carries the GSTIN, since the customer is
// registered when it is issued (Rule 53(1)(f)): Table 9B for registered persons, not Table 7.
#[test]
fn a_note_goes_by_the_registration_of_its_own_day() {
    let (_dir, mut api) = company_file();
    ok(api.execute(Command::AlterLedger(registers_mid_month())));
    sell(&mut api, 1, "INV/0001", date!(2026 - 10 - 14), 200_000);
    let mut note = note_of(BaseVoucherKind::CreditNote, KA_BUYER, Some(29), 1, 100_000);
    note.id = VoucherId(2);
    note.date = date!(2026 - 10 - 20);
    note.reference = Some("INV/0001".into());
    note.reference_date = Some(date!(2026 - 10 - 14));
    let _ = save_note(&mut api, "CN/0001", note);
    let ret = october(&mut api);
    assert_eq!(ret.gstr1.cdnr.len(), 1);
    assert_eq!(ret.gstr1.cdnr[0].ctin, gstin_of(KA_BUYER_GSTIN));
    assert_eq!(ret.gstr1.b2cs.len(), 1);
    assert_eq!(ret.gstr1.b2cs[0].line.taxable, Paise::new(200_000));
}

// Changes that cannot be kept are a typed error, and the ledger stays as it was.
#[test]
fn a_registration_with_no_gstin_is_not_saved() {
    let (_dir, mut api) = company_file();
    let mut l = registers_mid_month();
    l.party.as_mut().unwrap().registration_changes[0].gstin = None;
    assert!(matches!(
        api.execute(Command::AlterLedger(l)),
        Err(ApiError::Engine(_))
    ));
}
