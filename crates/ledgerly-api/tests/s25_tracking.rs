//! Round s25: delivery and receipt notes, invoices against their tracking numbers, and rejections.
//!
//! Sources, read 2026-11-29:
//! - the delivery note page (<https://help.tallysolutions.com/delivery-note/>): a delivery note
//!   records goods dispatched "with or without recording a sales voucher"; each item has a
//!   Tracking No. (a New Number, or Not Applicable); an invoice and a delivery note with the same
//!   tracking number are linked; the invoice is "accounted for against the party ledger" and the
//!   stock value is "updated when the Delivery Note is recorded".
//! - the receipt note page (<https://help.tallysolutions.com/receipt-note/>): the same for goods
//!   received; a receipt note with Not Applicable will "act as an inventory document" and "will
//!   not affect the accounts"; a purchase invoice selects the receipt note's tracking number; a
//!   partly billed receipt note stays in Purchase Bill Pending; a bill with a New Number before
//!   the goods arrive is under "Bills Recd. but Goods not Recd.".
//! - the purchases FAQ (<https://help.tallysolutions.com/purchases-faq/>): a Rejection Out returns
//!   goods "against a Receipt Note", "with or without selecting the tracking number", and
//!   "affects only the inventory reports". The delivery note page: customer returns are recorded
//!   with a Rejections In voucher.
//!
//! - the average cost page (te9rel60 "Average Cost",
//!   <https://help.tallysolutions.com/docs/te9rel60/Reports/Display_Inventory_Reports/costing_method_avg_cost.htm>):
//!   a bill against a receipt note adds its difference from the note to the inward cost; a
//!   rejection out against the note comes off the inward cost.
//! - the TallyPrime receipt note, delivery note and Purchase Bills Pending pages
//!   (<https://help.tallysolutions.com/purchase-bills-pending/>) give no accounting entry for a
//!   note not yet billed: it shows in the bills pending list.
//!
//! Seen failing (round s25): every test failed to compile before `tracking_pending`, the
//! `tracking` field and the checks existed. Then, by breaking the code:
//! - M1 the invoice line's skip in `stock_load` removed: three tests failed
//!   (`an_invoice_against_the_tracking_number_moves_no_stock_again`,
//!   `an_invoice_before_the_goods_moves_its_stock_with_the_note`,
//!   `a_purchase_against_a_receipt_note_at_another_rate_is_refused`).
//! - M2 the rate check removed: `a_purchase_against_a_receipt_note_at_another_rate_is_refused`
//!   failed. (That test now uses a FIFO Widget, same assertions: the average cost page documents
//!   the average cost case, which the `the_average_cost_page_example_*` tests cover.)
//!
//! The average cost follow-up (round s25, 4a): the six tests from `page_example` on failed before
//! `tracking_value` and `average_cost_adjusted` existed (a refusal of the 125.00 bill, or a closing
//! value given where none is sourced), except
//! `a_receipt_note_after_a_bill_at_another_rate_is_refused` and
//! `a_bill_difference_finer_than_a_paisa_is_refused`, which the old rate check already refused;
//! they were seen failing by mutation (M3 the note-after-bill refusal made `Ok`, M4 the
//! finer-than-a-paisa refusal made `Ok`). M5 the rejection out kept in the valuation moves failed
//! three tests (`rejections_return_goods_against_the_notes` among them).
//!
//! All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{ApiError, Command, TrackingSide};
use ledgerly_core::{
    Decimal, GodownId, LedgerId, Outcome, Paise, Period, Qty, Rate, SignedAmount, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, GodownAllocation, InventoryLine, LineRefs, Scenario, ValuationMethod, Voucher,
    VoucherMode, VoucherStatus,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{
    ITEM, KA_BUYER, MAIN, PURCHASE, SALES, SUPPLIER, UNIT, company_file, invoice, ok, vtype,
};
use time::Date;
use time::macros::date;

fn line(qty: i64, rupees: i64, ledger: Option<LedgerId>, tracking: Option<&str>) -> InventoryLine {
    InventoryLine {
        item: ITEM,
        qty: Qty(Decimal::from(qty)),
        unit: UNIT,
        rate: Rate(Decimal::from(rupees) / Decimal::from(qty)),
        discount_percent: None,
        amount: Paise::new(rupees * 100),
        ledger,
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty: Qty(Decimal::from(qty)),
            amount: Paise::new(rupees * 100),
        }],
        refs: LineRefs {
            side: None,
            tracking: tracking.map(str::to_owned),
            ..LineRefs::default()
        },
    }
}

