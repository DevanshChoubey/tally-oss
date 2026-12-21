//! Round s110: faults found by working stock figures out by hand and then reading the code.
//!
//! Provenance: every figure is `derived` by hand next to it, at average cost unless it says
//! otherwise: total inward value over total inward quantity, closed each 31 March
//! (`ledgerly_stock::avg` has the pages). Notes with items move stock and post to no ledger. All
//! data is fictional.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, ApiError, Command, CommandResult, TrackingSide};
use ledgerly_core::{
    BatchId, Decimal, LedgerId, Outcome, Paise, Period, Qty, Rate, SignedAmount, StockItemId,
    VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, Batch, GodownAllocation, InventoryLine, JournalSide, LineRefs, OpeningStock,
    Scenario, StandardCost, StockItem, ValuationMethod, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{
    ITEM, KA_BUYER, MAIN, MH_BUYER, SALES, SUPPLIER, UNIT, company_file, invoice, ok, widget,
};
use time::Date;
use time::macros::date;

fn line(qty: i64, rupees: i64, batch: Option<BatchId>, refs: LineRefs) -> InventoryLine {
    let (quantity, amount) = (Qty(Decimal::from(qty)), Paise::new(rupees * 100));
    InventoryLine {
        refs,
        item: ITEM,
        qty: quantity,
        unit: UNIT,
        rate: Rate(Decimal::from(rupees) / Decimal::from(qty)),
        discount_percent: None,
        amount,
        ledger: None,
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch,
            qty: quantity,
            amount,
        }],
    }
}

fn tracked(number: &str) -> LineRefs {
    LineRefs {
        tracking: Some(number.to_owned()),
        ..LineRefs::default()
    }
}

fn ordered(number: &str) -> LineRefs {
    LineRefs {
        order: Some(number.to_owned()),
        ..LineRefs::default()
    }
}

fn voucher(
    id: u64,
    base: BaseVoucherKind,
    party: Option<LedgerId>,
    on: Date,
    lines: Vec<InventoryLine>,
) -> Voucher {
    Voucher {
        id: VoucherId(id),
        number: Some(format!("N/{id}").into()),
        date: on,
        party,
        inventory_lines: lines.into(),
        ..invoice(base, VoucherMode::ItemInvoice, SUPPLIER, None, Vec::new())
    }
}

fn post(api: &mut Api, v: Voucher) -> Result<Outcome<CommandResult>, ApiError> {
    api.execute(Command::PostVoucher(v))
}

fn refusal(out: Result<Outcome<CommandResult>, ApiError>) -> String {
    match out {
        Err(e) => e.to_string(),
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    }
}

/// A receipt note of `qty` Widgets for `rupees` under no tracking number.
fn receive(api: &mut Api, id: u64, on: Date, qty: i64, rupees: i64) {
    let lines = vec![line(qty, rupees, None, LineRefs::default())];
    ok(post(
        api,
        voucher(id, BaseVoucherKind::ReceiptNote, Some(SUPPLIER), on, lines),
    ));
}

fn report(api: &Api, kind: ReportKind, from: Date, to: Date) -> Report {
    ok(api.report(&ReportParams {
        kind,
        period: Period::new(from, to).unwrap(),
        as_of: to,
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }))
}

fn cells(report: &Report, label: &str) -> Vec<Cell> {
    report
        .rows
        .iter()
        .find(|row| row.label == label)
        .unwrap_or_else(|| panic!("no row {label:?} in {:?}", report.rows))
        .cells
        .clone()
}

/// The Widget's closing quantity and value in the stock summary from `from` to `to`.
fn closing(api: &Api, from: Date, to: Date) -> Vec<Cell> {
    cells(&report(api, ReportKind::StockSummary, from, to), "Widget")[6..8].to_vec()
}

fn qty(n: i64) -> Cell {
    Cell::Qty(Qty(Decimal::from(n)))
}

fn dr(rupees: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(Paise::new(rupees * 100)))
}

const YEAR_1: Date = date!(2026 - 04 - 01);
const YEAR_2: Date = date!(2027 - 04 - 01);

fn pending(api: &Api, side: TrackingSide, on: Date) -> Vec<(String, LedgerId, Decimal)> {
    ok(api.tracking_pending(side, on))
        .into_iter()
        .map(|p| (p.tracking, p.party, p.pending.0))
        .collect()
}

