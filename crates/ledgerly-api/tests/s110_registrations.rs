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

use ledgerly_api::{
    Api, ApiError, Command, GstFiling, RegistrationCancellation, parse_ewb_response,
};
use ledgerly_core::{
    Clock, Date, Decimal, GodownId, Gstin, LedgerId, Outcome, Paise, Period, Rate, VoucherId,
};
use ledgerly_model::{BaseVoucherKind, Godown, JournalSide, ReservedGroup, Voucher, VoucherMode};
use s23_fixture::{COMPANY, KA_BUYER, SALES, gstin_of, invoice, items, ok, party, vtype};
use time::macros::{date, datetime};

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

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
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
    // The second took effect on 1 November: it has no return for October, not a return of nil.
    let reason = refusal(api.gstr3b(&mh(), october()));
    assert!(reason.contains("effective from 2026-11-01"), "{reason}");
    let november = ok(api.gstr3b(&mh(), november()));
    assert_eq!(november.outward_taxable_value, Paise::ZERO);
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

// derived: composition is taken from 1 April (Rules 3(3) and 4(1)) and left on any day (Rule 6(2)),
// for one registration. The Karnataka sale of 5 October rests on Karnataka's type alone.
#[test]
fn a_type_change_of_one_gstin_is_not_stopped_by_the_others_vouchers() {
    let (_dir, mut api) = s23_fixture::company_file();
    ok(api.add_gst_registration(&mh(), date!(2026 - 04 - 01), true));
    post(&mut api, sale(1, Some(ka()), 1_000_000));
    ok(api.record_registration_change(&mh(), date!(2026 - 10 - 01), false));
    // Maharashtra is regular from 1 October, so its sale of 5 October is taxed; Karnataka's type
    // on that day is what it was.
    post(&mut api, sale(2, Some(mh()), 2_000_000));
    let w = ok(api.gstr3b(&mh(), october()));
    assert_eq!(w.outward_tax.integrated, Paise::new(360_000));
    // Taking the change back would leave that sale under composition.
    let reason = refusal(api.remove_registration_change(&mh(), date!(2026 - 10 - 01)));
    assert!(reason.contains("2026-10-05"), "{reason}");
}

// derived: s.37(1) puts the GSTR-1 on "every registered person", so a filed copy is of one GSTIN,
// with that GSTIN's supplies only: 20,000.00 of Maharashtra's and not Karnataka's 10,000.00.
#[test]
fn a_filed_copy_belongs_to_one_gstin() {
    let (_dir, mut api) = two();
    post(&mut api, sale(1, Some(ka()), 1_000_000));
    post(&mut api, sale(2, Some(mh()), 2_000_000));
    // The day of filing must not be in the future.
    api.set_clock(Clock::Fixed(datetime!(2026-11-10 12:00 UTC)));
    let filed = ok(api.record_gstr1_filed(&mh(), october(), date!(2026 - 11 - 10), None));
    assert_eq!(filed.gstin, mh());
    assert_eq!(api.gstr1_filed(&mh()).unwrap(), vec![filed]);
    assert_eq!(api.gstr1_filed(&ka()).unwrap(), Vec::new());
}

// derived: each regular registration has a GSTR-1 of its own for October (s.37(1)), due 11
// November. Two good sales leave nothing to correct in either; a sale that records no GSTIN stops
// both, so the count is refused and not shown as nil.
#[test]
fn the_home_reminder_reads_the_return_of_every_gstin() {
    let (_dir, mut api) = two();
    post(&mut api, sale(1, Some(ka()), 1_000_000));
    post(&mut api, sale(2, Some(mh()), 2_000_000));
    let today = date!(2026 - 11 - 05);
    let due = api.home_nudges(today).unwrap().gstr1.unwrap();
    assert_eq!(due.period, october());
    assert_eq!(due.needs_correction, Outcome::Value(0));

    let (_dir, mut api) = s23_fixture::company_file();
    post(&mut api, sale(1, None, 1_000_000));
    ok(api.add_gst_registration(&mh(), date!(2026 - 11 - 01), false));
    let due = api.home_nudges(today).unwrap().gstr1.unwrap();
    assert!(
        matches!(due.needs_correction, Outcome::Unsupported(_)),
        "{due:?}"
    );
}

