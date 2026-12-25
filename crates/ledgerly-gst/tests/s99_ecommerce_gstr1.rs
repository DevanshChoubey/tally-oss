//! Round s99: GSTR-1 Table 14 and the sales that go through an e-commerce operator.
//!
//! Provenance: derived from notification 26/2022-Central Tax (the form's Table 14 and its table
//! specific instructions, read 2026-12-20,
//! <https://gstcouncil.gov.in/sites/default/files/2024-05/ct26-2022.pdf>) and the GSTN advisory
//! on the new Tables 14 and 15 (read 2026-12-20,
//! <https://tutorial.gst.gov.in/downloads/news/updated_advisory_new_table1415_cr23892_sj_10.01.2024.pdf>):
//! a section 52 sale stays in its own table and Table 14(a) lists it by operator; a section 9(5)
//! sale is in Table 14(b) alone, net of credit notes. The company is in Karnataka (29); the slab
//! is 18 percent from 22 Sep 2025 (`packs/rates-slabs.toml`). Every figure is worked by hand
//! beside its test; none is copied from the engine.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fs;
use std::path::PathBuf;

use ledgerly_core::{
    CompanyId, Decimal, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Period, Qty, Rate,
    SignedAmount, StateCode, StockItemId, UnitId, VoucherId, VoucherTypeId,
};
use ledgerly_gst::gstr1::{
    Bucket, BucketedVoucher, EcoRow, EcoTables, build_gstr1, build_gstr1_with_documents,
    ecommerce_tables,
};
use ledgerly_gst::gstr3b::{Gstr3bTaxAmounts, Gstr3bWorking, build_gstr3b};
use ledgerly_gst::pack::{RulePack, load_pack};
use ledgerly_gst_formats::gstr1::{Gstr1, ItemTax};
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
/// Operator A: a fictional TCS registration (check character worked by the GSTIN rule).
const OPERATOR_A_GSTIN: &str = "29AABCB1234C1CL";
/// Operator B: a second fictional TCS registration.
const OPERATOR_B_GSTIN: &str = "27AAGCM5678D1CJ";

const GOODS: StockItemId = StockItemId(1);
const SERVICE: StockItemId = StockItemId(2);
const EXEMPT_ITEM: StockItemId = StockItemId(3);
const SALES_LEDGER: LedgerId = LedgerId(10);
const BUYER: LedgerId = LedgerId(13);
const OPERATOR_A: LedgerId = LedgerId(30);
const OPERATOR_B: LedgerId = LedgerId(31);
const PLAIN_PARTY: LedgerId = LedgerId(32);

const SALES: VoucherTypeId = VoucherTypeId(1);
const CREDIT_NOTE: VoucherTypeId = VoucherTypeId(2);
const DEBIT_NOTE: VoucherTypeId = VoucherTypeId(4);

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn gstin(text: &str) -> Gstin {
    Gstin::parse(text).unwrap()
}

fn month(from: time::Date, to: time::Date) -> Period {
    Period::new(from, to).unwrap()
}

fn january() -> Period {
    month(date!(2026 - 01 - 01), date!(2026 - 01 - 31))
}