/// A stock-only voucher (a note or a rejection) of `base` with one line of the Widget.
fn note(
    id: u64,
    base: BaseVoucherKind,
    on: Date,
    qty: i64,
    rupees: i64,
    tracking: Option<&str>,
) -> Voucher {
    let party = if matches!(
        base,
        BaseVoucherKind::DeliveryNote | BaseVoucherKind::RejectionIn
    ) {
        KA_BUYER
    } else {
        SUPPLIER
    };
    Voucher {
        id: VoucherId(id),
        type_id: vtype(base),
        number: Some(format!("N/{id}").into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: Some(party),
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: Vec::new().into(),
        inventory_lines: vec![line(qty, rupees, None, tracking)].into(),
        gst: None,
        tally: None,
    }
}

/// A sales (to the Karnataka buyer) or purchase (from the supplier) invoice of the Widget.
fn bill(
    api: &mut ledgerly_api::Api,
    id: u64,
    base: BaseVoucherKind,
    on: Date,
    qty: i64,
    rupees: i64,
    tracking: Option<&str>,
) -> Result<Outcome<ledgerly_api::CommandResult>, ApiError> {
    let (party, ledger) = if base == BaseVoucherKind::Sales {
        (KA_BUYER, SALES)
    } else {
        (SUPPLIER, PURCHASE)
    };
    let mut draft = invoice(base, VoucherMode::ItemInvoice, party, Some(29), Vec::new());
    draft.inventory_lines = vec![line(qty, rupees, Some(ledger), tracking)].into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines.into();
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some(format!("V/{id}").into());
    draft.date = on;
    draft.id = VoucherId(id);
    api.execute(Command::PostVoucher(draft))
}

fn report(kind: ReportKind) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2027 - 03 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

/// The Widget's closing quantity and value on the stock summary.
fn closing(api: &ledgerly_api::Api) -> (Cell, Cell) {
    closing_on(api, date!(2027 - 03 - 31))
}

/// The Widget's row cells on the stock summary from 1 April 2026 to `to`.
fn summary_on(api: &ledgerly_api::Api, to: Date) -> Vec<Cell> {
    let mut p = report(ReportKind::StockSummary);
    p.period = Period::new(date!(2026 - 04 - 01), to).unwrap();
    p.as_of = to;
    let summary = ok(api.report(&p));
    summary
        .rows
        .iter()
        .find(|r| r.depth == 0 && r.label == "Widget")
        .unwrap()
        .cells
        .clone()
}

/// The Widget's closing quantity and value on the stock summary ending `to`.
fn closing_on(api: &ledgerly_api::Api, to: Date) -> (Cell, Cell) {
    let cells = summary_on(api, to);
    (cells[6].clone(), cells[7].clone())
}

/// The Widget has no value on the stock summary (round s96: the summary is still given, with the
/// Widget's quantities and no value): `what` and `reason` of its closing value cell.
fn unvalued(api: &ledgerly_api::Api) -> String {
    let summary = ok(api.report(&report(ReportKind::StockSummary)));
    let widget = summary
        .rows
        .iter()
        .find(|r| r.depth == 0 && r.label == "Widget")
        .unwrap();
    match &widget.cells[7] {
        Cell::Unsupported(u) => format!("{}: {}", u.what, u.reason),
        other @ (Cell::Amount(_)
        | Cell::Signed(_)
        | Cell::Qty(_)
        | Cell::Text(_)
        | Cell::Date(_)
        | Cell::Empty
        | Cell::Provisional { .. }) => {
            panic!("expected the Widget to have no value, got {other:?}")
        }
    }
}

fn dr_paise(paise: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(Paise::new(paise)))
}

