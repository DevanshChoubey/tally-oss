//! S23 tests: the working of FORM GST CMP-08, the composition taxpayer's quarterly statement.
//!
//! Provenance: `derived`, by hand from these primary sources:
//! * FORM GST CMP-08 in CBIC's CGST Rules Part-B forms, as amended to 1 June 2021
//!   (cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-B-Forms.pdf, read 2026-11-28;
//!   later amendments not read). Table 3, "Summary of self-assessed liability (net of advances,
//!   credit and debit notes and any other adjustment due to amendments etc.)", rows 1 "Outward
//!   supplies (including exempt supplies)", 2 "Inward supplies attracting reverse charge including
//!   import of services", 3 "Tax payable (1+2)"; columns value, integrated, central, State/UT tax
//!   and cess. Instruction 2: adjustments for advances and credit notes "shall be reported against
//!   the liability"; instruction 4: a negative total "shall be carried forward to the next tax
//!   period".
//! * CGST Act (cbic-gst.gov.in/hindi/CGST-bill-e.html, the Act as passed, read 2026-11-28):
//!   s.10(1) "subject to the provisions of sub-sections (3) and (4) of section 9" (reverse charge
//!   still applies); s.10(4) no tax collected; s.31(3)(c) "a bill of supply"; s.2(47) "exempt
//!   supply" counts in the turnover of row 1.
//! * Rule 7 (taxinformation.cbic.gov.in, read 2026-11-28): central tax at half per cent of the
//!   turnover in the State for a manufacturer, half per cent of the turnover of taxable supplies
//!   for any other s.10(1) supplier. Rule 62(1)(i): CMP-08 "till the 18th day of the month
//!   succeeding such quarter".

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
use ledgerly_gst::GstError;
use ledgerly_gst::composition::{Cmp08Amounts, Cmp08Working, CompositionCategory, build_cmp08};
use ledgerly_gst::pack::{RulePack, load_pack};
use ledgerly_model::{
    Address, BaseVoucherKind, BillAllocation, BillRefKind, Books, Company, EntityKind, Features,
    Group, GstClassification, GstRegistration, Ledger, LedgerLine, Masters, NegativeStockPolicy,
    NumberingConfig, NumberingMethod, PartyDetails, RegistrationType, RestartPeriod, TaxDetails,
    TaxLedgerKind, Taxability, Voucher, VoucherMode, VoucherStatus, VoucherType,
};
use time::macros::date;

const SLABS: &str = include_str!("../packs/rates-slabs.toml");
const RULES: &str = include_str!("../packs/gstr-rules.toml");
const RCM: &str = include_str!("../packs/rcm.toml");

const KARNATAKA: u8 = 29;
const MAHARASHTRA: u8 = 27;

const PURCHASE: VoucherTypeId = VoucherTypeId(1);
const SALES: VoucherTypeId = VoucherTypeId(2);
const CREDIT_NOTE: VoucherTypeId = VoucherTypeId(3);
const RECEIPT: VoucherTypeId = VoucherTypeId(4);
const DEBIT_NOTE: VoucherTypeId = VoucherTypeId(5);

const GOODS: LedgerId = LedgerId(10);
const EXEMPT: LedgerId = LedgerId(11);
const FREIGHT: LedgerId = LedgerId(12);
const NIL: LedgerId = LedgerId(13);
const GTA: LedgerId = LedgerId(20);
const PAPER: LedgerId = LedgerId(27);
const CUSTOMER: LedgerId = LedgerId(30);
const REG: LedgerId = LedgerId(31);
const OVERSEAS: LedgerId = LedgerId(33);
const CGST_OUT: LedgerId = LedgerId(40);
const SGST_OUT: LedgerId = LedgerId(41);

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

fn gstin() -> Gstin {
    // Fictional GSTIN from ledgerly-core's test vectors.
    Gstin::parse("29ABCDE1234F1ZW").unwrap()
}

/// The fourth quarter of FY 2025-26.
const QUARTER: Date = date!(2026 - 01 - 01);