fn february() -> Period {
    month(date!(2026 - 02 - 01), date!(2026 - 02 - 28))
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

/// The blocked-credit entries GSTR-3B reads (the working must read every entry it is given).
const BLOCKED_ENTRIES: &str = "[[entry]]\nid = \"itc.blocked.motor_vehicles\"\neffective_from = \"2017-07-01\"\nlegal_ref = \"CGST Act s.17(5)(a)\"\n\
     [entry.params]\nsection = \"17(5)(a)\"\nhsn_prefixes = \"8703\"\n\
     [[entry]]\nid = \"itc.blocked.vessels_aircraft\"\neffective_from = \"2017-07-01\"\nlegal_ref = \"CGST Act s.17(5)(aa)\"\n\
     [entry.params]\nsection = \"17(5)(aa)\"\nhsn_prefixes = \"8802\"\n\
     [[entry]]\nid = \"itc.blocked.food_beverages\"\neffective_from = \"2017-07-01\"\nlegal_ref = \"CGST Act s.17(5)(b)\"\n\
     [entry.params]\nsection = \"17(5)(b)\"\nhsn_prefixes = \"9963\"\n";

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
    m.voucher_types
        .insert(SALES, voucher_type(SALES, BaseVoucherKind::Sales, "Sales"));
    m.voucher_types.insert(
        CREDIT_NOTE,
        voucher_type(CREDIT_NOTE, BaseVoucherKind::CreditNote, "Credit Note"),
    );
    m.voucher_types.insert(
        DEBIT_NOTE,
        voucher_type(DEBIT_NOTE, BaseVoucherKind::DebitNote, "Debit Note"),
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
    m.stock_items.insert(GOODS, item(GOODS, "Widget", "8471"));
    m.stock_items.insert(SERVICE, item(SERVICE, "Stay", "9963"));
    let mut exempt = item(EXEMPT_ITEM, "Grain", "1001");
    exempt.gst_history = vec![GstHistory {
        effective_from: date!(2025 - 09 - 22),
        taxability: Taxability::Exempt,
        rate_percent: None,
    }];
    m.stock_items.insert(EXEMPT_ITEM, exempt);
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
        (PLAIN_PARTY, RegistrationType::Unregistered, None),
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
fn make(id: u64, type_id: VoucherTypeId, number: &str, on: time::Date) -> Voucher {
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

/// A January sale of goods worth `amount` paise to `pos`, through `via` when given.
fn sale(
    id: u64,
    number: &str,
    pos: u8,
    amount: i64,
    via: Option<(LedgerId, EcommerceSection)>,
) -> Voucher {
    let mut v = make(id, SALES, number, date!(2026 - 01 - 15));
    v.place_of_supply = Some(state(pos));
    v.inventory_lines = vec![line(GOODS, amount)].into();
    v.rare.ecommerce = via.map(|(operator, section)| EcommerceSupply { operator, section });
    v
}

/// A January sale of a service, through `via`.
fn service_sale(id: u64, number: &str, amount: i64, via: (LedgerId, EcommerceSection)) -> Voucher {
    let mut v = sale(id, number, GUJARAT, amount, Some(via));
    v.inventory_lines = vec![line(SERVICE, amount)].into();
    v
}

/// A credit note of `amount` paise on invoice `reference`, dated `on`, on goods.
fn note(id: u64, number: &str, on: time::Date, pos: u8, amount: i64, reference: &str) -> Voucher {
    let mut n = make(id, CREDIT_NOTE, number, on);
    n.place_of_supply = Some(state(pos));
    n.inventory_lines = vec![line(GOODS, amount)].into();
    n.reference = Some(reference.to_owned().into());
    n
}

fn gstr1(books: &Books, period: Period) -> (Gstr1, Vec<BucketedVoucher>) {
    match build_gstr1_with_documents(books, &gstin(OWN_GSTIN), period, &pack(), &[]).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("unexpected Unsupported: {u:?}"),
    }
}

fn tables(books: &Books, period: Period) -> EcoTables {
    match ecommerce_tables(books, &gstin(OWN_GSTIN), period, &pack()).unwrap() {
        Outcome::Value(t) => t,
        Outcome::Unsupported(u) => panic!("unexpected Unsupported: {u:?}"),
    }
}

fn bucket_of(buckets: &[BucketedVoucher], id: u64) -> &BucketedVoucher {
    buckets
        .iter()
        .find(|b| b.voucher == VoucherId(id))
        .unwrap_or_else(|| panic!("voucher {id} has no bucket"))
}

fn row(operator: &str, net: i64, integrated: i64, central: i64, state_ut: i64) -> EcoRow {
    EcoRow {
        operator: gstin(operator),
        net_value: paise(net),
        integrated: paise(integrated),
        central: paise(central),
        state_ut: paise(state_ut),
        cess: Paise::ZERO,
    }
}

const COLLECTS: EcommerceSection = EcommerceSection::Collects52;
const PAYS: EcommerceSection = EcommerceSection::Pays95;

// ---------------------------------------------------------------------------------------------
// Section 52

#[test]
fn a_section_52_sale_within_the_state_stays_in_table_7_and_is_listed_in_14a() {
    // derived: Rs 10,000.00 = 1,000,000 paise in Karnataka at 18 percent is CGST 90,000 and SGST
    // 90,000 (9 percent each). It is a sale to an unregistered buyer in the company's State, so
    // Table 7 holds it (Table 7 is consolidated and includes sales through an operator), and
    // Table 14(a) lists the same figures under operator A's GSTIN, once each.
    let b = books(vec![sale(
        1,
        "S/1",
        KARNATAKA,
        1_000_000,
        Some((OPERATOR_A, COLLECTS)),
    )]);
    let (r, buckets) = gstr1(&b, january());
    assert_eq!(bucket_of(&buckets, 1).bucket, Bucket::Ready);
    assert_eq!(r.b2cs.len(), 1);
    let seven = r.b2cs.first().unwrap();
    assert_eq!(seven.line.taxable, paise(1_000_000));
    assert_eq!(
        seven.line.tax,
        ItemTax::CgstSgst {
            cgst: paise(90_000),
            sgst: paise(90_000)
        }
    );
    let t = tables(&b, january());
    assert_eq!(
        t.collects_52,
        vec![row(OPERATOR_A_GSTIN, 1_000_000, 0, 90_000, 90_000)]
    );
    assert_eq!(t.pays_95, Vec::<EcoRow>::new());
}

#[test]
fn a_section_52_sale_between_states_stays_in_table_7_and_is_listed_in_14a() {
    // derived: Rs 5,000.00 = 500,000 paise to Gujarat at 18 percent is IGST 90,000 (the invoice
    // value 590,000 is under the Rs 2.5 lakh limit, so Table 7, not Table 5).
    let b = books(vec![sale(
        1,
        "S/1",
        GUJARAT,
        500_000,
        Some((OPERATOR_B, COLLECTS)),
    )]);
    let (r, _) = gstr1(&b, january());
    assert_eq!(r.b2cl, vec![]);
    assert_eq!(
        r.b2cs.first().unwrap().line.tax,
        ItemTax::Igst(paise(90_000))
    );
    let t = tables(&b, january());
    assert_eq!(
        t.collects_52,
        vec![row(OPERATOR_B_GSTIN, 500_000, 90_000, 0, 0)]
    );
}

#[test]
fn two_operators_have_their_own_rows_and_table_7_holds_every_sale_once() {
    // derived: operator A: 1,000,000 + 200,000 = 1,200,000 in Karnataka, CGST and SGST 9 percent
    // = 108,000 each. Operator B: 500,000 to Gujarat, IGST 90,000. A sale through none:
    // 300,000 in Karnataka, 27,000 each. Table 7 (Karnataka, intra, 18 percent) holds
    // 1,000,000 + 200,000 + 300,000 = 1,500,000 with CGST 135,000 and SGST 135,000, and the
    // Gujarat row holds 500,000: nothing is counted twice or left out.
    let b = books(vec![
        sale(1, "S/1", KARNATAKA, 1_000_000, Some((OPERATOR_A, COLLECTS))),
        sale(2, "S/2", KARNATAKA, 200_000, Some((OPERATOR_A, COLLECTS))),
        sale(3, "S/3", GUJARAT, 500_000, Some((OPERATOR_B, COLLECTS))),
        sale(4, "S/4", KARNATAKA, 300_000, None),
    ]);
    let (r, _) = gstr1(&b, january());
    let total: i64 = r.b2cs.iter().map(|x| x.line.taxable.get()).sum();
    assert_eq!(total, 2_000_000);
    let karnataka = r.b2cs.iter().find(|x| x.pos == state(KARNATAKA)).unwrap();
    assert_eq!(karnataka.line.taxable, paise(1_500_000));
    assert_eq!(
        karnataka.line.tax,
        ItemTax::CgstSgst {
            cgst: paise(135_000),
            sgst: paise(135_000)
        }
    );
    let t = tables(&b, january());
    assert_eq!(
        t.collects_52,
        // In the order of the operators' GSTINs: B is registered in State 27, A in 29.
        vec![
            row(OPERATOR_B_GSTIN, 500_000, 90_000, 0, 0),
            row(OPERATOR_A_GSTIN, 1_200_000, 0, 108_000, 108_000),
        ]
    );
}

// ---------------------------------------------------------------------------------------------
// Section 9(5)

#[test]
fn a_section_9_5_sale_is_in_14b_alone_and_counted_in_table_13() {
    // derived: a service of Rs 8,000.00 = 800,000 paise to Gujarat at 18 percent is IGST 144,000.
    // The operator pays it: Table 14(b) holds it, Tables 4, 5, 7 and 12 do not (the instructions
    // of Tables 4A, 4B and 8 and the GSTR-3B advisory keep it out of 3.1(a)), and the invoice
    // number is still counted in Table 13.
    let b = books(vec![service_sale(1, "S/1", 800_000, (OPERATOR_A, PAYS))]);
    let (r, buckets) = gstr1(&b, january());
    assert_eq!(bucket_of(&buckets, 1).bucket, Bucket::Ready);
    assert_eq!(
        (r.b2b.len(), r.b2cl.len(), r.b2cs.len(), r.hsn.len()),
        (0, 0, 0, 0)
    );
    assert_eq!(r.doc_issue.len(), 1);
    let t = tables(&b, january());
    assert_eq!(
        t.pays_95,
        vec![row(OPERATOR_A_GSTIN, 800_000, 144_000, 0, 0)]
    );
    assert_eq!(t.collects_52, Vec::<EcoRow>::new());
}

#[test]
fn a_section_9_5_sale_of_goods_is_refused_naming_the_voucher() {
    // derived: the GSTR-3B advisory says Table 3.1.1 is not for supplies of goods, so a sale of
    // goods marked section 9(5) is held back with its reason, never placed.
    let b = books(vec![sale(
        1,
        "S/1",
        GUJARAT,
        800_000,
        Some((OPERATOR_A, PAYS)),
    )]);
    let (_, buckets) = gstr1(&b, january());
    let held = bucket_of(&buckets, 1);
    assert_eq!(held.bucket, Bucket::NeedsCorrection);
    assert!(held.reason.as_deref().unwrap().contains("services only"));
}

// ---------------------------------------------------------------------------------------------
// Credit notes

#[test]
fn a_credit_note_in_the_same_month_takes_its_invoices_operator_and_section() {
    // derived: S/1 through A under section 52, 1,000,000 in Karnataka. CN/1 of 100,000 names it:
    // CGST 9,000 and SGST 9,000. Table 7 (Karnataka, intra, 18 percent) is 900,000 with 81,000
    // each, and row 14(a) of A is 900,000 with 81,000 each. A service S/2 through B under section
    // 9(5), 800,000 (IGST 144,000), and CN/2 of 100,000 on it (IGST 18,000): row 14(b) of B is
    // 700,000 with IGST 126,000, and the note is in no Table 9B and does not touch Table 7.
    let mut cn2 = note(4, "CN/2", date!(2026 - 01 - 20), GUJARAT, 100_000, "S/2");
    cn2.inventory_lines = vec![line(SERVICE, 100_000)].into();
    let b = books(vec![
        sale(1, "S/1", KARNATAKA, 1_000_000, Some((OPERATOR_A, COLLECTS))),
        service_sale(2, "S/2", 800_000, (OPERATOR_B, PAYS)),
        note(3, "CN/1", date!(2026 - 01 - 20), KARNATAKA, 100_000, "S/1"),
        cn2,
    ]);
    let (r, buckets) = gstr1(&b, january());
    assert_eq!(bucket_of(&buckets, 3).bucket, Bucket::Ready, "{buckets:?}");
    assert_eq!(bucket_of(&buckets, 4).bucket, Bucket::Ready, "{buckets:?}");
    let seven = r.b2cs.first().unwrap();
    assert_eq!(seven.line.taxable, paise(900_000));
    assert_eq!((r.cdnr.len(), r.cdnur.len()), (0, 0));
    let t = tables(&b, january());
    assert_eq!(
        t.collects_52,
        vec![row(OPERATOR_A_GSTIN, 900_000, 0, 81_000, 81_000)]
    );
    assert_eq!(
        t.pays_95,
        vec![row(OPERATOR_B_GSTIN, 700_000, 126_000, 0, 0)]
    );
}

#[test]
fn a_return_in_a_later_month_nets_against_that_months_sales_through_the_operator() {
    // derived: S/1 in January through B, 500,000 to Gujarat (IGST 90,000). In February a sale
    // S/2 through B of 700,000 (IGST 126,000) and CN/1 of 200,000 on S/1 (IGST 36,000): row 14(a)
    // of February is 700,000 - 200,000 = 500,000 with IGST 126,000 - 36,000 = 90,000.
    let mut feb = sale(2, "S/2", GUJARAT, 700_000, Some((OPERATOR_B, COLLECTS)));
    feb.date = date!(2026 - 02 - 10);
    let b = books(vec![
        sale(1, "S/1", GUJARAT, 500_000, Some((OPERATOR_B, COLLECTS))),
        feb,
        note(3, "CN/1", date!(2026 - 02 - 12), GUJARAT, 200_000, "S/1"),
    ]);
    let t = tables(&b, february());
    assert_eq!(
        t.collects_52,
        vec![row(OPERATOR_B_GSTIN, 500_000, 90_000, 0, 0)]
    );
    assert_eq!(t.issues, vec![]);
}

#[test]
fn a_return_that_takes_a_row_below_zero_is_given_with_its_sign() {
    // derived: S/1 in January through B (500,000). In February a sale S/2 of 700,000 through no
    // operator keeps Table 7 above zero, and CN/1 of 200,000 on S/1 is the only thing in B's row:
    // the row is 0 - 200,000 = -200,000, IGST 18% -36,000, "net of credit / debit note" (round
    // s111; it was refused before (manual "Create and Submit GSTR-3B", step 8.2(b): "From September,2024 onwards taxpayer can
    // enter the negative values in each cell"; note 21.5.1 of the GSTR-1 manual: Table 14 amounts
    // "can be positive or negative as it is reported at summary level"; both read 2026-12-25)).
    let mut feb = sale(2, "S/2", GUJARAT, 700_000, None);
    feb.date = date!(2026 - 02 - 10);
    let b = books(vec![
        sale(1, "S/1", GUJARAT, 500_000, Some((OPERATOR_B, COLLECTS))),
        feb,
        note(3, "CN/1", date!(2026 - 02 - 12), GUJARAT, 200_000, "S/1"),
    ]);
    let t = tables(&b, february());
    assert_eq!(
        t.collects_52,
        vec![row(OPERATOR_B_GSTIN, -200_000, -36_000, 0, 0)]
    );
    assert_eq!(t.issues, vec![]);
}

#[test]
fn a_credit_note_that_names_no_invoice_is_refused_when_the_books_use_an_operator() {
    // derived: the note's operator is its invoice's, and with none found the books cannot say
    // whether it is on a sale through an operator, so it is held back. Without any such sale the
    // same note is placed as before (the next test).
    let mut cn = note(2, "CN/1", date!(2026 - 01 - 20), KARNATAKA, 100_000, "S/1");
    cn.reference = None;
    let b = books(vec![
        sale(1, "S/1", KARNATAKA, 1_000_000, Some((OPERATOR_A, COLLECTS))),
        cn,
    ]);
    let (_, buckets) = gstr1(&b, january());
    let held = bucket_of(&buckets, 2);
    assert_eq!(held.bucket, Bucket::NeedsCorrection);
    assert!(held.reason.as_deref().unwrap().contains("operator"));
}

// ---------------------------------------------------------------------------------------------
// Other cases and the unchanged case

#[test]
fn a_sale_naming_a_ledger_that_is_not_an_operator_is_refused() {
    // derived: the sale names PLAIN_PARTY, which carries no operator GSTIN, so Table 14 has no
    // GSTIN to put the sale under.
    let b = books(vec![sale(
        1,
        "S/1",
        KARNATAKA,
        1_000_000,
        Some((PLAIN_PARTY, COLLECTS)),
    )]);
    let (_, buckets) = gstr1(&b, january());
    let held = bucket_of(&buckets, 1);
    assert_eq!(held.bucket, Bucket::NeedsCorrection);
    assert!(held.reason.as_deref().unwrap().contains("not marked"));
}

#[test]
fn the_file_is_refused_for_a_period_with_table_14_and_written_for_one_without() {
    // derived: no source read gives the file keys of Table 14, so build_gstr1 (the file's
    // builder) refuses a period that has it; the same company's other month has none.
    let mut feb = sale(2, "S/2", KARNATAKA, 100_000, None);
    feb.date = date!(2026 - 02 - 10);
    let b = books(vec![
        sale(1, "S/1", KARNATAKA, 1_000_000, Some((OPERATOR_A, COLLECTS))),
        feb,
    ]);
    let jan = build_gstr1(&b, &gstin(OWN_GSTIN), january(), &pack()).unwrap();
    assert!(matches!(jan, Outcome::Unsupported(_)));
    let feb = build_gstr1(&b, &gstin(OWN_GSTIN), february(), &pack()).unwrap();
    assert!(matches!(feb, Outcome::Value(_)));
}

#[test]
fn a_company_with_no_operator_gets_the_return_it_got_before() {
    // derived: Rs 10,000.00 in Karnataka (CGST 90,000, SGST 90,000) and a credit note with no
    // reference on it of 100,000 (9,000 each): Table 7 is 900,000 with 81,000 each, the note
    // needs no invoice (it is intra-State), Table 14 is empty, and the file builder succeeds.
    let mut cn = note(2, "CN/1", date!(2026 - 01 - 20), KARNATAKA, 100_000, "x");
    cn.reference = None;
    let b = books(vec![sale(1, "S/1", KARNATAKA, 1_000_000, None), cn]);
    let (r, buckets) = gstr1(&b, january());
    assert_eq!(bucket_of(&buckets, 2).bucket, Bucket::Ready);
    let seven = r.b2cs.first().unwrap();
    assert_eq!(seven.line.taxable, paise(900_000));
    assert_eq!(
        seven.line.tax,
        ItemTax::CgstSgst {
            cgst: paise(81_000),
            sgst: paise(81_000)
        }
    );
    assert_eq!(tables(&b, january()), EcoTables::default());
    let built = build_gstr1(&b, &gstin(OWN_GSTIN), january(), &pack()).unwrap();
    assert!(matches!(built, Outcome::Value(_)));
}

// ---------------------------------------------------------------------------------------------
// GSTR-3B

fn working(books: &Books, period: Period) -> Outcome<Gstr3bWorking> {
    build_gstr3b(books, &gstin(OWN_GSTIN), period, &pack(), None).unwrap()
}

fn value(books: &Books, period: Period) -> Gstr3bWorking {
    match working(books, period) {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("unexpected Unsupported: {u:?}"),
    }
}

fn heads(integrated: i64, central: i64, state_ut: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: paise(integrated),
        central: paise(central),
        state_ut: paise(state_ut),
        cess: Paise::ZERO,
    }
}

#[test]
fn a_section_9_5_sale_is_in_3_1_1_ii_not_3_1_a_and_a_section_52_sale_stays_in_3_1_a() {
    // derived: S/1 a service of 800,000 to Gujarat through A under s.9(5): IGST 18% = 144,000.
    // S/2 goods of 500,000 to Gujarat, no operator: IGST 90,000. S/3 goods of 1,000,000 in
    // Karnataka through B under s.52: CGST 90,000, SGST 90,000. Table 3.1(a) holds S/2 and S/3
    // only: value 1,500,000, IGST 90,000, CGST 90,000, SGST 90,000. Table 3.1.1(ii) holds S/1:
    // 800,000 and IGST 144,000, and it equals Table 14(b). Table 3.2 holds S/2 only (500,000,
    // IGST 90,000), not S/1.
    let b = books(vec![
        service_sale(1, "S/1", 800_000, (OPERATOR_A, PAYS)),
        sale(2, "S/2", GUJARAT, 500_000, None),
        sale(3, "S/3", KARNATAKA, 1_000_000, Some((OPERATOR_B, COLLECTS))),
    ]);
    let w = value(&b, january());
    assert_eq!(w.outward_taxable_value, paise(1_500_000));
    assert_eq!(w.outward_tax, heads(90_000, 90_000, 90_000));
    let Outcome::Value(pays) = &w.ecommerce_pays else {
        panic!("3.1.1(ii) was not worked out");
    };
    assert_eq!(pays.taxable_value, paise(800_000));
    assert_eq!(pays.tax, heads(144_000, 0, 0));
    assert_eq!(pays.vouchers, vec![VoucherId(1)]);
    let Outcome::Value(rows) = &w.inter_state_supplies else {
        panic!("3.2 was not worked out");
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows.first().unwrap().taxable_value, paise(500_000));
    // the same figure as Table 14(b)
    let t = tables(&b, january());
    assert_eq!(
        t.pays_95,
        vec![row(OPERATOR_A_GSTIN, 800_000, 144_000, 0, 0)]
    );
    let total: i64 = t.pays_95.iter().map(|r| r.net_value.get()).sum();
    assert_eq!(paise(total), pays.taxable_value);
    // GSTR-1 holds S/2 and S/3 in Table 7 (1,500,000), the same as 3.1(a): not S/1
    let (r, _) = gstr1(&b, january());
    let seven: i64 = r.b2cs.iter().map(|x| x.line.taxable.get()).sum();
    assert_eq!(paise(seven), w.outward_taxable_value);
}

#[test]
fn a_return_of_a_section_9_5_sale_in_a_later_month_takes_3_1_1_ii_down_not_3_1_a() {
    // derived: January S/1 800,000 (IGST 144,000) through A under s.9(5). In February S/2 of
    // 400,000 (IGST 72,000) through A and CN/1 of 100,000 (IGST 18,000) on S/1: 3.1.1(ii) of
    // February is 400,000 - 100,000 = 300,000 with IGST 72,000 - 18,000 = 54,000, and 14(b) is
    // the same. A February sale S/3 of 200,000 in Karnataka (CGST and SGST 18,000 each) is all
    // of 3.1(a): the note does not touch it.
    let mut s2 = service_sale(2, "S/2", 400_000, (OPERATOR_A, PAYS));
    s2.date = date!(2026 - 02 - 10);
    let mut cn = note(4, "CN/1", date!(2026 - 02 - 12), GUJARAT, 100_000, "S/1");
    cn.inventory_lines = vec![line(SERVICE, 100_000)].into();
    let mut s3 = sale(3, "S/3", KARNATAKA, 200_000, None);
    s3.date = date!(2026 - 02 - 11);
    let b = books(vec![
        service_sale(1, "S/1", 800_000, (OPERATOR_A, PAYS)),
        s2,
        s3,
        cn,
    ]);
    let w = value(&b, february());
    assert_eq!(w.outward_taxable_value, paise(200_000));
    assert_eq!(w.outward_tax, heads(0, 18_000, 18_000));
    let Outcome::Value(pays) = &w.ecommerce_pays else {
        panic!("3.1.1(ii) was not worked out");
    };
    assert_eq!(pays.taxable_value, paise(300_000));
    assert_eq!(pays.tax, heads(54_000, 0, 0));
    assert_eq!(
        tables(&b, february()).pays_95,
        vec![row(OPERATOR_A_GSTIN, 300_000, 54_000, 0, 0)]
    );
}

#[test]
fn a_return_below_zero_is_in_3_1_1_ii_with_its_sign() {
    // derived: in February only CN/1 of 100,000 on January's S/1 (through A under s.9(5)) and an
    // ordinary sale S/2 of 200,000 in Karnataka: 3.1.1(ii) is 0 - 100,000 = -100,000 with
    // IGST -18,000 (round s111; it was refused before the source was read:
    // (manual "Create and Submit GSTR-3B", step 8.2(b): "From September,2024 onwards taxpayer can
    // enter the negative values in each cell"; note 21.5.1 of the GSTR-1 manual: Table 14 amounts
    // "can be positive or negative as it is reported at summary level"; both read 2026-12-25)).
    // 3.1(a) is S/2 alone, 200,000.
    let mut cn = note(3, "CN/1", date!(2026 - 02 - 12), GUJARAT, 100_000, "S/1");
    cn.inventory_lines = vec![line(SERVICE, 100_000)].into();
    let mut s2 = sale(2, "S/2", KARNATAKA, 200_000, None);
    s2.date = date!(2026 - 02 - 11);
    let b = books(vec![
        service_sale(1, "S/1", 800_000, (OPERATOR_A, PAYS)),
        s2,
        cn,
    ]);
    let w = value(&b, february());
    assert_eq!(w.outward_taxable_value, paise(200_000));
    let Outcome::Value(pays) = &w.ecommerce_pays else {
        panic!("3.1.1(ii) was not worked out");
    };
    assert_eq!(pays.taxable_value, paise(-100_000));
    assert_eq!(pays.tax, heads(-18_000, 0, 0));
}

#[test]
fn a_section_9_5_sale_of_goods_makes_the_working_unsupported_naming_the_voucher() {
    // derived: Table 3.1.1 is for services only (the GSTR-3B advisory), so the sale is neither in
    // 3.1(a) nor in 3.1.1(ii); the working says which voucher and why.
    let b = books(vec![sale(
        1,
        "S/1",
        GUJARAT,
        800_000,
        Some((OPERATOR_A, PAYS)),
    )]);
    match working(&b, january()) {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("S/1"), "{}", u.reason);
            assert!(u.reason.contains("services only"), "{}", u.reason);
        }
        Outcome::Value(w) => panic!("expected Unsupported, got {w:?}"),
    }
}

