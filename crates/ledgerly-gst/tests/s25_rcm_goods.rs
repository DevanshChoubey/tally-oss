//! S25 tests: reverse charge on goods, the classes of CGST Act s.9(3) and IGST Act s.5(3) notified
//! in Notification No. 4/2017-Central Tax (Rate) and 4/2017-Integrated Tax (Rate), as amended up to
//! 04/2026, in `packs/rcm.toml`.
//!
//! Provenance: every expected answer is `derived` from the notification text cited in the header of
//! `packs/rcm.toml` (read on 2026-11-29): 4/2017-CT(R) sl.1 (0801 cashew nuts, not shelled or
//! peeled, from an agriculturist), sl.2 (1404 90 10 bidi wrapper leaves), sl.3A (essential oils by
//! tariff item; 3301 25 90 added by 14/2022-CT(R) from 1.1.2023), sl.8 (chapters 72 to 81 metal
//! scrap from an unregistered person, 06/2024-CT(R) from 10.10.2024) and sl.2A, 3B, 3C and 9 (1518
//! used cooking oil, 3915 plastic scrap, 4004 tyre scrap, 8549 e-waste, 04/2026-CT(R) from
//! 1.11.2026). The notifications say who pays, not the rate: the rate is the one set on each test
//! ledger (5% or 18%), taken through `packs/rates-slabs.toml` (`slab.five` 2.5% + 2.5% or 5% IGST,
//! `slab.eighteen` 9% + 9% or 18% IGST). Tax per head is rounded once per voucher to the paisa. The
//! hand working is next to each figure.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{
    CompanyId, Date, Decimal, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Rate, SignedAmount,
    StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_gst::compute::TaxHeads;
use ledgerly_gst::pack::{RulePack, load_pack};
use ledgerly_gst::rcm::{NoRcmReason, RcmLiability, RcmPayable, reverse_charge_for_company};
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, GstClassification, GstRegistration,
    Ledger, LedgerLine, Masters, NegativeStockPolicy, NumberingConfig, NumberingMethod,
    PartyDetails, RegistrationType, RestartPeriod, TaxDetails, TaxLedgerKind, Taxability, Voucher,
    VoucherMode, VoucherStatus, VoucherType,
};
use time::macros::date;

const SLABS: &str = include_str!("../packs/rates-slabs.toml");
const RULES: &str = include_str!("../packs/gstr-rules.toml");
const RCM: &str = include_str!("../packs/rcm.toml");

const KARNATAKA: u8 = 29;
const MAHARASHTRA: u8 = 27;

const CASHEW: LedgerId = LedgerId(20);
const BIDI_LEAVES: LedgerId = LedgerId(21);
const BIDI_HEADING: LedgerId = LedgerId(22);
const MINT_OIL_OTHER: LedgerId = LedgerId(23);
const METAL: LedgerId = LedgerId(24);
const PLASTIC_SCRAP: LedgerId = LedgerId(25);
const E_WASTE: LedgerId = LedgerId(26);
const PLASTIC_PIPE: LedgerId = LedgerId(27);
const TYRE_SCRAP: LedgerId = LedgerId(28);
const COOKING_OIL: LedgerId = LedgerId(29);
const UNREG_MH: LedgerId = LedgerId(32);
const UNREG: LedgerId = LedgerId(30);
const REG: LedgerId = LedgerId(31);
const CGST_IN: LedgerId = LedgerId(40);
const SGST_IN: LedgerId = LedgerId(41);

fn pack() -> RulePack {
    load_pack(SLABS)
        .unwrap()
        .merge(&load_pack(RULES).unwrap())
        .unwrap()
        .merge(&load_pack(RCM).unwrap())
        .unwrap()
}

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn company(kind: EntityKind) -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Co".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: state(KARNATAKA),
        pan: None,
        registrations: vec![GstRegistration {
            // Fictional GSTIN from ledgerly-core's test vectors.
            gstin: Gstin::parse("29ABCDE1234F1ZW").unwrap(),
            state: state(KARNATAKA),
            effective_from: date!(2017 - 07 - 01),
            composition: false,
            type_changes: Vec::new(),
            address: None,
        }],
        fy_start: date!(2025 - 04 - 01),
        books_begin: date!(2022 - 04 - 01),
        entity_kind: kind,
        features: Features {
            gst: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Warn,
        keyboard_preset: None,
    }
}

