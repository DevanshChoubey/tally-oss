//! Round s111: an item line billed for another quantity than its actual one, from entry to the stock,
//! the e-invoice, GSTR-1, the e-way bill and the print.
//!
//! Provenance: derived, with the working in each test. The rules are the sources of
//! `ledgerly_model::billed` (help.tallysolutions.com, read 2026-12-25): the stock moves by the actual
//! quantity, the rate is for the billed one. The e-invoice's are FORM GST INV-1, item details A.1.2.7
//! to A.1.2.11 (<https://cbic-gst.gov.in/pdf/18052021-CGST-Rules-2017-Part-B-Forms.pdf>, pages 387 and
//! 388, read 2026-12-25): the gross amount is the price times the quantity, and `Free_Qty` is the
//! "quantity of item(s), if any, given free of charge". All data is fictional.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, ApiError, Command, CommandResult, EwbTransport, TransMode, VehicleType};
use ledgerly_core::{Decimal, Outcome, Paise, Period, Qty, Rate, SignedAmount, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, GodownAllocation, InventoryLine, LineRefs, Scenario, ValuationMethod, Voucher,
    VoucherMode,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{
    COMPANY, ITEM, KA_BUYER, MAIN, SALES, SUPPLIER, UNIT, company_file, gstin_of, invoice, ok,
    save_note, widget,
};
use serde_json::Value;
use time::Date;
use time::macros::date;

/// `actual` Widgets of which `billed` are billed at `rate` rupees.
fn line(actual: i64, billed: i64, rate: i64) -> InventoryLine {
    let amount = Paise::new(billed * rate * 100);
    InventoryLine {
        refs: LineRefs {
            billed: (billed != actual).then(|| Qty(Decimal::from(billed))),
            ..LineRefs::default()
        },
        item: ITEM,
        qty: Qty(Decimal::from(actual)),
        unit: UNIT,
        rate: Rate(Decimal::from(rate)),
        discount_percent: None,
        amount,
        ledger: None,
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty: Qty(Decimal::from(actual)),
            amount,
        }],
    }
}

/// A sale of `one` to the Karnataka buyer on 5 October 2026.
fn sale(one: InventoryLine) -> Voucher {
    Voucher {
        inventory_lines: vec![InventoryLine {
            ledger: Some(SALES),
            ..one
        }]
        .into(),
        ..invoice(
            BaseVoucherKind::Sales,
            VoucherMode::ItemInvoice,
            KA_BUYER,
            Some(29),
            Vec::new(),
        )
    }
}

/// A voucher of `base` that moves stock and posts nothing.
fn note(id: u64, base: BaseVoucherKind, on: Date, one: InventoryLine) -> Voucher {
    Voucher {
        id: VoucherId(id),
        number: Some(format!("N/{id}").into()),
        date: on,
        inventory_lines: vec![one].into(),
        ..invoice(base, VoucherMode::ItemInvoice, SUPPLIER, None, Vec::new())
    }
}

fn post(api: &mut Api, v: Voucher) -> Result<Outcome<CommandResult>, ApiError> {
    api.execute(Command::PostVoucher(v))
}

fn refused(out: Result<Outcome<CommandResult>, ApiError>) -> String {
    match out {
        Err(e) => e.to_string(),
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    }
}

