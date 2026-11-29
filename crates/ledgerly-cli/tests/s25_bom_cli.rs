//! Round s25: `ledgerly stock bom` prints an item's bill of materials scaled to a quantity made,
//! from the API's `bom_fill`; with a rate for each component (and any additional cost) it also
//! prints the manufacturing journal's amounts from the API's `manufacture`.
//!
//! Sources, read 2026-11-29: the manage inventory in manufacturing page
//! (<https://help.tallysolutions.com/manage-inventory-in-manufacturing-tally/>): a BOM's lines are
//! for its unit of manufacture; the manufacturing journal page
//! (<https://help.tallysolutions.com/manufacturing-journal/>): the BOM's components fill the
//! Components (Consumption) side and their rates are entered; the release 6.3 manufacturing
//! journal voucher page
//! (<https://help.tallysolutions.com/article/te9rel63/Voucher_Entry/Inventory_Vouchers/Manufacturing_Journal_Voucher.htm>):
//! "Amount = Effective Cost x % of Cost Allocation" and "Allocation to Primary Item = Effective
//! Cost - Total cost of co-products/by-products/scrap"; the release 4.9 page
//! (<https://help.tallysolutions.com/docs/te9rel49/03_VOUCHER_ENTRY_IN_TALLY/02_Inventory_Vouchers/Manufacturing_Journal_Voucher.htm>):
//! the Effective Cost is the Cost of Components plus the additional cost. All data is fictional.
//!
//! Seen failing (round s25): both tests failed before `stock bom` existed (unrecognized
//! subcommand).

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
use ledgerly_core::{Decimal, LedgerId, Qty, Rate, StockItemId};
use ledgerly_model::{Bom, BomLine, BomLineKind, ReservedGroup, StockItem};
use s23_fixture::{ITEM, MAIN, company_file, ok, plain, widget};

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

fn named(id: u64, name: &str) -> StockItem {
    StockItem {
        id: StockItemId(id),
        name: name.to_owned(),
        ..widget()
    }
}

/// Widget (the fixture's item), Offcut and Gadget; one Gadget is made of 4 Widgets and gives 1
/// Offcut with 10% of the cost. A Manufacturing wages ledger exists.
fn factory() -> (tempfile::TempDir, std::path::PathBuf) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::CreateStockItem(named(3, "Offcut"))));
    let bom = Bom {
        name: "Standard".to_owned(),
        unit_of_manufacture: Qty(Decimal::ONE),
        lines: vec![
            BomLine {
                item: ITEM,
                godown: MAIN,
                qty: Qty(Decimal::from(4)),
                kind: BomLineKind::Component,
            },
            BomLine {
                item: StockItemId(3),
                godown: MAIN,
                qty: Qty(Decimal::ONE),
                kind: BomLineKind::ByProduct {
                    cost_percent: Rate(Decimal::from(10)),
                },
            },
        ],
    };
    ok(api.execute(Command::CreateStockItem(StockItem {
        boms: vec![bom],
        ..named(2, "Gadget")
    })));
    ok(api.execute(Command::CreateLedger(plain(
        LedgerId(40),
        "Manufacturing wages",
        ReservedGroup::DirectExpenses,
    ))));
    drop(api);
    let path = dir.path().join("company.ledgerly");
    (dir, path)
}

#[test]
fn stock_bom_prints_the_lines_scaled_to_the_quantity_made() {
    let (_dir, path) = factory();
    let out = ledgerly(&[
        "stock",
        "bom",
        path.to_str().unwrap(),
        "--item",
        "Gadget",
        "--bom",
        "Standard",
        "--qty",
        "5",
    ]);
    // provenance: derived. 5 Gadgets take 5 x 4 = 20 Widgets and give 5 x 1 = 5 Offcuts, the
    // by-product with its 10%.
    assert_eq!(
        stdout(&out),
        "item\tGadget\nbom\tStandard\nquantity\t5\n\
         line\titem\tgodown\ttype\tquantity\trate %\n\
         1\tWidget\tMain Location\tComponent\t20\t\n\
         2\tOffcut\tMain Location\tBy-Product\t5\t10\n"
    );
}

#[test]
fn stock_bom_with_rates_prints_the_manufacturing_journal_amounts() {
    let (_dir, path) = factory();
    let out = ledgerly(&[
        "stock",
        "bom",
        path.to_str().unwrap(),
        "--item",
        "Gadget",
        "--bom",
        "Standard",
        "--qty",
        "5",
        "--rate",
        "Widget=100",
        "--additional",
        "Manufacturing wages=100",
    ]);
    // provenance: derived. Cost of Components 20 x 100.00 = 2,000.00; additional cost 100.00;
    // Effective Cost 2,100.00; Offcut 10% = 210.00 at 210.00 / 5 = 42.00; Gadget 2,100.00 -
    // 210.00 = 1,890.00 at 1,890.00 / 5 = 378.00.
    assert_eq!(
        stdout(&out),
        "item\tGadget\nbom\tStandard\nquantity\t5\n\
         line\titem\tgodown\ttype\tquantity\trate %\n\
         1\tWidget\tMain Location\tComponent\t20\t\n\
         2\tOffcut\tMain Location\tBy-Product\t5\t10\n\
         cost of components\t2000.00\n\
         additional cost\t100.00\n\
         effective cost\t2100.00\n\
         made\titem\tquantity\trate\tamount\n\
         Gadget\t5\t378\t1890.00\n\
         Offcut\t5\t42\t210.00\n"
    );
}
