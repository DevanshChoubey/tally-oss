//! Round s110: GSTR-9 rows 4G1 and 5C1, the supplies through an e-commerce operator on which the
//! operator pays the tax (CGST Act s.9(5)).
//!
//! Provenance: derived by hand in each test from notification 12/2024-Central Tax para 39 (read
//! 2026-12-21, <https://gstcouncil.gov.in/sites/default/files/2024-09/central-tax-12-2024-11072024.pdf>):
//! 4G1 "[E-commerce operator to report]" from GSTR-1 Table 15, 4H "Sub-total (A to G1 above)", 5C1
//! "[Supplier to report]" from Table 14(b). The books are those of `s99_ecommerce_gstr1.rs`: a
//! company in Karnataka, buyers in Gujarat, everything at 18 percent (IGST).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fs;
use std::path::PathBuf;

use ledgerly_core::{
    CompanyId, Date, Decimal, FinancialYear, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Qty,
    Rate, SignedAmount, StateCode, StockItemId, UnitId, VoucherId, VoucherTypeId,
};
use ledgerly_gst::gstr9::{
    Gstr9Amounts, Gstr9Working, Table4Row, Table5Row, build_gstr9_with_facts,
};
use ledgerly_gst::pack::{RulePack, load_pack};
use ledgerly_gst::return_facts::ReturnFacts;
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EcommerceSection, EcommerceSupply, EntityKind,
    Features, GstHistory, GstRegistration, InventoryLine, Ledger, Masters, NegativeStockPolicy,
    NumberingConfig, NumberingMethod, PartyDetails, RegistrationType, RestartPeriod, StockItem,
    Taxability, Unit, UnitKind, ValuationMethod, Voucher, VoucherMode, VoucherStatus, VoucherType,
};
use time::macros::date;

const KARNATAKA: u8 = 29;
const GUJARAT: u8 = 24;
const OWN_GSTIN: &str = "29ABCDE1234F1ZW";
/// Two fictional TCS registrations, as in `s99_ecommerce_gstr1.rs`.
const OPERATOR_A_GSTIN: &str = "29AABCB1234C1CL";
const OPERATOR_B_GSTIN: &str = "27AAGCM5678D1CJ";

const GOODS: StockItemId = StockItemId(1);
const SERVICE: StockItemId = StockItemId(2);
const SALES_LEDGER: LedgerId = LedgerId(10);
const BUYER: LedgerId = LedgerId(13);
const OPERATOR_A: LedgerId = LedgerId(30);
const OPERATOR_B: LedgerId = LedgerId(31);

const SALES: VoucherTypeId = VoucherTypeId(1);
const CREDIT_NOTE: VoucherTypeId = VoucherTypeId(2);

/// The blocked-credit entries GSTR-3B reads (the working must read every entry it is given).
const BLOCKED_ENTRIES: &str = "[[entry]]\nid = \"itc.blocked.motor_vehicles\"\neffective_from = \"2017-07-01\"\nlegal_ref = \"CGST Act s.17(5)(a)\"\n\
     [entry.params]\nsection = \"17(5)(a)\"\nhsn_prefixes = \"8703\"\n\
     [[entry]]\nid = \"itc.blocked.vessels_aircraft\"\neffective_from = \"2017-07-01\"\nlegal_ref = \"CGST Act s.17(5)(aa)\"\n\
     [entry.params]\nsection = \"17(5)(aa)\"\nhsn_prefixes = \"8802\"\n\
     [[entry]]\nid = \"itc.blocked.food_beverages\"\neffective_from = \"2017-07-01\"\nlegal_ref = \"CGST Act s.17(5)(b)\"\n\
     [entry.params]\nsection = \"17(5)(b)\"\nhsn_prefixes = \"9963\"\n";

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn gstin(text: &str) -> Gstin {
    Gstin::parse(text).unwrap()
}

fn paise(n: i64) -> Paise {
    Paise::new(n)
}