// derived: s.16(6) gives more time to the registered person whose registration was cancelled and
// restored, and s.25(4) makes each registration a person. An invoice of 31 March 2026 is of the
// year 2025-26, so s.16(4) ends its credit on 30 November 2026: a purchase of 5 December is late,
// with no credit. Maharashtra's restoration changes that for a Maharashtra purchase only.
#[test]
fn a_restored_registration_gives_time_to_its_own_purchases_only() {
    let (_dir, mut api) = two();
    s23_fixture::classify_purchases(&mut api);
    let restored = RegistrationCancellation {
        ordered_on: date!(2026 - 11 - 15),
        effective_from: date!(2026 - 11 - 01),
        revoked_on: Some(date!(2026 - 12 - 01)),
    };
    ok(api.set_registration_cancellations(&mh(), &[restored]));
    let bill = |own: Gstin| {
        let mut v = Voucher {
            date: date!(2026 - 12 - 05),
            reference: Some("S-1".into()),
            reference_date: Some(date!(2026 - 03 - 31)),
            inventory_lines: items(1, 100_000, s23_fixture::PURCHASE).into(),
            ..invoice(
                BaseVoucherKind::Purchase,
                VoucherMode::ItemInvoice,
                s23_fixture::SUPPLIER,
                Some(29),
                Vec::new(),
            )
        };
        v.rare.gst_registration = Some(own);
        v
    };
    match ok(api.invoice_gst(&bill(ka()))).eligible_itc {
        Some(Outcome::Value(credit)) => assert_eq!(credit.eligible, Paise::ZERO),
        other => panic!("{other:?}"),
    }
    match ok(api.invoice_gst(&bill(mh()))).eligible_itc {
        Some(Outcome::Unsupported(u)) => assert!(u.reason.contains("s.16(6)"), "{u:?}"),
        other => panic!("{other:?}"),
    }
}

// derived: both GSTINs have an invoice 1 (Rule 46(b)), and only the first GSTIN's has an e-invoice
// here (Rule 46(a): one address is kept). So the IRP's row for invoice 1 is of the first's.
#[test]
fn a_document_number_of_both_gstins_is_the_one_that_has_an_e_invoice() {
    let (_dir, mut api) = two();
    let first = post(&mut api, sale(1, Some(ka()), 1_000_000));
    let other = post(&mut api, sale(2, Some(mh()), 2_000_000));
    assert_eq!(number(&api, first), number(&api, other));
    assert_eq!(ok(api.einvoice_voucher("INV", "1")), first);
    // A number only Maharashtra has is still found, and its document is refused in words.
    let third = post(&mut api, sale(3, Some(mh()), 100_000));
    assert_eq!(ok(api.einvoice_voucher("INV", "2")), third);
}

// derived: Rule 46(b) lets each GSTIN have an invoice 1, here to one buyer: Karnataka's of 1 Widget
// on 5 October and Maharashtra's of 3 on 20 October. A note of Karnataka on invoice 1 is about 1
// Widget of 5 October, not the later invoice.
#[test]
fn the_invoice_shown_beside_a_note_is_of_the_notes_gstin() {
    let (_dir, mut api) = two();
    post(&mut api, sale(1, Some(ka()), 1_000_000));
    let mut later = sale(2, Some(mh()), 2_000_000);
    later.inventory_lines = items(3, 2_000_000, SALES).into();
    later.date = date!(2026 - 10 - 20);
    post(&mut api, later);
    let shown = |own: Gstin| {
        let found =
            ok(api.invoiced_against_of(BaseVoucherKind::CreditNote, KA_BUYER, "1", Some(&own)));
        (found.date, found.lines[0].qty.0)
    };
    assert_eq!(shown(ka()), (SALE_DAY, Decimal::from(1)));
    assert_eq!(shown(mh()), (date!(2026 - 10 - 20), Decimal::from(3)));
}

/// A transfer of one Widget worth 100.00 from Main Location to the Pune store.
fn transfer(id: u64, on: Date) -> Voucher {
    const PUNE: GodownId = GodownId(2);
    let side = |side: JournalSide, godown: GodownId| {
        let mut line = items(1, 10_000, SALES).remove(0);
        line.ledger = None;
        line.refs.side = Some(side);
        line.godowns[0].godown = godown;
        line
    };
    Voucher {
        id: VoucherId(id),
        party: None,
        date: on,
        inventory_lines: vec![
            side(JournalSide::Source, s23_fixture::MAIN),
            side(JournalSide::Destination, PUNE),
        ]
        .into(),
        ..invoice(
            BaseVoucherKind::StockJournal,
            VoucherMode::AsVoucher,
            KA_BUYER,
            None,
            Vec::new(),
        )
    }
}

