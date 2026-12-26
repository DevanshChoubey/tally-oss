//! Round s111: `ledgerly create-company`, `ledgerly post` and `ledgerly repair` on the command line.
//!
//! derived: the figures are the ones each test writes in its JSON. Rs 1,180.50 is 1,180 x 100 + 50
//! = 118,050 paise. Vouchers of a type are numbered from 1 by the default numbering of a new
//! company. The GSTIN is fictional; its check character follows from the other fourteen.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

use ledgerly_api::{Api, verify_file};
use ledgerly_core::{DrCr, Outcome};
use ledgerly_model::Books;

fn ledgerly(args: &[&str], input: &str) -> Output {
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A command that does not read its input may have ended before all of it is written.
    let _unread = child.stdin.take().unwrap().write_all(input.as_bytes());
    child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn create(dir: &Path) -> PathBuf {
    let file = dir.join("asha.ledgerly");
    let run = ledgerly(
        &[
            "create-company",
            file.to_str().unwrap(),
            "--name",
            "Asha Traders",
            "--state",
            "27",
            "--books-begin",
            "2026-04-01",
        ],
        "",
    );
    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    file
}

fn post(file: &Path, json: &str, more: &[&str]) -> Output {
    let mut args = vec!["post", file.to_str().unwrap(), "--json", "-"];
    args.extend(more);
    ledgerly(&args, json)
}

fn books(file: &Path) -> Books {
    let Outcome::Value(books) = Api::open(file).unwrap().books().unwrap() else {
        panic!("the books are not computed");
    };
    books
}

const LEDGERS: &str = r#""ledgers": [
    { "name": "City Bank", "under": "Bank Accounts", "opening": "5000", "opening_side": "Dr",
      "bank": { "account_number": "001", "ifsc": "CITY0000001", "bank_name": "City Bank" } },
    { "name": "Ravi Stores", "under": "Sundry Debtors", "bill_wise": true },
    { "name": "Office Rent", "under": "Indirect Expenses" }
  ]"#;

/// A receipt from Ravi Stores of `amount`.
fn receipt(amount: &str) -> String {
    format!(
        r#"{{ "type": "Receipt", "date": "2026-05-04", "party": "Ravi Stores", "lines": [
          {{ "ledger": "City Bank", "side": "Dr", "amount": "{amount}",
             "bank": {{ "type": "NEFT", "number": "N1" }} }},
          {{ "ledger": "Ravi Stores", "side": "Cr", "amount": "{amount}",
             "bills": [ {{ "type": "Advance", "name": "A-1", "amount": "{amount}" }} ] }} ] }}"#
    )
}

fn rent(amount: &str) -> String {
    format!(
        r#"{{ "type": "Payment", "date": "2026-05-05", "lines": [
          {{ "ledger": "Office Rent", "side": "Dr", "amount": "{amount}" }},
          {{ "ledger": "Cash", "side": "Cr", "amount": "{amount}" }} ] }}"#
    )
}

#[test]
fn a_new_company_takes_ledgers_and_vouchers_in_one_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = create(dir.path());
    let json = format!(
        "{{ {LEDGERS}, \"vouchers\": [{}, {}] }}",
        receipt("1180.50"),
        rent("200")
    );
    let run = post(&file, &json, &[]);
    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    let out = text(&run.stdout);
    assert!(out.contains("ledger\tCity Bank\n"), "{out}");
    assert!(
        out.contains("voucher\tReceipt\t1\t2026-05-04\tid "),
        "{out}"
    );
    assert!(
        out.contains("voucher\tPayment\t1\t2026-05-05\tid "),
        "{out}"
    );

    let held = books(&file);
    assert_eq!(held.vouchers.len(), 2);
    let first = held.vouchers.values().find(|v| v.party.is_some()).unwrap();
    assert_eq!(first.ledger_lines[0].amount.amount.get(), 118_050);
    assert_eq!(first.ledger_lines[0].amount.side, DrCr::Dr);
    assert!(verify_file(&file).unwrap().is_ok());

    // The same file again would double the books.
    let twice = format!("{{ \"vouchers\": [{}] }}", rent("200"));
    let run = post(&file, &twice, &[]);
    assert_eq!(run.status.code(), Some(1), "{}", text(&run.stderr));
    assert!(text(&run.stderr).contains("--again"));
    let run = post(&file, &twice, &["--again"]);
    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert!(text(&run.stdout).contains("voucher\tPayment\t2\t"));
}