// Voucher numbers start again at 1 each year (the default of every type), and a note's tracking
// number is its own number. So the new year's first note has last year's first number.
#[test]
fn the_first_delivery_note_of_a_new_year_is_not_last_years_of_another_customer() {
    use BaseVoucherKind::{DeliveryNote, RejectionIn};
    let (_dir, mut api) = company_file();
    receive(&mut api, 1, date!(2026 - 04 - 10), 20, 2_000);
    let sent = |id, party, on, n| {
        voucher(
            id,
            DeliveryNote,
            Some(party),
            on,
            vec![line(n, n * 150, None, tracked("1"))],
        )
    };
    ok(post(&mut api, sent(2, KA_BUYER, date!(2026 - 05 - 01), 3)));
    // Within the year it is one number, and one customer's.
    let said = refusal(post(&mut api, sent(3, MH_BUYER, date!(2027 - 03 - 31), 2)));
    assert!(said.contains("another party"), "{said}");
    ok(post(&mut api, sent(3, MH_BUYER, YEAR_2, 2)));
    // A rejection means its own customer's note: 1 of the 2 comes back.
    let back = voucher(
        4,
        RejectionIn,
        Some(MH_BUYER),
        date!(2027 - 04 - 05),
        vec![line(1, 150, None, tracked("1"))],
    );
    ok(post(&mut api, back));
    assert_eq!(
        pending(&api, TrackingSide::Sales, date!(2027 - 04 - 30)),
        [
            ("1".to_owned(), KA_BUYER, Decimal::from(3)),
            ("1".to_owned(), MH_BUYER, Decimal::from(1)),
        ]
    );
    // A customer with no note of that number still has nothing under it.
    let other = voucher(
        5,
        RejectionIn,
        Some(SUPPLIER),
        date!(2027 - 04 - 06),
        vec![line(1, 150, None, tracked("1"))],
    );
    let said = refusal(post(&mut api, other));
    assert!(said.contains("another party"), "{said}");
}

#[test]
fn receipt_notes_of_two_years_with_one_number_are_valued_apart() {
    // derived: 10 for 1,000.00 in 2026-27. In 2027-28 another supplier's note, also number 1,
    // brings 10 for 1,200.00: 20 for 2,200.00.
    let (_dir, mut api) = company_file();
    for (id, party, on, rupees) in [
        (1, SUPPLIER, date!(2026 - 05 - 01), 1_000),
        (2, KA_BUYER, date!(2027 - 05 - 01), 1_200),
    ] {
        let lines = vec![line(10, rupees, None, tracked("1"))];
        ok(post(
            &mut api,
            voucher(id, BaseVoucherKind::ReceiptNote, Some(party), on, lines),
        ));
    }
    assert_eq!(
        closing(&api, YEAR_2, date!(2028 - 03 - 31)),
        [qty(20), dr(2_200)]
    );
}

#[test]
fn the_first_order_of_a_new_year_is_not_last_years_of_another_customer() {
    use BaseVoucherKind::{DeliveryNote, SalesOrder};
    let (_dir, mut api) = company_file();
    receive(&mut api, 1, date!(2026 - 04 - 10), 20, 2_000);
    let order = |id, party, on, n: i64| {
        let mut l = line(n, n * 150, None, ordered("1"));
        l.ledger = Some(SALES);
        voucher(id, SalesOrder, Some(party), on, vec![l])
    };
    ok(post(&mut api, order(2, KA_BUYER, date!(2026 - 05 - 01), 5)));
    let said = refusal(post(&mut api, order(3, MH_BUYER, date!(2026 - 06 - 01), 4)));
    assert!(said.contains("already the number of"), "{said}");
    ok(post(&mut api, order(3, MH_BUYER, YEAR_2, 4)));
    let sent = voucher(
        4,
        DeliveryNote,
        Some(MH_BUYER),
        date!(2027 - 04 - 10),
        vec![line(3, 450, None, ordered("1"))],
    );
    ok(post(&mut api, sent));
    // derived: 5 of the first order, and 4 - 3 = 1 of the second.
    let open: Vec<(LedgerId, Decimal)> =
        ok(api.order_outstanding(TrackingSide::Sales, date!(2027 - 04 - 30)))
            .into_iter()
            .map(|o| (o.party, o.pending.0))
            .collect();
    assert_eq!(
        open,
        [(KA_BUYER, Decimal::from(5)), (MH_BUYER, Decimal::from(1)),]
    );
}