// derived: goods sent from one State to another are a supply between distinct persons (s.25(4),
// Schedule I para 2). The godowns hold no State, so October's return names the one transfer of
// October as not checked, for either GSTIN; the one of November is not in it. With one GSTIN there
// is no other person to supply.
#[test]
fn a_transfer_between_godowns_is_named_as_not_checked() {
    let (_dir, mut api) = s23_fixture::company_file();
    ok(api.execute(Command::CreateGodown(Godown {
        id: GodownId(2),
        name: "Pune Store".to_owned(),
        parent: None,
        tally: None,
        gst_place: None,
    })));
    s23_fixture::classify_purchases(&mut api);
    let mut bought = Voucher {
        id: VoucherId(1),
        date: date!(2026 - 09 - 01),
        inventory_lines: items(10, 100_000, s23_fixture::PURCHASE).into(),
        ..invoice(
            BaseVoucherKind::Purchase,
            VoucherMode::ItemInvoice,
            s23_fixture::SUPPLIER,
            Some(29),
            Vec::new(),
        )
    };
    bought.number = Some("P-1".into());
    post(&mut api, bought);
    for (id, on) in [(2, date!(2026 - 10 - 10)), (3, date!(2026 - 11 - 10))] {
        ok(api.execute(Command::PostVoucher(transfer(id, on))));
    }
    assert_eq!(ok(api.unchecked_stock_journals(october())), None);
    ok(api.add_gst_registration(&mh(), date!(2026 - 04 - 01), false));
    let said = ok(api.unchecked_stock_journals(october())).unwrap();
    assert!(said.contains("2026-10-10"), "{said}");
    assert!(said.contains("Main Location, Pune Store"), "{said}");
    assert!(said.contains("not checked"), "{said}");
    assert!(!said.contains("2026-11-10"), "{said}");
    let december = Period::new(date!(2026 - 12 - 01), date!(2026 - 12 - 31)).unwrap();
    assert_eq!(ok(api.unchecked_stock_journals(december)), None);
}

// derived: a sale of 10,000.00 entered while Karnataka was the only GSTIN, supplied in Karnataka,
// has CGST 900.00 and SGST 900.00 (IGST Act s.8). Under Maharashtra it would be inter-State (s.7),
// IGST 1,800.00 and no CGST, and Karnataka's tax fits it: recording it as Maharashtra's is refused
// by name, and nothing is recorded.
#[test]
fn a_sale_with_the_tax_of_one_gstin_is_not_recorded_under_another() {
    let (_dir, mut api) = s23_fixture::company_file();
    post(&mut api, sale(1, None, 1_000_000));
    ok(api.add_gst_registration(&mh(), date!(2026 - 04 - 01), false));
    let (from, to) = (date!(2026 - 04 - 01), date!(2026 - 10 - 31));
    let reason = refusal(api.record_registration_between(&mh(), from, to));
    for part in [
        "voucher 1 of",
        "CGST of Rs 900",
        "gives Rs 0",
        ka().as_str(),
    ] {
        assert!(reason.contains(part), "{part}: {reason}");
    }
    assert_eq!(ok(api.vouchers_without_registration(from, to)), 1);
    assert_eq!(ok(api.record_registration_between(&ka(), from, to)), 1);
    let none = Vec::<String>::new();
    assert_eq!(ok(api.vouchers_taxed_otherwise(&ka(), from, to)), none);
}

// derived: Maharashtra's GSTIN takes effect on 1 November 2026 and Karnataka's was in force on 5
// October, so a sale of 5 October was not made under Maharashtra's. A purchase is taxed by the
// supplier's State and the place of supply, so its tax alone would not show it.
#[test]
fn a_voucher_from_before_a_gstin_took_effect_is_not_recorded_under_it() {
    let (_dir, mut api) = s23_fixture::company_file();
    post(&mut api, sale(1, None, 1_000_000));
    ok(api.add_gst_registration(&mh(), date!(2026 - 11 - 01), false));
    let (from, to) = (date!(2026 - 04 - 01), date!(2026 - 10 - 31));
    let reason = refusal(api.record_registration_between(&mh(), from, to));
    assert!(reason.contains("takes effect on 2026-11-01"), "{reason}");
    assert!(reason.contains("voucher 1 of"), "{reason}");
    assert_eq!(ok(api.vouchers_without_registration(from, to)), 1);
}