fn ledger(id: LedgerId) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: format!("Ledger {}", id.0),
        aliases: vec![],
        group: Some(GroupId(1)),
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

fn service(id: LedgerId, sac: &str, percent: i64) -> Ledger {
    let mut l = ledger(id);
    l.gst = Some(GstClassification {
        hsn: Some(Hsn::parse(sac).unwrap()),
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::new(percent, 0))),
        nature: None,
        reverse_charge: false,
    });
    l
}

fn masters() -> Masters {
    let mut m = Masters::default();
    m.voucher_types.insert(
        VoucherTypeId(1),
        VoucherType {
            id: VoucherTypeId(1),
            name: "Purchase".to_owned(),
            base: BaseVoucherKind::Purchase,
            abbreviation: "Pur".to_owned(),
            numbering: NumberingConfig {
                method: NumberingMethod::Automatic,
                prevent_renumbering: true,
                prefix: String::new(),
                suffix: String::new(),
                width: 0,
                restart: RestartPeriod::Yearly,
                series: vec![],
                start: 1,
                prefill_zero: true,
            },
            active: true,
            tally: None,
            print_after_save: false,
            renumber: ledgerly_model::Renumbering::Retain,
        },
    );
    for l in [
        service(CASHEW, "08013100", 5),
        service(BIDI_LEAVES, "14049010", 18),
        service(BIDI_HEADING, "1404", 18),
        service(MINT_OIL_OTHER, "33012590", 18),
        service(METAL, "72044900", 18),
        service(PLASTIC_SCRAP, "39151000", 18),
        service(E_WASTE, "85491100", 18),
        service(PLASTIC_PIPE, "3917", 18),
        service(TYRE_SCRAP, "40040000", 18),
        service(COOKING_OIL, "1518", 18),
    ] {
        m.ledgers.insert(l.id, l);
    }
    for (id, registration, home) in [
        (UNREG, RegistrationType::Unregistered, KARNATAKA),
        (REG, RegistrationType::Regular, KARNATAKA),
        (UNREG_MH, RegistrationType::Unregistered, MAHARASHTRA),
    ] {
        let mut l = ledger(id);
        l.party = Some(PartyDetails {
            registration,
            gstin: None,
            pan: None,
            state: Some(state(home)),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        });
        m.ledgers.insert(id, l);
    }
    for (id, kind) in [
        (CGST_IN, TaxLedgerKind::Cgst),
        (SGST_IN, TaxLedgerKind::Sgst),
    ] {
        let mut l = ledger(id);
        l.tax = Some(TaxDetails {
            kind,
            rate_percent: None,
        });
        m.ledgers.insert(id, l);
    }
    m
}

fn line(ledger: LedgerId, paise: i64) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount: SignedAmount::dr(Paise::new(paise)),
        bills: vec![].into(),
        cost: vec![].into(),
    }
}

