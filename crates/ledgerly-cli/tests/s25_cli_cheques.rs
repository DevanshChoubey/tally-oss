//! S25: `ledgerly cheque-range` keeps the cheque ranges of the bank accounts in the company file,
//! and `ledgerly export cheque-register` writes the Cheque Register as CSV.
//!
//! Source, read 2026-11-29: `help.tallysolutions.com/cheque-payments-set-up/`
//! (a range is From Number, To Number and the Name of Cheque Book) and
//! `help.tallysolutions.com/tally-prime/banking-utilities/cheque-register/` (bank-wise rows with
//! Available Cheques, Unreconciled, Reconciled, Cancelled and Out of Period).
//!
//! Provenance: `derived` from the sample company, whose only cheque is 004512 on the Saptagiri
//! account, paid on 20 Nov 2026 (PY/0318) and not cleared by the bank. With the range 4501 to 4525
//! (25 leaves), 24 are available. Out of Period goes by the cheque's date (`pending`: the page
//! does not say which date decides).
//!
//! Seen failing (2026-11-29), each against one mutation, then restored: `ChequeRange::leaves`
//! without the `+ 1` (ledgerly-reports) fails the first test (23 available, not 24);
//! `add_cheque_range` with no overlap check (ledgerly-api) fails the second (4520 to 4530 is
//! saved); `print_cheque` looking for the cheque on a debit line instead of the credit line
//! (ledgerly-api) fails the third (PY/0318 "pays nothing by cheque").
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};
use std::process::Output;

use ledgerly_core::Clock;
use time::OffsetDateTime;

const BANK: &str = "Saptagiri Commercial Bank A/c";

fn company() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sample.ledgerly");
    ledgerly_sample::create(&file, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    (dir, file)
}

fn ledgerly(args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .output()
        .unwrap()
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn ok(out: &Output) {
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn register(file: &Path, dir: &Path, from: &str, to: &str) -> String {
    let csv = dir.join(format!("register-{from}.csv"));
    ok(&ledgerly(&[
        "export",
        "cheque-register",
        path(file),
        "--from",
        from,
        "--to",
        to,
        "--out",
        path(&csv),
    ]));
    std::fs::read_to_string(csv).unwrap()
}

fn row<'a>(csv: &'a str, label: &str) -> Vec<&'a str> {
    csv.lines()
        .map(|l| l.split(',').collect::<Vec<_>>())
        .find(|f| f.first() == Some(&label))
        .unwrap_or_else(|| panic!("no row {label} in\n{csv}"))
}

#[test]
fn a_cheque_range_is_kept_and_the_register_counts_its_unused_leaves() {
    let (dir, file) = company();
    let f = path(&file);
    ok(&ledgerly(&[
        "cheque-range",
        "add",
        f,
        "--bank",
        BANK,
        "--from",
        "4501",
        "--to",
        "4525",
        "--name",
        "Book 1",
    ]));
    let list = ledgerly(&["cheque-range", "list", f]);
    ok(&list);
    assert_eq!(
        String::from_utf8_lossy(&list.stdout),
        format!("{BANK}\t4501\t4525\tBook 1\n")
    );
    let csv = register(&file, dir.path(), "2026-04-01", "2027-03-31");
    assert_eq!(
        csv.lines().next().unwrap(),
        "Particulars,Available Cheques,Unreconciled,Reconciled,Cancelled,Out of Period"
    );
    // derived: 25 leaves less 004512 = 24 available; 004512 is not cleared: 1 unreconciled.
    assert_eq!(row(&csv, BANK), [BANK, "24", "1", "0", "0", "0"]);
    // derived: 004512 is dated 20 Nov 2026, after a period ending 31 Oct 2026.
    let early = register(&file, dir.path(), "2026-04-01", "2026-10-31");
    assert_eq!(row(&early, BANK), [BANK, "24", "0", "0", "0", "1"]);
    ok(&ledgerly(&[
        "cheque-range",
        "remove",
        f,
        "--bank",
        BANK,
        "--from",
        "4501",
    ]));
    let list = ledgerly(&["cheque-range", "list", f]);
    ok(&list);
    assert_eq!(String::from_utf8_lossy(&list.stdout), "");
}