fn pack() -> RulePack {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("packs")
        .join("rates-slabs.toml");
    let mut text = fs::read_to_string(path).unwrap();
    text.push_str(
        "\n[[entry]]\nid = \"gstr1.b2cl_threshold\"\neffective_from = \"2024-08-01\"\nlegal_ref = \"fixture for the s99 tests\"\n[entry.params]\ninvoice_value_rupees = \"250000\"\n",
    );
    text.push_str(
        "\n[[entry]]\nid = \"gstr1.hsn_credit_notes\"\neffective_from = \"2024-08-01\"\nlegal_ref = \"fixture for the s99 tests\"\n[entry.params]\ntreatment = \"net\"\n",
    );
    text.push_str(BLOCKED_ENTRIES);
    load_pack(&text).unwrap()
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

fn party_ledger(id: LedgerId, registration: RegistrationType, operator: Option<&str>) -> Ledger {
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
            gstin: None,
            pan: None,
            state: Some(state(GUJARAT)),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: operator.map(gstin),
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

fn item(id: StockItemId, name: &str, hsn: &str) -> StockItem {
    StockItem {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: vec![],
        group: None,
        unit: UnitId(1),
        alt_unit: None,
        hsn: Some(Hsn::parse(hsn).unwrap()),
        gst_history: vec![GstHistory {
            effective_from: date!(2025 - 09 - 22),
            taxability: Taxability::Taxable,
            rate_percent: Some(Rate(Decimal::new(18, 0))),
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
    }
}

fn masters() -> Masters {
    let mut m = Masters::default();
    for (id, base, name) in [
        (SALES, BaseVoucherKind::Sales, "Sales"),
        (CREDIT_NOTE, BaseVoucherKind::CreditNote, "Credit Note"),
    ] {
        m.voucher_types.insert(id, voucher_type(id, base, name));
    }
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
    m.stock_items.insert(GOODS, item(GOODS, "Widget", "8471"));
    m.stock_items.insert(SERVICE, item(SERVICE, "Stay", "9963"));
    m.ledgers.insert(
        SALES_LEDGER,
        Ledger {
            party: None,
            ..party_ledger(SALES_LEDGER, RegistrationType::Regular, None)
        },
    );
    for (id, registration, operator) in [
        (BUYER, RegistrationType::Unregistered, None),
        (
            OPERATOR_A,
            RegistrationType::Regular,
            Some(OPERATOR_A_GSTIN),
        ),
        (
            OPERATOR_B,
            RegistrationType::Regular,
            Some(OPERATOR_B_GSTIN),
        ),
    ] {
        m.ledgers
            .insert(id, party_ledger(id, registration, operator));
    }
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

fn line(item: StockItemId, amount_paise: i64) -> InventoryLine {
    InventoryLine {
        refs: ledgerly_model::LineRefs::default(),
        item,
        qty: Qty(Decimal::ONE),
        unit: UnitId(1),
        rate: Rate(Decimal::new(amount_paise, 2)),
        discount_percent: None,
        amount: paise(amount_paise),
        ledger: Some(SALES_LEDGER),
        godowns: vec![],
    }
}

/// A voucher of one line, dated `on`, to the unregistered buyer, with place of supply `pos`.
fn make(id: u64, type_id: VoucherTypeId, number: &str, on: Date) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id,
        number: Some(number.to_owned().into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: Some(BUYER),
        place_of_supply: Some(state(GUJARAT)),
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

/// A sale to Gujarat of `amount` paise of `what`; `operator` pays the tax on it when given.
fn sale(id: u64, on: Date, what: StockItemId, amount: i64, operator: Option<LedgerId>) -> Voucher {
    let mut v = make(id, SALES, &format!("S/{id}"), on);
    v.inventory_lines = vec![line(what, amount)].into();
    v.rare.ecommerce = operator.map(|operator| EcommerceSupply {
        operator,
        section: EcommerceSection::Pays95,
    });
    v
}

/// A credit note of `amount` paise on the service invoice `reference`.
fn note(id: u64, on: Date, amount: i64, reference: &str) -> Voucher {
    let mut n = make(id, CREDIT_NOTE, &format!("CN/{id}"), on);
    n.inventory_lines = vec![line(SERVICE, amount)].into();
    n.reference = Some(reference.to_owned().into());
    n
}

fn working(books: &Books, pays_as_operator: Option<bool>) -> Gstr9Working {
    let facts = ReturnFacts {
        pays_as_operator,
        ..ReturnFacts::default()
    };
    let year = FinancialYear::april(2025).unwrap();
    let today = date!(2026 - 06 - 01);
    match build_gstr9_with_facts(books, &gstin(OWN_GSTIN), year, today, &pack(), &facts).unwrap() {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("unexpected Unsupported: {u:?}"),
    }
}

fn integrated(taxable: i64, tax: i64) -> Outcome<Gstr9Amounts> {
    Outcome::Value(Gstr9Amounts {
        taxable: paise(taxable),
        integrated: paise(tax),
        ..Gstr9Amounts::default()
    })
}

fn reason<T: std::fmt::Debug>(row: Option<&Outcome<T>>) -> &str {
    match row {
        Some(Outcome::Unsupported(u)) => &u.reason,
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

/// January: a service of 500,000 through B and a note of 100,000 on it, and goods of 700,000
/// through nobody. February: a service of 300,000 through A.
fn year_books() -> Books {
    books(vec![
        sale(1, date!(2026 - 01 - 15), SERVICE, 500_000, Some(OPERATOR_B)),
        note(2, date!(2026 - 01 - 20), 100_000, "S/1"),
        sale(3, date!(2026 - 01 - 15), GOODS, 700_000, None),
        sale(4, date!(2026 - 02 - 10), SERVICE, 300_000, Some(OPERATOR_A)),
    ])
}

#[test]
fn row_5c1_adds_up_table_14b_of_the_months() {
    // derived: Table 14(b) is 500,000 - 100,000 = 400,000 in January and 300,000 in February, so
    // 5C1 is 700,000 paise. 5A to 5F are nil, so 5G is 700,000 too. The goods of 700,000 are 4A
    // with IGST 18% = 126,000; the services are in no row of table 4.
    let w = working(&year_books(), Some(false));
    assert_eq!(w.row5(Table5Row::C1), Some(&Outcome::Value(paise(700_000))));
    assert_eq!(w.row5(Table5Row::G), Some(&Outcome::Value(paise(700_000))));
    assert_eq!(w.row4(Table4Row::A), Some(&integrated(700_000, 126_000)));
    assert_eq!(w.row5(Table5Row::H), Some(&Outcome::Value(Paise::ZERO)));
}

#[test]
fn a_company_that_is_no_operator_has_a_nil_4g1_and_a_4h() {
    // derived: 4G1 is for the operator to report, and the company said it is not one: nil. 4H adds
    // A to G1: 700,000 with IGST 126,000 (4A), the rest nil.
    let w = working(&year_books(), Some(false));
    assert_eq!(
        w.row4(Table4Row::G1),
        Some(&Outcome::Value(Gstr9Amounts::default()))
    );
    assert_eq!(w.row4(Table4Row::H), Some(&integrated(700_000, 126_000)));
}

#[test]
fn row_4g1_is_refused_until_the_company_says_whether_it_is_an_operator() {
    // derived: nothing recorded, so nil would be a guess; 4H adds 4G1 and is refused with it. 5C1
    // is the supplier's row and does not depend on the answer.
    let w = working(&year_books(), None);
    assert!(reason(w.row4(Table4Row::G1)).contains("not recorded"));
    assert!(reason(w.row4(Table4Row::H)).contains("4G1"));
    assert_eq!(w.row5(Table5Row::C1), Some(&Outcome::Value(paise(700_000))));
}

#[test]
fn row_4g1_of_an_operator_is_refused_naming_table_15() {
    // derived: the row comes from GSTR-1 Table 15, which is not worked out from the books.
    let w = working(&year_books(), Some(true));
    assert!(reason(w.row4(Table4Row::G1)).contains("Table 15"));
    assert!(reason(w.row4(Table4Row::H)).contains("4G1"));
}

#[test]
fn row_5c1_nets_a_month_whose_notes_are_more_than_its_sales() {
    // derived: January 14(b) is 500,000. February has goods of 700,000 and CN/2 of 200,000 on
    // S/1, so operator B's row for February is -200,000, which Table 14(b) holds from September
    // 2024 (round s111, sources in `s99_ecommerce_gstr1.rs`; it was refused before they were
    // read). 5C1 is the year's Table 14(b): 500,000 - 200,000 = 300,000.
    let b = books(vec![
        sale(1, date!(2026 - 01 - 15), SERVICE, 500_000, Some(OPERATOR_B)),
        note(2, date!(2026 - 02 - 12), 200_000, "S/1"),
        sale(3, date!(2026 - 02 - 10), GOODS, 700_000, None),
    ]);
    let w = working(&b, Some(false));
    assert_eq!(w.row5(Table5Row::C1), Some(&Outcome::Value(paise(300_000))));
}
