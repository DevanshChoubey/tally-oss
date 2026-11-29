//! S26: the `payroll` commands reach the payroll masters.
//!
//! Provenance: `derived`, as in the API test `s26_payroll_masters`: a master given as JSON is
//! saved and listed; the PF rate is 10% or 12% (Code on Social Security 2020 s.16(1)(a)).
//!
//! Seen failing (round s26): written before the `payroll` command existed; all three failed with
//! exit 2 (unknown subcommand) on the status assertion.
//! The attendance and process test failed on the same assertion (exit 2) with both
//! subcommands answering exit 2 unrun.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s26_payroll_fixture/mod.rs"]
mod s26_payroll_fixture;

use std::process::{Command, Output};

use s26_payroll_fixture::*;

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

fn path_of(dir: &tempfile::TempDir) -> String {
    dir.path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned()
}

#[test]
fn an_employee_given_as_json_is_saved_and_listed() {
    // provenance: derived — the employee read back is the one saved.
    let (dir, api) = payroll_file();
    drop(api);
    let json = dir.path().join("ravi.json");
    std::fs::write(
        &json,
        serde_json::to_string(&employee(RAVI, "Ravi Patil", FACTORY)).unwrap(),
    )
    .unwrap();
    let file = path_of(&dir);
    let out = ledgerly(&[
        "payroll",
        "put",
        &file,
        "--kind",
        "employee",
        "--json",
        &json.to_string_lossy(),
    ]);
    assert_eq!(stdout(&out), "saved\n");
    let list = stdout(&ledgerly(&["payroll", "masters", &file]));
    assert!(
        list.contains("payroll.employee.1\temployee\tE001\tRavi Patil\tjoined 2026-04-01"),
        "{list}"
    );
    assert!(list.contains("config\tPF rate 12%"), "{list}");
    let all = stdout(&ledgerly(&["payroll", "masters", &file, "--json"]));
    let doc: serde_json::Value = serde_json::from_str(&all).unwrap();
    assert_eq!(doc["employees"][0]["name"], "Ravi Patil");
}

#[test]
fn a_pf_rate_of_eleven_percent_is_refused() {
    // provenance: derived — s.16(1)(a) allows 10% or 12%.
    let (dir, api) = bare_file();
    drop(api);
    let file = path_of(&dir);
    let out = ledgerly(&["payroll", "config", &file, "--pf-rate", "11"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("unsupported: PF rate"));
    let out = ledgerly(&["payroll", "config", &file, "--pf-rate", "10"]);
    assert_eq!(stdout(&out), "payroll settings saved\n");
}

#[test]
fn a_removed_employee_is_no_longer_listed() {
    // provenance: derived — removal by the key the list prints.
    let (dir, mut api) = payroll_file();
    ok(api
        .put_employee(&employee(RAVI, "Ravi Patil", FACTORY))
        .unwrap());
    drop(api);
    let file = path_of(&dir);
    let out = ledgerly(&["payroll", "remove", &file, "--key", "payroll.employee.1"]);
    assert_eq!(stdout(&out), "removed payroll.employee.1\n");
    let list = stdout(&ledgerly(&["payroll", "masters", &file]));
    assert!(!list.contains("Ravi Patil"), "{list}");
}

#[test]
fn attendance_by_auto_fill_then_the_salary_voucher_is_worked_and_posted() {
    // provenance: derived — Ravi alone in Factory, 30 days present of November's 30, salary
    // details Basic on attendance 30,000 and HRA 12,000: net 42,000, credited to Salary
    // Payable; Dr Basic 30,000 and HRA 12,000.
    let (dir, mut api) = payroll_file();
    ok(api
        .put_employee(&employee(RAVI, "Ravi Patil", FACTORY))
        .unwrap());
    ok(api
        .put_salary_details(&salary(
            ledgerly_api::payroll::rules::masters::SalaryOwner::Group(FACTORY),
            time::macros::date!(2026 - 04 - 01),
            &[(BASIC, Some(30_000)), (HRA, Some(12_000))],
        ))
        .unwrap());
    drop(api);
    let file = path_of(&dir);
    let out = ledgerly(&[
        "payroll",
        "attendance",
        &file,
        "--date",
        "2026-11-30",
        "--type",
        "1",
        "--value",
        "30",
        "--group",
        "1",
    ]);
    assert_eq!(stdout(&out), "attendance voucher 1 saved\t1 entries\n");
    let out = stdout(&ledgerly(&[
        "payroll",
        "process",
        &file,
        "--process",
        "salary",
        "--from",
        "2026-11-01",
        "--to",
        "2026-11-30",
        "--ledger",
        "Salary Payable",
        "--post",
    ]));
    assert!(
        out.contains("employee\tRavi Patil\tearnings 42000.00\tdeductions 0.00\tnet 42000.00"),
        "{out}"
    );
    assert!(out.contains("Dr\tBasic Pay\t30000.00"), "{out}");
    assert!(out.contains("Dr\tHouse Rent Allowance\t12000.00"), "{out}");
    assert!(out.contains("Cr\tSalary Payable\t42000.00"), "{out}");
    assert!(out.contains("posted\t"), "{out}");
    // Processing the month again is refused.
    let again = ledgerly(&[
        "payroll",
        "process",
        &file,
        "--process",
        "salary",
        "--from",
        "2026-11-01",
        "--to",
        "2026-11-30",
        "--ledger",
        "Salary Payable",
    ]);
    assert_eq!(again.status.code(), Some(2));
}