fn qty(n: i64) -> Cell {
    Cell::Qty(Qty(Decimal::from(n)))
}

fn dr(rupees: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(Paise::new(rupees * 100)))
}

/// The reason text of a refused command.
fn refusal(out: Result<Outcome<ledgerly_api::CommandResult>, ApiError>) -> String {
    match out {
        Err(e) => e.to_string(),
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    }
}

/// A company holding 100 Widgets bought on 1 May at 100.00 (10,000.00) in Main Location.
fn stocked() -> (tempfile::TempDir, ledgerly_api::Api) {
    let (dir, mut api) = company_file();
    ok(bill(
        &mut api,
        1,
        BaseVoucherKind::Purchase,
        date!(2026 - 05 - 01),
        100,
        10_000,
        None,
    ));
    (dir, api)
}

/// A company whose Widget is valued at FIFO, holding 100 Widgets bought on 1 May at 100.00.
fn stocked_fifo() -> (tempfile::TempDir, ledgerly_api::Api) {
    let (dir, mut api) = company_file();
    let mut widget = s23_fixture::widget();
    widget.valuation = ValuationMethod::Fifo;
    ok(api.execute(Command::AlterStockItem(widget)));
    ok(bill(
        &mut api,
        1,
        BaseVoucherKind::Purchase,
        date!(2026 - 05 - 01),
        100,
        10_000,
        None,
    ));
    (dir, api)
}

/// (tracking number, party, pending quantity) rows of the pending list on `side`.
fn pending(api: &ledgerly_api::Api, side: TrackingSide) -> Vec<(String, LedgerId, Decimal)> {
    ok(api.tracking_pending(side, date!(2027 - 03 - 31)))
        .into_iter()
        .map(|p| (p.tracking, p.party, p.pending.0))
        .collect()
}

#[test]
fn a_delivery_note_moves_the_stock_and_no_account() {
    let (_dir, mut api) = stocked();
    let before = ok(api.report(&report(ReportKind::TrialBalance)));
    ok(api.execute(Command::PostVoucher(note(
        2,
        BaseVoucherKind::DeliveryNote,
        date!(2026 - 06 - 01),
        10,
        1_500,
        Some("DN/1"),
    ))));
    // provenance: derived. The delivery note page: the stock value is updated when the delivery
    // note is recorded, so 100 - 10 = 90 Widgets remain at the average cost 100.00 = 9,000.00;
    // the invoice, not the note, is accounted against the party, and no page gives an accounting
    // entry for an unbilled note, so the trial balance (which leaves closing stock out) is as it
    // was. The closing stock on the profit and loss and balance sheet moves with the note.
    assert_eq!(closing(&api), (qty(90), dr(9_000)));
    assert_eq!(ok(api.report(&report(ReportKind::TrialBalance))), before);
    // provenance: derived. 10 delivered on DN/1, nothing billed: 10 pending billing.
    assert_eq!(
        pending(&api, TrackingSide::Sales),
        [("DN/1".to_owned(), KA_BUYER, Decimal::from(10))]
    );
}