fn registration(from: Date, composition: bool) -> GstRegistration {
    GstRegistration {
        gstin: gstin(),
        state: state(KARNATAKA),
        effective_from: from,
        composition,
        type_changes: Vec::new(),
        address: None,
    }
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Co".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: state(KARNATAKA),
        pan: None,
        registrations: vec![registration(date!(2017 - 07 - 01), true)],
        fy_start: date!(2025 - 04 - 01),
        books_begin: date!(2025 - 04 - 01),
        entity_kind: EntityKind::Proprietorship,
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

fn classified(id: LedgerId, code: &str, taxability: Taxability, percent: Option<i64>) -> Ledger {
    let mut l = ledger(id);
    l.gst = Some(GstClassification {
        hsn: Some(Hsn::parse(code).unwrap()),
        taxability,
        rate_percent: percent.map(|p| Rate(Decimal::new(p, 0))),
        nature: None,
        reverse_charge: false,
    });
    l
}

fn voucher_type(id: VoucherTypeId, base: BaseVoucherKind) -> VoucherType {
    VoucherType {
        id,
        name: format!("{base:?}"),
        base,
        abbreviation: String::new(),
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
    }
}

fn masters() -> Masters {
    let mut m = Masters::default();
    m.groups.insert(
        GroupId(1),
        Group {
            id: GroupId(1),
            name: "Group 1".to_owned(),
            aliases: vec![],
            parent: None,
            reserved: None,
            nature: None,
            affects_gross_profit: false,
            ineligible_itc: None,
            tally: None,
        },
    );
    for (id, base) in [
        (PURCHASE, BaseVoucherKind::Purchase),
        (SALES, BaseVoucherKind::Sales),
        (CREDIT_NOTE, BaseVoucherKind::CreditNote),
        (RECEIPT, BaseVoucherKind::Receipt),
        (DEBIT_NOTE, BaseVoucherKind::DebitNote),
    ] {
        m.voucher_types.insert(id, voucher_type(id, base));
    }
    for l in [
        classified(GOODS, "482010", Taxability::Taxable, Some(18)),
        classified(EXEMPT, "070110", Taxability::Exempt, None),
        classified(NIL, "100630", Taxability::NilRated, None),
        classified(GTA, "996791", Taxability::Taxable, Some(5)),
        classified(PAPER, "482010", Taxability::Taxable, Some(18)),
        ledger(FREIGHT),
    ] {
        m.ledgers.insert(l.id, l);
    }
    for (id, registration, code) in [
        (CUSTOMER, RegistrationType::Consumer, KARNATAKA),
        (REG, RegistrationType::Regular, KARNATAKA),
        (OVERSEAS, RegistrationType::Overseas, KARNATAKA),
    ] {
        let mut l = ledger(id);
        l.party = Some(PartyDetails {
            registration,
            gstin: None,
            pan: None,
            state: Some(state(code)),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        });
        m.ledgers.insert(id, l);
    }
    let mut cgst = ledger(CGST_OUT);
    cgst.tax = Some(TaxDetails {
        kind: TaxLedgerKind::Cgst,
        rate_percent: None,
    });
    m.ledgers.insert(CGST_OUT, cgst);
    m
}

fn dr(ledger: LedgerId, paise: i64) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount: SignedAmount::dr(Paise::new(paise)),
        bills: vec![].into(),
        cost: vec![].into(),
    }
}

fn cr(ledger: LedgerId, paise: i64) -> LedgerLine {
    LedgerLine {
        amount: SignedAmount::cr(Paise::new(paise)),
        ..dr(ledger, paise)
    }
}

fn voucher(
    id: u64,
    type_id: VoucherTypeId,
    on: Date,
    party: LedgerId,
    lines: Vec<LedgerLine>,
) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id,
        number: Some(id.to_string().into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: Some(party),
        place_of_supply: Some(state(KARNATAKA)),
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: lines.into(),
        inventory_lines: vec![].into(),
        gst: None,
        tally: None,
    }
}

/// A bill of supply to a consumer: the party line debited with the sum of the credited lines.
fn sale(id: u64, on: Date, lines: Vec<(LedgerId, i64)>) -> Voucher {
    let total: i64 = lines.iter().map(|(_, p)| p).sum();
    let mut all = vec![dr(CUSTOMER, total)];
    all.extend(lines.into_iter().map(|(l, p)| cr(l, p)));
    voucher(id, SALES, on, CUSTOMER, all)
}

/// A credit note to the consumer, the reverse of [`sale`].
fn credit_note(id: u64, on: Date, ledger: LedgerId, paise: i64) -> Voucher {
    voucher(
        id,
        CREDIT_NOTE,
        on,
        CUSTOMER,
        vec![cr(CUSTOMER, paise), dr(ledger, paise)],
    )
}

fn purchase(id: u64, on: Date, party: LedgerId, ledger: LedgerId, paise: i64) -> Voucher {
    voucher(
        id,
        PURCHASE,
        on,
        party,
        vec![dr(ledger, paise), cr(party, paise)],
    )
}

fn books(vouchers: Vec<Voucher>) -> Books {
    Books {
        company: company(),
        masters: masters(),
        vouchers: vouchers.into_iter().map(|v| (v.id, v)).collect(),
        postings: vec![].into(),
        stock_moves: vec![].into(),
    }
}

fn working(b: &Books, category: CompositionCategory) -> Cmp08Working {
    match build_cmp08(b, &gstin(), QUARTER, category, &pack()).unwrap() {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("working unsupported: {u:?}"),
    }
}

fn reason<T: std::fmt::Debug>(o: &Outcome<T>) -> String {
    match o {
        Outcome::Unsupported(u) => format!("{} {}", u.what, u.reason),
        Outcome::Value(v) => panic!("expected unsupported, got {v:?}"),
    }
}

/// 1,00,000.00 of taxable goods and 20,000.00 of exempt goods, both in January 2026.
fn two_sales() -> Vec<Voucher> {
    vec![
        sale(1, date!(2026 - 01 - 10), vec![(GOODS, 10_000_000)]),
        sale(2, date!(2026 - 02 - 10), vec![(EXEMPT, 2_000_000)]),
    ]
}

#[test]
fn a_manufacturers_row_1_is_its_whole_turnover_with_half_a_per_cent_central_tax() {
    // provenance: derived — row 1 includes exempt supplies: 1,00,000.00 + 20,000.00 =
    // 1,20,000.00 = 12,000,000 paise; Rule 7 sl.1: 0.5% of it = 600.00 = 60,000 paise.
    let w = working(&books(two_sales()), CompositionCategory::Manufacturer);
    let Outcome::Value(row) = &w.outward else {
        panic!("row 1 unsupported: {:?}", w.outward)
    };
    assert_eq!(row.value, Paise::new(12_000_000));
    assert_eq!(row.taxable_value, Paise::new(10_000_000));
    assert_eq!(row.central, Outcome::Value(Paise::new(60_000)));
    assert_eq!(row.integrated, Paise::ZERO);
    assert_eq!(row.vouchers, vec![VoucherId(1), VoucherId(2)]);
    assert!(matches!(row.state_ut, Outcome::Unsupported(_)));
}