#[test]
fn a_post_dated_rejection_comes_off_its_note_from_its_date() {
    // derived: 10 for 2,000.00 and, under R1, 10 for 1,000.00: 20 for 3,000.00. A rejection out
    // of 4 at 100.00 against R1 takes 4 and 400.00 off the inward cost (the average cost page, as
    // for a regular one): 16 for 2,600.00. As an issue it would leave 16 x 150.00 = 2,400.00.
    let (_dir, mut api) = company_file();
    receive(&mut api, 1, date!(2026 - 05 - 01), 10, 2_000);
    let under = |n: i64| vec![line(n, n * 100, None, tracked("R1"))];
    let note = voucher(
        2,
        BaseVoucherKind::ReceiptNote,
        Some(SUPPLIER),
        date!(2026 - 06 - 01),
        under(10),
    );
    ok(post(&mut api, note));
    let mut back = voucher(
        3,
        BaseVoucherKind::RejectionOut,
        Some(SUPPLIER),
        date!(2026 - 06 - 10),
        under(4),
    );
    back.status = VoucherStatus::PostDated;
    ok(post(&mut api, back));
    assert_eq!(
        closing(&api, YEAR_1, date!(2026 - 06 - 30)),
        [qty(16), dr(2_600)]
    );
    assert_eq!(
        closing(&api, YEAR_1, date!(2026 - 06 - 09)),
        [qty(20), dr(3_000)]
    );
    // derived: 10 received less 4 sent back is 6 to be billed, and 10 the day before.
    let on = |d| pending(&api, TrackingSide::Purchase, d)[0].2;
    assert_eq!(on(date!(2026 - 06 - 10)), Decimal::from(6));
    assert_eq!(on(date!(2026 - 06 - 09)), Decimal::from(10));
}

#[test]
fn standard_cost_from_the_books_first_day_gives_the_first_year_its_statements() {
    let (_dir, mut api) = company_file();
    // derived: 10 held at a standard cost of 50.00 from the first day: 500.00 both when the year
    // opens and when it closes. The second item has no cost and no stock: worth nothing, and no
    // reason to refuse the statements.
    let at_cost = StockItem {
        valuation: ValuationMethod::StandardCost,
        standard_costs: vec![StandardCost {
            from: YEAR_1,
            rate: Rate(Decimal::from(50)),
        }],
        opening: vec![OpeningStock {
            godown: MAIN,
            batch: None,
            qty: Qty(Decimal::from(10)),
            rate: Rate(Decimal::from(45)),
        }],
        ..widget()
    };
    ok(api.execute(Command::AlterStockItem(at_cost)));
    ok(api.execute(Command::CreateStockItem(StockItem {
        id: StockItemId(2),
        name: "Gadget".to_owned(),
        valuation: ValuationMethod::StandardCost,
        ..widget()
    })));
    let to = date!(2027 - 03 - 31);
    let account = report(&api, ReportKind::ProfitAndLoss, YEAR_1, to);
    assert_eq!(cells(&account, "Opening stock"), vec![dr(500)]);
    let sheet = report(&api, ReportKind::BalanceSheet, YEAR_1, to);
    assert!(
        cells(&sheet, "Closing stock").contains(&dr(500)),
        "{:?}",
        sheet.rows
    );
}

#[test]
fn an_optional_voucher_does_not_stop_a_count_and_a_later_entry_moves_its_shortage() {
    use BaseVoucherKind::{DeliveryNote, PhysicalStock};
    let (_dir, mut api) = company_file();
    let day = date!(2026 - 05 - 10);
    receive(&mut api, 1, date!(2026 - 05 - 01), 10, 1_000);
    let mut maybe = voucher(
        2,
        DeliveryNote,
        Some(KA_BUYER),
        day,
        vec![line(1, 150, None, LineRefs::default())],
    );
    maybe.status = VoucherStatus::Optional;
    ok(post(&mut api, maybe));
    let count = voucher(
        3,
        PhysicalStock,
        None,
        day,
        vec![line(8, 800, None, LineRefs::default())],
    );
    ok(post(&mut api, count));
    // derived: 10 in the books, 8 counted, 2 short at 100.00: 8 for 800.00.
    let end = date!(2026 - 05 - 31);
    assert_eq!(closing(&api, YEAR_1, end), [qty(8), dr(800)]);
    // 5 more for 500.00 entered for 5 May: 15 in the books on the 10th, still 8 counted, so 7
    // short; 15 for 1,500.00 is 100.00 each, 8 for 800.00.
    receive(&mut api, 4, date!(2026 - 05 - 05), 5, 500);
    assert_eq!(closing(&api, YEAR_1, end), [qty(8), dr(800)]);
    let row = cells(
        &report(&api, ReportKind::StockSummary, YEAR_1, end),
        "Widget",
    );
    assert_eq!((&row[2], &row[4]), (&qty(15), &qty(7)));
}

const B1: BatchId = BatchId(1);
const B2: BatchId = BatchId(2);