#[test]
fn an_invoice_against_the_tracking_number_moves_no_stock_again() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(note(
        2,
        BaseVoucherKind::DeliveryNote,
        date!(2026 - 06 - 01),
        10,
        1_500,
        Some("DN/1"),
    ))));
    let before = ok(api.report(&report(ReportKind::TrialBalance)));
    ok(bill(
        &mut api,
        3,
        BaseVoucherKind::Sales,
        date!(2026 - 06 - 05),
        6,
        900,
        Some("DN/1"),
    ));
    // provenance: derived. The stock left with the delivery note (delivery note page), so the
    // invoice of 6 against DN/1 leaves 90 Widgets at 100.00 = 9,000.00; it is accounted, so the
    // trial balance changes; 10 - 6 = 4 stay pending billing (a partly billed note stays
    // pending, receipt note page).
    assert_eq!(closing(&api), (qty(90), dr(9_000)));
    assert_ne!(ok(api.report(&report(ReportKind::TrialBalance))), before);
    assert_eq!(
        pending(&api, TrackingSide::Sales),
        [("DN/1".to_owned(), KA_BUYER, Decimal::from(4))]
    );
    ok(bill(
        &mut api,
        4,
        BaseVoucherKind::Sales,
        date!(2026 - 06 - 06),
        4,
        600,
        Some("DN/1"),
    ));
    // provenance: derived. 6 + 4 = 10 billed: the note is closed.
    assert_eq!(pending(&api, TrackingSide::Sales), []);
    assert_eq!(closing(&api), (qty(90), dr(9_000)));
}

#[test]
fn an_invoice_before_the_goods_moves_its_stock_with_the_note() {
    let (_dir, mut api) = stocked();
    ok(bill(
        &mut api,
        2,
        BaseVoucherKind::Purchase,
        date!(2026 - 06 - 01),
        20,
        2_000,
        Some("RN/7"),
    ));
    // provenance: derived. The receipt note page: a bill with a New Number before the goods is
    // "Bills Recd. but Goods not Recd."; the goods are not in stock yet: 100 Widgets, 10,000.00,
    // and 20 billed but not received shows as -20 pending (more billed than received).
    assert_eq!(closing(&api), (qty(100), dr(10_000)));
    assert_eq!(
        pending(&api, TrackingSide::Purchase),
        [("RN/7".to_owned(), SUPPLIER, Decimal::from(-20))]
    );
    ok(api.execute(Command::PostVoucher(note(
        3,
        BaseVoucherKind::ReceiptNote,
        date!(2026 - 06 - 03),
        20,
        2_000,
        Some("RN/7"),
    ))));
    // provenance: derived. The receipt note brings the 20 in at its amount: 120 for 10,000.00 +
    // 2,000.00 = 12,000.00 (average cost 100.00).
    assert_eq!(closing(&api), (qty(120), dr(12_000)));
    assert_eq!(pending(&api, TrackingSide::Purchase), []);
}

#[test]
fn a_purchase_against_a_receipt_note_at_another_rate_is_refused() {
    // Moved to a FIFO item in round s25 (4a follow-up): the average cost page documents the bill
    // rate difference for average cost (see `the_average_cost_page_example_*`); for FIFO no page
    // says what it does, so it stays refused. Same assertions as before.
    let (_dir, mut api) = stocked_fifo();
    ok(api.execute(Command::PostVoucher(note(
        2,
        BaseVoucherKind::ReceiptNote,
        date!(2026 - 06 - 01),
        20,
        2_000,
        Some("RN/1"),
    ))));
    // DELIBERATE: the stock came in at 100.00 with the note; for FIFO no page says whether a bill
    // at 110.00 revalues it, so the closing stock would have no sourced figure.
    let reason = refusal(bill(
        &mut api,
        3,
        BaseVoucherKind::Purchase,
        date!(2026 - 06 - 05),
        20,
        2_200,
        Some("RN/1"),
    ));
    assert!(reason.contains("RN/1"), "{reason}");
    assert!(reason.contains("rate"), "{reason}");
    ok(bill(
        &mut api,
        4,
        BaseVoucherKind::Purchase,
        date!(2026 - 06 - 05),
        20,
        2_000,
        Some("RN/1"),
    ));
    // provenance: derived. 100 + 20 = 120 Widgets for 12,000.00.
    assert_eq!(closing(&api), (qty(120), dr(12_000)));
}

