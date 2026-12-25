//! Round s111 review: a debit note against a tracking number after the vouchers it rests on change.
//!
//! provenance: derived. A debit note under a receipt note's tracking number moves no stock, because the
//! rejection out of that number sent the goods back (the average cost page's example, cited in
//! `ledgerly_stock::tracking`). So once the rejection is gone the goods are back in the stock while the
//! supplier's account still has them returned: the change has to be refused, as an order is kept for
//! its notes.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, ApiError, Command, CommandResult};
use ledgerly_core::{Decimal, LedgerId, Outcome, Paise, Qty, Rate, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, GodownAllocation, InventoryLine, LineRefs, Voucher, VoucherMode, VoucherStatus,
};
use s23_fixture::{
    ITEM, KA_BUYER, MAIN, PURCHASE, SALES, SUPPLIER, UNIT, company_file, invoice, ok, vtype,
};
use time::Date;
use time::macros::date;

fn q(n: i64) -> Qty {
    Qty(Decimal::from(n))
}

/// `qty` Widgets for `paise` in all.
fn line(qty: i64, paise: i64, tracking: Option<&str>, order: Option<&str>) -> InventoryLine {
    InventoryLine {
        item: ITEM,
        qty: q(qty),
        unit: UNIT,
        rate: Rate(Decimal::new(paise, 2) / Decimal::from(qty)),
        discount_percent: None,
        amount: Paise::new(paise),
        ledger: None,
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty: q(qty),
            amount: Paise::new(paise),
        }],
        refs: LineRefs {
            tracking: tracking.map(str::to_owned),
            order: order.map(str::to_owned),
            ..LineRefs::default()
        },
    }
}

/// An order, a note or a rejection.
fn stock_voucher(id: u64, base: BaseVoucherKind, on: Date, lines: Vec<InventoryLine>) -> Voucher {
    let sales = matches!(
        base,
        BaseVoucherKind::SalesOrder | BaseVoucherKind::DeliveryNote | BaseVoucherKind::RejectionIn
    );
    Voucher {
        id: VoucherId(id),
        type_id: vtype(base),
        number: Some(format!("N/{id}").into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: Some(if sales { KA_BUYER } else { SUPPLIER }),
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: Vec::new().into(),
        inventory_lines: lines.into(),
        gst: None,
        tally: None,
    }
}

/// Posts a sales or purchase invoice or a debit note with `lines`.
fn bill(
    api: &mut Api,
    id: u64,
    base: BaseVoucherKind,
    on: Date,
    lines: Vec<InventoryLine>,
) -> Result<Outcome<CommandResult>, ApiError> {
    let (party, ledger) = if base == BaseVoucherKind::Sales {
        (KA_BUYER, SALES)
    } else {
        (SUPPLIER, PURCHASE)
    };
    let mut draft = invoice(base, VoucherMode::ItemInvoice, party, Some(29), Vec::new());
    let lines: Vec<InventoryLine> = lines
        .into_iter()
        .map(|l| InventoryLine {
            ledger: Some(ledger),
            ..l
        })
        .collect();
    draft.inventory_lines = lines.into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines.into();
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some(format!("V/{id}").into());
    draft.date = on;
    draft.id = VoucherId(id);
    api.execute(Command::PostVoucher(draft))
}

/// The ledger an invoice total's rounding to the rupee goes to.
fn rounding(api: &mut Api) {
    let mut round = s23_fixture::plain(
        LedgerId(40),
        "Round off",
        ledgerly_model::ReservedGroup::IndirectExpenses,
    );
    round.reserved = Some(ledgerly_model::ReservedLedger::InvoiceRounding);
    ok(api.execute(Command::CreateLedger(round)));
}

fn post(api: &mut Api, v: Voucher) {
    ok(api.execute(Command::PostVoucher(v)));
}

fn refusal(out: Result<Outcome<CommandResult>, ApiError>) -> String {
    match out {
        Err(e) => e.to_string(),
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    }
}

/// The average cost page's entries but its debit note: RN/1 100 at 120.00 on 2 April; 50 billed at
/// 125.00 on 4 April; 15 sold on 5 April; 5 rejected out at 120.00 on 10 April; 47 billed at 135.00
/// on 24 April.
fn page_example(api: &mut Api) {
    rounding(api);
    post(
        api,
        stock_voucher(
            2,
            BaseVoucherKind::ReceiptNote,
            date!(2026 - 04 - 02),
            vec![line(100, 1_200_000, Some("RN/1"), None)],
        ),
    );
    ok(bill(
        api,
        3,
        BaseVoucherKind::Purchase,
        date!(2026 - 04 - 04),
        vec![line(50, 625_000, Some("RN/1"), None)],
    ));
    ok(bill(
        api,
        4,
        BaseVoucherKind::Sales,
        date!(2026 - 04 - 05),
        vec![line(15, 225_000, None, None)],
    ));
    post(
        api,
        stock_voucher(
            5,
            BaseVoucherKind::RejectionOut,
            date!(2026 - 04 - 10),
            vec![line(5, 60_000, Some("RN/1"), None)],
        ),
    );
    ok(bill(
        api,
        6,
        BaseVoucherKind::Purchase,
        date!(2026 - 04 - 24),
        vec![line(47, 634_500, Some("RN/1"), None)],
    ));
}

/// The page's example with its debit note, no. 7, for 2 of the 5 rejected out.
fn with_debit_note() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    page_example(&mut api);
    ok(bill(
        &mut api,
        7,
        BaseVoucherKind::DebitNote,
        date!(2026 - 04 - 11),
        vec![line(2, 24_000, Some("RN/1"), None)],
    ));
    (dir, api)
}