#[test]
fn any_other_supplier_pays_on_its_taxable_turnover_only() {
    // provenance: derived — Rule 7 sl.3: 0.5% of the taxable 1,00,000.00 = 500.00.
    let w = working(&books(two_sales()), CompositionCategory::OtherSupplier);
    let Outcome::Value(row) = &w.outward else {
        panic!("row 1 unsupported: {:?}", w.outward)
    };
    assert_eq!(row.central, Outcome::Value(Paise::new(50_000)));
}

#[test]
fn a_credit_note_is_netted_against_row_1() {
    // provenance: derived — instruction 2: 1,20,000.00 - 10,000.00 = 1,10,000.00; 0.5% = 550.00.
    let mut vs = two_sales();
    vs.push(credit_note(3, date!(2026 - 03 - 05), GOODS, 1_000_000));
    let w = working(&books(vs), CompositionCategory::Manufacturer);
    let Outcome::Value(row) = &w.outward else {
        panic!("row 1 unsupported: {:?}", w.outward)
    };
    assert_eq!(row.value, Paise::new(11_000_000));
    assert_eq!(row.taxable_value, Paise::new(9_000_000));
    assert_eq!(row.central, Outcome::Value(Paise::new(55_000)));
    assert_eq!(row.vouchers, vec![VoucherId(1), VoucherId(2), VoucherId(3)]);
}

#[test]
fn credit_notes_that_take_row_1_below_zero_are_unsupported() {
    // provenance: derived — instruction 4 carries a negative total forward, which needs the
    // earlier quarters' statements.
    let vs = vec![credit_note(3, date!(2026 - 03 - 05), GOODS, 1_000_000)];
    let w = working(&books(vs), CompositionCategory::Manufacturer);
    assert!(reason(&w.outward).contains("carried forward"));
}

#[test]
fn sales_outside_the_quarter_and_cancelled_or_optional_ones_are_left_out() {
    // provenance: derived — the quarter is January to March 2026.
    let mut vs = two_sales();
    vs.push(sale(4, date!(2025 - 12 - 31), vec![(GOODS, 500_000)]));
    vs.push(sale(5, date!(2026 - 04 - 01), vec![(GOODS, 500_000)]));
    let mut cancelled = sale(6, date!(2026 - 01 - 15), vec![(GOODS, 500_000)]);
    cancelled.status = VoucherStatus::Cancelled;
    let mut optional = sale(7, date!(2026 - 01 - 15), vec![(GOODS, 500_000)]);
    optional.status = VoucherStatus::Optional;
    vs.extend([cancelled, optional]);
    let w = working(&books(vs), CompositionCategory::Manufacturer);
    let Outcome::Value(row) = &w.outward else {
        panic!("row 1 unsupported: {:?}", w.outward)
    };
    assert_eq!(row.value, Paise::new(12_000_000));
}

#[test]
fn a_sale_with_an_unclassified_line_is_unsupported() {
    // provenance: derived — the freight line has no GST classification, so the bill's value
    // cannot be split into taxable and exempt turnover.
    let mut vs = two_sales();
    vs.push(sale(
        8,
        date!(2026 - 01 - 20),
        vec![(GOODS, 100_000), (FREIGHT, 5_000)],
    ));
    let w = working(&books(vs), CompositionCategory::Manufacturer);
    // The message names the ledger as the user knows it, never its internal id (rule B3).
    assert!(reason(&w.outward).contains("ledger `Ledger 12`"));
}

#[test]
fn a_sale_that_posts_tax_is_unsupported() {
    // provenance: derived — s.10(4): a composition taxpayer "shall not collect any tax".
    let mut vs = two_sales();
    vs.push(sale(
        9,
        date!(2026 - 01 - 20),
        vec![(GOODS, 100_000), (CGST_OUT, 9_000)],
    ));
    let w = working(&books(vs), CompositionCategory::Manufacturer);
    assert!(reason(&w.outward).contains("s.10(4)"));
}

#[test]
fn a_nil_rated_sale_is_unsupported() {
    // provenance: derived — whether a nil-rated supply is a taxable supply for Rule 7 sl.3 is not
    // decided from the sources read.
    let mut vs = two_sales();
    vs.push(sale(10, date!(2026 - 01 - 20), vec![(NIL, 100_000)]));
    let w = working(&books(vs), CompositionCategory::Manufacturer);
    assert!(reason(&w.outward).contains("nil"));
}

#[test]
fn an_inter_state_sale_is_unsupported() {
    // provenance: derived — Rule 7 measures turnover in the State; an inter-State supply is not
    // worked out.
    let mut vs = two_sales();
    let mut outside = sale(11, date!(2026 - 01 - 20), vec![(GOODS, 100_000)]);
    outside.place_of_supply = Some(state(MAHARASHTRA));
    vs.push(outside);
    let w = working(&books(vs), CompositionCategory::Manufacturer);
    assert!(reason(&w.outward).contains("inter-State"));
}

