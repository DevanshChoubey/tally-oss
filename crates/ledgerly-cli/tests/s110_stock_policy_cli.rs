//! Round s110: `ledgerly stock policy` reads and sets what a voucher that takes stock below zero
//! does, and `ledgerly stock note` follows it.
//!
//! Source: the sales configuration page (<https://help.tallysolutions.com/f12-configurations-in-txns/>,
//! read 2026-12-21): a warning, after which the user can proceed. Quantities are `derived` next to
//! each test. All data is fictional.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::process::{Command as Process, Output};

use s23_fixture::company_file;

fn ledgerly(args: &[&str]) -> Output {
    Process::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// An empty company with the item Widget, and its path.
fn company() -> (tempfile::TempDir, String) {
    let (dir, api) = company_file();
    drop(api);
    let file = dir.path().join("company.ledgerly");
    let file = file.to_string_lossy().into_owned();
    (dir, file)
}

fn note(file: &str, kind: &str, party: &str, line: &str) -> Output {
    ledgerly(&[
        "stock",
        "note",
        file,
        "--kind",
        kind,
        "--party",
        party,
        "--date",
        "2026-06-01",
        "--line",
        line,
    ])
}

#[test]
fn the_choice_is_printed_set_and_followed() {
    let (_dir, file) = company();
    assert_eq!(text(&ledgerly(&["stock", "policy", &file]).stdout), "ask\n");
    // derived: none held, 3 delivered: -3. Under ask nobody can answer here, so it goes in and the
    // warning is printed.
    let out = note(
        &file,
        "delivery-note",
        "Ka Buyer",
        "item=Widget,qty=3,rate=10",
    );
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(text(&out.stderr).contains("warning: Widget would be 3 pcs below zero"));
    let set = ledgerly(&["stock", "policy", &file, "--set", "refuse"]);
    assert_eq!(text(&set.stdout), "refuse\n");
    // derived: -3 - 1 = -4, refused, and the message says how to change the choice.
    let out = note(
        &file,
        "delivery-note",
        "Ka Buyer",
        "item=Widget,qty=1,rate=10",
    );
    assert_ne!(out.status.code(), Some(0), "{out:?}");
    let err = text(&out.stderr);
    assert!(
        err.contains("4 pcs below zero") && err.contains("ledgerly stock policy"),
        "{err}"
    );
}

/// The first receipt note and the first delivery note both take their own number, 1, as their
/// tracking number (the delivery note and receipt note pages, read 2026-12-21).
#[test]
fn the_first_note_of_each_side_is_posted_with_its_own_number() {
    let (_dir, file) = company();
    for (kind, party) in [("receipt-note", "Supplier"), ("delivery-note", "Ka Buyer")] {
        let out = note(&file, kind, party, "item=Widget,qty=5,rate=10");
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert!(text(&out.stdout).ends_with("\t1\n"), "{out:?}");
    }
}

#[test]
fn an_item_with_a_comma_in_its_name_is_quoted() {
    let (dir, mut api) = company_file();
    let mut kit = s23_fixture::widget();
    "Drip kit, 1 acre".clone_into(&mut kit.name);
    s23_fixture::ok(api.execute(ledgerly_api::Command::AlterStockItem(kit)));
    drop(api);
    let file = dir.path().join("company.ledgerly");
    let file = file.to_string_lossy();
    let line = r#"item="Drip kit, 1 acre",qty=2,rate=150"#;
    let out = note(&file, "receipt-note", "Supplier", line);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
}
