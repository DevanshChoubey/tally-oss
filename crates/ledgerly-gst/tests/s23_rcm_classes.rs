//! S23 tests: the notified reverse-charge classes of `packs/rcm.toml` and the recipient,
//! forward-charge and declaration rules of `rcm.rs`.
//!
//! Provenance: every expected answer is `derived` from the notification text quoted in
//! `packs/rcm.toml` (13/2017-CT(R) and 10/2017-IT(R) as amended up to 08/2026, read on CBIC's tax
//! information portal on 2026-11-27) and the SAC codes of the Annexure to 11/2017-CT(R). Rates come
//! from `packs/rates-slabs.toml` (`slab.five` 2.5% + 2.5%, `slab.eighteen` 9% + 9%, from
//! 22 September 2025). Tax per head is rounded once per voucher to the paisa (card G4 policy). The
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

const GTA: LedgerId = LedgerId(20);
const LEGAL: LedgerId = LedgerId(21);
const SPONSOR: LedgerId = LedgerId(22);
const CAB: LedgerId = LedgerId(23);
const CAB_FIVE: LedgerId = LedgerId(24);
const SHOP_RENT: LedgerId = LedgerId(25);
const HOUSE_RENT: LedgerId = LedgerId(26);
const GTA_TWELVE: LedgerId = LedgerId(27);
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
        service(GTA, "996791", 5),
        service(LEGAL, "998212", 18),
        service(SPONSOR, "998397", 18),
        service(CAB, "996601", 18),
        service(CAB_FIVE, "996601", 5),
        service(SHOP_RENT, "997212", 18),
        service(HOUSE_RENT, "997211", 18),
        service(GTA_TWELVE, "996791", 12),
    ] {
        m.ledgers.insert(l.id, l);
    }
    for (id, registration) in [
        (UNREG, RegistrationType::Unregistered),
        (REG, RegistrationType::Regular),
    ] {
        let mut l = ledger(id);
        l.party = Some(PartyDetails {
            registration,
            gstin: None,
            pan: None,
            state: Some(state(KARNATAKA)),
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

const JAN_2026: Date = date!(2026 - 01 - 15);
const NOV_2026: Date = date!(2026 - 11 - 15);

#[test]
fn the_bundled_rcm_pack_loads_and_merges_with_the_other_packs() {
    let merged = pack();
    assert!(merged.version().ends_with("+2026.1-rcm"));
}

#[test]
fn gta_from_an_unregistered_supplier_is_payable_by_the_registered_recipient() {
    // 13/2017-CT(R) sl.1: GTA (SAC 996791) to "any person registered under the CGST Act": the
    // recipient pays. Intra-state, 5%: 10,000 x 2.5% = 250 CGST and 250 SGST.
    let v = purchase(JAN_2026, UNREG, vec![line(GTA, 1_000_000)], false);
    let p = payable(&v, EntityKind::Company);
    assert_eq!(p.class_id, "gta");
    assert_eq!(p.heads, TaxHeads::CgstSgst);
    assert_eq!(p.totals.cgst, rupees(250));
    assert_eq!(p.totals.sgst, rupees(250));
    assert!(p.legal_ref.contains("13/2017-CT(R) sl.1"));
    assert_eq!(p.declared, None);
}

#[test]
fn a_registered_gta_that_charges_tax_on_its_invoice_has_opted_for_forward_charge() {
    // Second proviso to sl.1 (05/2022-CT(R)): no reverse charge where the registered GTA issues a
    // tax invoice charging central tax. The invoice carries 250 CGST and 250 SGST.
    let v = purchase(
        JAN_2026,
        REG,
        vec![
            line(GTA, 1_000_000),
            line(CGST_IN, 25_000),
            line(SGST_IN, 25_000),
        ],
        false,
    );
    assert_eq!(
        not_applicable(&v, EntityKind::Company),
        NoRcmReason::SupplierChargedTax
    );
}

#[test]
fn a_registered_gta_whose_invoice_charges_no_tax_is_reverse_charge() {
    let v = purchase(JAN_2026, REG, vec![line(GTA, 1_000_000)], false);
    assert_eq!(payable(&v, EntityKind::Company).totals.cgst, rupees(250));
}

#[test]
fn legal_services_need_the_users_mark_because_the_books_do_not_say_who_the_supplier_is() {
    // sl.2: only an advocate or a firm of advocates. Unmarked and untaxed: the engine cannot tell.
    let unmarked = purchase(JAN_2026, REG, vec![line(LEGAL, 5_000_000)], false);
    let why = unsupported(&unmarked, EntityKind::Company);
    assert!(why.contains("advocate"), "{why}");
    // Marked: the user declares the condition. 50,000 x 9% = 4,500 CGST and 4,500 SGST.
    let marked = purchase(JAN_2026, REG, vec![line(LEGAL, 5_000_000)], true);
    let p = payable(&marked, EntityKind::Company);
    assert_eq!(p.class_id, "legal");
    assert_eq!(p.totals.cgst, rupees(4_500));
    assert_eq!(p.totals.sgst, rupees(4_500));
    assert!(p.declared.as_deref().unwrap().contains("advocate"));
}

#[test]
fn legal_services_on_an_invoice_that_charges_tax_are_the_suppliers_forward_charge() {
    let v = purchase(
        JAN_2026,
        REG,
        vec![
            line(LEGAL, 5_000_000),
            line(CGST_IN, 450_000),
            line(SGST_IN, 450_000),
        ],
        false,
    );
    assert_eq!(
        not_applicable(&v, EntityKind::Company),
        NoRcmReason::SupplierChargedTax
    );
}

#[test]
fn sponsorship_reaches_only_a_body_corporate_or_a_partnership_firm() {
    // sl.4 column (4): "Any body corporate or partnership firm". A proprietor is neither.
    // The recipient test comes first, so an unmarked voucher is answered for a proprietor.
    let unmarked = purchase(JAN_2026, UNREG, vec![line(SPONSOR, 1_000_000)], false);
    assert_eq!(
        not_applicable(&unmarked, EntityKind::Proprietorship),
        NoRcmReason::RecipientNotCovered
    );
    // From 16.1.2025 the supplier must not be a body corporate, so the mark is needed.
    // 10,000 x 9% = 900 each head.
    let v = purchase(JAN_2026, UNREG, vec![line(SPONSOR, 1_000_000)], true);
    // An LLP is a partnership firm for this notification (Explanation (e), 22/2017-CT(R)).
    assert_eq!(payable(&v, EntityKind::Llp).totals.cgst, rupees(900));
    // A trust, society or HUF ("Other") may or may not be a body corporate: not decided.
    let why = unsupported(&v, EntityKind::Other);
    assert!(why.contains("body corporate"), "{why}");
}

#[test]
fn sponsorship_before_16_january_2025_did_not_depend_on_the_supplier() {
    // Before 07/2025-CT(R) the supplier was "Any person", so the recipient test alone decides.
    // 2024-12-10 is checked on a proprietor recipient (no rate needed for NotApplicable).
    let v = purchase(
        date!(2024 - 12 - 10),
        REG,
        vec![line(SPONSOR, 1_000_000)],
        false,
    );
    assert_eq!(
        not_applicable(&v, EntityKind::Proprietorship),
        NoRcmReason::RecipientNotCovered
    );
}

#[test]
fn renting_a_cab_with_fuel_goes_to_a_body_corporate_only() {
    let unmarked = purchase(NOV_2026, UNREG, vec![line(CAB_FIVE, 1_000_000)], false);
    // sl.15 column (4): "Any body corporate". A partnership firm is not one.
    assert_eq!(
        not_applicable(&unmarked, EntityKind::Partnership),
        NoRcmReason::RecipientNotCovered
    );
    // Whether an LLP is a body corporate under Companies Act s.2(11) is not settled here.
    let v = purchase(NOV_2026, UNREG, vec![line(CAB_FIVE, 1_000_000)], true);
    let why = unsupported(&v, EntityKind::Llp);
    assert!(why.contains("body corporate"), "{why}");
    // Marked, company recipient: 10,000 x 2.5% = 250 each head.
    assert_eq!(payable(&v, EntityKind::Company).totals.sgst, rupees(250));
}

#[test]
fn a_cab_invoice_charging_the_notified_rate_is_forward_charge_and_another_rate_is_not() {
    // From 1.11.2026 (08/2026-CT(R)) the supplier escapes sl.15 by an invoice charging central tax
    // at 9 per cent: 18% in all. 10,000 x 9% = 900 CGST and 900 SGST on the invoice.
    let at_18 = purchase(
        NOV_2026,
        REG,
        vec![
            line(CAB, 1_000_000),
            line(CGST_IN, 90_000),
            line(SGST_IN, 90_000),
        ],
        false,
    );
    assert_eq!(
        not_applicable(&at_18, EntityKind::Company),
        NoRcmReason::SupplierChargedTax
    );
    // An invoice charging 5% is not the notified rate, but the supplier's own invoice charges tax
    // and the user has not marked the voucher, so the books record a forward-charge supply.
    let at_5_unmarked = purchase(
        NOV_2026,
        REG,
        vec![
            line(CAB_FIVE, 1_000_000),
            line(CGST_IN, 25_000),
            line(SGST_IN, 25_000),
        ],
        false,
    );
    assert_eq!(
        not_applicable(&at_5_unmarked, EntityKind::Company),
        NoRcmReason::SupplierChargedTax
    );
    // Marked as well as taxed: the mark and the supplier's invoice disagree.
    let mut both = at_5_unmarked.clone();
    both.reverse_charge = true;
    let why = unsupported(&both, EntityKind::Company);
    assert!(why.contains("charges tax"), "{why}");
}

#[test]
fn renting_commercial_property_from_an_unregistered_landlord_is_reverse_charge_from_10_october_2024()
 {
    // sl.5AB (09/2024-CT(R), from 10.10.2024): 50,000 x 9% = 4,500 CGST and 4,500 SGST.
    let v = purchase(JAN_2026, UNREG, vec![line(SHOP_RENT, 5_000_000)], false);
    let p = payable(&v, EntityKind::Proprietorship);
    assert_eq!(p.class_id, "commercial_rent_unregistered");
    assert_eq!(p.totals.cgst, rupees(4_500));
    // A registered landlord charges the tax itself.
    let reg = purchase(JAN_2026, REG, vec![line(SHOP_RENT, 5_000_000)], false);
    assert_eq!(
        not_applicable(&reg, EntityKind::Company),
        NoRcmReason::SupplierRegistered
    );
    // The day before 09/2024 came into force the class did not exist.
    let before = purchase(
        date!(2024 - 10 - 09),
        UNREG,
        vec![line(SHOP_RENT, 5_000_000)],
        false,
    );
    assert_eq!(
        not_applicable(&before, EntityKind::Company),
        NoRcmReason::NotNotified
    );
}

#[test]
fn renting_a_residential_dwelling_to_a_registered_person_is_reverse_charge_from_any_landlord() {
    // sl.5AA (05/2022-CT(R)): supplier "Any", recipient "Any registered person".
    let v = purchase(JAN_2026, REG, vec![line(HOUSE_RENT, 2_000_000)], false);
    let p = payable(&v, EntityKind::Proprietorship);
    assert_eq!(p.class_id, "residential_rent");
    // 20,000 x 9% = 1,800 each head.
    assert_eq!(p.totals.cgst, rupees(1_800));
}

#[test]
fn an_unregistered_suppliers_invoice_that_carries_tax_is_unsupported() {
    let v = purchase(
        JAN_2026,
        UNREG,
        vec![
            line(SHOP_RENT, 5_000_000),
            line(CGST_IN, 450_000),
            line(SGST_IN, 450_000),
        ],
        false,
    );
    let why = unsupported(&v, EntityKind::Company);
    assert!(why.contains("unregistered"), "{why}");
}

#[test]
fn dates_before_the_index_starts_are_unsupported() {
    // The index starts on 22.8.2017, when 22/2017-CT(R) was published (round s66; it started on
    // 1.10.2019 in round s45 and on 18.7.2022 before).
    let v = purchase(
        date!(2017 - 08 - 21),
        UNREG,
        vec![line(GTA, 1_000_000)],
        false,
    );
    let why = unsupported(&v, EntityKind::Company);
    assert!(why.contains("rcm.classes"), "{why}");
}

/// Every occurrence is replaced (round s45: once the pack held entries before 18 July 2022, the
/// first occurrence could be in an entry not in force on the test's date).
fn bad_pack(from: &str, to: &str) -> String {
    let text = RCM.replace(from, to);
    assert_ne!(text, RCM, "the replacement must change the pack");
    text
}

#[test]
fn unknown_tokens_and_a_blank_declaration_are_pack_errors() {
    let on = JAN_2026;
    let v = purchase(on, UNREG, vec![line(GTA, 1_000_000)], false);
    for text in [
        bad_pack(r#"recipient = "registered""#, r#"recipient = "anyone""#),
        bad_pack(
            r#"forward_charge = "any_tax""#,
            r#"forward_charge = "sometimes""#,
        ),
        bad_pack(
            r#"forward_charge = "rate:12""#,
            r#"forward_charge = "rate:twelve""#,
        ),
        bad_pack(
            r#"requires = "the supplier is an arbitral tribunal""#,
            r#"requires = " ""#,
        ),
    ] {
        let merged = load_pack(SLABS)
            .unwrap()
            .merge(&load_pack(&text).unwrap())
            .unwrap();
        let rules = match merged.for_time_of_supply(on) {
            Outcome::Value(r) => r,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        };
        let got = reverse_charge_for_company(&v, &masters(), &rules, &company(EntityKind::Company));
        assert!(got.is_err(), "expected a pack error, got {got:?}");
    }
}

// ---- Round s45: the classes before 18 July 2022 ----
//
// Provenance: derived. Read on 2026-12-07: 13/2017-CT(R) as published 28.6.2017 (sl.1 column (2)
// "goods transport agency (GTA) in respect of transportation of goods by road to-" a registered
// person, among others); 22/2017-CT(R) of 22.8.2017 inserts ", who has not paid central tax at the
// rate of 6%," after "goods transport agency (GTA)" (22/2017-IT(R): "integrated tax at the rate of
// 12%"); 05/2022-CT(R) and 05/2022-IT(R) omit those words and add the forward-charge proviso from
// 18.7.2022, and insert sl.5AA (renting of residential dwelling) from the same day. Their notes name
// 29/2019-CT(R) and 28/2019-IT(R) of 31.12.2019 as the amendments before them.

const JUN_2021: Date = date!(2021 - 06 - 15);

#[test]
fn before_18_july_2022_a_gta_invoice_charging_12_percent_is_forward_charge() {
    // "who has not paid central tax at the rate of 6%": a GTA whose invoice charges 6% CGST and
    // 6% SGST is outside sl.1. 10,000 x 6% = 600 CGST and 600 SGST.
    let v = purchase(
        JUN_2021,
        REG,
        vec![
            line(GTA_TWELVE, 1_000_000),
            line(CGST_IN, 60_000),
            line(SGST_IN, 60_000),
        ],
        false,
    );
    assert_eq!(
        not_applicable(&v, EntityKind::Company),
        NoRcmReason::SupplierChargedTax
    );
}

#[test]
fn before_18_july_2022_a_gta_invoice_charging_5_percent_is_still_reverse_charge() {
    // A GTA that has not paid central tax at 6% is in sl.1 whatever its invoice says, so tax on
    // its invoice at 2.5% + 2.5% contradicts the notification (the 05/2022 proviso, which lets any
    // rate opt out, is not yet in force).
    let v = purchase(
        JUN_2021,
        REG,
        vec![
            line(GTA, 1_000_000),
            line(CGST_IN, 25_000),
            line(SGST_IN, 25_000),
        ],
        false,
    );
    let why = unsupported(&v, EntityKind::Company);
    assert!(why.contains("reverse charge class `gta`"), "{why}");
}

#[test]
fn renting_a_residential_dwelling_before_18_july_2022_is_not_reverse_charge() {
    // sl.5AA was inserted by 05/2022-CT(R) from 18.7.2022; on 15.6.2021 no class lists 997211.
    let v = purchase(JUN_2021, REG, vec![line(HOUSE_RENT, 5_000_000)], false);
    assert_eq!(
        not_applicable(&v, EntityKind::Company),
        NoRcmReason::NotNotified
    );
}

#[test]
fn renting_a_cab_from_1_october_2019_reads_as_clarified_by_circular_130() {
    // sl.15 from 1.10.2019 (22/2019-CT(R)); 29/2019-CT(R) of 31.12.2019 substituted it, and
    // Circular No. 130/49/2019-GST para 6 says that amendment is clarificatory and applies to
    // 1.10.2019 to 31.12.2019 as well. The class is in the list on 1.10.2019: an invoice at 18%
    // (10,000 x 9% = 900 CGST and 900 SGST) is not the notified 12%, but the supplier's own invoice
    // charges tax and the voucher is unmarked, so the books record a forward-charge supply.
    let v = purchase(
        date!(2019 - 10 - 01),
        REG,
        vec![
            line(CAB, 1_000_000),
            line(CGST_IN, 90_000),
            line(SGST_IN, 90_000),
        ],
        false,
    );
    assert_eq!(
        not_applicable(&v, EntityKind::Company),
        NoRcmReason::SupplierChargedTax
    );
}

// Round s66: reverse charge from 22 August 2017 to 30 September 2019. Provenance: derived from
// Notification No. 13/2017-CT(R) as published and amended by 22/2017, 33/2017, 3/2018, 15/2018,
// 29/2018 and 05/2019-CT(R), its corrigendum of 25.9.2017, 8/2017-CT(R) as amended by 38/2017,
// 10/2018, 12/2018 and 22/2018-CT(R), and CGST Act s.9(4) as substituted from 1.2.2019 (the GST
// Council's copies, read 2026-12-09; sources in `packs/rcm.toml`).

const JUN_2018: Date = date!(2018 - 06 - 15);
const MAR_2019: Date = date!(2019 - 03 - 15);

#[test]
fn before_1_february_2019_an_unregistered_suppliers_unlisted_supply_is_unsupported() {
    // The original s.9(4) put every taxable supply by an unregistered supplier to a registered
    // person under reverse charge; 8/2017-CT(R) exempts only the central tax, and the State tax
    // and integrated tax exemptions were not read. Renting a dwelling (997211) is in no class on
    // 15.6.2018.
    let v = purchase(JUN_2018, UNREG, vec![line(HOUSE_RENT, 5_000_000)], false);
    let why = unsupported(&v, EntityKind::Company);
    assert!(why.contains("s.9(4)"), "{why}");
    assert!(why.contains("unregistered supplier"), "{why}");
}

#[test]
fn from_1_february_2019_an_unregistered_suppliers_unlisted_supply_is_not_reverse_charge() {
    // s.9(4) as substituted from 1.2.2019 by Act 31 of 2018 reaches only notified classes of
    // registered persons (7/2019-CT(R): promoters).
    let v = purchase(MAR_2019, UNREG, vec![line(HOUSE_RENT, 5_000_000)], false);
    assert_eq!(
        not_applicable(&v, EntityKind::Company),
        NoRcmReason::NotNotified
    );
}

#[test]
fn in_2018_a_gta_invoice_charging_12_percent_is_forward_charge() {
    // sl.1 with the words of 22/2017-CT(R) (from 22.8.2017): "who has not paid central tax at the
    // rate of 6%". 10,000 x 6% = 600 CGST and 600 SGST.
    let v = purchase(
        JUN_2018,
        REG,
        vec![
            line(GTA_TWELVE, 1_000_000),
            line(CGST_IN, 60_000),
            line(SGST_IN, 60_000),
        ],
        false,
    );
    assert_eq!(
        not_applicable(&v, EntityKind::Company),
        NoRcmReason::SupplierChargedTax
    );
}

#[test]
fn in_2018_a_gta_invoice_charging_5_percent_is_still_reverse_charge() {
    // As from 1.10.2019 to 17.7.2022: a GTA that has not paid central tax at 6% is in sl.1.
    let v = purchase(
        JUN_2018,
        REG,
        vec![
            line(GTA, 1_000_000),
            line(CGST_IN, 25_000),
            line(SGST_IN, 25_000),
        ],
        false,
    );
    let why = unsupported(&v, EntityKind::Company);
    assert!(why.contains("reverse charge class `gta`"), "{why}");
}

#[test]
fn a_gta_supply_from_an_unregistered_supplier_in_2018_is_the_class_not_s_9_4() {
    // sl.1 lists GTA whoever supplies it: the class decides, not the unread s.9(4) exemptions.
    // The tax itself waits on the 5% slab of 2018, which the shipped rates pack marks pending.
    let v = purchase(JUN_2018, UNREG, vec![line(GTA, 1_000_000)], false);
    let why = unsupported(&v, EntityKind::Company);
    assert!(!why.contains("s.9(4)"), "{why}");
    assert!(why.contains("pending"), "{why}");
}

#[test]
fn security_services_are_listed_from_1_january_2019() {
    // sl.14, inserted by 29/2018-CT(R) from 1.1.2019. On 15.6.2018 SAC 998525 is in no class, so
    // a registered supplier's untaxed invoice for it is not reverse charge; on 15.3.2019 it is the
    // class, which needs the user's mark (a body corporate supplier is outside it).
    let mut m = masters();
    let guards = service(LedgerId(28), "998525", 18);
    m.ledgers.insert(guards.id, guards);
    let run_on = |on: Date| {
        let v = purchase(on, REG, vec![line(LedgerId(28), 1_000_000)], false);
        let rules = match pack().for_time_of_supply(on) {
            Outcome::Value(r) => r,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        };
        reverse_charge_for_company(&v, &m, &rules, &company(EntityKind::Company)).unwrap()
    };
    assert!(
        matches!(
            run_on(JUN_2018),
            Outcome::Value(RcmLiability::NotApplicable(NoRcmReason::NotNotified))
        ),
        "{:?}",
        run_on(JUN_2018)
    );
    match run_on(MAR_2019) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("security personnel"), "{u:?}"),
        other @ Outcome::Value(_) => panic!("expected the class's declaration, got {other:?}"),
    }
}

#[test]
fn legal_services_before_25_september_2017_read_as_first_published() {
    // Before the corrigendum of 25.9.2017, sl.2 reached an individual advocate's representational
    // services and a firm of advocates' legal services; the mark declares which.
    let v = purchase(
        date!(2017 - 09 - 10),
        REG,
        vec![line(LEGAL, 1_000_000)],
        false,
    );
    let why = unsupported(&v, EntityKind::Company);
    assert!(why.contains("representational services"), "{why}");
    let v = purchase(
        date!(2017 - 09 - 25),
        REG,
        vec![line(LEGAL, 1_000_000)],
        false,
    );
    let why = unsupported(&v, EntityKind::Company);
    assert!(!why.contains("representational services"), "{why}");
    assert!(why.contains("firm of advocates"), "{why}");
}

#[test]
fn before_1_february_2019_a_listed_supply_to_a_recipient_outside_the_class_is_still_s_9_4() {
    // sl.4 (sponsorship) reaches a body corporate or partnership firm only, so a proprietor is
    // outside the class; but the original s.9(4) still put an unregistered supplier's taxable
    // supply to any registered person under reverse charge, so the answer is not "not covered".
    let v = purchase(JUN_2018, UNREG, vec![line(SPONSOR, 1_000_000)], false);
    let why = unsupported(&v, EntityKind::Proprietorship);
    assert!(why.contains("s.9(4)"), "{why}");
    // A registered sponsor is outside s.9(4): the class's recipient test alone decides.
    let v = purchase(JUN_2018, REG, vec![line(SPONSOR, 1_000_000)], false);
    assert_eq!(
        not_applicable(&v, EntityKind::Proprietorship),
        NoRcmReason::RecipientNotCovered
    );
    // From 1.2.2019 the substituted s.9(4) no longer reaches it.
    let v = purchase(MAR_2019, UNREG, vec![line(SPONSOR, 1_000_000)], false);
    assert_eq!(
        not_applicable(&v, EntityKind::Proprietorship),
        NoRcmReason::RecipientNotCovered
    );
}

#[test]
fn the_original_s_9_4_ends_on_31_january_2019() {
    let v = purchase(
        date!(2019 - 01 - 31),
        UNREG,
        vec![line(HOUSE_RENT, 5_000_000)],
        false,
    );
    let why = unsupported(&v, EntityKind::Company);
    assert!(why.contains("s.9(4)"), "{why}");
    let v = purchase(
        date!(2019 - 02 - 01),
        UNREG,
        vec![line(HOUSE_RENT, 5_000_000)],
        false,
    );
    assert_eq!(
        not_applicable(&v, EntityKind::Company),
        NoRcmReason::NotNotified
    );
}

#[test]
fn security_services_join_the_list_on_1_january_2019_not_before() {
    let mut m = masters();
    let guards = service(LedgerId(28), "998525", 18);
    m.ledgers.insert(guards.id, guards);
    let run_on = |on: Date| {
        let v = purchase(on, REG, vec![line(LedgerId(28), 1_000_000)], false);
        let rules = match pack().for_time_of_supply(on) {
            Outcome::Value(r) => r,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        };
        reverse_charge_for_company(&v, &m, &rules, &company(EntityKind::Company)).unwrap()
    };
    let before = run_on(date!(2018 - 12 - 31));
    assert!(
        matches!(
            before,
            Outcome::Value(RcmLiability::NotApplicable(NoRcmReason::NotNotified))
        ),
        "{before:?}"
    );
    match run_on(date!(2019 - 01 - 01)) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("security personnel"), "{u:?}"),
        other @ Outcome::Value(_) => panic!("expected the class's declaration, got {other:?}"),
    }
}

#[test]
fn a_cab_hired_on_30_september_2019_is_not_yet_a_class() {
    // sl.15 (renting a motor vehicle) was inserted by 22/2019-CT(R) from 1.10.2019.
    let v = purchase(
        date!(2019 - 09 - 30),
        UNREG,
        vec![line(CAB_FIVE, 1_000_000)],
        false,
    );
    assert_eq!(
        not_applicable(&v, EntityKind::Company),
        NoRcmReason::NotNotified
    );
}