#[test]
fn a_post_dated_sale_in_the_quarter_is_unsupported() {
    // provenance: derived — a post-dated voucher is not yet in the books' figures.
    let mut vs = two_sales();
    let mut later = sale(12, date!(2026 - 03 - 20), vec![(GOODS, 100_000)]);
    later.status = VoucherStatus::PostDated;
    vs.push(later);
    let w = working(&books(vs), CompositionCategory::Manufacturer);
    assert!(reason(&w.outward).contains("post-dated"));
}

#[test]
fn an_advance_received_in_the_quarter_makes_row_1_unsupported() {
    // provenance: derived — instruction 2: advances are reported against the liability; the
    // engine does not work out tax on advances.
    let mut vs = two_sales();
    let mut line = cr(CUSTOMER, 100_000);
    line.bills = vec![BillAllocation {
        kind: BillRefKind::Advance,
        name: "ADV-1".to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::cr(Paise::new(100_000)),
    }]
    .into();
    vs.push(voucher(
        13,
        RECEIPT,
        date!(2026 - 02 - 01),
        CUSTOMER,
        vec![dr(FREIGHT, 100_000), line],
    ));
    let w = working(&books(vs), CompositionCategory::Manufacturer);
    assert!(reason(&w.outward).contains("advance"));
}

#[test]
fn row_2_is_nil_when_no_purchase_is_under_reverse_charge() {
    // provenance: derived — paper (HSN 4820) from a regular supplier is not a notified class of
    // packs/rcm.toml, so nothing attracts reverse charge.
    let mut vs = two_sales();
    vs.push(purchase(20, date!(2026 - 01 - 05), REG, PAPER, 500_000));
    let w = working(&books(vs), CompositionCategory::Manufacturer);
    assert_eq!(
        w.inward_reverse_charge,
        Outcome::Value(Cmp08Amounts::default())
    );
}

#[test]
fn a_reverse_charge_purchase_makes_row_2_unsupported() {
    // provenance: derived — s.10(1) keeps s.9(3) for a composition taxpayer, but the pack's
    // recipient conditions are not checked for one (packs/rcm.toml: "The engine never charges a
    // composition recipient").
    let mut vs = two_sales();
    let mut gta = purchase(21, date!(2026 - 01 - 05), REG, GTA, 1_000_000);
    gta.reverse_charge = true;
    gta.rare.supply_date = Some(date!(2026 - 01 - 05));
    vs.push(gta);
    let w = working(&books(vs), CompositionCategory::Manufacturer);
    assert!(reason(&w.inward_reverse_charge).contains("voucher 21"));
}

#[test]
fn a_pack_without_the_reverse_charge_classes_makes_row_2_unsupported() {
    // provenance: derived — without packs/rcm.toml the notified classes are unknown, so an
    // unmarked purchase of goods transport (SAC 9967) may be under reverse charge.
    let mut vs = two_sales();
    vs.push(purchase(24, date!(2026 - 01 - 05), REG, GTA, 1_000_000));
    let b = books(vs);
    let no_rcm = load_pack(SLABS)
        .unwrap()
        .merge(&load_pack(RULES).unwrap())
        .unwrap();
    let Outcome::Value(w) = build_cmp08(
        &b,
        &gstin(),
        QUARTER,
        CompositionCategory::Manufacturer,
        &no_rcm,
    )
    .unwrap() else {
        panic!("working unsupported")
    };
    assert!(reason(&w.inward_reverse_charge).contains("voucher 24"));
}

#[test]
fn a_purchase_entered_as_plain_lines_makes_row_2_unsupported() {
    // provenance: derived — its taxable lines cannot be told apart, so whether it attracts
    // reverse charge is not known.
    let mut vs = two_sales();
    let mut plain = purchase(25, date!(2026 - 01 - 05), REG, PAPER, 500_000);
    plain.mode = VoucherMode::AsVoucher;
    vs.push(plain);
    let w = working(&books(vs), CompositionCategory::Manufacturer);
    assert!(reason(&w.inward_reverse_charge).contains("voucher 25"));
}

#[test]
fn a_purchase_from_outside_india_makes_row_2_unsupported() {
    // provenance: derived — row 2 includes "import of services", which is not worked out.
    let mut vs = two_sales();
    vs.push(purchase(
        22,
        date!(2026 - 01 - 05),
        OVERSEAS,
        PAPER,
        500_000,
    ));
    let w = working(&books(vs), CompositionCategory::Manufacturer);
    assert!(reason(&w.inward_reverse_charge).contains("outside India"));
}

#[test]
fn a_debit_note_in_the_quarter_makes_row_2_unsupported() {
    // provenance: derived — table 3 is net of debit notes; whether one adjusts a reverse-charge
    // purchase is not worked out.
    let mut vs = two_sales();
    vs.push(voucher(
        23,
        DEBIT_NOTE,
        date!(2026 - 01 - 25),
        REG,
        vec![dr(REG, 100_000), cr(PAPER, 100_000)],
    ));
    let w = working(&books(vs), CompositionCategory::Manufacturer);
    assert!(reason(&w.inward_reverse_charge).contains("debit note"));
}

#[test]
fn row_3_is_unsupported_while_state_tax_is() {
    // provenance: derived — row 3 is rows 1 + 2 in every column; row 1's State/UT tax is not
    // worked out (the State GST rules were not read).
    let w = working(&books(two_sales()), CompositionCategory::Manufacturer);
    assert!(reason(&w.tax_payable).contains("State"));
}

