//! Round s111: faults found by posting a trader's vouchers with `ledgerly post`.
//!
//! Provenance: `derived` by hand beside each case. All data is fictional.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;
use std::process::Command;

fn ledgerly(args: &[&str]) -> String {
    let run = Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .output()
        .unwrap();
    let words = String::from_utf8_lossy(&run.stderr).into_owned();
    assert_eq!(run.status.code(), Some(0), "{args:?}: {words}");
    String::from_utf8_lossy(&run.stdout).into_owned()
}

/// A customer with 30 days' credit. Bill S-1 of 4 May 2026 gives no days, so it takes the
/// customer's: due 3 June 2026, 27 days late on 30 June. S-2 of the same day gives 60 days (3
/// July) and S-3 a due date (its own day): what is written wins. The invoice screen does the same.
#[test]
fn a_new_bill_takes_the_customers_credit_days() {
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();
    let (file, json, out) = (at("t.ledgerly"), at("e.json"), at("bills.csv"));
    ledgerly(&[
        "create-company",
        &file,
        "--name",
        "T",
        "--state",
        "27",
        "--books-begin",
        "2026-04-01",
    ]);
    let sale = |name: &str, more: &str| {
        format!(
            r#"{{ "type": "Sales", "date": "2026-05-04", "party": "Asha", "lines": [
              {{ "ledger": "Asha", "side": "Dr", "amount": "100", "bills": [
                 {{ "type": "New Ref", "name": "{name}", "amount": "100"{more} }} ] }},
              {{ "ledger": "Goods", "side": "Cr", "amount": "100" }} ] }}"#
        )
    };
    let entries = format!(
        r#"{{ "ledgers": [
             {{ "name": "Asha", "under": "Sundry Debtors", "bill_wise": true, "credit_days": 30 }},
             {{ "name": "Goods", "under": "Sales Accounts" }} ],
           "vouchers": [ {}, {}, {} ] }}"#,
        sale("S-1", ""),
        sale("S-2", r#", "credit_days": 60"#),
        sale("S-3", r#", "due_date": "2026-05-04""#)
    );
    std::fs::write(Path::new(&json), entries).unwrap();
    ledgerly(&["post", &file, "--json", &json, "--again"]);
    ledgerly(&[
        "export",
        "outstandings",
        &file,
        "--from",
        "2026-04-01",
        "--to",
        "2026-06-30",
        "--out",
        &out,
    ]);
    let bills = std::fs::read_to_string(&out).unwrap();
    for start in [
        "  S-1,2026-05-04,2026-06-03,",
        "  S-2,2026-05-04,2026-07-03,",
        "  S-3,2026-05-04,2026-05-04,",
    ] {
        assert!(bills.lines().any(|l| l.starts_with(start)), "{bills}");
    }
}

/// A contractor's bill of Rs 40,000 with 2% (800) deducted, posted after two other vouchers, so
/// its id in the file (3) is not its number (Journal 1). The lists end each row with the name; the
/// id stays, as `tds working` and `tds challan` ask for it. A bill with no tax line is refused.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one company set up and read through the program, step by step"
)]
fn the_tds_lists_name_each_voucher_beside_its_id() {
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();
    let (file, json) = (at("t.ledgerly"), at("e.json"));
    ledgerly(&[
        "create-company",
        &file,
        "--name",
        "T",
        "--state",
        "27",
        "--books-begin",
        "2026-04-01",
    ]);
    let line = |ledger: &str, side: &str, amount: &str| {
        format!(r#"{{ "ledger": "{ledger}", "side": "{side}", "amount": "{amount}" }}"#)
    };
    let voucher = |kind: &str, day: &str, lines: &[String]| {
        format!(
            r#"{{ "type": "{kind}", "date": "{day}", "lines": [ {} ] }}"#,
            lines.join(", ")
        )
    };
    let small = |day: &str| {
        voucher(
            "Payment",
            day,
            &[line("Tea", "Dr", "10"), line("Cash", "Cr", "10")],
        )
    };
    let first = format!(
        r#"{{ "ledgers": [
             {{ "name": "Tea", "under": "Indirect Expenses" }},
             {{ "name": "Contract", "under": "Indirect Expenses" }},
             {{ "name": "Shah", "under": "Sundry Creditors",
                "party": {{ "registration": "unregistered", "pan": "AAAFS1234K", "state": 27 }} }},
             {{ "name": "TDS", "under": "Duties & Taxes", "tax": {{ "kind": "tds" }} }} ],
           "vouchers": [ {}, {} ] }}"#,
        small("2026-04-05"),
        small("2026-04-06")
    );
    std::fs::write(&json, first).unwrap();
    ledgerly(&["post", &file, "--json", &json]);
    let tds = |args: &[&str]| {
        let mut all = vec!["tds", args[0], &file, "--tax", "tds"];
        all.extend(&args[1..]);
        ledgerly(&all)
    };
    tds(&[
        "deductor",
        "--tan",
        "PNEF12345C",
        "--status",
        "not_individual_huf",
        "--office",
        "other",
        "--name",
        "Asha",
        "--designation",
        "Director",
    ]);
    let role = |ledger: &str, role: &str, more: &[&str]| {
        let mut all = vec!["ledger", "--ledger", ledger, "--role", role];
        all.extend(more);
        tds(&all);
    };
    role("Shah", "deductee", &["--deductee-type", "firm"]);
    role("Contract", "expense", &["--nature", "contractor"]);
    role("TDS", "duty", &[]);
    let bill = voucher(
        "Journal",
        "2026-05-10",
        &[
            line("Contract", "Dr", "40000"),
            line("Shah", "Cr", "39200"),
            line("TDS", "Cr", "800"),
        ],
    );
    std::fs::write(&json, format!(r#"{{ "vouchers": [ {bill} ] }}"#)).unwrap();
    ledgerly(&["post", &file, "--json", &json]);
    let owed = tds(&["outstandings", "--on", "2026-06-30"]);
    let row = owed.lines().find(|l| l.starts_with("2026-05-10\t3\t"));
    assert!(row.is_some_and(|l| l.ends_with("\tJournal 1")), "{owed}");
    let quarter = tds(&["return", "--year", "2026", "--quarter", "1"]);
    let row = quarter.lines().find(|l| l.starts_with("deductee\t"));
    assert!(row.is_some_and(|l| l.ends_with("\tJournal 1")), "{quarter}");
}