#[test]
fn rejections_return_goods_against_the_notes() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(note(
        2,
        BaseVoucherKind::DeliveryNote,
        date!(2026 - 06 - 01),
        10,
        1_500,
        Some("DN/1"),
    ))));
    let before = ok(api.report(&report(ReportKind::TrialBalance)));
    ok(api.execute(Command::PostVoucher(note(
        3,
        BaseVoucherKind::RejectionIn,
        date!(2026 - 06 - 02),
        3,
        300,
        Some("DN/1"),
    ))));
    // provenance: derived. Rejections In bring the 3 back: 100 - 10 + 3 = 93. Average cost
    // (periodic): inwards 100 for 10,000.00, rate 100.00 (the 3 back are a negative outward, round
    // s110); 93 x 100.00 = 9,300.00. Inventory only: the trial balance is as it was. DN/1: 10 delivered,
    // 3 rejected, 7 pending billing.
    assert_eq!(closing(&api), (qty(93), dr(9_300)));
    assert_eq!(ok(api.report(&report(ReportKind::TrialBalance))), before);
    assert_eq!(
        pending(&api, TrackingSide::Sales),
        [("DN/1".to_owned(), KA_BUYER, Decimal::from(7))]
    );
    ok(api.execute(Command::PostVoucher(note(
        4,
        BaseVoucherKind::ReceiptNote,
        date!(2026 - 06 - 03),
        20,
        2_000,
        Some("RN/1"),
    ))));
    ok(api.execute(Command::PostVoucher(note(
        5,
        BaseVoucherKind::RejectionOut,
        date!(2026 - 06 - 04),
        5,
        500,
        Some("RN/1"),
    ))));
    // provenance: derived. 93 + 20 - 5 = 108. Inwards 120 for 12,000.00 less 5 for 500.00, rate 100.00: 10,800.00.
    // RN/1: 20 received, 5 rejected out, 15 pending billing.
    assert_eq!(closing(&api), (qty(108), dr(10_800)));
    assert_eq!(
        pending(&api, TrackingSide::Purchase),
        [("RN/1".to_owned(), SUPPLIER, Decimal::from(15))]
    );
}

#[test]
fn a_note_without_a_tracking_number_is_an_inventory_document_only() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(note(
        2,
        BaseVoucherKind::ReceiptNote,
        date!(2026 - 06 - 01),
        20,
        2_000,
        None,
    ))));
    // provenance: derived. The receipt note page: with Not Applicable it acts "as an inventory
    // document": 120 Widgets for 12,000.00, and nothing pending.
    assert_eq!(closing(&api), (qty(120), dr(12_000)));
    assert_eq!(pending(&api, TrackingSide::Purchase), []);
}

#[test]
fn a_tracking_number_belongs_to_the_notes_and_their_invoices() {
    let (_dir, mut api) = stocked();
    // A delivery note's tracking number on a purchase invoice: the number is of the sales side.
    ok(api.execute(Command::PostVoucher(note(
        2,
        BaseVoucherKind::DeliveryNote,
        date!(2026 - 06 - 01),
        10,
        1_500,
        Some("DN/1"),
    ))));
    let reason = refusal(bill(
        &mut api,
        3,
        BaseVoucherKind::Purchase,
        date!(2026 - 06 - 05),
        10,
        1_000,
        Some("DN/1"),
    ));
    assert!(reason.contains("DN/1"), "{reason}");
    // A tracking number on a stock journal line: only notes, rejections and their invoices
    // carry one (delivery note and receipt note pages).
    let mut journal = note(
        4,
        BaseVoucherKind::StockJournal,
        date!(2026 - 06 - 05),
        1,
        100,
        Some("X/1"),
    );
    journal.party = None;
    journal.inventory_lines[0].refs.side = Some(ledgerly_model::JournalSide::Source);
    let reason = refusal(api.execute(Command::PostVoucher(journal)));
    assert!(reason.contains("tracking"), "{reason}");
}