#[test]
fn the_statement_is_due_on_the_18th_after_the_quarter() {
    // provenance: derived — Rule 62(1)(i): 18 April 2026.
    let w = working(&books(two_sales()), CompositionCategory::Manufacturer);
    assert_eq!(w.due, Outcome::Value(date!(2026 - 04 - 18)));
    assert_eq!(w.quarter.to(), date!(2026 - 03 - 31));
}

#[test]
fn a_regular_registration_has_no_cmp08() {
    // provenance: derived — CMP-08 is filed by a s.10 taxpayer (instruction 1).
    let mut b = books(two_sales());
    b.company.registrations = vec![registration(date!(2017 - 07 - 01), false)];
    let o = build_cmp08(
        &b,
        &gstin(),
        QUARTER,
        CompositionCategory::Manufacturer,
        &pack(),
    )
    .unwrap();
    assert!(reason(&o).contains("composition"));
}

#[test]
fn a_registration_that_starts_inside_the_quarter_is_unsupported() {
    // provenance: derived — the levy then covers only part of the quarter.
    let mut b = books(two_sales());
    b.company.registrations = vec![registration(date!(2026 - 02 - 01), true)];
    let o = build_cmp08(
        &b,
        &gstin(),
        QUARTER,
        CompositionCategory::Manufacturer,
        &pack(),
    )
    .unwrap();
    assert!(reason(&o).contains("2026-02-01"));
}

#[test]
fn a_date_that_does_not_start_a_quarter_is_an_error() {
    // provenance: derived — CMP-08 is a statement for a quarter (Rule 62(1)(i)).
    let b = books(two_sales());
    let e = build_cmp08(
        &b,
        &gstin(),
        date!(2026 - 02 - 01),
        CompositionCategory::Manufacturer,
        &pack(),
    );
    assert!(matches!(e, Err(GstError::Invalid { .. })));
}

#[test]
fn an_unknown_gstin_is_not_found() {
    // provenance: derived — the statement is for one of the company's registrations.
    let b = books(two_sales());
    // Fictional GSTIN of the sample's GSTR-2B files.
    let other = Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap();
    let e = build_cmp08(
        &b,
        &other,
        QUARTER,
        CompositionCategory::Manufacturer,
        &pack(),
    );
    assert!(matches!(e, Err(GstError::NotFound { .. })));
}

// ---------------------------------------------------------------------------------------------
// Round 4: State tax in Maharashtra, cess, s.170 rounding and the November 2026 layout.
//
// Sources, read 2026-11-28:
// * Maharashtra GST Rules, rule 7, consolidated "as on 23.11.2023" (mahagst.gov.in), its Table
//   substituted w.e.f. 1 April 2020 by Notification 50/2020 (GST-1020/C.R.68/Taxation-1): State
//   tax at half per cent of the turnover in the State (manufacturers), two and a half per cent of
//   it (Schedule II 6(b)), half per cent of the turnover of taxable supplies (any other s.10(1)
//   supplier), and "three percent. of the turnover of taxable supplies of goods and services in
//   the State" (s.10(2A)). CGST Rule 7 sl.4, after Corrigendum G.S.R. 412(E), is three per cent
//   of the "turnover of supplies".
// * GST (Compensation to States) Act s.8(1) proviso (taxinformation.cbic.gov.in): "no such cess
//   shall be leviable on supplies made by a taxable person who has decided to opt for
//   composition levy under section 10".
// * CGST Act s.170 (taxinformation.cbic.gov.in): tax payable "rounded off to the nearest rupee";
//   a part of fifty paise or more "shall be increased to one rupee", less "shall be ignored".
// * Notification 05/2026-Central Tax (26 Oct 2026, in force 1 Nov 2026), para 27: CMP-08
//   table 3 rows 1 "Outward supplies of Goods (including exempt supplies)", 1(a) services other
//   than through an ECO liable under s.9(5), 1(b) services through such an ECO, 2, 3 "Tax
//   payable (1+1(a)+2)"; instruction 3C: no tax on 1(b).

use ledgerly_gst::composition::Cmp08Layout;

/// A fictional GSTIN in Maharashtra (state code 27), check character worked out by the GSTIN
/// algorithm.
const MH_GSTIN: &str = "27ABCDE1234F1Z0";

/// The books moved to Maharashtra: registration, company, parties and places of supply.
fn in_maharashtra(mut b: Books) -> Books {
    let g = Gstin::parse(MH_GSTIN).unwrap();
    b.company.state = state(MAHARASHTRA);
    for r in &mut b.company.registrations {
        r.gstin = g.clone();
        r.state = state(MAHARASHTRA);
    }
    for l in b.masters.ledgers.values_mut() {
        if let Some(p) = &mut l.party {
            p.state = Some(state(MAHARASHTRA));
        }
    }
    for v in b.vouchers.values_mut() {
        v.place_of_supply = Some(state(MAHARASHTRA));
    }
    b
}

fn mh_working(b: &Books, quarter: Date, category: CompositionCategory) -> Cmp08Working {
    let g = Gstin::parse(MH_GSTIN).unwrap();
    match build_cmp08(b, &g, quarter, category, &pack()).unwrap() {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("working unsupported: {u:?}"),
    }
}