#[test]
fn one_bad_voucher_keeps_the_whole_file_out() {
    let dir = tempfile::tempdir().unwrap();
    let file = create(dir.path());
    let before = std::fs::read(&file).unwrap();
    // The second voucher does not balance: 200 against 150.
    let uneven = rent("200").replacen(
        "\"Cr\", \"amount\": \"200\"",
        "\"Cr\", \"amount\": \"150\"",
        1,
    );
    let json = format!(
        "{{ {LEDGERS}, \"vouchers\": [{}, {uneven}] }}",
        receipt("100")
    );
    let run = post(&file, &json, &[]);
    assert_eq!(run.status.code(), Some(1), "{}", text(&run.stdout));
    let why = text(&run.stderr);
    assert!(why.contains("nothing was saved"), "{why}");
    assert!(why.contains("voucher 2 (Payment of 2026-05-05)"), "{why}");
    assert_eq!(text(&run.stdout), "");
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

/// 18% on Rs 1,000 within the State is CGST 9% = 90.00 and SGST 9% = 90.00 (CGST Act s.9 and the
/// State Act's s.9, each at half the rate), so the invoice is 1,000 + 90 + 90 = 1,180.
#[test]
fn a_sale_is_posted_only_with_the_tax_the_engine_works_out() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("gst.ledgerly");
    let run = ledgerly(
        &[
            "create-company",
            file.to_str().unwrap(),
            "--name",
            "G",
            "--state",
            "27",
            "--books-begin",
            "2026-04-01",
            "--gstin",
            "27ABCDE1234F1Z0",
        ],
        "",
    );
    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    let ledgers = r#"{ "ledgers": [
        { "name": "CGST", "under": "Duties & Taxes", "tax": { "kind": "cgst" } },
        { "name": "SGST", "under": "Duties & Taxes", "tax": { "kind": "sgst" } },
        { "name": "Fees", "under": "Sales Accounts",
          "gst": { "taxability": "Taxable", "rate": "18", "hsn": "9983" } },
        { "name": "Meena", "under": "Sundry Debtors",
          "party": { "registration": "unregistered", "state": 27 } } ] }"#;
    assert_eq!(post(&file, ledgers, &[]).status.code(), Some(0));
    let sale = |total: &str, tax: Option<&str>| {
        let tax = tax.map_or_else(String::new, |tax| {
            format!(
                r#", {{ "ledger": "CGST", "side": "Cr", "amount": "{tax}" }},
                    {{ "ledger": "SGST", "side": "Cr", "amount": "{tax}" }}"#
            )
        });
        format!(
            r#"{{ "vouchers": [ {{ "type": "Sales", "date": "2026-05-04", "party": "Meena",
              "place_of_supply": 27, "lines": [
                {{ "ledger": "Meena", "side": "Dr", "amount": "{total}" }},
                {{ "ledger": "Fees", "side": "Cr", "amount": "1000" }} {tax} ] }} ] }}"#
        )
    };
    let wrong = post(&file, &sale("1160", Some("80")), &[]);
    assert_eq!(wrong.status.code(), Some(1), "{}", text(&wrong.stdout));
    let left_out = post(&file, &sale("1000", None), &[]);
    assert_eq!(
        left_out.status.code(),
        Some(1),
        "{}",
        text(&left_out.stdout)
    );
    let why = text(&left_out.stderr);
    assert!(why.contains("CGST 90.00, SGST 90.00"), "{why}");
    let right = post(&file, &sale("1180", Some("90")), &[]);
    assert_eq!(right.status.code(), Some(0), "{}", text(&right.stderr));
    let held = books(&file);
    assert_eq!(held.vouchers.len(), 1);
    assert!(held.vouchers.values().next().unwrap().gst.is_some());
}