fn purchase(on: Date, party: LedgerId, lines: Vec<LedgerLine>, marked: bool) -> Voucher {
    Voucher {
        id: VoucherId(1),
        type_id: VoucherTypeId(1),
        number: Some("1".to_owned().into()),
        rare: ledgerly_model::RareFields {
            supply_date: Some(on),
            ..ledgerly_model::RareFields::EMPTY
        }
        .into(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: Some(party),
        place_of_supply: Some(state(KARNATAKA)),
        reverse_charge: marked,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: lines.into(),
        inventory_lines: vec![].into(),
        gst: None,
        tally: None,
    }
}

fn run(v: &Voucher, kind: EntityKind) -> Outcome<RcmLiability> {
    let on = v.rare.supply_date.unwrap();
    let rules = match pack().for_time_of_supply(on) {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Outcome::Unsupported(u),
    };
    reverse_charge_for_company(v, &masters(), &rules, &company(kind)).unwrap()
}

fn payable(v: &Voucher, kind: EntityKind) -> RcmPayable {
    match run(v, kind) {
        Outcome::Value(RcmLiability::Payable(p)) => p,
        other @ (Outcome::Value(RcmLiability::NotApplicable(_)) | Outcome::Unsupported(_)) => {
            panic!("expected Payable, got {other:?}")
        }
    }
}

fn not_applicable(v: &Voucher, kind: EntityKind) -> NoRcmReason {
    match run(v, kind) {
        Outcome::Value(RcmLiability::NotApplicable(r)) => r,
        other @ (Outcome::Value(RcmLiability::Payable(_)) | Outcome::Unsupported(_)) => {
            panic!("expected NotApplicable, got {other:?}")
        }
    }
}

fn unsupported(v: &Voucher, kind: EntityKind) -> String {
    match run(v, kind) {
        Outcome::Unsupported(u) => format!("{}: {}", u.what, u.reason),
        Outcome::Value(l) => panic!("expected Unsupported, got {l:?}"),
    }
}

fn rupees(r: i64) -> Paise {
    Paise::new(r * 100)
}

const OCT_2024_BEFORE: Date = date!(2024 - 10 - 09);
const OCT_2024_FROM: Date = date!(2024 - 10 - 10);
// Rate slabs before 22.9.2025 are not verified in `packs/rates-slabs.toml`, so worked tax uses dates
// from then on; the earlier dates test only whether a class is notified.
const JAN_2026: Date = date!(2026 - 01 - 15);
const OCT_2026: Date = date!(2026 - 10 - 31);
const NOV_2026: Date = date!(2026 - 11 - 01);
const DEC_2022: Date = date!(2022 - 12 - 31);
const JAN_2023: Date = date!(2023 - 01 - 01);

#[test]
fn plastic_scrap_from_an_unregistered_supplier_is_reverse_charge_from_1_november_2026() {
    // 4/2017-CT(R) sl.3B, inserted by 04/2026-CT(R) from 1.11.2026: 3915 waste, parings and scrap
    // of plastics, any unregistered person to any registered person. No condition the books cannot
    // check, so the purchase is payable even unmarked. Intra-state, 18% on the ledger:
    // 10,000.00 x 9% = 900.00 CGST and 900.00 SGST.
    let v = purchase(NOV_2026, UNREG, vec![line(PLASTIC_SCRAP, 1_000_000)], false);
    let p = payable(&v, EntityKind::Company);
    assert_eq!(p.class_id, "plastic_scrap");
    assert_eq!(p.heads, TaxHeads::CgstSgst);
    assert_eq!(p.totals.cgst, rupees(900));
    assert_eq!(p.totals.sgst, rupees(900));
    assert!(p.legal_ref.contains("sl.3B"), "{}", p.legal_ref);
    assert_eq!(p.declared, None);
    // The day before, 3915 was not notified.
    let before = purchase(OCT_2026, UNREG, vec![line(PLASTIC_SCRAP, 1_000_000)], false);
    assert_eq!(
        not_applicable(&before, EntityKind::Company),
        NoRcmReason::NotNotified
    );
}

#[test]
fn e_waste_from_a_registered_supplier_is_not_reverse_charge() {
    // sl.9 (8549) names "any unregistered person" as the supplier.
    let v = purchase(NOV_2026, REG, vec![line(E_WASTE, 1_000_000)], false);
    assert_eq!(
        not_applicable(&v, EntityKind::Company),
        NoRcmReason::SupplierRegistered
    );
    // From an unregistered supplier: 50,000.00 x 9% = 4,500.00 CGST and 4,500.00 SGST.
    let unreg = purchase(NOV_2026, UNREG, vec![line(E_WASTE, 5_000_000)], false);
    let p = payable(&unreg, EntityKind::Company);
    assert_eq!(p.class_id, "e_waste");
    assert_eq!(p.totals.cgst, rupees(4_500));
    assert_eq!(p.totals.sgst, rupees(4_500));
}

#[test]
fn metal_scrap_needs_the_mark_because_chapters_72_to_81_hold_every_article_of_those_metals() {
    // sl.8 (06/2024-CT(R), from 10.10.2024): "Metal scrap" of chapters 72 to 81 from any
    // unregistered person. The class is matched by chapter, so the user's mark declares that the
    // goods are scrap.
    let unmarked = purchase(OCT_2024_FROM, UNREG, vec![line(METAL, 1_000_000)], false);
    let why = unsupported(&unmarked, EntityKind::Company);
    assert!(why.contains("metal scrap"), "{why}");
    assert!(why.contains("sl.8"), "{why}");
    // Marked: 10,000.00 x 9% = 900.00 CGST and 900.00 SGST.
    let marked = purchase(JAN_2026, UNREG, vec![line(METAL, 1_000_000)], true);
    let p = payable(&marked, EntityKind::Company);
    assert_eq!(p.class_id, "metal_scrap");
    assert_eq!(p.totals.cgst, rupees(900));
    assert_eq!(p.totals.sgst, rupees(900));
    assert!(p.legal_ref.contains("sl.8"), "{}", p.legal_ref);
    assert_eq!(p.declared.as_deref(), Some("the goods are metal scrap"));
    // On 9.10.2024 sl.8 was not in force: a marked purchase is refused, the pack says not notified.
    let before = purchase(OCT_2024_BEFORE, UNREG, vec![line(METAL, 1_000_000)], true);
    let why = unsupported(&before, EntityKind::Company);
    assert!(why.contains("no notified class"), "{why}");
}

#[test]
fn cashew_from_an_agriculturist_is_declared_by_the_mark_and_a_taxed_invoice_is_forward_charge() {
    // sl.1: cashew nuts, not shelled or peeled, from an agriculturist. 0801 also holds shelled
    // cashew and coconuts, and the books do not record that the supplier is an agriculturist.
    // Marked, 5% on the ledger: 20,000.00 x 2.5% = 500.00 CGST and 500.00 SGST.
    let marked = purchase(NOV_2026, REG, vec![line(CASHEW, 2_000_000)], true);
    let p = payable(&marked, EntityKind::Company);
    assert_eq!(p.class_id, "cashew");
    assert_eq!(p.totals.cgst, rupees(500));
    assert_eq!(p.totals.sgst, rupees(500));
    assert!(p.declared.as_deref().unwrap().contains("agriculturist"));
    // A registered supplier whose invoice charges tax is the supplier's forward charge.
    let taxed = purchase(
        NOV_2026,
        REG,
        vec![
            line(CASHEW, 2_000_000),
            line(CGST_IN, 50_000),
            line(SGST_IN, 50_000),
        ],
        false,
    );
    assert_eq!(
        not_applicable(&taxed, EntityKind::Company),
        NoRcmReason::SupplierChargedTax
    );
}

#[test]
fn cashew_from_another_state_is_igst_on_the_recipient() {
    // IGST Act s.5(3), 4/2017-IT(R) sl.1. Supplier in Maharashtra, place of supply Karnataka, 5%:
    // 20,000.00 x 5% = 1,000.00 IGST.
    let v = purchase(NOV_2026, UNREG_MH, vec![line(CASHEW, 2_000_000)], true);
    let p = payable(&v, EntityKind::Company);
    assert_eq!(p.heads, TaxHeads::Igst);
    assert_eq!(p.totals.igst, rupees(1_000));
    assert_eq!(p.totals.cgst, Paise::ZERO);
    assert_eq!(p.totals.sgst, Paise::ZERO);
}

#[test]
fn an_hsn_shorter_than_the_notified_tariff_item_is_refused_not_answered() {
    // sl.2 names tariff item 1404 90 10. A ledger with only heading 1404 may or may not be bidi
    // wrapper leaves: neither "payable" nor "not notified" can be said.
    let short = purchase(NOV_2026, REG, vec![line(BIDI_HEADING, 1_000_000)], true);
    let why = unsupported(&short, EntityKind::Company);
    assert!(why.contains("1404"), "{why}");
    assert!(why.contains("too short"), "{why}");
    // The full tariff item, marked: 10,000.00 x 9% = 900.00 CGST and 900.00 SGST.
    let full = purchase(NOV_2026, REG, vec![line(BIDI_LEAVES, 1_000_000)], true);
    let p = payable(&full, EntityKind::Company);
    assert_eq!(p.class_id, "bidi_leaves");
    assert_eq!(p.totals.cgst, rupees(900));
    assert_eq!(p.totals.sgst, rupees(900));
}

#[test]
fn mint_oil_3301_25_90_is_notified_only_from_1_january_2023() {
    // 10/2021-CT(R) listed 33012400 and 33012510 to 33012540; 14/2022-CT(R) substituted sl.3A
    // from 1.1.2023 and added 3301 25 90. From an unregistered person.
    let before = purchase(
        DEC_2022,
        UNREG,
        vec![line(MINT_OIL_OTHER, 1_000_000)],
        false,
    );
    assert_eq!(
        not_applicable(&before, EntityKind::Company),
        NoRcmReason::NotNotified
    );
    // From 1.1.2023 the class matches: a registered supplier is outside it ("any unregistered
    // person"), where an un-notified HSN would be NotNotified.
    let first_day = purchase(JAN_2023, REG, vec![line(MINT_OIL_OTHER, 1_000_000)], false);
    assert_eq!(
        not_applicable(&first_day, EntityKind::Company),
        NoRcmReason::SupplierRegistered
    );
    // 10,000.00 x 9% = 900.00 CGST and 900.00 SGST.
    let after = purchase(
        JAN_2026,
        UNREG,
        vec![line(MINT_OIL_OTHER, 1_000_000)],
        false,
    );
    let p = payable(&after, EntityKind::Company);
    assert_eq!(p.class_id, "mint_oils");
    assert_eq!(p.totals.cgst, rupees(900));
    assert_eq!(p.totals.sgst, rupees(900));
    assert!(p.legal_ref.contains("14/2022"), "{}", p.legal_ref);
}

#[test]
fn tyre_scrap_and_used_cooking_oil_need_the_mark() {
    // sl.3C (4004 is all soft-rubber waste, not only tyres) and sl.2A (1518 also holds other
    // modified fats and oils): the mark declares the description.
    for (ledger, needs) in [
        (TYRE_SCRAP, "waste and scrap of tyres"),
        (COOKING_OIL, "used cooking oil"),
    ] {
        let unmarked = purchase(NOV_2026, UNREG, vec![line(ledger, 1_000_000)], false);
        let why = unsupported(&unmarked, EntityKind::Company);
        assert!(why.contains(needs), "{why}");
        // Marked: 10,000.00 x 9% = 900.00 CGST and 900.00 SGST.
        let marked = purchase(NOV_2026, UNREG, vec![line(ledger, 1_000_000)], true);
        let p = payable(&marked, EntityKind::Company);
        assert_eq!(p.totals.cgst, rupees(900));
        assert_eq!(p.totals.sgst, rupees(900));
    }
}

#[test]
fn a_marked_purchase_of_goods_no_entry_notifies_is_refused() {
    // 3917 (tubes, pipes and hoses of plastics) is in no entry of 4/2017-CT(R) as amended up to
    // 04/2026: only 3915 (plastic scrap) is.
    let v = purchase(NOV_2026, UNREG, vec![line(PLASTIC_PIPE, 1_000_000)], true);
    let why = unsupported(&v, EntityKind::Company);
    assert!(why.contains("no notified class"), "{why}");
}