fn row_1(w: &Cmp08Working) -> &ledgerly_gst::composition::Cmp08Outward {
    match &w.outward {
        Outcome::Value(row) => row,
        Outcome::Unsupported(u) => panic!("row 1 unsupported: {u:?}"),
    }
}

#[test]
fn in_maharashtra_the_state_tax_is_rule_7_of_the_state_rules() {
    // provenance: derived — MGST rule 7 sl.1: 0.5% of the turnover in the State 1,20,000.00 =
    // 600.00; sl.3: 0.5% of the taxable 1,00,000.00 = 500.00.
    let b = in_maharashtra(books(two_sales()));
    let m = mh_working(&b, QUARTER, CompositionCategory::Manufacturer);
    assert_eq!(row_1(&m).state_ut, Outcome::Value(Paise::new(60_000)));
    let o = mh_working(&b, QUARTER, CompositionCategory::OtherSupplier);
    assert_eq!(row_1(&o).state_ut, Outcome::Value(Paise::new(50_000)));
}

#[test]
fn a_section_10_2a_persons_state_tax_in_maharashtra_is_on_its_taxable_turnover() {
    // provenance: derived — CGST Rule 7 sl.4: 3% of the turnover of supplies 1,20,000.00 =
    // 3,600.00; MGST rule 7 sl.4 (consolidated text): 3% of the turnover of taxable supplies
    // 1,00,000.00 = 3,000.00.
    let b = in_maharashtra(books(two_sales()));
    let w = mh_working(&b, QUARTER, CompositionCategory::Section10_2A);
    assert_eq!(row_1(&w).central, Outcome::Value(Paise::new(360_000)));
    assert_eq!(row_1(&w).state_ut, Outcome::Value(Paise::new(300_000)));
}

#[test]
fn state_tax_outside_maharashtra_names_the_rule_not_read() {
    // provenance: derived — only the Maharashtra GST Rules were read; Karnataka's were not.
    let w = working(&books(two_sales()), CompositionCategory::Manufacturer);
    let Outcome::Value(row) = &w.outward else {
        panic!("row 1 unsupported: {:?}", w.outward)
    };
    assert!(reason(&row.state_ut).contains("29"));
}

#[test]
fn no_cess_is_levied_on_a_composition_taxpayers_supplies() {
    // provenance: derived — Compensation Cess Act s.8(1) proviso.
    let w = working(&books(two_sales()), CompositionCategory::Manufacturer);
    let Outcome::Value(row) = &w.outward else {
        panic!("row 1 unsupported: {:?}", w.outward)
    };
    assert_eq!(row.cess, Outcome::Value(Paise::ZERO));
}

#[test]
fn row_3_in_maharashtra_is_rows_1_and_2_rounded_to_the_rupee() {
    // provenance: derived — 0.5% of 1,00,150.00 = 500.75; s.170: 75 paise is fifty or more, so
    // 501.00 = 50,100 paise for central and for State tax; row 2 is nil; cess nil (s.8(1)).
    let b = in_maharashtra(books(vec![sale(
        1,
        date!(2026 - 01 - 10),
        vec![(GOODS, 10_015_000)],
    )]));
    let w = mh_working(&b, QUARTER, CompositionCategory::Manufacturer);
    assert_eq!(row_1(&w).central, Outcome::Value(Paise::new(50_100)));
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
}

#[test]
fn fifty_paise_is_rounded_up_and_less_is_ignored() {
    // provenance: derived — s.170: 0.5% of 1,00,100.00 = 500.50, fifty paise, so 501.00;
    // 0.5% of 1,00,099.00 = 500.495, a part of 49.5 paise, ignored, so 500.00 (also a tax that
    // is not a whole number of paise is now rounded instead of refused).
    for (turnover, tax) in [(10_010_000, 50_100), (10_009_900, 50_000)] {
        let b = in_maharashtra(books(vec![sale(
            1,
            date!(2026 - 01 - 10),
            vec![(GOODS, turnover)],
        )]));
        let w = mh_working(&b, QUARTER, CompositionCategory::Manufacturer);
        let Outcome::Value(t) = &w.tax_payable else {
            panic!("row 3 unsupported: {:?}", w.tax_payable)
        };
        assert_eq!((t.central, t.state_ut), (Paise::new(tax), Paise::new(tax)));
    }
}

#[test]
fn until_september_2026_the_form_has_rows_1_and_2_only() {
    // provenance: derived — 05/2026-CT is in force from 1 November 2026; the statement for July
    // to September 2026 is due on 18 October 2026, before it.
    let w = working(&books(two_sales()), CompositionCategory::Manufacturer);
    assert_eq!(w.layout, Cmp08Layout::Original);
    assert_eq!(w.services, None);
    assert_eq!(w.services_eco, None);
}

