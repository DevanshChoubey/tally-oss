//! S23: the CMP-08 working over a real company file, and the composition category it needs.
//!
//! Provenance: `derived` by hand in each test from:
//! * CGST Rules rule 7 and Maharashtra GST Rules rule 7 (Table substituted w.e.f. 1 April 2020):
//!   half per cent of the turnover in the State for a manufacturer, for each of central and State
//!   tax (taxinformation.cbic.gov.in and mahagst.gov.in, read 2026-11-28).
//! * CGST Act s.170: rounded off to the nearest rupee, fifty paise or more up.
//! * Rule 62(1)(i): CMP-08 "till the 18th day of the month succeeding such quarter".
//! * FORM GST CMP-02 Table 5 (as amended by Notification 05/2026-CT): the category is the
//!   taxpayer's declaration, so the books cannot supply it.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Cmp08Amounts, Command, CompositionCategory};
use ledgerly_core::{
    Clock, CompanyId, Date, Decimal, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Period, Rate,
    SignedAmount, StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_gst::registration_type::invoice_across_change;
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, GstClassification, GstRegistration,
    Ledger, LedgerLine, NegativeStockPolicy, PartyDetails, RegistrationType, ReservedGroup,
    Taxability, Voucher, VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

/// A fictional Maharashtra GSTIN with a valid check character.
const GSTIN: &str = "27ABCDE1234F1Z0";
const CUSTOMER: LedgerId = LedgerId(10);
const SALES: LedgerId = LedgerId(20);
const QUARTER: Date = date!(2026 - 07 - 01);

fn state() -> StateCode {
    StateCode::new(27).unwrap()
}

fn gstin() -> Gstin {
    Gstin::parse(GSTIN).unwrap()
}

fn group_id(group: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
        .unwrap()
        .id
}

fn vtype(base: BaseVoucherKind) -> VoucherTypeId {
    default_voucher_types()
        .into_iter()
        .find(|t| t.base == base)
        .unwrap()
        .id
}

fn ledger(id: LedgerId, name: &str, group: ReservedGroup) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group_id(group)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn company(composition: bool) -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Composition Works".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: state(),
        pan: None,
        registrations: vec![GstRegistration {
            gstin: gstin(),
            state: state(),
            effective_from: date!(2026 - 04 - 01),
            composition,
            type_changes: Vec::new(),
            address: None,
        }],
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Proprietorship,
        features: Features {
            gst: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

/// A bill of supply of drip laterals (HSN 3917) to a walk-in customer, with no tax line.
fn sale(id: u64, on: Date, paise: i64) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::Sales),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: Some(CUSTOMER),
        place_of_supply: Some(state()),
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(CUSTOMER, SignedAmount::dr(Paise::new(paise))),
            line(SALES, SignedAmount::cr(Paise::new(paise))),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

fn company_file(composition: bool) -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = Api::create(&path, &company(composition), clock).unwrap();
    let mut customer = ledger(CUSTOMER, "Walk-in", ReservedGroup::SundryDebtors);
    customer.party = Some(PartyDetails {
        registration: RegistrationType::Unregistered,
        gstin: None,
        pan: None,
        state: Some(state()),
        address: Address::default(),
        price_level: None,
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    let mut sales = ledger(SALES, "Sales", ReservedGroup::SalesAccounts);
    sales.gst = Some(GstClassification {
        hsn: Some(Hsn::parse("3917").unwrap()),
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(18))),
        nature: None,
        reverse_charge: false,
    });
    for l in [customer, sales] {
        assert!(matches!(
            api.execute(Command::CreateLedger(l)),
            Ok(Outcome::Value(_))
        ));
    }
    (dir, api)
}

fn post(api: &mut Api, v: Voucher) {
    let r = api.execute(Command::PostVoucher(v));
    assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
}

#[test]
fn with_no_category_recorded_the_working_is_unsupported() {
    // provenance: derived — the category is the CMP-02 declaration; the books cannot supply it.
    let (_dir, mut api) = company_file(true);
    post(&mut api, sale(1, date!(2026 - 08 - 10), 10_015_000));
    assert_eq!(api.composition_category().unwrap(), Outcome::Value(None));
    match api.cmp08(&gstin(), QUARTER).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("category"), "{u:?}"),
        Outcome::Value(w) => panic!("expected unsupported, got {w:?}"),
    }
}