// derived: the e-way bill of the sale was made for the company's one GSTIN of the day, Karnataka's,
// and the portal holds that as the supplier. The two GSTINs are of one State here, so the tax is
// the same under both and only the bill tells them apart.
#[test]
fn a_sale_with_an_eway_bill_stays_with_the_gstin_the_bill_names() {
    const ANSWER: &str = r#"{"ewayBillNo":191008688443,"ewayBillDate":"05/10/2026 03:18:00 PM","validUpto":"06/10/2026 11:59:00 PM","alert":""}"#;
    let (_dir, mut api) = s23_fixture::company_file();
    let id = post(&mut api, sale(1, None, 1_000_000));
    ok(api.record_ewb(id, &parse_ewb_response(ANSWER).unwrap()));
    let second = gstin_of("29ABCDE1234F2Z");
    ok(api.add_gst_registration(&second, date!(2026 - 04 - 01), false));
    let (from, to) = (date!(2026 - 04 - 01), date!(2026 - 10 - 31));
    let mut altered = ok(api.books()).vouchers.get(&id).unwrap().clone();
    altered.rare.gst_registration = Some(second.clone());
    for reason in [
        refusal(api.record_registration_between(&second, from, to)),
        refusal(api.execute(Command::AlterVoucher(altered))),
    ] {
        assert!(reason.contains("e-way bill 191008688443"), "{reason}");
        assert!(reason.contains(ka().as_str()), "{reason}");
    }
    assert_eq!(ok(api.record_registration_between(&ka(), from, to)), 1);
}

// derived: the sale holds CGST 900.00 and SGST 900.00, 18 per cent of 10,000.00. With the item
// since changed to 5 per cent, Karnataka's State gives CGST 250.00 and Maharashtra's IGST 500.00:
// the tax is neither's, so the sale is recorded as the user says and named with both amounts.
#[test]
fn a_sale_whose_tax_is_no_gstins_is_recorded_and_named() {
    let (_dir, mut api) = s23_fixture::company_file();
    post(&mut api, sale(1, None, 1_000_000));
    ok(api.add_gst_registration(&mh(), date!(2026 - 04 - 01), false));
    let mut item = s23_fixture::widget();
    item.gst_history[0].rate_percent = Some(Rate(Decimal::from(5)));
    ok(api.execute(Command::AlterStockItem(item)));
    let (from, to) = (date!(2026 - 04 - 01), date!(2026 - 10 - 31));
    assert_eq!(ok(api.record_registration_between(&ka(), from, to)), 1);
    let named = ok(api.vouchers_taxed_otherwise(&ka(), from, to));
    assert_eq!(named.len(), 1, "{named:?}");
    for part in ["voucher 1 of", "CGST of Rs 900.00", "Rs 250.00"] {
        assert!(named[0].contains(part), "{part}: {named:?}");
    }
    assert_eq!(
        ok(api.vouchers_taxed_otherwise(&ka(), to, to)),
        Vec::<String>::new()
    );
}

#[test]
fn a_change_to_composition_reads_the_filing_frequency_of_its_own_gstin() {
    // derived: the company filed quarterly while it had one GSTIN; that GSTIN now files monthly.
    // Its March 2027 return ends on 31 March, before composition begins on 1 April 2027, so
    // nothing filed turns to composition. Read as a quarter it would run to 31 May.
    let (_dir, mut api) = s23_fixture::company_file();
    ok(api.set_gst_filing(GstFiling::Quarterly));
    ok(api.add_gst_registration(&mh(), date!(2026 - 11 - 01), false));
    ok(api.set_gst_filing_of(&ka(), GstFiling::Monthly));
    let march = Period::new(date!(2027 - 03 - 01), date!(2027 - 03 - 31)).unwrap();
    ok(api.mark_gstr3b_filed(&ka(), march, date!(2027 - 04 - 20)));
    ok(api.record_registration_change(&ka(), date!(2027 - 04 - 01), true));
}

