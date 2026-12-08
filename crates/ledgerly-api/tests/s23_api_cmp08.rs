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

use std::collections::BTreeMap;

use ledgerly_api::{Api, Cmp08Amounts, Command, CompositionCategory};
use ledgerly_core::{
    Clock, CompanyId, Date, Decimal, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Rate,
    SignedAmount, StateCode, VoucherId, VoucherTypeId,
};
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
        ineligible_itc: None,
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        bank: None,
    }
}

/// A bill of supply of drip laterals (HSN 3917) to a walk-in customer, with no tax line.
fn sale(id: u64, on: Date, paise: i64) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::Sales),
        number: None,
        series: None,
        date: on,
        supply_date: None,
        payment_date: None,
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
        ],
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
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