#[test]
fn from_october_2026_goods_go_to_row_1_and_rows_1a_and_1b_are_nil_without_services() {
    // provenance: derived — 05/2026-CT para 27: row 1 is goods; with no service line the
    // services rows are nil; row 3 = 1 + 1(a) + 2: 0.5% of 1,00,000.00 = 500.00 each.
    let b = in_maharashtra(books(vec![sale(
        1,
        date!(2026 - 10 - 15),
        vec![(GOODS, 10_000_000)],
    )]));
    let w = mh_working(&b, date!(2026 - 10 - 01), CompositionCategory::Manufacturer);
    assert_eq!(w.layout, Cmp08Layout::ServicesSplit);
    assert_eq!(w.services, Some(Outcome::Value(Cmp08Amounts::default())));
    assert_eq!(
        w.services_eco,
        Some(Outcome::Value(Cmp08Amounts::default()))
    );
    assert_eq!(row_1(&w).value, Paise::new(10_000_000));
    assert_eq!(
        w.tax_payable,
        Outcome::Value(Cmp08Amounts {
            value: Paise::new(10_000_000),
            integrated: Paise::ZERO,
            central: Paise::new(50_000),
            state_ut: Paise::new(50_000),
            cess: Paise::ZERO,
        })
    );
    assert_eq!(w.due, Outcome::Value(date!(2027 - 01 - 18)));
}

#[test]
fn from_october_2026_a_service_line_makes_rows_1a_and_3_unsupported() {
    // provenance: derived — 1(a) excludes and 1(b) holds services through an ECO liable under
    // s.9(5); the books do not record whether a sale went through one.
    let b = in_maharashtra(books(vec![sale(
        1,
        date!(2026 - 10 - 15),
        vec![(GOODS, 10_000_000), (GTA, 500_000)],
    )]));
    let w = mh_working(&b, date!(2026 - 10 - 01), CompositionCategory::Manufacturer);
    let Some(services) = &w.services else {
        panic!("no row 1(a)")
    };
    assert!(reason(services).contains("electronic commerce operator"));
    assert!(matches!(w.tax_payable, Outcome::Unsupported(_)));
}

#[test]
fn from_october_2026_a_line_with_no_hsn_or_sac_is_unsupported() {
    // provenance: derived — row 1 is goods and row 1(a) services; a line with neither code
    // cannot be placed.
    let mut b = books(vec![sale(
        1,
        date!(2026 - 10 - 15),
        vec![(LedgerId(14), 10_000_000)],
    )]);
    let mut bare = classified(LedgerId(14), "482010", Taxability::Taxable, Some(18));
    if let Some(g) = &mut bare.gst {
        g.hsn = None;
    }
    b.masters.ledgers.insert(LedgerId(14), bare);
    let b = in_maharashtra(b);
    let w = mh_working(&b, date!(2026 - 10 - 01), CompositionCategory::Manufacturer);
    assert!(reason(&w.outward).contains("HSN"));
}

// ---------------------------------------------------------------------------------------------
// Round s110: a registration that changes type (the sources are in `registration_type`)

use ledgerly_core::{FinancialYear, Period};
use ledgerly_gst::compute::compute_voucher_tax;
use ledgerly_gst::gstr1::build_gstr1;
use ledgerly_gst::gstr3b::build_gstr3b;
use ledgerly_gst::gstr9::{Table4Row, build_gstr9};
use ledgerly_gst::registration_type::note_across_change;
use ledgerly_model::GstTypeChange;

/// The books, with the registration regular from `on` (it starts as composition).
fn regular_from(on: Date, vouchers: Vec<Voucher>) -> Books {
    let mut b = books(vouchers);
    let registration = b.company.registrations.first_mut().unwrap();
    registration.type_changes = vec![GstTypeChange {
        from: on,
        composition: false,
    }];
    b
}

/// The two sales of [`two_sales`] under composition, and 50,000.00 of taxable goods on 20 Feb.
fn three_sales() -> Vec<Voucher> {
    let mut all = two_sales();
    all.push(sale(3, date!(2026 - 02 - 20), vec![(GOODS, 5_000_000)]));
    all
}

fn month(from: Date, to: Date) -> Period {
    Period::new(from, to).unwrap()
}

#[test]
fn cmp_08_of_the_quarter_of_a_withdrawal_covers_the_days_before_it() {
    // derived: Rule 62(5), the period tax was paid under composition: 1 January to 14 February.
    // The sales of 10 January (1,00,000.00) and 10 February (20,000.00) are in it, the one of
    // 20 February is not. Rule 7 sl.1: 0.5% of 1,20,000.00 = 600.00 central tax. Due on the 18th
    // of the month after the quarter in which the withdrawal falls: 18 April 2026.
    let b = regular_from(date!(2026 - 02 - 15), three_sales());
    let w = working(&b, CompositionCategory::Manufacturer);
    assert_eq!(
        w.covers,
        month(date!(2026 - 01 - 01), date!(2026 - 02 - 14))
    );
    assert_eq!(w.quarter, month(QUARTER, date!(2026 - 03 - 31)));
    let Outcome::Value(row) = &w.outward else {
        panic!("{:?}", w.outward)
    };
    assert_eq!(row.value, Paise::new(12_000_000));
    assert_eq!(row.central, Outcome::Value(Paise::new(60_000)));
    assert_eq!(row.vouchers, vec![VoucherId(1), VoucherId(2)]);
    assert_eq!(w.due, Outcome::Value(date!(2026 - 04 - 18)));
}

#[test]
fn cmp_08_is_refused_for_a_quarter_that_is_regular_or_turns_composition() {
    // derived: s.10 taxpayers alone furnish it; a change to composition inside a quarter is not
    // one Rule 4(1) gives.
    let build = |b: &Books| {
        build_cmp08(
            b,
            &gstin(),
            QUARTER,
            CompositionCategory::Manufacturer,
            &pack(),
        )
        .unwrap()
    };
    let b = regular_from(QUARTER, vec![]);
    assert!(reason(&build(&b)).contains("not a composition one"));
    let mut b = books(vec![]);
    b.company.registrations[0].composition = false;
    b.company.registrations[0].type_changes = vec![GstTypeChange {
        from: date!(2026 - 02 - 01),
        composition: true,
    }];
    assert!(reason(&build(&b)).contains("2026-02-01"));
}

