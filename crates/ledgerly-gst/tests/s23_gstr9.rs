//! S23: GSTR-9 tables 4, 5 and 17 for FY 2025-26, worked out from the twelve GSTR-1 months.
//!
//! Provenance: `derived` by hand in each test from FORM GSTR-9 as substituted by Notification
//! 74/2018-Central Tax (rows 4A-4N and 5A-5N, table 17, and their instructions; read 2026-11-29)
//! and Notification 12/2024-Central Tax para 39 (rows 4G1 and 5C1; read 2026-11-29). The 4A
//! instruction: supplies to unregistered persons "net of credit notes or debit notes"; 4B: supplies
//! to registered persons, "Details of debit and credit notes are to be mentioned separately"; 4I:
//! "credit notes issued in respect of B to B supplies (4B) ..."; table 17: "Table 12 of FORM GSTR-1
//! may be used", "Quantity is to be reported net of returns". The fixtures are those of
//! `g8_gstr1.rs` (GST 2.0 slabs, 18 per cent from 22 Sep 2025), with every voucher dated after
//! that day. Expected figures are hand arithmetic; none is copied from the engine.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::format_push_string,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fs;
use std::path::PathBuf;

use ledgerly_core::{
    CompanyId, Date, Decimal, FinancialYear, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Qty,
    Rate, SignedAmount, StateCode, StockItemId, UnitId, VoucherId, VoucherTypeId,
};
use ledgerly_gst::gstr9::{Gstr9Amounts, Gstr9Working, Table4Row, Table5Row, build_gstr9};
use ledgerly_gst::pack::{RulePack, load_pack};
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, GstClassification, GstHistory,
    GstRegistration, InventoryLine, Ledger, Masters, NegativeStockPolicy, NumberingConfig,
    NumberingMethod, PartyDetails, RegistrationType, RestartPeriod, StockItem, Taxability, Unit,
    UnitKind, ValuationMethod, Voucher, VoucherMode, VoucherStatus, VoucherType,
};
use time::macros::date;

const KARNATAKA: u8 = 29;
const GUJARAT: u8 = 24;

/// Fictional GSTIN from the core test vectors (Karnataka): the company's own registration.
const OWN_GSTIN: &str = "29ABCDE1234F1ZW";
/// Fictional GSTIN from the formats test vectors (Gujarat): a registered recipient.
const BUYER_GSTIN: &str = "24AAACB1111C1ZT";

const ITEM: StockItemId = StockItemId(1);
const SALES_LEDGER: LedgerId = LedgerId(10);
const REGISTERED: LedgerId = LedgerId(11);
const REGISTERED_NO_GSTIN: LedgerId = LedgerId(12);
const UNREGISTERED: LedgerId = LedgerId(13);

const SALES: VoucherTypeId = VoucherTypeId(1);
const CREDIT_NOTE: VoucherTypeId = VoucherTypeId(2);
const PURCHASE: VoucherTypeId = VoucherTypeId(3);

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn gstin(text: &str) -> Gstin {
    Gstin::parse(text).unwrap()
}

fn paise(n: i64) -> Paise {
    Paise::new(n)
}

fn rate(percent: i64) -> Rate {
    Rate(Decimal::new(percent, 0))
}

// ---------------------------------------------------------------------------------------------
// Fixtures

/// The real slab pack plus the two GSTR-1 entries, each only when asked for.
fn pack(threshold_rupees: Option<&str>, credit_note_treatment: Option<&str>) -> RulePack {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("packs")
        .join("rates-slabs.toml");
    let mut text = fs::read_to_string(path).unwrap();
    if let Some(t) = threshold_rupees {
        text.push_str(&format!(
            "\n[[entry]]\nid = \"gstr1.b2cl_threshold\"\neffective_from = \"2024-08-01\"\nlegal_ref = \"fixture for the G8 tests\"\n[entry.params]\ninvoice_value_rupees = \"{t}\"\n"
        ));
    }
    if let Some(t) = credit_note_treatment {
        text.push_str(&format!(
            "\n[[entry]]\nid = \"gstr1.hsn_credit_notes\"\neffective_from = \"2024-08-01\"\nlegal_ref = \"fixture for the G8 tests\"\n[entry.params]\ntreatment = \"{t}\"\n"
        ));
    }
    load_pack(&text).unwrap()
}