#[test]
fn a_rejection_against_another_partys_note_is_refused() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(note(
        2,
        BaseVoucherKind::DeliveryNote,
        date!(2026 - 06 - 01),
        10,
        1_500,
        Some("DN/1"),
    ))));
    let mut rejection = note(
        3,
        BaseVoucherKind::RejectionIn,
        date!(2026 - 06 - 02),
        3,
        300,
        Some("DN/1"),
    );
    rejection.party = Some(SUPPLIER);
    let reason = refusal(api.execute(Command::PostVoucher(rejection)));
    assert!(reason.contains("DN/1"), "{reason}");
}

#[test]
fn the_pending_list_counts_a_note_in_any_godown() {
    // A note in the second godown: the pending list is per tracking number and party, whatever
    // the godown.
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::CreateGodown(ledgerly_model::Godown {
        id: GodownId(2),
        name: "Store Room".to_owned(),
        parent: None,
        tally: None,
        gst_place: None,
    })));
    let mut rn = note(
        2,
        BaseVoucherKind::ReceiptNote,
        date!(2026 - 06 - 01),
        20,
        2_000,
        Some("RN/2"),
    );
    rn.inventory_lines[0].godowns[0].godown = GodownId(2);
    ok(api.execute(Command::PostVoucher(rn)));
    // provenance: derived. 20 received on RN/2, none billed.
    assert_eq!(
        pending(&api, TrackingSide::Purchase),
        [("RN/2".to_owned(), SUPPLIER, Decimal::from(20))]
    );
    assert_eq!(closing(&api), (qty(120), dr(12_000)));
}

/// The average cost page's example (te9rel60 "Average Cost", read 2026-11-29), on the Widget at
/// average cost in a company with no other stock: RN/1 receives 100 at 120.00 on 2 April; a
/// purchase against RN/1 bills 50 at 125.00 on 4 April; 15 are sold on 5 April; a rejection out
/// against RN/1 returns 5 at 120.00 on 10 April; a purchase against RN/1 bills 47 at 135.00 on
/// 24 April.
fn page_example(api: &mut ledgerly_api::Api) {
    // The 24 April bill's tax (6,345.00 at 18 per cent) rounds by 0.10: a rounding ledger takes it.
    let mut round = s23_fixture::plain(
        LedgerId(40),
        "Round off",
        ledgerly_model::ReservedGroup::IndirectExpenses,
    );
    round.reserved = Some(ledgerly_model::ReservedLedger::InvoiceRounding);
    ok(api.execute(Command::CreateLedger(round)));
    ok(api.execute(Command::PostVoucher(note(
        2,
        BaseVoucherKind::ReceiptNote,
        date!(2026 - 04 - 02),
        100,
        12_000,
        Some("RN/1"),
    ))));
    ok(bill(
        api,
        3,
        BaseVoucherKind::Purchase,
        date!(2026 - 04 - 04),
        50,
        6_250,
        Some("RN/1"),
    ));
    ok(bill(
        api,
        4,
        BaseVoucherKind::Sales,
        date!(2026 - 04 - 05),
        15,
        2_250,
        None,
    ));
    ok(api.execute(Command::PostVoucher(note(
        5,
        BaseVoucherKind::RejectionOut,
        date!(2026 - 04 - 10),
        5,
        600,
        Some("RN/1"),
    ))));
    ok(bill(
        api,
        6,
        BaseVoucherKind::Purchase,
        date!(2026 - 04 - 24),
        47,
        6_345,
        Some("RN/1"),
    ));
}