#[test]
fn gstr_1_and_gstr_3b_take_the_type_of_their_month_and_refuse_the_month_of_the_change() {
    // derived: s.37 and s.39(1) leave out a person paying tax under s.10; the month with the
    // change is refused, naming the date.
    let b = regular_from(date!(2026 - 02 - 15), three_sales());
    let january = month(date!(2026 - 01 - 01), date!(2026 - 01 - 31));
    let february = month(date!(2026 - 02 - 01), date!(2026 - 02 - 28));
    let march = month(date!(2026 - 03 - 01), date!(2026 - 03 - 31));
    let one = |p| build_gstr1(&b, &gstin(), p, &pack()).unwrap();
    let three_b = |p| build_gstr3b(&b, &gstin(), p, &pack(), None).unwrap();
    assert!(reason(&one(january)).contains("composition taxpayer"));
    assert!(reason(&three_b(january)).contains("composition taxpayers"));
    assert!(reason(&one(february)).contains("2026-02-15"));
    assert!(reason(&three_b(february)).contains("2026-02-15"));
    assert!(matches!(one(march), Outcome::Value(_)));
    assert!(matches!(three_b(march), Outcome::Value(_)));
}

#[test]
fn gstr_9_of_the_year_is_for_the_regular_months() {
    // derived: GST portal FAQ on GSTR-9: a taxpayer who opted out of composition in the year
    // files it for the period taxed at normal rates. Regular from 1 February: of the three
    // sales, those of 10 February (exempt, not in 4A) and 20 February (50,000.00) count, and
    // 18% of 50,000.00 is 4,500.00 central and 4,500.00 State tax.
    let year = FinancialYear {
        start: date!(2025 - 04 - 01),
    };
    let today = date!(2026 - 06 - 01);
    let build = |b: &Books| build_gstr9(b, &gstin(), year, today, &pack()).unwrap();
    // The invoice of 20 February posts that tax (round s111: Rule 46(l) and (m); a taxable sale
    // posted without it is a mismatch).
    let mut b = regular_from(date!(2026 - 02 - 01), three_sales());
    let mut sgst = ledger(SGST_OUT);
    sgst.tax = Some(TaxDetails {
        kind: TaxLedgerKind::Sgst,
        rate_percent: None,
    });
    b.masters.ledgers.insert(SGST_OUT, sgst);
    let taxed = vec![(GOODS, 5_000_000), (CGST_OUT, 450_000), (SGST_OUT, 450_000)];
    b.vouchers
        .insert(VoucherId(3), sale(3, date!(2026 - 02 - 20), taxed));
    let Outcome::Value(w) = build(&b) else {
        panic!("not worked out")
    };
    let Some(Outcome::Value(a)) = w.row4(Table4Row::A) else {
        panic!("{:?}", w.row4(Table4Row::A))
    };
    assert_eq!(a.taxable, Paise::new(5_000_000));
    assert_eq!(a.central, Paise::new(450_000));
    assert_eq!(a.state_ut, Paise::new(450_000));
    // A change inside a month refuses the year, naming the date.
    let refused = build(&regular_from(date!(2026 - 02 - 15), three_sales()));
    assert!(reason(&refused).contains("2026-02-15"));
}

#[test]
fn a_vouchers_tax_takes_the_type_of_its_own_day() {
    // derived: s.10(4), no tax collected under composition; after the change 18% of 50,000.00.
    let b = regular_from(date!(2026 - 02 - 15), three_sales());
    let tax = |id: u64| {
        let v = b.vouchers.get(&VoucherId(id)).unwrap();
        let pack = pack();
        let Outcome::Value(rules) = pack.for_time_of_supply(v.date) else {
            panic!("no rules")
        };
        compute_voucher_tax(v, &b.masters, &rules, &b.company).unwrap()
    };
    assert!(reason(&tax(1)).contains("composition"));
    let Outcome::Value(after) = tax(3) else {
        panic!("not worked out")
    };
    assert_eq!(after.totals.cgst, Paise::new(450_000));
}

#[test]
fn a_credit_note_on_a_supply_of_the_other_type_is_held_back() {
    // derived: s.34(1) gives the note on a tax invoice; the sale of 10 January was a bill of
    // supply with no tax, the one of 20 February a taxed one.
    let note = |reference: Option<&str>| {
        let mut n = credit_note(9, date!(2026 - 03 - 05), GOODS, 100_000);
        n.reference = reference.map(Into::into);
        n
    };
    let b = regular_from(date!(2026 - 02 - 15), three_sales());
    let held = note_across_change(&b, &note(Some("1"))).unwrap();
    assert!(held.contains("2026-01-10"), "{held}");
    let unknown = note_across_change(&b, &note(None)).unwrap();
    assert!(unknown.contains("2026-02-15"), "{unknown}");
    assert_eq!(note_across_change(&b, &note(Some("3"))), None);
    // With no change recorded nothing is held back.
    assert_eq!(note_across_change(&books(three_sales()), &note(None)), None);
}