fn stored(api: &Api, id: u64) -> Voucher {
    ok(api.books())
        .vouchers
        .get(&VoucherId(id))
        .unwrap()
        .clone()
}

fn says_the_debit_note(text: &str) {
    assert!(text.contains("V/7") && text.contains("RN/1"), "{text}");
}

#[test]
fn a_rejection_a_debit_note_rests_on_cannot_be_deleted_or_cancelled() {
    let (_dir, mut api) = with_debit_note();
    says_the_debit_note(&refusal(api.execute(Command::DeleteVoucher(VoucherId(5)))));
    says_the_debit_note(&refusal(api.execute(Command::CancelVoucher(VoucherId(5)))));
    // Once the debit note is cancelled, it can.
    ok(api.execute(Command::CancelVoucher(VoucherId(7))));
    ok(api.execute(Command::DeleteVoucher(VoucherId(5))));
}

#[test]
fn a_rejection_cannot_be_altered_below_its_debit_note() {
    let (_dir, mut api) = with_debit_note();
    let with = |api: &Api, qty, paise, tracking| {
        let mut v = stored(api, 5);
        v.inventory_lines = vec![line(qty, paise, tracking, None)].into();
        Command::AlterVoucher(v)
    };
    // 1 rejected out, 2 debited.
    let change = with(&api, 1, 12_000, Some("RN/1"));
    says_the_debit_note(&refusal(api.execute(change)));
    // No longer under the number.
    let change = with(&api, 5, 60_000, None);
    says_the_debit_note(&refusal(api.execute(change)));
    // 2 rejected out for the 2 debited is enough.
    let change = with(&api, 2, 24_000, Some("RN/1"));
    ok(api.execute(change));
}

/// RN/1 for 100 at 120.00 (no. 2), one bill for `billed` at 125.00 (no. 3), 5 rejected out (no. 5) and
/// 2 debited at 120.00 (no. 7).
fn with_one_bill(billed: i64) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    rounding(&mut api);
    post(
        &mut api,
        stock_voucher(
            2,
            BaseVoucherKind::ReceiptNote,
            date!(2026 - 04 - 02),
            vec![line(100, 1_200_000, Some("RN/1"), None)],
        ),
    );
    ok(bill(
        &mut api,
        3,
        BaseVoucherKind::Purchase,
        date!(2026 - 04 - 04),
        vec![line(billed, billed * 12_500, Some("RN/1"), None)],
    ));
    post(
        &mut api,
        stock_voucher(
            5,
            BaseVoucherKind::RejectionOut,
            date!(2026 - 04 - 10),
            vec![line(5, 60_000, Some("RN/1"), None)],
        ),
    );
    ok(bill(
        &mut api,
        7,
        BaseVoucherKind::DebitNote,
        date!(2026 - 04 - 11),
        vec![line(2, 24_000, Some("RN/1"), None)],
    ));
    (dir, api)
}

#[test]
fn the_receipt_note_of_a_debit_note_keeps_its_rate_and_stays() {
    let (_dir, mut api) = with_one_bill(50);
    // The note at the bill's 125.00 agrees with the bill, but the debit note is at 120.00.
    let mut v = stored(&api, 2);
    v.inventory_lines = vec![line(100, 1_250_000, Some("RN/1"), None)].into();
    says_the_debit_note(&refusal(api.execute(Command::AlterVoucher(v))));
    let _text = refusal(api.execute(Command::DeleteVoucher(VoucherId(2))));
    let _text = refusal(api.execute(Command::CancelVoucher(VoucherId(2))));
}

#[test]
fn the_bill_of_a_debit_note_keeps_what_was_debited() {
    let (_dir, mut api) = with_one_bill(50);
    says_the_debit_note(&refusal(api.execute(Command::DeleteVoucher(VoucherId(3)))));
    says_the_debit_note(&refusal(api.execute(Command::CancelVoucher(VoucherId(3)))));
    let mut v = stored(&api, 3);
    v.inventory_lines[0].refs.tracking = None;
    says_the_debit_note(&refusal(api.execute(Command::AlterVoucher(v))));
    // A change that takes nothing from under the debit note goes in.
    let mut v = stored(&api, 3);
    v.narration = "checked".into();
    ok(api.execute(Command::AlterVoucher(v)));
}