#[test]
fn a_change_of_batch_is_no_purchase_of_the_batch_and_no_movement_of_the_godown() {
    let (_dir, mut api) = company_file();
    ok(api.execute(Command::AlterStockItem(StockItem {
        batches_enabled: true,
        ..widget()
    })));
    for (id, name) in [(B1, "First lot"), (B2, "Second lot")] {
        ok(api.execute(Command::CreateBatch(Batch {
            id,
            item: ITEM,
            name: name.to_owned(),
            mfg: None,
            expiry: None,
        })));
    }
    let note = voucher(
        1,
        BaseVoucherKind::ReceiptNote,
        Some(SUPPLIER),
        date!(2026 - 05 - 01),
        vec![line(10, 1_000, Some(B1), LineRefs::default())],
    );
    ok(post(&mut api, note));
    let on = |side| LineRefs {
        side: Some(side),
        ..LineRefs::default()
    };
    let journal = voucher(
        2,
        BaseVoucherKind::StockJournal,
        None,
        date!(2026 - 05 - 02),
        vec![
            line(4, 400, Some(B1), on(JournalSide::Source)),
            line(4, 400, Some(B2), on(JournalSide::Destination)),
        ],
    );
    ok(post(&mut api, journal));
    let end = date!(2026 - 05 - 31);
    // derived: 10 came in for 1,000.00, all to the one godown, and nothing left it.
    let summary = report(&api, ReportKind::StockSummary, YEAR_1, end);
    let godown = summary.rows.iter().find(|r| r.depth == 1).unwrap();
    assert_eq!(godown.cells[2..5], [qty(10), dr(1_000), qty(0)]);
    // The first lot took the 10 and gave 4; the second received 4 from it, which it did not buy.
    let batches = report(&api, ReportKind::BatchSummary, YEAR_1, end);
    let first = cells(&batches, "First lot");
    assert_eq!(first[2..5], [qty(10), dr(1_000), qty(4)]);
    let second = cells(&batches, "Second lot");
    assert_eq!((&second[2], &second[6]), (&qty(4), &qty(4)));
    assert!(matches!(second[3], Cell::Unsupported(_)), "{second:?}");
}

/// A sales invoice or a credit note of `n` Widgets to the Karnataka buyer, with its tax.
fn bill(
    api: &mut Api,
    id: u64,
    base: BaseVoucherKind,
    n: i64,
    against: Option<(&str, Date)>,
) -> Result<Outcome<CommandResult>, ApiError> {
    bill_on(api, id, base, date!(2026 - 10 - 05), n, against)
}

/// As [`bill`], dated `on`.
fn bill_on(
    api: &mut Api,
    id: u64,
    base: BaseVoucherKind,
    on: Date,
    n: i64,
    against: Option<(&str, Date)>,
) -> Result<Outcome<CommandResult>, ApiError> {
    let mut v = invoice(
        base,
        VoucherMode::ItemInvoice,
        KA_BUYER,
        Some(29),
        Vec::new(),
    );
    let mut sold = line(n, n * 100, None, LineRefs::default());
    sold.ledger = Some(SALES);
    v.inventory_lines = vec![sold].into();
    v.id = VoucherId(id);
    v.date = on;
    v.reference = against.map(|(number, _)| number.into());
    v.reference_date = against.map(|(_, on)| on);
    let built = ok(api.invoice_gst(&v));
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    v.number = Some(if base == BaseVoucherKind::Sales {
        "1".into()
    } else {
        format!("C/{id}").into()
    });
    post(api, v)
}

#[test]
fn a_return_against_an_invoice_of_before_the_books_is_not_held_to_this_years_number() {
    use BaseVoucherKind::{CreditNote, Sales};
    let (_dir, mut api) = company_file();
    receive(&mut api, 1, date!(2026 - 04 - 10), 20, 2_000);
    // Invoice 1 of 5 October 2026 has 2. The customer returns 5 of last year's invoice 1, of
    // February 2026, which these books do not hold.
    ok(bill(&mut api, 2, Sales, 2, None));
    ok(bill(
        &mut api,
        3,
        CreditNote,
        5,
        Some(("1", date!(2026 - 02 - 10))),
    ));
    // derived: of this year's invoice 1, 5 of the 2 cannot come back.
    let this_year = Some(("1", date!(2026 - 10 - 05)));
    let said = refusal(bill(&mut api, 4, CreditNote, 5, this_year));
    assert!(said.contains("has only 2 pcs"), "{said}");
    ok(bill(&mut api, 4, CreditNote, 2, this_year));
}

#[test]
fn a_note_is_shown_the_latest_invoice_of_a_number_used_each_year() {
    use BaseVoucherKind::{CreditNote, Sales};
    let (_dir, mut api) = company_file();
    receive(&mut api, 1, date!(2026 - 04 - 10), 20, 2_000);
    // derived: invoice 1 of 2026-27 has 2 and invoice 1 of 2027-28 has 4.
    ok(bill(&mut api, 2, Sales, 2, None));
    let second = date!(2027 - 04 - 05);
    ok(bill_on(&mut api, 3, Sales, second, 4, None));
    let found = ok(api.invoiced_against(CreditNote, KA_BUYER, "1"));
    assert_eq!(found.date, second);
    assert_eq!(found.lines[0].qty, Qty(Decimal::from(4)));
}