#[test]
fn overlapping_ranges_and_ranges_on_other_ledgers_are_refused() {
    let (_dir, file) = company();
    let f = path(&file);
    ok(&ledgerly(&[
        "cheque-range",
        "add",
        f,
        "--bank",
        BANK,
        "--from",
        "4501",
        "--to",
        "4525",
    ]));
    let clash = ledgerly(&[
        "cheque-range",
        "add",
        f,
        "--bank",
        BANK,
        "--from",
        "4520",
        "--to",
        "4530",
    ]);
    assert_eq!(clash.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&clash.stderr)
            .contains("shares leaves with the range 4501 to 4525"),
        "{}",
        String::from_utf8_lossy(&clash.stderr)
    );
    let party = ledgerly(&[
        "cheque-range",
        "add",
        f,
        "--bank",
        "Vardhaman Logistics",
        "--from",
        "1",
        "--to",
        "9",
    ]);
    assert_eq!(party.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&party.stderr).contains("is not a bank account"));
    // s31: the reason names the ledger, never its internal number.
    assert!(
        String::from_utf8_lossy(&party.stderr)
            .contains("Vardhaman Logistics is not a bank account"),
        "{}",
        String::from_utf8_lossy(&party.stderr)
    );
    let backwards = ledgerly(&[
        "cheque-range",
        "add",
        f,
        "--bank",
        BANK,
        "--from",
        "9",
        "--to",
        "1",
    ]);
    assert_eq!(backwards.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&backwards.stderr).contains("runs upward"));
}

const LAYOUT: &str = r"
width_mm = 203
height_mm = 92
date = { x_mm = 160, y_mm = 10, width_mm = 40 }
payee = { x_mm = 20, y_mm = 25, width_mm = 150 }
amount_words = { x_mm = 20, y_mm = 40, width_mm = 120 }
amount_figures = { x_mm = 160, y_mm = 40, width_mm = 40 }
";

#[test]
fn a_cheque_prints_on_the_layout_stored_for_its_bank() {
    // derived: PY/0318 pays Kaveri Packaging Pvt Ltd 50,000.00 by cheque 004512 dated 20 Nov 2026
    // from the Saptagiri account; no favouring name is stored, so the payee is its one debit
    // ledger. The PDF is uncompressed, so its text can be read.
    let (dir, file) = company();
    let f = path(&file);
    let pdf = dir.path().join("cheque.pdf");
    let none = ledgerly(&[
        "print-cheque",
        f,
        "--voucher",
        "PY/0318",
        "--out",
        path(&pdf),
    ]);
    assert_eq!(none.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&none.stderr).contains("no cheque layout is set for"),
        "{}",
        String::from_utf8_lossy(&none.stderr)
    );
    assert!(!pdf.exists());
    let layout = dir.path().join("layout.toml");
    std::fs::write(&layout, LAYOUT).unwrap();
    ok(&ledgerly(&[
        "cheque-layout",
        "set",
        f,
        "--bank",
        BANK,
        "--layout",
        path(&layout),
    ]));
    ok(&ledgerly(&[
        "print-cheque",
        f,
        "--voucher",
        "PY/0318",
        "--out",
        path(&pdf),
    ]));
    let text = String::from_utf8_lossy(&std::fs::read(&pdf).unwrap()).into_owned();
    for want in [
        "(20-11-2026)",
        "(Kaveri Packaging Pvt Ltd)",
        "(50,000.00)",
        "(Rupees Fifty Thousand Only)",
    ] {
        assert!(text.contains(want), "{want} not in the PDF");
    }
    // A receipt pays no cheque.
    let receipt = ledgerly(&[
        "print-cheque",
        f,
        "--voucher",
        "RC/0219",
        "--out",
        path(&pdf),
    ]);
    assert_eq!(receipt.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&receipt.stderr).contains("pays nothing by cheque"));
}