#[test]
fn a_manufacturer_in_maharashtra_pays_half_a_per_cent_each_rounded_to_the_rupee() {
    // provenance: derived — 0.5% of 1,00,150.00 = 500.75, rounded by s.170 to 501.00 for each
    // of central and State tax; due 18 October 2026 (Rule 62(1)(i)).
    let (_dir, mut api) = company_file(true);
    post(&mut api, sale(1, date!(2026 - 08 - 10), 10_015_000));
    api.set_composition_category(CompositionCategory::Manufacturer)
        .unwrap();
    assert_eq!(
        api.composition_category().unwrap(),
        Outcome::Value(Some(CompositionCategory::Manufacturer))
    );
    let Outcome::Value(w) = api.cmp08(&gstin(), QUARTER).unwrap() else {
        panic!("working unsupported")
    };
    assert_eq!(
        w.tax_payable,
        Outcome::Value(Cmp08Amounts {
            value: Paise::new(10_015_000),
            integrated: Paise::ZERO,
            central: Paise::new(50_100),
            state_ut: Paise::new(50_100),
            cess: Paise::ZERO,
        })
    );
    assert_eq!(w.due, Outcome::Value(date!(2026 - 10 - 18)));
}

#[test]
fn the_category_survives_reopening_the_file() {
    // provenance: derived — the setting is an event in the company file.
    let (dir, mut api) = company_file(true);
    api.set_composition_category(CompositionCategory::OtherSupplier)
        .unwrap();
    drop(api);
    let api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    assert_eq!(
        api.composition_category().unwrap(),
        Outcome::Value(Some(CompositionCategory::OtherSupplier))
    );
}

#[test]
fn a_regular_registration_has_no_cmp08() {
    // provenance: derived — CMP-08 is furnished by a person paying tax under s.10.
    let (_dir, mut api) = company_file(false);
    api.set_composition_category(CompositionCategory::Manufacturer)
        .unwrap();
    match api.cmp08(&gstin(), QUARTER).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("composition"), "{u:?}"),
        Outcome::Value(w) => panic!("expected unsupported, got {w:?}"),
    }
}

// ---------------------------------------------------------------------------------------------
// Round s110: a change of type from a day

fn refused(o: Outcome<()>) -> String {
    match o {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(()) => panic!("expected unsupported"),
    }
}

#[test]
fn a_withdrawal_is_recorded_kept_in_the_file_and_removed() {
    // provenance: derived — CGST Rule 62(5): CMP-08 for the days before the withdrawal. Only the
    // sale of 10 August is before it: 0.5% of 1,00,150.00 = 500.75, rounded to 501.00 (s.170).
    let (dir, mut api) = company_file(true);
    let on = date!(2026 - 08 - 16);
    post(&mut api, sale(1, date!(2026 - 08 - 10), 10_015_000));
    api.set_composition_category(CompositionCategory::Manufacturer)
        .unwrap();
    assert_eq!(
        api.record_registration_change(&gstin(), on, false).unwrap(),
        Outcome::Value(())
    );
    drop(api);
    let mut api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    post(&mut api, sale(2, date!(2026 - 08 - 20), 5_000_000));
    let Outcome::Value(w) = api.cmp08(&gstin(), QUARTER).unwrap() else {
        panic!("working unsupported")
    };
    assert_eq!(w.covers.to(), date!(2026 - 08 - 15));
    let Outcome::Value(payable) = &w.tax_payable else {
        panic!("{:?}", w.tax_payable)
    };
    assert_eq!(payable.central, Paise::new(50_100));
    // The sale of 20 August rests on the change, so it stays.
    let why = refused(api.remove_registration_change(&gstin(), on).unwrap());
    assert!(why.contains("2026-08-20"), "{why}");
}

