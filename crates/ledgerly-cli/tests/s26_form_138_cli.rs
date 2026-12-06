//! S26: the salary tax payment, its challan and the Form 138 file from the command line.
//!
//! Provenance: `derived`, as in the API test `s26_form_138`: Meera's April and May tax, 13,867
//! each, paid together (27,734.00) by challan 00417 of 7 June 2026 at BSR 0510308; the CD
//! record is laid out by hand from Protean's "Form Number 138 (24Q) - Q1 to Q3" format (version
//! 1.1, read 2026-12-01). Ravi had no tax and is named as left out.
//!
//! Seen failing: written before the four subcommands existed; the test failed on the status
//! assertion (exit 2, unrecognized subcommand).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s26_payroll_fixture/mod.rs"]
mod s26_payroll_fixture;

use std::process::{Command, Output};

use s26_payroll_fixture::*;
use time::macros::date;

fn ledgerly(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ledgerly"))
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

#[test]
fn salary_tax_is_paid_reconciled_and_filed() {
    let (dir, mut api) = form_138_books();
    salary_month(&mut api, 2026, 4, date!(2026 - 04 - 30), 9101);
    salary_month(&mut api, 2026, 5, date!(2026 - 05 - 31), 9102);
    drop(api);
    let file = dir
        .path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned();
    let paid = stdout(&ledgerly(&[
        "payroll",
        "salary-tax-pay",
        &file,
        "--from",
        "2026-04-01",
        "--to",
        "2026-05-31",
        "--bank",
        "State Bank",
        "--mode",
        "neft",
        "--date",
        "2026-06-07",
    ]));
    assert_eq!(paid, "posted\t9103\t27734.00\n");
    let saved = stdout(&ledgerly(&[
        "payroll",
        "salary-challan",
        &file,
        "--payment",
        "9103",
        "--bsr",
        "0510308",
        "--challan",
        "00417",
        "--challan-date",
        "2026-06-07",
        "--interest",
        "0",
        "--fee",
        "0",
    ]));
    assert_eq!(saved, "challan details saved on voucher 9103\n");
    let list = stdout(&ledgerly(&["payroll", "salary-challans", &file]));
    assert_eq!(
        list,
        "payment\tdate\ttax\tinterest\tfee\tBSR code\tchallan\tchallan date\n\
         9103\t2026-06-07\t27734.00\t0.00\t0.00\t0510308\t00417\t2026-06-07\n"
    );
    let out = dir.path().join("q1.txt");
    let printed = stdout(&ledgerly(&[
        "payroll",
        "form138",
        &file,
        "--quarter",
        "1",
        "--out",
        &out.to_string_lossy(),
        "--earlier-regular",
        "no",
        "--date",
        "2026-07-20",
    ]));
    assert_eq!(
        printed,
        format!(
            "form\tForm 138\nfile\t{}\nsuggested name\tPNEF12345C_138_Q1_2026-27.txt\n\
             left out\tRavi Patil\n",
            out.display()
        )
    );
    let text = std::fs::read_to_string(&out).unwrap();
    let cd = text.split("\r\n").nth(2).unwrap();
    assert_eq!(
        cd,
        "3^CD^1^1^2^N^^27734.00^0.00^0.00^0.00^27734.00^C^^0510308^^00417^^07062026^^\
         27734.00^27734.00^200^0.00^0.00^^^^^"
    );
    let refused = ledgerly(&[
        "payroll",
        "form138",
        &file,
        "--quarter",
        "4",
        "--out",
        &out.to_string_lossy(),
        "--earlier-regular",
        "no",
    ]);
    assert_eq!(refused.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("Q4"));
}