#[test]
fn a_company_with_no_operator_has_an_empty_3_1_1_ii() {
    // derived: 1,000,000 in Karnataka, CGST 90,000 and SGST 90,000, all of 3.1(a); 3.1.1(ii) is
    // nothing.
    let b = books(vec![sale(1, "S/1", KARNATAKA, 1_000_000, None)]);
    let w = value(&b, january());
    assert_eq!(w.outward_taxable_value, paise(1_000_000));
    assert_eq!(w.outward_tax, heads(0, 90_000, 90_000));
    assert_eq!(
        w.ecommerce_pays,
        Outcome::Value(ledgerly_gst::gstr3b::EcommercePays::default())
    );
}

// ---------------------------------------------------------------------------------------------
// Table 8 lines in Table 14(a)

/// A January section 52 sale of goods worth `taxable` and grain (exempt) worth `exempt` paise.
fn mixed_sale(id: u64, number: &str, taxable: i64, exempt: i64) -> Voucher {
    let mut v = sale(id, number, KARNATAKA, 1, Some((OPERATOR_A, COLLECTS)));
    let mut lines = Vec::new();
    if taxable != 0 {
        lines.push(line(GOODS, taxable));
    }
    if exempt != 0 {
        lines.push(line(EXEMPT_ITEM, exempt));
    }
    v.inventory_lines = lines.into();
    v
}