#[test]
fn a_change_the_rules_or_the_books_do_not_allow_is_refused() {
    // provenance: derived — Rules 3(3) and 4(1): composition from the beginning of a financial
    // year only; Rule 6: regular from any day.
    let (_dir, mut api) = company_file(false);
    let g = gstin();
    let why = refused(
        api.record_registration_change(&g, date!(2026 - 10 - 01), true)
            .unwrap(),
    );
    assert!(why.contains("1 April"), "{why}");
    let why = refused(
        api.record_registration_change(&g, date!(2026 - 10 - 01), false)
            .unwrap(),
    );
    assert!(why.contains("already regular"), "{why}");
    let why = refused(
        api.record_registration_change(&g, date!(2026 - 04 - 01), true)
            .unwrap(),
    );
    assert!(why.contains("books begin"), "{why}");
    let next_year = date!(2027 - 04 - 01);
    assert_eq!(
        api.record_registration_change(&g, next_year, true).unwrap(),
        Outcome::Value(())
    );
    // The company's details do not carry a change of type.
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books")
    };
    let mut company = books.company;
    company.registrations[0].type_changes.clear();
    let why = refused(api.alter_company(&company).unwrap());
    assert!(why.contains("on its own"), "{why}");
    assert_eq!(
        api.remove_registration_change(&g, next_year).unwrap(),
        Outcome::Value(())
    );
}

#[test]
fn a_change_is_refused_while_a_sale_after_it_was_entered_under_the_old_type() {
    // provenance: derived — the sale was entered with no tax (s.10(4)); after the change it needs
    // a tax invoice (Rule 6(2)).
    let (_dir, mut api) = company_file(true);
    post(&mut api, sale(1, date!(2026 - 08 - 20), 5_000_000));
    let why = refused(
        api.record_registration_change(&gstin(), date!(2026 - 08 - 16), false)
            .unwrap(),
    );
    assert!(why.contains("2026-08-20"), "{why}");
}

#[test]
fn a_filed_regular_return_is_not_turned_to_composition_even_a_nil_one() {
    // provenance: derived — CGST Act s.39(1): the monthly return is of a registered person "other
    // than" one paying tax under s.10. Nothing was sold or bought, so each return is a nil one.
    // March 2027 ends before the change of 1 April 2027; April 2027 does not.
    let (_dir, mut api) = company_file(false);
    let (g, next_year) = (gstin(), date!(2027 - 04 - 01));
    let month = |from, to| Period::new(from, to).unwrap();
    let march = month(date!(2027 - 03 - 01), date!(2027 - 03 - 31));
    let april = month(next_year, date!(2027 - 04 - 30));
    let filed = |api: &mut Api, period, on| {
        assert_eq!(
            api.mark_gstr3b_filed(&gstin(), period, on).unwrap(),
            Outcome::Value(())
        );
    };
    filed(&mut api, march, date!(2027 - 04 - 20));
    assert_eq!(
        api.record_registration_change(&g, next_year, true).unwrap(),
        Outcome::Value(())
    );
    assert_eq!(
        api.remove_registration_change(&g, next_year).unwrap(),
        Outcome::Value(())
    );
    filed(&mut api, april, date!(2027 - 05 - 20));
    let why = refused(api.record_registration_change(&g, next_year, true).unwrap());
    assert!(why.contains("GSTR-3B of 2027-04-01"), "{why}");
    // Nor by the company's details, for all periods.
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books")
    };
    let mut company = books.company;
    company.registrations[0].composition = true;
    let why = refused(api.alter_company(&company).unwrap());
    assert!(why.contains("GSTR-3B of 2027-03-01"), "{why}");
}

#[test]
fn a_withdrawal_stays_once_a_return_after_it_is_filed() {
    // provenance: derived — regular from 16 August 2026, and September's GSTR-3B filed nil. Without
    // the withdrawal September would be under composition, which files none.
    let (_dir, mut api) = company_file(true);
    let on = date!(2026 - 08 - 16);
    assert_eq!(
        api.record_registration_change(&gstin(), on, false).unwrap(),
        Outcome::Value(())
    );
    let september = Period::new(date!(2026 - 09 - 01), date!(2026 - 09 - 30)).unwrap();
    assert_eq!(
        api.mark_gstr3b_filed(&gstin(), september, date!(2026 - 10 - 20))
            .unwrap(),
        Outcome::Value(())
    );
    let why = refused(api.remove_registration_change(&gstin(), on).unwrap());
    assert!(why.contains("GSTR-3B of 2026-09-01"), "{why}");
}

