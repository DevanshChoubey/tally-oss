//! Round s27: `ledgerly stock note` posts a delivery note, receipt note, rejection in or
//! rejection out from the command line, through the same engine command the note screen uses.
//!
//! Sources, read 2026-11-30: the delivery note page (<https://help.tallysolutions.com/delivery-note/>:
//! a note's Tracking No. is, by default, its own number), the receipt note page
//! (<https://help.tallysolutions.com/receipt-note/>), and the Rejections In page
//! (<https://help.tallysolutions.com/docs/te9rel49/03_VOUCHER_ENTRY_IN_TALLY/02_Inventory_Vouchers/Rejections_In_Voucher_Sales_Returns.htm>:
//! "Under the List of Tracking Numbers, the details of Delivery note along with Tracking number
//! will be displayed"). Expected figures are derived by hand next to each one. All data is
//! fictional.
//!
//! Seen failing (round s27): every test failed before `stock note` existed: three on the
//! exit-code assertion ("unrecognized subcommand 'note'", exit 2 where 0 was expected), and the
//! unknown-item test on its stderr assertion (the error named the subcommand, not "Gadget").

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::process::{Command as Process, Output};

use ledgerly_api::Command;
use ledgerly_core::{Decimal, Paise, Qty, Rate, VoucherId};
use ledgerly_model::{BaseVoucherKind, GodownAllocation, InventoryLine, LineRefs, VoucherMode};
use s23_fixture::{ITEM, MAIN, PURCHASE, SUPPLIER, UNIT, company_file, invoice, ok};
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

/// A company with 100 Widgets bought on 1 May for 10,000.00, in Main Location.
fn company() -> (tempfile::TempDir, String) {
    let (dir, mut api) = company_file();
    let mut draft = invoice(
        BaseVoucherKind::Purchase,
        VoucherMode::ItemInvoice,
        SUPPLIER,
        Some(29),
        Vec::new(),
    );
    draft.inventory_lines = vec![InventoryLine {
        refs: LineRefs::default(),
        item: ITEM,
        qty: Qty(Decimal::from(100)),
        unit: UNIT,
        rate: Rate(Decimal::from(100)),
        discount_percent: None,
        amount: Paise::new(1_000_000),
        ledger: Some(PURCHASE),
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty: Qty(Decimal::from(100)),
            amount: Paise::new(1_000_000),
        }],
    }]
    .into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines.into();
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some("V/1".to_owned().into());
    draft.date = date!(2026 - 05 - 01);
    draft.id = VoucherId(1);
    ok(api.execute(Command::PostVoucher(draft)));
    let file = dir
        .path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned();
    drop(api);
    (dir, file)
}

/// Posts a delivery note of 10 Widgets at 150.00 to Ka Buyer on 1 June and returns its number.
fn deliver(file: &str) -> String {
    let text = stdout(&ledgerly(&[
        "stock",
        "note",
        file,
        "--kind",
        "delivery-note",
        "--party",
        "Ka Buyer",
        "--date",
        "2026-06-01",
        "--line",
        "item=Widget,qty=10,rate=150",
    ]));
    let fields: Vec<&str> = text.trim_end().split('\t').collect();
    assert_eq!(fields.len(), 3, "{text}");
    assert_eq!(fields[0], "posted", "{text}");
    fields[2].to_owned()
}

fn held(file: &str) -> String {
    stdout(&ledgerly(&["stock", "held", file, "--on", "2026-06-30"]))
}

fn sales_pending(file: &str) -> String {
    stdout(&ledgerly(&[
        "stock",
        "pending",
        file,
        "--side",
        "sales",
        "--on",
        "2026-06-30",
    ]))
}

#[test]
fn a_delivery_note_posted_from_the_command_line_sends_the_stock_out_under_its_own_number() {
    let (_dir, file) = company();
    let number = deliver(&file);
    // provenance: derived. 100 held, 10 delivered on 1 June: 90 left in Main Location.
    assert!(
        held(&file).ends_with("Widget\tMain Location\t\t90\n"),
        "{}",
        held(&file)
    );
    // provenance: derived. The note's Tracking No. is its own number (delivery note page);
    // 10 noted, none billed, 10 pending.
    let pending = sales_pending(&file);
    assert!(
        pending.ends_with(&format!(
            "{number}\tKa Buyer\tWidget\t2026-06-01\t10\t0\t10\n"
        )),
        "{pending}"
    );
}

#[test]
fn a_rejection_in_against_the_note_brings_the_goods_back_and_lowers_what_is_pending() {
    let (_dir, file) = company();
    let number = deliver(&file);
    let line = format!("item=Widget,qty=4,rate=150,tracking={number}");
    stdout(&ledgerly(&[
        "stock",
        "note",
        &file,
        "--kind",
        "rejection-in",
        "--party",
        "Ka Buyer",
        "--date",
        "2026-06-05",
        "--line",
        &line,
    ]));
    // provenance: derived. 100 - 10 delivered + 4 returned = 94 held.
    assert!(held(&file).ends_with("\t94\n"), "{}", held(&file));
    // provenance: derived. Noted is the notes less the rejections: 10 - 4 = 6; billed 0;
    // pending 6.
    let pending = sales_pending(&file);
    assert!(
        pending.ends_with(&format!(
            "{number}\tKa Buyer\tWidget\t2026-06-01\t6\t0\t6\n"
        )),
        "{pending}"
    );
}

#[test]
fn the_engine_refuses_a_rejection_against_another_partys_number_and_nothing_is_posted() {
    let (_dir, file) = company();
    let number = deliver(&file);
    let line = format!("item=Widget,qty=4,rate=150,tracking={number}");
    let out = ledgerly(&[
        "stock",
        "note",
        &file,
        "--kind",
        "rejection-in",
        "--party",
        "Mh Buyer",
        "--date",
        "2026-06-05",
        "--line",
        &line,
    ]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    // provenance: derived. The refused rejection moved nothing: still 90 held.
    assert!(held(&file).ends_with("\t90\n"), "{}", held(&file));
}

#[test]
fn a_line_that_names_no_item_is_refused_with_the_name() {
    let (_dir, file) = company();
    let out = ledgerly(&[
        "stock",
        "note",
        &file,
        "--kind",
        "receipt-note",
        "--party",
        "Supplier",
        "--date",
        "2026-06-01",
        "--line",
        "item=Gadget,qty=1,rate=10",
    ]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("Gadget"), "{err}");
}