#[test]
fn an_exempt_line_of_a_section_52_sale_is_in_the_net_value_of_14a_without_tax() {
    // derived: notification 26/2022-CT: 14(a) holds the supplies "reported in any table from 4 to
    // 10", and Table 8 is one of them. S/1 has goods of 1,000,000 in Karnataka (CGST 90,000, SGST
    // 90,000) and grain of 200,000 (exempt): the row is 1,200,000 with tax 90,000 + 90,000.
    // S/2 is grain of 300,000 alone: it adds 300,000 and no tax, so the row is 1,500,000 with the
    // same tax. CN/1 on S/1 of 100,000 of goods (9,000 each) takes the row to 1,400,000 with
    // 81,000 + 81,000.
    let b = books(vec![
        mixed_sale(1, "S/1", 1_000_000, 200_000),
        mixed_sale(2, "S/2", 0, 300_000),
        note(3, "CN/1", date!(2026 - 01 - 20), KARNATAKA, 100_000, "S/1"),
    ]);
    let t = tables(&b, january());
    assert_eq!(
        t.collects_52,
        vec![row(OPERATOR_A_GSTIN, 1_400_000, 0, 81_000, 81_000)]
    );
}

#[test]
fn a_section_52_sale_of_exempt_lines_only_is_in_14a_net_of_a_note_with_such_a_line() {
    // derived (round s111; the row was 300,000 with the note left out): S/1 is grain of 300,000 only
    // and CN/1 on it has a grain line of 100,000. Whether the line is in Table 8 or in Table 9B is not
    // settled (`gstr1::nil_notes`, with the texts), so GSTR-1 lists the note and Table 8 stays at
    // 300,000. Table 14(a) does not turn on that: it is the "net value of supplies" of "any table
    // from 4 to 10" (Notification 26/2022-CT), "net of credit / debit note" (GSTN advisory on Tables
    // 14 and 15, module `ecommerce`): 300,000 - 100,000 = 200,000 and no tax.
    let mut cn = note(2, "CN/1", date!(2026 - 01 - 20), KARNATAKA, 100_000, "S/1");
    cn.inventory_lines = vec![line(EXEMPT_ITEM, 100_000)].into();
    let b = books(vec![mixed_sale(1, "S/1", 0, 300_000), cn]);
    let t = tables(&b, january());
    assert_eq!(t.collects_52, vec![row(OPERATOR_A_GSTIN, 200_000, 0, 0, 0)]);
    let (r, buckets) = gstr1(&b, january());
    let held = bucket_of(&buckets, 2);
    assert_eq!(held.bucket, Bucket::NeedsCorrection);
    assert_eq!(
        held.untaxed_note.as_ref().map(|n| n.value),
        Some(paise(100_000))
    );
    assert_eq!(r.nil.len(), 1);
    assert_eq!(r.nil[0].exempt, paise(300_000));
}