fn unsupported<T: std::fmt::Debug>(out: Result<Outcome<T>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

/// The closing quantity and value of the Widget on 31 March 2027.
fn closing(api: &Api) -> Vec<Cell> {
    let report = ok(api.report(&ReportParams {
        kind: ReportKind::StockSummary,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2027 - 03 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }));
    let row = report.rows.iter().find(|r| r.label == "Widget").unwrap();
    row.cells[6..8].to_vec()
}

/// 12 received of which 10 billed at 1,000.00, 12 received and billed at 1,000.00, then 12 sent out of
/// which `sent` billed at 1,500.00.
fn two_receipts(method: ValuationMethod, sent: i64) -> Vec<Cell> {
    let (_dir, mut api) = company_file();
    let mut item = widget();
    item.valuation = method;
    ok(api.execute(Command::AlterStockItem(item)));
    let receipt = BaseVoucherKind::ReceiptNote;
    let delivery = BaseVoucherKind::DeliveryNote;
    for v in [
        note(1, receipt, date!(2026 - 10 - 01), line(12, 10, 1_000)),
        note(2, receipt, date!(2026 - 10 - 02), line(12, 12, 1_000)),
        note(3, delivery, date!(2026 - 10 - 03), line(12, sent, 1_500)),
    ] {
        ok(post(&mut api, v));
    }
    closing(&api)
}

fn held(n: i64, rupees: i64) -> Vec<Cell> {
    vec![
        Cell::Qty(Qty(Decimal::from(n))),
        Cell::Amount(SignedAmount::dr(Paise::new(rupees * 100))),
    ]
}

// derived: the first receipt is 12 Widgets for 10 x 1,000 = 10,000.00, the second 12 for 12,000.00. The
// 12 sent out are the actual quantity, whatever is billed (10, or none), so 12 stay.
// FIFO: the first 12 left, the second 12 stay at 12,000.00.
// Average: 22,000.00 / 24 x 12 = 11,000.00.
#[test]
fn the_stock_moves_by_the_actual_quantity_at_the_lines_amount() {
    for sent in [10, 0, 12] {
        assert_eq!(two_receipts(ValuationMethod::Fifo, sent), held(12, 12_000));
        assert_eq!(
            two_receipts(ValuationMethod::AverageCost, sent),
            held(12, 11_000)
        );
    }
}

// derived: 12 supplied, 10 billed at 1,000.00: Quantity 10, Free 2, gross and assessable 10,000.00, and
// 9% + 9% on it. The voucher read back holds both quantities.
#[test]
fn the_e_invoice_gives_the_billed_and_the_free_quantity() {
    let (_dir, mut api) = company_file();
    let id = save_note(&mut api, "SI/0001", sale(line(12, 10, 1_000)));
    let v: Value = serde_json::from_str(&ok(api.einvoice_json(id))).unwrap();
    let item = &v["ItemList"][0];
    assert_eq!(item["Qty"].as_f64(), Some(10.0));
    assert_eq!(item["FreeQty"].as_f64(), Some(2.0));
    assert_eq!(item["UnitPrice"].as_f64(), Some(1_000.0));
    assert_eq!(item["TotAmt"].as_f64(), Some(10_000.0));
    assert_eq!(item["AssAmt"].as_f64(), Some(10_000.0));
    assert_eq!(item["CgstAmt"].as_f64(), Some(900.0));
    let books = ok(api.books());
    let kept = &books.vouchers.get(&id).unwrap().inventory_lines[0];
    assert_eq!(kept.qty, Qty(Decimal::from(12)));
    assert_eq!(kept.billed_qty(), Qty(Decimal::from(10)));
}

// derived: 10 supplied and 12 billed: the form has no field for goods billed and not supplied.
#[test]
fn more_billed_than_supplied_has_no_place_in_the_e_invoice() {
    let (_dir, mut api) = company_file();
    let id = save_note(&mut api, "SI/0001", sale(line(10, 12, 1_000)));
    let why = unsupported(api.einvoice_json(id));
    assert!(
        why.contains("Widget is billed for 12 and 10 moved"),
        "{why}"
    );
}

fn road() -> EwbTransport {
    EwbTransport {
        transporter_id: None,
        transporter_name: None,
        mode: Some(TransMode::Road),
        distance_km: 120,
        doc_no: None,
        doc_date: None,
        vehicle_no: Some("KA01AB1234".to_owned()),
        vehicle_type: Some(VehicleType::Regular),
    }
}

// derived: no source read says which quantity these two give, so each is refused by name, and the
// invoice still stands in GSTR-1's Table 4 at its value of 10,000.00.
#[test]
fn the_e_way_bill_and_table_12_are_refused_and_table_4_is_not() {
    let (_dir, mut api) = company_file();
    let id = save_note(&mut api, "SI/0001", sale(line(12, 10, 1_000)));
    let why = unsupported(api.eway_bill_json(id, &road()));
    assert!(
        why.contains("Widget is billed for another quantity"),
        "{why}"
    );
    let why = unsupported(api.einvoice_json_with_ewb(id, &road()));
    assert!(
        why.contains("Widget is billed for another quantity"),
        "{why}"
    );

    let october = Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap();
    let got = ok(api.gstr1(&gstin_of(COMPANY), october));
    let row = &got.gstr1.b2b[0].invoices[0];
    assert_eq!(row.items[0].taxable, Paise::new(1_000_000));
    assert!(got.gstr1.hsn.is_empty(), "{:?}", got.gstr1.hsn);
    let said = format!("{got:?}");
    assert!(
        said.contains("billed for 10 and 12 moved; no source read says which quantity Table 12"),
        "{said}"
    );
}

/// The strings a PDF writes as text (no string here has a bracket or an escape).
fn texts(pdf: &[u8]) -> Vec<String> {
    pdf.split(|b| *b == b'(')
        .skip(1)
        .filter_map(|part| part.split(|b| *b == b')').next())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect()
}

// derived: rule 46 asks for the "quantity in case of goods"; the rate is for the billed 10, so the
// invoice shows the 12 supplied and the 10 billed. One that bills what it supplies has one quantity.
#[test]
fn the_printed_invoice_shows_both_quantities() {
    let (_dir, mut api) = company_file();
    let id = save_note(&mut api, "SI/0001", sale(line(12, 10, 1_000)));
    let shown = texts(&ok(api.print_voucher(id))).join(" | ");
    assert!(shown.contains("Actual"), "{shown}");
    assert!(shown.contains("Billed"), "{shown}");
    let mut plain = sale(line(12, 12, 1_000));
    plain.id = VoucherId(2);
    let id = save_note(&mut api, "SI/0002", plain);
    let shown = texts(&ok(api.print_voucher(id))).join(" | ");
    assert!(!shown.contains("Billed"), "{shown}");
}

// derived: no page read says which quantity a tracking number, an order or a stock count takes. A
// billed quantity equal to the actual one, or an amount on a line that bills nothing, is no fact.
#[test]
fn a_billed_quantity_is_refused_where_nothing_says_what_it_counts() {
    let (_dir, mut api) = company_file();
    let on = date!(2026 - 10 - 01);
    let delivery = BaseVoucherKind::DeliveryNote;
    let with = |change: &dyn Fn(&mut InventoryLine)| {
        let mut one = line(12, 10, 1_000);
        change(&mut one);
        one
    };
    let tracked = with(&|l| l.refs.tracking = Some("DN/1".to_owned()));
    let why = refused(post(&mut api, note(1, delivery, on, tracked)));
    assert!(why.contains("tracking number"), "{why}");
    let ordered = with(&|l| l.refs.order = Some("SO/1".to_owned()));
    let why = refused(post(&mut api, note(1, delivery, on, ordered.clone())));
    assert!(why.contains("against an order"), "{why}");
    let why = refused(post(
        &mut api,
        note(1, BaseVoucherKind::SalesOrder, on, ordered),
    ));
    assert!(
        why.contains("which of the two this voucher counts"),
        "{why}"
    );
    let same = with(&|l| l.refs.billed = Some(l.qty));
    let why = refused(post(&mut api, note(1, delivery, on, same)));
    assert!(why.contains("leave it out"), "{why}");
    let free = with(&|l| l.refs.billed = Some(Qty(Decimal::ZERO)));
    let why = refused(post(&mut api, note(1, delivery, on, free)));
    assert!(why.contains("amount must be zero"), "{why}");
    let below = with(&|l| l.refs.billed = Some(Qty(Decimal::from(-1))));
    let why = refused(post(&mut api, note(1, delivery, on, below)));
    assert!(why.contains("below zero"), "{why}");
}

// derived: a line and a company stored before this round have neither field, and one that uses neither
// is written as before.
#[test]
fn the_stored_form_is_unchanged_without_a_billed_quantity() {
    let text = serde_json::to_string(&line(12, 12, 1_000)).unwrap();
    assert!(!text.contains("billed"), "{text}");
    assert_eq!(
        serde_json::from_str::<InventoryLine>(&text).unwrap(),
        line(12, 12, 1_000)
    );
    let text = serde_json::to_string(&line(12, 10, 1_000)).unwrap();
    assert_eq!(
        serde_json::from_str::<InventoryLine>(&text).unwrap(),
        line(12, 10, 1_000)
    );
    let mut company = s23_fixture::company();
    let text = serde_json::to_string(&company).unwrap();
    assert!(!text.contains("actual_billed"), "{text}");
    company.features.actual_billed = true;
    let text = serde_json::to_string(&company).unwrap();
    assert!(text.contains("actual_billed"), "{text}");
}

// derived: the switch is kept with the company, and turning it off again is not refused by a line that
// holds a billed quantity, which shows it all the same.
#[test]
fn the_company_switch_is_kept() {
    let (_dir, mut api) = company_file();
    let mut company = ok(api.books()).company.clone();
    assert!(!company.features.actual_billed);
    company.features.actual_billed = true;
    ok(api.alter_company(&company));
    assert!(ok(api.books()).company.features.actual_billed);
    save_note(&mut api, "SI/0001", sale(line(12, 10, 1_000)));
    company.features.actual_billed = false;
    ok(api.alter_company(&company));
}