#[test]
fn an_invoice_across_a_change_of_type_is_not_printed_as_a_tax_invoice() {
    // provenance: derived — Rule 6(2): a tax invoice "for every taxable supply made thereafter", so
    // a supply of 10 August billed on 20 August, regular from the 16th, is no tax invoice. The other
    // way round, s.31(3)(c) and s.31(1) do not settle the document.
    let (_dir, mut api) = company_file(true);
    let (g, on) = (gstin(), date!(2026 - 08 - 16));
    assert_eq!(
        api.record_registration_change(&g, on, false).unwrap(),
        Outcome::Value(())
    );
    let mut late = sale(1, date!(2026 - 08 - 20), 5_000_000);
    late.rare.supply_date = Some(date!(2026 - 08 - 10));
    post(&mut api, late);
    let Outcome::Unsupported(u) = api.print_voucher_document(VoucherId(1)).unwrap() else {
        panic!("printed")
    };
    assert!(u.reason.contains("rule 6(2)"), "{}", u.reason);

    assert_eq!(
        api.record_registration_change(&g, date!(2027 - 04 - 01), true)
            .unwrap(),
        Outcome::Value(())
    );
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books")
    };
    let mut v = sale(2, date!(2027 - 04 - 05), 5_000_000);
    assert_eq!(invoice_across_change(&books, &v), None);
    v.rare.supply_date = Some(date!(2027 - 03 - 30));
    let why = invoice_across_change(&books, &v).unwrap();
    assert!(why.contains("s.31(3)(c)"), "{why}");
}

// ---------------------------------------------------------------------------------------------
// Round s111: two GSTINs on one PAN

const KARNATAKA: &str = "29ABCDE1234F1ZW";

/// A bill of supply of `own`, supplied in its own State.
fn sale_of(own: &Gstin, id: u64, paise: i64) -> Voucher {
    let mut v = sale(id, date!(2026 - 08 - 10), paise);
    v.place_of_supply = own.state();
    v.rare.gst_registration = Some(own.clone());
    v
}

#[test]
fn each_composition_gstin_has_its_own_statement_and_category() {
    // provenance: derived. CGST Act s.25(4) and s.10(1): the tax is on the turnover in the State of
    // each registration. Maharashtra: 0.5% of 1,00,000.00 = 500.00. Karnataka: 0.5% of 2,00,000.00
    // = 1,000.00 of central tax.
    let (_dir, mut api) = company_file(true);
    let ka = Gstin::parse(KARNATAKA).unwrap();
    assert!(matches!(
        api.add_gst_registration(&ka, date!(2026 - 04 - 01), true),
        Ok(Outcome::Value(()))
    ));
    post(&mut api, sale_of(&gstin(), 1, 10_000_000));
    post(&mut api, sale_of(&ka, 2, 20_000_000));
    api.set_composition_category(CompositionCategory::Manufacturer)
        .unwrap();
    // Karnataka is asked for its own category.
    assert_eq!(
        api.composition_category_of(&ka).unwrap(),
        Outcome::Value(None)
    );
    let Outcome::Unsupported(u) = api.cmp08(&ka, QUARTER).unwrap() else {
        panic!("a category is needed")
    };
    assert!(u.reason.contains("category"), "{u:?}");
    // One of s.10(2A) beside one of s.10(1) is refused (provisos to s.10(2) and s.10(2A)).
    let _ = api
        .set_composition_category_of(&ka, CompositionCategory::Section10_2A)
        .unwrap();
    let Outcome::Unsupported(u) = api.cmp08(&ka, QUARTER).unwrap() else {
        panic!("two sub-sections")
    };
    assert!(u.reason.contains("different sub-sections"), "{u:?}");
    let _ = api
        .set_composition_category_of(&ka, CompositionCategory::Manufacturer)
        .unwrap();
    for (own, value, central) in [(gstin(), 10_000_000, 50_000), (ka, 20_000_000, 100_000)] {
        let Outcome::Value(w) = api.cmp08(&own, QUARTER).unwrap() else {
            panic!("{own}: no working")
        };
        let Outcome::Value(row) = &w.outward else {
            panic!("{own}: {:?}", w.outward)
        };
        assert_eq!(row.value, Paise::new(value), "{own}");
        assert_eq!(row.central, Outcome::Value(Paise::new(central)), "{own}");
    }
}