#[test]
fn the_average_cost_page_example_revalues_the_noted_stock_at_the_bill_rate() {
    let (_dir, mut api) = company_file();
    page_example(&mut api);
    // provenance: derived from the average cost page
    // (<https://help.tallysolutions.com/docs/te9rel60/Reports/Display_Inventory_Reports/costing_method_avg_cost.htm>,
    // read 2026-11-29): Average Cost = Total Inward Value / Total Inward Qty; "The difference
    // between the Receipt Note value and Purchase value will be added" to the Inward Cost, and
    // "the Rejection Out value automatically gets reduced from the Inward Cost". Its debit note
    // of 11 April (2 at 120.00 against the rejection) is left out: the page gives it no effect
    // ("[2 x 240] - [2 x 240] = Zero"), and debit notes carry no tracking number here.
    // 2 Apr: 100 for 12,000.00.
    assert_eq!(
        closing_on(&api, date!(2026 - 04 - 02)),
        (qty(100), dr(12_000))
    );
    // 4 Apr: 6,250.00 - 50 x 120.00 = 250.00 added: 100 for 12,250.00 (rate 122.50).
    assert_eq!(
        closing_on(&api, date!(2026 - 04 - 04)),
        (qty(100), dr(12_250))
    );
    // 5 Apr: 85 x 12,250.00 / 100 = 10,412.50.
    assert_eq!(
        closing_on(&api, date!(2026 - 04 - 05)),
        (qty(85), dr_paise(1_041_250))
    );
    // 10 Apr: the pool is 95 for 12,250.00 - 600.00 = 11,650.00; 80 x 11,650.00 / 95 =
    // 9,810.526... = 9,810.53 (the page: 80 at 122.63, 9,810.53).
    assert_eq!(
        closing_on(&api, date!(2026 - 04 - 10)),
        (qty(80), dr_paise(981_053))
    );
    // 24 Apr: 47 x 135.00 - 47 x 120.00 = 705.00 added: 95 for 12,355.00; 80 x 12,355.00 / 95 =
    // 10,404.210... = 10,404.21 (the page: 80 at 130.05, 10,404.21). The rate is not rounded
    // first: 80 x 130.05 would be 10,404.00.
    assert_eq!(
        closing_on(&api, date!(2026 - 04 - 24)),
        (qty(80), dr_paise(1_040_421))
    );
    // provenance: derived. RN/1: 100 received less 5 rejected = 95; 50 + 47 = 97 billed; 2 billed
    // beyond the goods (the page's debit note, not built, would settle them).
    assert_eq!(
        pending(&api, TrackingSide::Purchase),
        [("RN/1".to_owned(), SUPPLIER, Decimal::from(-2))]
    );
}

#[test]
fn the_stock_summary_gives_no_inwards_or_outwards_value_for_a_revalued_item() {
    let (_dir, mut api) = company_file();
    page_example(&mut api);
    let cells = summary_on(&api, date!(2026 - 04 - 30));
    // provenance: derived. Quantities: 100 in on RN/1; 15 sold and 5 rejected out = 20 out.
    assert_eq!(cells[2], qty(100));
    assert_eq!(cells[4], qty(20));
    // No page says how the stock summary shows the bill differences and the rejection taken off
    // the inward cost, so the inwards and outwards values are not given.
    assert!(matches!(cells[3], Cell::Unsupported(_)), "{:?}", cells[3]);
    assert!(matches!(cells[5], Cell::Unsupported(_)), "{:?}", cells[5]);
    assert_eq!(cells[7], dr_paise(1_040_421));
}

#[test]
fn a_revalued_item_moved_off_average_cost_has_no_closing_value() {
    let (_dir, mut api) = company_file();
    page_example(&mut api);
    let mut widget = s23_fixture::widget();
    widget.valuation = ValuationMethod::Fifo;
    let altered = api.execute(Command::AlterStockItem(widget));
    // Either the change is refused, or the stock is left without a value: the bill differences
    // and the rejection have no sourced FIFO treatment.
    if altered.is_ok() {
        let reason = unvalued(&api);
        assert!(
            reason.contains("Widget") && reason.contains("FIFO"),
            "{reason}"
        );
    }
}

#[test]
fn a_rejection_out_of_a_fifo_item_has_no_closing_value() {
    let (_dir, mut api) = stocked_fifo();
    ok(api.execute(Command::PostVoucher(note(
        2,
        BaseVoucherKind::ReceiptNote,
        date!(2026 - 06 - 01),
        20,
        2_400,
        Some("RN/1"),
    ))));
    ok(api.execute(Command::PostVoucher(note(
        3,
        BaseVoucherKind::RejectionOut,
        date!(2026 - 06 - 02),
        5,
        600,
        Some("RN/1"),
    ))));
    // No page gives a rejection out's effect under FIFO (the FIFO page has none), so the stock
    // is not valued.
    let reason = unvalued(&api);
    assert!(
        reason.contains("Widget") && reason.contains("FIFO"),
        "{reason}"
    );
}

