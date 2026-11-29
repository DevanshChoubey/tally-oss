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
//!   failed.
//!
//! All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::collections::BTreeMap;

use ledgerly_api::{ApiError, Command, TrackingSide};
use ledgerly_core::{
    Decimal, GodownId, LedgerId, Outcome, Paise, Period, Qty, Rate, SignedAmount, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, GodownAllocation, InventoryLine, LineRefs, Scenario, Voucher, VoucherMode,
    VoucherStatus,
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
        number: Some(format!("N/{id}")),
        series: None,
        date: on,
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: Some(party),
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: String::new(),
        ledger_lines: Vec::new(),
        inventory_lines: vec![line(qty, rupees, None, tracking)],
        gst: None,
        tally: None,
        extra: BTreeMap::new(),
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
    draft.inventory_lines = vec![line(qty, rupees, Some(ledger), tracking)];
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines;
    draft.gst = Some(built.stored);
    draft.number = Some(format!("V/{id}"));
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
    let summary = ok(api.report(&report(ReportKind::StockSummary)));
    let row = summary
        .rows
        .iter()
        .find(|r| r.depth == 0 && r.label == "Widget")
        .unwrap();
    (row.cells[6].clone(), row.cells[7].clone())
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
    let (_dir, mut api) = stocked();
    ok(api.execute(Command::PostVoucher(note(
        2,
        BaseVoucherKind::ReceiptNote,
        date!(2026 - 06 - 01),
        20,
        2_000,
        Some("RN/1"),
    ))));
    // DELIBERATE: the stock came in at 100.00 with the note; no page says whether a bill at
    // 110.00 revalues it, so the closing stock would have no sourced figure.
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
    // (periodic): inwards 100 for 10,000.00 and 3 for 300.00 = 103 for 10,300.00, rate 100.00;
    // 93 x 100.00 = 9,300.00. Inventory only: the trial balance is as it was. DN/1: 10 delivered,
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
    // provenance: derived. 93 + 20 - 5 = 108. Inwards 123 for 12,300.00, rate 100.00: 10,800.00.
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
