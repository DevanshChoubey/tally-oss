//! Round s25: `ledgerly stock pending` prints the bills pending list of delivery and receipt
//! notes (tracking numbers not yet fully billed), from the API's `tracking_pending`.
//!
//! Sources, read 2026-11-29: the delivery note page (<https://help.tallysolutions.com/delivery-note/>)
//! and the receipt note page (<https://help.tallysolutions.com/receipt-note/>): an invoice selects
//! the note's tracking number; a partly billed note stays pending. Expected figures are derived by
//! hand next to each one. All data is fictional.
//!
//! Seen failing (round s25): both tests failed before the `stock` command existed (exit 2,
//! unknown subcommand).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::collections::BTreeMap;
use std::process::{Command as Process, Output};

use ledgerly_api::Command;
use ledgerly_core::{Decimal, Paise, Qty, Rate, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, GodownAllocation, InventoryLine, LineRefs, Voucher, VoucherMode, VoucherStatus,
};
use s23_fixture::{
    ITEM, KA_BUYER, MAIN, PURCHASE, SUPPLIER, UNIT, company_file, invoice, ok, vtype,
};
use time::Date;
use time::macros::date;

fn ledgerly(args: &[&str]) -> Output {
    Process::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn line(qty: i64, rupees: i64, tracking: &str) -> InventoryLine {
    InventoryLine {
        item: ITEM,
        qty: Qty(Decimal::from(qty)),
        unit: UNIT,
        rate: Rate(Decimal::from(rupees) / Decimal::from(qty)),
        discount_percent: None,
        amount: Paise::new(rupees * 100),
        ledger: None,
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty: Qty(Decimal::from(qty)),
            amount: Paise::new(rupees * 100),
        }],
        refs: LineRefs {
            side: None,
            tracking: Some(tracking.to_owned()),
        },
    }
}

fn note(
    id: u64,
    base: BaseVoucherKind,
    on: Date,
    qty: i64,
    rupees: i64,
    tracking: &str,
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
        inventory_lines: vec![line(qty, rupees, tracking)],
        gst: None,
        tally: None,
        extra: BTreeMap::new(),
    }
}

/// A company with 100 Widgets bought on 1 May, 10 delivered on DN/1 (1 June) and 12 received on
/// RN/1 (2 June).
fn company() -> (tempfile::TempDir, String) {
    let (dir, mut api) = company_file();
    let mut draft = invoice(
        BaseVoucherKind::Purchase,
        VoucherMode::ItemInvoice,
        SUPPLIER,
        Some(29),
        Vec::new(),
    );
    let mut bought = line(100, 10_000, "-");
    bought.refs.tracking = None;
    bought.ledger = Some(PURCHASE);
    draft.inventory_lines = vec![bought];
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines;
    draft.gst = Some(built.stored);
    draft.number = Some("V/1".to_owned());
    draft.date = date!(2026 - 05 - 01);
    draft.id = VoucherId(1);
    ok(api.execute(Command::PostVoucher(draft)));
    ok(api.execute(Command::PostVoucher(note(
        2,
        BaseVoucherKind::DeliveryNote,
        date!(2026 - 06 - 01),
        10,
        1_500,
        "DN/1",
    ))));
    ok(api.execute(Command::PostVoucher(note(
        3,
        BaseVoucherKind::ReceiptNote,
        date!(2026 - 06 - 02),
        12,
        1_200,
        "RN/1",
    ))));
    let file = dir
        .path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned();
    drop(api);
    (dir, file)
}

#[test]
fn the_sales_side_lists_the_delivery_note_not_yet_billed() {
    let (_dir, file) = company();
    let text = stdout(&ledgerly(&[
        "stock",
        "pending",
        &file,
        "--side",
        "sales",
        "--on",
        "2026-06-30",
    ]));
    // provenance: derived. DN/1 delivered 10 Widgets to Ka Buyer on 1 June and nothing is
    // billed: noted 10, billed 0, pending 10.
    assert_eq!(
        text,
        "side\tsales\n\
         as on\t2026-06-30\n\
         tracking\tparty\titem\tfirst date\tnoted\tbilled\tpending\n\
         DN/1\tKa Buyer\tWidget\t2026-06-01\t10\t0\t10\n"
    );
}

#[test]
fn the_purchase_side_lists_the_receipt_note_and_the_date_limits_it() {
    let (_dir, file) = company();
    let text = stdout(&ledgerly(&[
        "stock",
        "pending",
        &file,
        "--side",
        "purchase",
        "--on",
        "2026-06-30",
    ]));
    // provenance: derived. RN/1 received 12 Widgets from the Supplier on 2 June, none billed.
    assert!(
        text.ends_with("RN/1\tSupplier\tWidget\t2026-06-02\t12\t0\t12\n"),
        "{text}"
    );
    let before = stdout(&ledgerly(&[
        "stock",
        "pending",
        &file,
        "--side",
        "purchase",
        "--on",
        "2026-06-01",
    ]));
    // provenance: derived. On 1 June RN/1 is not yet recorded, so no row follows the header.
    assert!(
        before.ends_with("tracking\tparty\titem\tfirst date\tnoted\tbilled\tpending\n"),
        "{before}"
    );
}
