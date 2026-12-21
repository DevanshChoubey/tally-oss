//! Round s110: a company with a second GSTIN, through the API: adding it, recording which GSTIN
//! the vouchers so far belong to, and entering, numbering, filing and printing for each.
//!
//! Provenance: `derived`, by hand, beside each case. CGST Act s.25(4) (each registration is a
//! distinct person) and Schedule I para 2
//! (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>); CGST Rules 46(a) and 46(b)
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>), read 2026-12-21.
//! Tax at 18 per cent: CGST 9 and SGST 9 within a State, IGST 18 between States.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::fmt::Debug;

use ledgerly_api::{Api, ApiError, Command, GstFiling};
use ledgerly_core::{Date, Gstin, LedgerId, Outcome, Paise, Period, VoucherId};
use ledgerly_model::{BaseVoucherKind, ReservedGroup, Voucher, VoucherMode};
use s23_fixture::{COMPANY, KA_BUYER, SALES, gstin_of, invoice, items, ok, party, vtype};
use time::macros::date;

/// The company's Maharashtra GSTIN, first 14 characters.
const MAHARASHTRA: &str = "27ABCDE1234F1Z";
const SALE_DAY: Date = date!(2026 - 10 - 05);

fn ka() -> Gstin {
    gstin_of(COMPANY)
}

fn mh() -> Gstin {
    gstin_of(MAHARASHTRA)
}

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

/// A sale of `paise` to the Karnataka buyer, delivered in Karnataka, under `own`.
fn sale(id: u64, own: Option<Gstin>, paise: i64) -> Voucher {
    let mut v = Voucher {
        id: VoucherId(id),
        inventory_lines: items(1, paise, SALES).into(),
        ..invoice(
            BaseVoucherKind::Sales,
            VoucherMode::ItemInvoice,
            KA_BUYER,
            Some(29),
            Vec::new(),
        )
    };
    v.rare.gst_registration = own;
    v
}

/// Posts `v` with its GST block, numbered by the program.
fn post(api: &mut Api, mut v: Voucher) -> VoucherId {
    let built = ok(api.invoice_gst(&v));
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    let id = v.id;
    ok(api.execute(Command::PostVoucher(v)));
    id
}

/// The company with Maharashtra added from 1 Apr 2026.
fn two() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = s23_fixture::company_file();
    ok(api.add_gst_registration(&mh(), date!(2026 - 04 - 01), false));
    (dir, api)
}

fn refusal<T: Debug>(out: Result<Outcome<T>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        Err(e) => e.to_string(),
        Ok(Outcome::Value(v)) => panic!("expected a refusal, got {v:?}"),
    }
}

fn number(api: &Api, id: VoucherId) -> String {
    let books = ok(api.books());
    let v = books.vouchers.get(&id).unwrap();
    v.number.as_deref().unwrap().to_owned()
}

#[test]
fn vouchers_from_before_the_second_gstin_are_named_until_their_gstin_is_recorded() {
    let (_dir, mut api) = s23_fixture::company_file();
    post(&mut api, sale(1, None, 1_000_000));
    let alone = ok(api.gstr3b(&ka(), october()));
    // 10,000.00 at 9% + 9% = 900.00 each.
    assert_eq!(alone.outward_tax.central, Paise::new(90_000));

    ok(api.add_gst_registration(&mh(), date!(2026 - 11 - 01), false));
    for own in [ka(), mh()] {
        let reason = refusal(api.gstr3b(&own, october()));
        assert!(reason.contains("voucher 1 of"), "{reason}");
        let reason = refusal(api.gstr1(&own, october()));
        assert!(reason.contains("voucher 1 of"), "{reason}");
    }

    let (from, to) = (date!(2026 - 04 - 01), date!(2026 - 10 - 31));
    // The day range is the user's: the sale of 5 Oct is not in one that ends on 4 Oct.
    let before = date!(2026 - 10 - 04);
    assert_eq!(ok(api.vouchers_without_registration(from, before)), 0);
    assert_eq!(ok(api.record_registration_between(&ka(), from, before)), 0);
    assert_eq!(ok(api.vouchers_without_registration(from, to)), 1);
    assert_eq!(ok(api.record_registration_between(&ka(), from, to)), 1);
    assert_eq!(ok(api.vouchers_without_registration(from, to)), 0);
    assert_eq!(ok(api.record_registration_between(&mh(), from, to)), 0);

    // The figures of the first GSTIN are what they were before there was a second.
    assert_eq!(ok(api.gstr3b(&ka(), october())), alone);
    let other = ok(api.gstr3b(&mh(), october()));
    assert_eq!(other.outward_taxable_value, Paise::ZERO);
}

#[test]
fn a_voucher_in_the_locked_period_stops_the_whole_recording() {
    let (_dir, mut api) = s23_fixture::company_file();
    post(&mut api, sale(1, None, 1_000_000));
    let mut later = sale(2, None, 500_000);
    later.date = date!(2026 - 10 - 20);
    post(&mut api, later);
    ok(api.add_gst_registration(&mh(), date!(2026 - 11 - 01), false));
    ok(api.execute(Command::LockPeriod(date!(2026 - 10 - 10))));
    let (from, to) = (date!(2026 - 04 - 01), date!(2026 - 10 - 31));
    refusal(api.record_registration_between(&ka(), from, to));
    assert_eq!(ok(api.vouchers_without_registration(from, to)), 2);
}