// derived: the October GSTR-1 of the one GSTIN holds the sale of 5 October (s.37(1)), so it is
// that GSTIN's. A second GSTIN of the same State gives the same tax, and its return would report
// the sale again.
#[test]
fn a_sale_filed_by_one_gstin_is_not_recorded_under_another() {
    let (_dir, mut api) = s23_fixture::company_file();
    post(&mut api, sale(1, None, 1_000_000));
    api.set_clock(Clock::Fixed(datetime!(2026-11-10 12:00 UTC)));
    ok(api.record_gstr1_filed(&ka(), october(), date!(2026 - 11 - 10), None));
    let second = gstin_of("29ABCDE1234F2Z");
    ok(api.add_gst_registration(&second, date!(2026 - 04 - 01), false));
    let (from, to) = (date!(2026 - 04 - 01), date!(2026 - 10 - 31));
    let reason = refusal(api.record_registration_between(&second, from, to));
    assert!(reason.contains("filed in GSTR-1 of"), "{reason}");
    assert!(reason.contains(ka().as_str()), "{reason}");
    assert_eq!(ok(api.record_registration_between(&ka(), from, to)), 1);
}

// derived: a GSTIN added by mistake that nothing names is no registered person's (s.25(4)), so it
// can go: the company holds one again, and the old sale, which records none, is that one's: 900.00
// CGST on 10,000.00 as before. The frequency last chosen for the GSTIN left is still in force.
#[test]
fn a_gstin_added_by_mistake_is_removed_and_the_first_is_as_before() {
    let (_dir, mut api) = s23_fixture::company_file();
    post(&mut api, sale(1, None, 1_000_000));
    ok(api.set_gst_filing(GstFiling::Monthly));
    let alone = ok(api.gstr1(&ka(), october()));
    ok(api.add_gst_registration(&mh(), date!(2026 - 04 - 01), false));
    ok(api.set_gst_filing_of(&ka(), GstFiling::Quarterly));
    ok(api.set_gst_filing_of(&mh(), GstFiling::Monthly));
    ok(api.remove_gst_registration(&mh()));
    assert_eq!(ok(api.books()).company.registrations.len(), 1);
    assert_eq!(ok(api.gstr1(&ka(), october())), alone);
    let filing = |api: &Api| api.gst_filing_of(&ka()).unwrap();
    assert_eq!(filing(&api), Some(GstFiling::Quarterly));
    ok(api.set_gst_filing_of(&ka(), GstFiling::Monthly));
    assert_eq!(filing(&api), Some(GstFiling::Monthly));
}

// derived: what names a GSTIN would be left with no registration behind it, so each stops the
// removal in words; the first GSTIN is the one whose State and address the company has.
#[test]
fn a_gstin_that_something_names_is_not_removed() {
    let refused = |name_it: &dyn Fn(&mut Api), gstin: &Gstin, why: &str| {
        let (_dir, mut api) = two();
        name_it(&mut api);
        let reason = refusal(api.remove_gst_registration(gstin));
        assert!(reason.contains(why), "{why}: {reason}");
        assert_eq!(ok(api.books()).company.registrations.len(), 2);
    };
    refused(&|_| {}, &ka(), "the company's first GSTIN");
    let other = gstin_of("33ABCDE1234F1Z");
    refused(&|_| {}, &other, "not a registration of the company");
    let sold = |api: &mut Api| {
        post(api, sale(1, Some(mh()), 1_000_000));
    };
    refused(&sold, &mh(), "records it");
    let filed = |api: &mut Api| {
        ok(api.mark_gstr3b_filed(&mh(), october(), date!(2026 - 11 - 20)));
    };
    refused(&filed, &mh(), "GSTR-3B from 2026-10-01 is marked filed");
    let turned = |api: &mut Api| {
        ok(api.record_registration_change(&mh(), date!(2027 - 04 - 01), true));
    };
    refused(&turned, &mh(), "registration type is recorded");
    let cancelled = |api: &mut Api| {
        let history = [RegistrationCancellation {
            ordered_on: date!(2026 - 11 - 15),
            effective_from: date!(2026 - 11 - 01),
            revoked_on: None,
        }];
        ok(api.set_registration_cancellations(&mh(), &history));
    };
    refused(&cancelled, &mh(), "a cancellation is recorded");
    // The other GSTIN's return does not stop it, nor a cancellation taken back.
    let (_dir, mut api) = two();
    cancelled(&mut api);
    ok(api.set_registration_cancellations(&mh(), &[]));
    ok(api.mark_gstr3b_filed(&ka(), october(), date!(2026 - 11 - 20)));
    ok(api.remove_gst_registration(&mh()));
}
