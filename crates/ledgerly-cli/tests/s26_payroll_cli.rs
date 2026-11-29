//! S26: the `payroll` commands reach the payroll masters.
//!
//! Provenance: `derived`, as in the API test `s26_payroll_masters`: a master given as JSON is
//! saved and listed; the PF rate is 10% or 12% (Code on Social Security 2020 s.16(1)(a)).
//!
//! Seen failing (round s26): written before the `payroll` command existed; all three failed with
//! exit 2 (unknown subcommand) on the status assertion.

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