#[test]
fn a_gstin_is_added_once_and_stays_while_a_voucher_records_it() {
    let (_dir, mut api) = two();
    let reason = refusal(api.add_gst_registration(&mh(), date!(2026 - 04 - 01), false));
    assert!(reason.contains(mh().as_str()), "{reason}");

    let without_mh = |api: &Api| {
        let mut company = ok(api.books()).company.clone();
        company.registrations.truncate(1);
        company
    };
    post(&mut api, sale(1, Some(mh()), 1_000_000));
    let company = without_mh(&api);
    let reason = refusal(api.alter_company(&company));
    assert!(reason.contains(mh().as_str()), "{reason}");
    assert!(reason.contains("records it"), "{reason}");
}

#[test]
fn a_gstin_no_voucher_records_can_be_taken_off() {
    let (_dir, mut api) = two();
    let mut company = ok(api.books()).company.clone();
    company.registrations.truncate(1);
    ok(api.alter_company(&company));
    assert_eq!(ok(api.books()).company.registrations.len(), 1);
}

#[test]
fn each_gstin_has_its_own_tax_and_its_own_invoice_numbers() {
    // Rule 46(b): the serial number is unique for a financial year of one registered person, so
    // both registrations have an invoice 1.
    let (_dir, mut api) = two();
    let first = post(&mut api, sale(1, Some(ka()), 1_000_000));
    let second = post(&mut api, sale(2, Some(mh()), 2_000_000));
    assert_eq!(number(&api, first), "1");
    assert_eq!(number(&api, second), "1");
    let third = post(&mut api, sale(3, Some(mh()), 100_000));
    assert_eq!(number(&api, third), "2");
    let sales = vtype(BaseVoucherKind::Sales);
    for (own, next) in [(ka(), "2"), (mh(), "3")] {
        let shown = ok(api.next_voucher_number_of(sales, SALE_DAY, Some(&own)));
        assert_eq!(shown.as_deref(), Some(next));
    }

    // Karnataka to Karnataka: 10,000.00 at 9% + 9%. Maharashtra to Karnataka: 20,000.00 +
    // 1,000.00 = 21,000.00 at 18% = 3,780.00 IGST.
    let w = ok(api.gstr3b(&ka(), october()));
    assert_eq!(w.outward_tax.central, Paise::new(90_000));
    assert_eq!(w.outward_tax.state_ut, Paise::new(90_000));
    assert_eq!(w.outward_tax.integrated, Paise::ZERO);
    let w = ok(api.gstr3b(&mh(), october()));
    assert_eq!(w.outward_tax.central, Paise::ZERO);
    assert_eq!(w.outward_tax.integrated, Paise::new(378_000));
}

#[test]
fn a_sale_with_no_gstin_chosen_has_no_tax_worked_out() {
    let (_dir, api) = two();
    let reason = refusal(api.invoice_gst(&sale(1, None, 1_000_000)));
    assert!(reason.contains("several GSTINs"), "{reason}");
}

#[test]
fn a_gstin_not_yet_in_force_is_refused_at_entry() {
    let (_dir, mut api) = s23_fixture::company_file();
    ok(api.add_gst_registration(&mh(), date!(2026 - 11 - 01), false));
    let reason = refusal(api.execute(Command::PostVoucher(sale(1, Some(mh()), 1_000_000))));
    assert!(reason.contains("takes effect on 2026-11-01"), "{reason}");
}

#[test]
fn a_sale_to_the_companys_own_other_gstin_is_refused_at_entry() {
    let (_dir, mut api) = two();
    let branch = LedgerId(60);
    ok(api.execute(Command::CreateLedger(party(
        branch,
        "Mumbai Branch",
        ReservedGroup::SundryDebtors,
        MAHARASHTRA,
        27,
    ))));
    let mut v = sale(1, Some(ka()), 1_000_000);
    v.party = Some(branch);
    v.place_of_supply = Some(s23_fixture::state(27));
    let reason = refusal(api.execute(Command::PostVoucher(v)));
    assert!(reason.contains("Schedule I para 2"), "{reason}");
}

#[test]
fn each_gstin_has_its_own_filing_frequency() {
    let (_dir, mut api) = s23_fixture::company_file();
    ok(api.set_gst_filing(GstFiling::Quarterly));
    assert_eq!(
        api.gst_filing_of(&ka()).unwrap(),
        Some(GstFiling::Quarterly)
    );
    // With a second GSTIN the one choice is not taken for either.
    ok(api.add_gst_registration(&mh(), date!(2026 - 04 - 01), false));
    assert_eq!(api.gst_filing_of(&ka()).unwrap(), None);
    assert_eq!(api.gst_filing_of(&mh()).unwrap(), None);
    ok(api.set_gst_filing_of(&mh(), GstFiling::Monthly));
    assert_eq!(api.gst_filing_of(&ka()).unwrap(), None);
    assert_eq!(api.gst_filing_of(&mh()).unwrap(), Some(GstFiling::Monthly));
}

#[test]
fn documents_are_issued_for_the_gstin_whose_address_is_kept_and_refused_for_the_other() {
    // Rule 46(a): an invoice shows the supplier's name, address and GSTIN. The company's record
    // holds one address, that of its first GSTIN.
    let (_dir, mut api) = two();
    let first = post(&mut api, sale(1, Some(ka()), 1_000_000));
    let second = post(&mut api, sale(2, Some(mh()), 1_000_000));
    let json: serde_json::Value = serde_json::from_str(&ok(api.einvoice_json(first))).unwrap();
    assert_eq!(json["SellerDtls"]["Gstin"], ka().as_str());
    ok(api.print_voucher(first));
    for reason in [
        refusal(api.einvoice_json(second)),
        refusal(api.print_voucher(second)),
    ] {
        assert!(reason.contains(mh().as_str()), "{reason}");
        assert!(reason.contains("address"), "{reason}");
    }
}