#[test]
fn a_rejection_out_without_a_tracking_number_has_no_closing_value_at_average_cost() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(note(
        2,
        BaseVoucherKind::RejectionOut,
        date!(2026 - 06 - 02),
        5,
        500,
        None,
    ))));
    // The average cost page takes a rejection out against a receipt note's tracking number off
    // the inward cost; one with no tracking number has no source, so the stock is not valued.
    let reason = unvalued(&api);
    assert!(
        reason.contains("Widget") && reason.contains("no tracking number"),
        "{reason}"
    );
}

#[test]
fn a_receipt_note_after_a_bill_at_another_rate_is_refused() {
    let (_dir, mut api) = stocked();
    ok(bill(
        &mut api,
        2,
        BaseVoucherKind::Purchase,
        date!(2026 - 06 - 01),
        10,
        1_250,
        Some("RN/9"),
    ));
    // The page's difference is taken from a bill against a note already received; a note after
    // a bill at another rate has no source.
    let reason = refusal(api.execute(Command::PostVoucher(note(
        3,
        BaseVoucherKind::ReceiptNote,
        date!(2026 - 06 - 03),
        10,
        1_200,
        Some("RN/9"),
    ))));
    assert!(reason.contains("RN/9"), "{reason}");
}

#[test]
fn a_bill_difference_finer_than_a_paisa_is_refused() {
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(note(
        2,
        BaseVoucherKind::ReceiptNote,
        date!(2026 - 06 - 01),
        3,
        100,
        Some("RN/1"),
    ))));
    // 1 at 50.00 against a note rate of 33.333...: the difference 16.666... is not a paisa
    // amount, so there is no figure for it.
    let reason = refusal(bill(
        &mut api,
        3,
        BaseVoucherKind::Purchase,
        date!(2026 - 06 - 05),
        1,
        50,
        Some("RN/1"),
    ));
    assert!(reason.contains("RN/1"), "{reason}");
}

/// Round s110: the two sides number their notes apart. Both help pages give a note its own number
/// as the tracking number by default, and each voucher type starts at 1.
#[test]
fn a_receipt_note_and_a_delivery_note_may_have_the_same_number() {
    let (_dir, mut api) = stocked();
    let day = date!(2026 - 06 - 01);
    for (id, base, n) in [
        (2, BaseVoucherKind::ReceiptNote, 20),
        (3, BaseVoucherKind::DeliveryNote, 10),
    ] {
        ok(api.execute(Command::PostVoucher(note(
            id,
            base,
            day,
            n,
            n * 100,
            Some("1"),
        ))));
    }
    // provenance: derived. 20 received and 10 delivered, neither billed.
    assert_eq!(
        pending(&api, TrackingSide::Purchase),
        [("1".to_owned(), SUPPLIER, Decimal::from(20))]
    );
    assert_eq!(
        pending(&api, TrackingSide::Sales),
        [("1".to_owned(), KA_BUYER, Decimal::from(10))]
    );
    // Each side's invoice takes its own: 20 billed leaves the purchase side with nothing.
    let bought = date!(2026 - 06 - 02);
    ok(bill(
        &mut api,
        4,
        BaseVoucherKind::Purchase,
        bought,
        20,
        2_000,
        Some("1"),
    ));
    assert_eq!(pending(&api, TrackingSide::Purchase), []);
    // Another customer still cannot take the number on the sales side.
    let mut other = note(5, BaseVoucherKind::DeliveryNote, day, 1, 100, Some("1"));
    other.party = Some(SUPPLIER);
    let reason = refusal(api.execute(Command::PostVoucher(other)));
    assert!(reason.contains("another party"), "{reason}");
}
