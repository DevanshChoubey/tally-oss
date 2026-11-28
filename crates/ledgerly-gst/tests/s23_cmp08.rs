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

use std::collections::BTreeMap;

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
    }
}

fn classified(id: LedgerId, code: &str, taxability: Taxability, percent: Option<i64>) -> Ledger {
    let mut l = ledger(id);
    l.gst = Some(GstClassification {
        hsn: Some(Hsn::parse(code).unwrap()),
        taxability,
        rate_percent: percent.map(|p| Rate(Decimal::new(p, 0))),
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
        },
        active: true,
        tally: None,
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
        ineligible_itc: None,
        ledger,
        amount: SignedAmount::dr(Paise::new(paise)),
        bills: vec![],
        cost: vec![],
        bank: None,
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
        number: Some(id.to_string()),
        series: None,
        date: on,
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: Some(party),
        place_of_supply: Some(state(KARNATAKA)),
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: String::new(),
        ledger_lines: lines,
        inventory_lines: vec![],
        gst: None,
        tally: None,
        extra: BTreeMap::new(),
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
        postings: vec![],
        stock_moves: vec![],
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
    assert!(reason(&w.outward).contains("ledger 12"));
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
    }];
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
    gta.supply_date = Some(date!(2026 - 01 - 05));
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