#[test]
fn a_composition_gstin_beside_a_regular_one_on_the_pan_is_refused() {
    // provenance: derived. CGST Act s.10(2), proviso: not "unless all such registered persons opt".
    let (_dir, mut api) = company_file(true);
    let ka = Gstin::parse(KARNATAKA).unwrap();
    assert!(matches!(
        api.add_gst_registration(&ka, date!(2026 - 04 - 01), false),
        Ok(Outcome::Value(()))
    ));
    api.set_composition_category(CompositionCategory::Manufacturer)
        .unwrap();
    let Outcome::Unsupported(u) = api.cmp08(&gstin(), QUARTER).unwrap() else {
        panic!("a mix was worked out")
    };
    assert!(u.reason.contains("s.10(2)"), "{u:?}");
    assert!(u.reason.contains(KARNATAKA), "{u:?}");
}

/// The answer of Maharashtra's CMP-08 of the quarter with a regular Karnataka GSTIN on the PAN whose
/// cancellation takes effect on `effective_from`, revoked on `revoked_on`.
fn beside_a_cancelled_one(
    effective_from: ledgerly_core::Date,
    revoked_on: Option<ledgerly_core::Date>,
) -> Outcome<ledgerly_gst::composition::Cmp08Working> {
    let (_dir, mut api) = company_file(true);
    let ka = Gstin::parse(KARNATAKA).unwrap();
    assert!(matches!(
        api.add_gst_registration(&ka, date!(2026 - 04 - 01), false),
        Ok(Outcome::Value(()))
    ));
    api.set_composition_category(CompositionCategory::Manufacturer)
        .unwrap();
    let cancelled = ledgerly_api::RegistrationCancellation {
        ordered_on: effective_from,
        effective_from,
        revoked_on,
    };
    assert_eq!(
        api.set_registration_cancellations(&ka, &[cancelled])
            .unwrap(),
        Outcome::Value(())
    );
    api.cmp08(&gstin(), QUARTER).unwrap()
}

#[test]
fn a_regular_gstin_cancelled_before_the_quarter_does_not_stop_the_statement() {
    // provenance: derived. CGST Act s.10(2), proviso, speaks of "registered persons" on the same
    // PAN; one whose registration is cancelled from 1 July 2026 (s.29) is none in the quarter July
    // to September 2026. Cancelled from 15 July it still was one from 1 to 14 July. A cancellation
    // revoked (s.30) leaves the person registered throughout.
    assert!(matches!(
        beside_a_cancelled_one(date!(2026 - 07 - 01), None),
        Outcome::Value(_)
    ));
    for (from, revoked) in [
        (date!(2026 - 07 - 15), None),
        (date!(2026 - 07 - 01), Some(date!(2026 - 10 - 10))),
    ] {
        match beside_a_cancelled_one(from, revoked) {
            Outcome::Unsupported(u) => assert!(u.reason.contains("s.10(2)"), "{u:?}"),
            Outcome::Value(_) => panic!("{from}: the regular GSTIN was in force"),
        }
    }
}

#[test]
fn a_gstin_that_starts_the_day_after_the_quarter_does_not_stop_the_statement() {
    // provenance: derived. CGST Act s.10(2A), proviso: all persons registered on the PAN opt under
    // one sub-section. Karnataka's registration takes effect on 1 April 2027 under s.10(2A), so in
    // the quarter January to March 2027, 90 days ending on 31 March, Maharashtra under s.10(1) has
    // no other on its PAN. In April to June 2027 it has.
    let (_dir, mut api) = company_file(true);
    let ka = Gstin::parse(KARNATAKA).unwrap();
    assert!(matches!(
        api.add_gst_registration(&ka, date!(2027 - 04 - 01), true),
        Ok(Outcome::Value(()))
    ));
    api.set_composition_category(CompositionCategory::Manufacturer)
        .unwrap();
    let _ = api
        .set_composition_category_of(&ka, CompositionCategory::Section10_2A)
        .unwrap();
    let january = api.cmp08(&gstin(), date!(2027 - 01 - 01)).unwrap();
    assert!(matches!(january, Outcome::Value(_)), "{january:?}");
    let Outcome::Unsupported(u) = api.cmp08(&gstin(), date!(2027 - 04 - 01)).unwrap() else {
        panic!("two sub-sections in one quarter")
    };
    assert!(u.reason.contains("different sub-sections"), "{u:?}");
}