#[test]
fn a_section_9_5_sale_that_gstr_1_holds_back_makes_the_working_refuse_naming_it() {
    // derived: S/1 is a service sold under s.9(5) through a ledger that is not marked as an
    // operator, so GSTR-1 holds the sale back (no GSTIN to put it under). GSTR-3B counts a
    // 3.1.1(ii) sale only where GSTR-1 places it in 14(b), so the working is refused naming
    // S/1 and GSTR-1's reason, instead of leaving the sale out of both tables.
    let b = books(vec![service_sale(1, "S/1", 800_000, (PLAIN_PARTY, PAYS))]);
    let (_, buckets) = gstr1(&b, january());
    assert_eq!(bucket_of(&buckets, 1).bucket, Bucket::NeedsCorrection);
    match working(&b, january()) {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("S/1"), "{}", u.reason);
            assert!(u.reason.contains("not marked"), "{}", u.reason);
        }
        Outcome::Value(w) => panic!("expected Unsupported, got {w:?}"),
    }
}

#[test]
fn a_debit_note_on_a_sale_through_an_operator_is_named_and_the_table_is_not_complete() {
    // derived: the advisory says Table 14 is "net of credit / debit note". A debit note voucher
    // here is an inward document and GSTR-1 places no outward debit note, so DN/1 on S/1 would
    // leave the row short: it is named in the issues (and 14(a) shows needs correction).
    let mut dn = make(2, DEBIT_NOTE, "DN/1", date!(2026 - 01 - 20));
    dn.reference = Some("S/1".to_owned().into());
    dn.inventory_lines = vec![line(GOODS, 50_000)].into();
    let b = books(vec![
        sale(1, "S/1", KARNATAKA, 1_000_000, Some((OPERATOR_A, COLLECTS))),
        dn,
    ]);
    let t = tables(&b, january());
    assert_eq!(t.issues.len(), 1);
    assert_eq!(t.issues[0].voucher, VoucherId(2));
    assert!(
        t.issues[0].reason.contains("DN/1"),
        "{}",
        t.issues[0].reason
    );
}