#[test]
fn amounts_are_exact_text_and_unknown_fields_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = create(dir.path());
    let before = std::fs::read(&file).unwrap();
    let cases = [
        // A third decimal is never rounded away.
        (rent("10.005"), "at most two decimals"),
        (rent("-10"), "no sign"),
        // The voucher screen takes no line of zero.
        (rent("0"), "zero is not posted"),
        // A JSON number.
        (rent("10").replace("\"10\"", "10"), "expected a string"),
        (
            rent("10").replace("\"date\"", "\"dated\""),
            "unknown field `dated`",
        ),
    ];
    for (voucher, reason) in cases {
        let json = format!("{{ {LEDGERS}, \"vouchers\": [{voucher}] }}");
        let run = post(&file, &json, &[]);
        assert_ne!(run.status.code(), Some(0), "{voucher}");
        let why = text(&run.stderr);
        assert!(why.contains(reason), "{why}");
    }
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

#[test]
fn a_company_whose_gstin_is_of_another_state_is_not_created() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.ledgerly");
    let mut args = vec![
        "create-company",
        file.to_str().unwrap(),
        "--name",
        "A",
        "--books-begin",
        "2026-04-01",
        "--gstin",
        "27ABCDE1234F1Z0",
        "--state",
    ];
    args.push("29");
    let run = ledgerly(&args, "");
    assert_eq!(run.status.code(), Some(2));
    assert!(text(&run.stderr).contains("29 Karnataka"));
    assert!(!file.exists());
    args.pop();
    args.push("27");
    let run = ledgerly(&args, "");
    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    // Never over an existing file.
    let run = ledgerly(&args, "");
    assert_eq!(run.status.code(), Some(2));
    assert!(text(&run.stderr).contains("already exists"));
}

#[test]
fn repair_says_what_it_did_and_where_the_copy_is() {
    let dir = tempfile::tempdir().unwrap();
    let file = create(dir.path());
    let json = format!("{{ {LEDGERS}, \"vouchers\": [{}] }}", rent("200"));
    assert_eq!(post(&file, &json, &[]).status.code(), Some(0));
    let repair = || ledgerly(&["repair", file.to_str().unwrap()], "");
    let run = repair();
    assert_eq!(run.status.code(), Some(0));
    assert!(text(&run.stdout).contains("Nothing to repair"));

    let outside = || rusqlite::Connection::open(&file).unwrap();
    outside()
        .execute("UPDATE postings SET paise = 1", [])
        .unwrap();
    let run = repair();
    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    let out = text(&run.stdout);
    // What differs comes before what was done. Rent paid: Rs 200.00.
    let (before, after) = out.split_once("Copy of the file").unwrap();
    assert!(before.contains("Rent Dr 200.00"), "{out}");
    assert!(before.contains("Dr 0.01"), "{out}");
    assert!(before.contains("cut off looks the same"), "{out}");
    assert!(after.contains("One entry was added to the log"), "{out}");
    let copy = out
        .lines()
        .find_map(|l| l.strip_prefix("Copy of the file as it was before: "))
        .unwrap();
    assert!(Path::new(copy).is_file(), "{out}");
    assert!(verify_file(&file).unwrap().is_ok());

    outside()
        .execute("UPDATE events SET hash = zeroblob(32) WHERE seq = 2", [])
        .unwrap();
    let before = std::fs::read(&file).unwrap();
    let run = repair();
    assert_eq!(run.status.code(), Some(1));
    assert!(text(&run.stderr).contains("not repaired: the event log itself"));
    assert_eq!(std::fs::read(&file).unwrap(), before);
}