fn full_pack() -> RulePack {
    pack(Some("100000"), Some("net"))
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
        registrations: vec![GstRegistration {
            gstin: gstin(OWN_GSTIN),
            state: state(KARNATAKA),
            effective_from: date!(2017 - 07 - 01),
            composition: false,
            type_changes: Vec::new(),
            address: None,
        }],
        fy_start: date!(2025 - 04 - 01),
        books_begin: date!(2025 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features {
            gst: true,
            inventory: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Warn,
        keyboard_preset: None,
    }
}

fn party_ledger(
    id: LedgerId,
    registration: RegistrationType,
    gstin_text: Option<&str>,
    code: u8,
) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: format!("Party {}", id.0),
        aliases: vec![],
        group: Some(GroupId(1)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: Some(PartyDetails {
            registration,
            gstin: gstin_text.map(gstin),
            pan: None,
            state: Some(state(code)),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn voucher_type(id: VoucherTypeId, base: BaseVoucherKind, name: &str) -> VoucherType {
    VoucherType {
        id,
        name: name.to_owned(),
        base,
        abbreviation: name.to_owned(),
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

#[expect(
    clippy::too_many_lines,
    reason = "the fixture lists every master the tests use"
)]
fn masters() -> Masters {
    let mut m = Masters::default();
    m.voucher_types
        .insert(SALES, voucher_type(SALES, BaseVoucherKind::Sales, "Sales"));
    m.voucher_types.insert(
        CREDIT_NOTE,
        voucher_type(CREDIT_NOTE, BaseVoucherKind::CreditNote, "Credit Note"),
    );
    m.voucher_types.insert(
        PURCHASE,
        voucher_type(PURCHASE, BaseVoucherKind::Purchase, "Purchase"),
    );
    m.units.insert(
        UnitId(1),
        Unit {
            id: UnitId(1),
            symbol: "pcs".to_owned(),
            formal_name: "Pieces".to_owned(),
            decimals: 0,
            kind: UnitKind::Simple,
            uqc: Some("PCS".to_owned()),
            tally: None,
        },
    );
    m.stock_items.insert(
        ITEM,
        StockItem {
            ineligible_itc: None,
            id: ITEM,
            name: "Widget".to_owned(),
            aliases: vec![],
            group: None,
            unit: UnitId(1),
            alt_unit: None,
            hsn: Some(Hsn::parse("8471").unwrap()),
            gst_history: vec![GstHistory {
                effective_from: date!(2025 - 09 - 22),
                taxability: Taxability::Taxable,
                rate_percent: Some(rate(18)),
            }],
            valuation: ValuationMethod::AverageCost,
            batches_enabled: false,
            track_mfg_date: false,
            use_expiry_dates: false,
            reverse_charge: false,
            opening: vec![],
            standard_costs: vec![],
            tally: None,
            prices: Vec::new(),
            standard_prices: Vec::new(),
            boms: Vec::new(),
        },
    );
    m.ledgers.insert(
        SALES_LEDGER,
        Ledger {
            ineligible_itc: None,
            gst: Some(GstClassification {
                hsn: None,
                taxability: Taxability::Taxable,
                rate_percent: Some(rate(5)),
                nature: None,
                reverse_charge: false,
            }),
            party: None,
            ..party_ledger(SALES_LEDGER, RegistrationType::Regular, None, KARNATAKA)
        },
    );
    m.ledgers.insert(
        REGISTERED,
        party_ledger(
            REGISTERED,
            RegistrationType::Regular,
            Some(BUYER_GSTIN),
            GUJARAT,
        ),
    );
    m.ledgers.insert(
        REGISTERED_NO_GSTIN,
        party_ledger(
            REGISTERED_NO_GSTIN,
            RegistrationType::Regular,
            None,
            GUJARAT,
        ),
    );
    m.ledgers.insert(
        UNREGISTERED,
        party_ledger(UNREGISTERED, RegistrationType::Unregistered, None, GUJARAT),
    );
    m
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

fn voucher(id: u64, type_id: VoucherTypeId, number: &str, party: LedgerId, pos: u8) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id,
        number: Some(number.to_owned().into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2025 - 10 - 15),
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: Some(party),
        place_of_supply: Some(state(pos)),
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![].into(),
        inventory_lines: vec![].into(),
        gst: None,
        tally: None,
    }
}

fn inv_line(amount_paise: i64) -> InventoryLine {
    InventoryLine {
        refs: ledgerly_model::LineRefs::default(),
        item: ITEM,
        qty: Qty(Decimal::ONE),
        unit: UnitId(1),
        rate: Rate(Decimal::new(amount_paise, 2)),
        discount_percent: None,
        amount: paise(amount_paise),
        ledger: Some(SALES_LEDGER),
        godowns: vec![],
    }
}

/// A sales voucher with one inventory line per amount (in paise).
fn sale(id: u64, number: &str, party: LedgerId, pos: u8, amounts: &[i64]) -> Voucher {
    Voucher {
        inventory_lines: amounts.iter().map(|a| inv_line(*a)).collect(),
        ..voucher(id, SALES, number, party, pos)
    }
}

/// An unregistered buyer in Karnataka, the company's own State: an intra-State B2CS sale.
const LOCAL_UNREGISTERED: LedgerId = LedgerId(15);

fn books_with(vouchers: Vec<Voucher>) -> Books {
    let mut b = books(vouchers);
    b.masters.ledgers.insert(
        LOCAL_UNREGISTERED,
        party_ledger(
            LOCAL_UNREGISTERED,
            RegistrationType::Unregistered,
            None,
            KARNATAKA,
        ),
    );
    b
}

fn dated(mut v: Voucher, on: Date) -> Voucher {
    v.date = on;
    v
}

fn fy() -> FinancialYear {
    FinancialYear::april(2025).unwrap()
}

fn working(books: &Books, today: Date) -> Outcome<Gstr9Working> {
    build_gstr9(books, &gstin(OWN_GSTIN), fy(), today, &full_pack()).unwrap()
}

fn value(w: &Outcome<Gstr9Working>) -> &Gstr9Working {
    match w {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("unexpected Unsupported: {u:?}"),
    }
}

fn four(w: &Gstr9Working, row: Table4Row) -> Gstr9Amounts {
    match w.row4(row).unwrap() {
        Outcome::Value(a) => *a,
        Outcome::Unsupported(u) => panic!("{} unsupported: {u:?}", row.code()),
    }
}

fn five(w: &Gstr9Working, row: Table5Row) -> Paise {
    match w.row5(row).unwrap() {
        Outcome::Value(p) => *p,
        Outcome::Unsupported(u) => panic!("{} unsupported: {u:?}", row.code()),
    }
}

/// A B2B sale in October, a B2CS sale in January and a credit note to the B2B buyer in February.
fn year_books() -> Books {
    let mut note = voucher(3, CREDIT_NOTE, "CN-1", REGISTERED, GUJARAT);
    note.inventory_lines = vec![inv_line(100_000)].into();
    books_with(vec![
        dated(
            sale(1, "INV-1", REGISTERED, GUJARAT, &[1_000_000]),
            date!(2025 - 10 - 15),
        ),
        dated(
            sale(2, "INV-2", LOCAL_UNREGISTERED, KARNATAKA, &[200_000]),
            date!(2026 - 01 - 10),
        ),
        dated(note, date!(2026 - 02 - 05)),
    ])
}

#[test]
fn a_year_that_has_not_ended_has_no_annual_return() {
    // provenance: derived. The annual return is for the financial year, 1 April 2025 to
    // 31 March 2026 (CGST Act s.44, Rule 80); on 31 March 2026 the year has not ended.
    let b = year_books();
    assert!(matches!(
        working(&b, date!(2026 - 03 - 31)),
        Outcome::Unsupported(_)
    ));
    assert!(matches!(
        working(&b, date!(2026 - 04 - 01)),
        Outcome::Value(_)
    ));
}

#[test]
fn table_4_adds_up_the_months_and_keeps_credit_notes_in_4i() {
    // provenance: derived.
    // 4B: INV-1 to a registered buyer in Gujarat, inter-State: Rs 10,000.00 = 1,000,000 paise,
    //     IGST 18% = 180,000 paise.
    // 4A: INV-2 to an unregistered buyer in Karnataka, intra-State (B2CS): 200,000 paise,
    //     CGST 9% = 18,000 and SGST 9% = 18,000.
    // 4I: CN-1 to the registered buyer, 100,000 paise, IGST 18% = 18,000: kept apart from 4B.
    // 4C to 4F: no export, SEZ, deemed export or advance in the year: nil.
    let w = working(&year_books(), date!(2026 - 11 - 21));
    let w = value(&w);
    assert_eq!(
        four(w, Table4Row::B),
        Gstr9Amounts {
            taxable: Paise::new(1_000_000),
            integrated: Paise::new(180_000),
            ..Gstr9Amounts::default()
        }
    );
    assert_eq!(
        four(w, Table4Row::A),
        Gstr9Amounts {
            taxable: Paise::new(200_000),
            central: Paise::new(18_000),
            state_ut: Paise::new(18_000),
            ..Gstr9Amounts::default()
        }
    );
    assert_eq!(
        four(w, Table4Row::I),
        Gstr9Amounts {
            taxable: Paise::new(100_000),
            integrated: Paise::new(18_000),
            ..Gstr9Amounts::default()
        }
    );
    for row in [
        Table4Row::C,
        Table4Row::D,
        Table4Row::E,
        Table4Row::F,
        Table4Row::J,
    ] {
        assert_eq!(four(w, row), Gstr9Amounts::default(), "{}", row.code());
    }
    // 4G is GSTR-3B table 3.1(d), and GSTR-3B is not worked out for February 2026, the month of
    // CN-1: the note names no original invoice, so whether CGST Act s.34(2) still lets it reduce
    // tax is not known (its 3.1(a), below zero, no longer refuses the month since round s111). So
    // 4G is not worked out either. 4G1 needs the e-commerce operator, 4K and 4L what was filed; the
    // sub-totals that add them up are not worked out either.
    for row in [
        Table4Row::G,
        Table4Row::G1,
        Table4Row::H,
        Table4Row::K,
        Table4Row::L,
        Table4Row::M,
        Table4Row::N,
    ] {
        assert!(
            matches!(w.row4(row), Some(Outcome::Unsupported(_))),
            "{}",
            row.code()
        );
    }
}

#[test]
fn without_notes_or_reverse_charge_purchases_4g_is_nil() {
    // provenance: derived. With CN-1 left out, every month's GSTR-3B is worked out and none has a
    // purchase, so 3.1(d) is nil in each and 4G, its sum, is nil.
    let mut b = year_books();
    b.vouchers.remove(&VoucherId(3));
    let w = working(&b, date!(2026 - 11 - 21));
    assert_eq!(four(value(&w), Table4Row::G), Gstr9Amounts::default());
}

#[test]
fn table_5_and_17_from_the_months() {
    // provenance: derived. No export, SEZ, reverse-charge, exempt, nil-rated or non-GST supply:
    // 5A to 5F are nil, and 5C1 is nil because every line is goods (HSN 8471), and s.9(5) covers
    // notified services only; so 5G = 0. Table 17, one row for 8471, PCS, 18%: quantity
    // 1 + 1 - 1 = 1 (net of the return on CN-1), taxable 1,000,000 + 200,000 - 100,000 =
    // 1,100,000, IGST 180,000 - 18,000 = 162,000, CGST 18,000, SGST 18,000.
    let w = working(&year_books(), date!(2026 - 11 - 21));
    let w = value(&w);
    for row in [
        Table5Row::A,
        Table5Row::B,
        Table5Row::C,
        Table5Row::C1,
        Table5Row::D,
        Table5Row::E,
        Table5Row::F,
        Table5Row::G,
        Table5Row::H,
        Table5Row::I,
    ] {
        assert_eq!(five(w, row), Paise::ZERO, "{}", row.code());
    }
    for row in [
        Table5Row::J,
        Table5Row::K,
        Table5Row::L,
        Table5Row::M,
        Table5Row::N,
    ] {
        assert!(
            matches!(w.row5(row), Some(Outcome::Unsupported(_))),
            "{}",
            row.code()
        );
    }
    let rows = match &w.table17 {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(rows.len(), 1);
    let r = rows.first().unwrap();
    assert_eq!(r.hsn.as_str(), "8471");
    assert_eq!(r.uqc, "PCS");
    assert_eq!(r.rate, rate(18));
    assert_eq!(r.qty, Qty(Decimal::ONE));
    assert_eq!(r.taxable, Paise::new(1_100_000));
    assert_eq!(r.integrated, Paise::new(162_000));
    assert_eq!(r.central, Paise::new(18_000));
    assert_eq!(r.state_ut, Paise::new(18_000));
}

#[test]
fn a_month_with_a_voucher_gstr1_cannot_place_refuses_the_year() {
    // provenance: derived. A sale to a registered party with no GSTIN cannot be placed in GSTR-1
    // (its B2B row is keyed by the GSTIN), so November 2025 is incomplete and the year is not
    // added up: a partial sum would be a wrong annual figure.
    let mut b = year_books();
    let stray = dated(
        sale(9, "INV-9", REGISTERED_NO_GSTIN, GUJARAT, &[50_000]),
        date!(2025 - 11 - 03),
    );
    b.vouchers.insert(stray.id, stray);
    match working(&b, date!(2026 - 11 - 21)) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("November 2025"), "{u:?}"),
        Outcome::Value(_) => panic!("a year with an incomplete month was added up"),
    }
}

#[test]
fn books_that_begin_inside_the_year_do_not_hold_it() {
    // provenance: derived. Books beginning on 1 October 2025 hold no record of April to
    // September, so the year's tables cannot be worked out from them.
    let mut b = year_books();
    b.company.books_begin = date!(2025 - 10 - 01);
    assert!(matches!(
        working(&b, date!(2026 - 11 - 21)),
        Outcome::Unsupported(_)
    ));
}

#[test]
fn a_credit_note_on_exempt_goods_is_in_5h_and_5d_is_before_it() {
    // provenance: derived. Instruction to row 5H: "Aggregate value of credit notes issued in respect
    // of supplies declared in 5A, 5B, 5C, 5D, 5E and 5F shall be declared here" (FORM GSTR-9, CGST
    // Rules Part B, https://cbic-gst.gov.in/pdf/CGST-Rules-2017-Part-B-Forms.pdf, read 2026-12-25);
    // the option to give 5A to 5F net of them was for the years to 2023-24. Grain of 300,000 paise
    // sold in October 2025 and 100,000 taken back in February 2026: 5D 300,000 and 5H 100,000, with
    // 5G the sum of 5A to 5F = 300,000. Table 17 is not short of any code.
    const GRAIN: StockItemId = StockItemId(2);
    let mut b = year_books();
    let mut grain = b.masters.stock_items.get(&ITEM).cloned().unwrap();
    grain.id = GRAIN;
    "Grain".clone_into(&mut grain.name);
    grain.hsn = Some(Hsn::parse("1001").unwrap());
    for h in &mut grain.gst_history {
        h.taxability = Taxability::Exempt;
        h.rate_percent = None;
    }
    b.masters.stock_items.insert(GRAIN, grain);
    let of_grain = |amount: i64| {
        let mut line = inv_line(amount);
        line.item = GRAIN;
        line
    };
    let mut sold = voucher(4, SALES, "INV-4", REGISTERED, GUJARAT);
    sold.inventory_lines = vec![of_grain(300_000)].into();
    let mut note = dated(
        voucher(5, CREDIT_NOTE, "CN-2", REGISTERED, GUJARAT),
        date!(2026 - 02 - 10),
    );
    note.reference = Some("INV-4".to_owned().into());
    note.reference_date = Some(date!(2025 - 10 - 15));
    note.inventory_lines = vec![of_grain(100_000)].into();
    b.vouchers.insert(sold.id, sold);
    b.vouchers.insert(note.id, note);
    let w = working(&b, date!(2026 - 11 - 21));
    let w = value(&w);
    assert_eq!(five(w, Table5Row::D), Paise::new(300_000));
    assert_eq!(five(w, Table5Row::G), Paise::new(300_000));
    assert_eq!(five(w, Table5Row::H), Paise::new(100_000));
    assert!(matches!(w.table17, Outcome::Value(_)));
}
