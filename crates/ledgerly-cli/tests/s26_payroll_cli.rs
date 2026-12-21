//! S26: the `payroll` commands reach the payroll masters.
//!
//! Provenance: `derived`, as in the API test `s26_payroll_masters`: a master given as JSON is
//! saved and listed; the PF rate is 10% or 12% (Code on Social Security 2020 s.16(1)(a)).
//!
//! Seen failing (round s26): written before the `payroll` command existed; all three failed with
//! exit 2 (unknown subcommand) on the status assertion.
//! The attendance and process test failed on the same assertion (exit 2) with both
//! subcommands answering exit 2 unrun.
//! The pay slip report test failed on the status assertion (exit 2, unrecognized subcommand
//! 'report') before `payroll report` existed.
//! The unit test (cp1) failed on the status assertion (exit 2, invalid value 'unit' for
//! `--kind`) before `KindFlag::Unit` existed (`$TMPDIR/cp1-fail-2.log`).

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
fn a_unit_of_work_given_as_json_is_saved_and_listed() {
    // provenance: derived — the help's example simple unit
    // (https://help.tallysolutions.com/create-payroll-units-tally/, read 2026-11-30): symbol
    // min, formal name Minutes; the fixture already records unit 1, Pcs.
    let (dir, api) = payroll_file();
    drop(api);
    let json = dir.path().join("min.json");
    std::fs::write(
        &json,
        serde_json::to_string(&simple_unit(
            ledgerly_api::payroll::rules::masters::PayrollUnitId(2),
            "min",
            "Minutes",
        ))
        .unwrap(),
    )
    .unwrap();
    let file = path_of(&dir);
    let out = ledgerly(&[
        "payroll",
        "put",
        &file,
        "--kind",
        "unit",
        "--json",
        &json.to_string_lossy(),
    ]);
    assert_eq!(stdout(&out), "saved\n");
    let list = stdout(&ledgerly(&["payroll", "masters", &file]));
    assert!(
        list.contains("payroll.unit.2\tunit (work)\tmin\tMinutes\t0 decimal places"),
        "{list}"
    );
    assert!(
        list.contains("payroll.unit.1\tunit (work)\tPcs\tPieces\t0 decimal places"),
        "{list}"
    );
    let all = stdout(&ledgerly(&["payroll", "masters", &file, "--json"]));
    let doc: serde_json::Value = serde_json::from_str(&all).unwrap();
    assert_eq!(doc["units"][1]["symbol"], "min");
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

#[test]
fn the_pay_slip_report_prints_the_posted_salary() {
    // provenance: derived — as above: Ravi's November net 42,000 (4,200,000 paise), Basic
    // 30,000 for the month and the year (no earlier salary).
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
    let nov = ["--from", "2026-11-01", "--to", "2026-11-30"];
    stdout(&ledgerly(&[
        "payroll",
        "attendance",
        &file,
        "--date",
        "2026-11-30",
        "--type",
        "1",
        "--value",
        "30",
    ]));
    stdout(&ledgerly(
        &[
            &[
                "payroll",
                "process",
                &file,
                "--process",
                "salary",
                "--ledger",
                "Salary Payable",
                "--post",
            ][..],
            &nov[..],
        ]
        .concat(),
    ));
    let slip = stdout(&ledgerly(
        &[
            &[
                "payroll",
                "report",
                &file,
                "--kind",
                "slip",
                "--employee",
                "1",
            ][..],
            &nov[..],
        ]
        .concat(),
    ));
    let doc: serde_json::Value = serde_json::from_str(&slip).unwrap();
    assert_eq!(doc["net"], 4_200_000);
    assert_eq!(doc["lines"][0]["amount"], 3_000_000);
    assert_eq!(doc["lines"][0]["year_to_date"], 3_000_000);
    // December has no salary voucher: refused (exit 2).
    let dec = ledgerly(&[
        "payroll",
        "report",
        &file,
        "--kind",
        "slip",
        "--employee",
        "1",
        "--from",
        "2026-12-01",
        "--to",
        "2026-12-31",
    ]);
    assert_eq!(dec.status.code(), Some(2));
}

#[test]
fn a_date_in_a_master_may_be_written_as_year_month_day() {
    // provenance: derived — round s110: the same employee with the dates written "2026-04-01" is
    // saved as the one with [2026, 91] (1 April is day 31 + 28 + 31 + 1 = 91 of 2026). A name that
    // looks like a date stays a name, and a date outside the calendar is refused by its field.
    let (dir, api) = payroll_file();
    drop(api);
    let file = path_of(&dir);
    let json = dir.path().join("ravi.json");
    let put = |doc: &serde_json::Value| {
        std::fs::write(&json, doc.to_string()).unwrap();
        ledgerly(&[
            "payroll",
            "put",
            &file,
            "--kind",
            "employee",
            "--json",
            &json.to_string_lossy(),
        ])
    };
    let mut doc = serde_json::to_value(employee(RAVI, "2026-04-01", FACTORY)).unwrap();
    assert_eq!(doc["joined"], serde_json::json!([2026, 91]));
    let stored = doc.clone();
    doc["joined"] = "2026-04-01".into();
    doc["pf"]["joined"] = "2026-04-01".into();
    doc["date_of_birth"] = "1990-06-15".into();
    assert_eq!(stdout(&put(&doc)), "saved\n");
    let all = stdout(&ledgerly(&["payroll", "masters", &file, "--json"]));
    let read: serde_json::Value = serde_json::from_str(&all).unwrap();
    assert_eq!(read["employees"][0], stored);
    doc["joined"] = "2026-02-30".into();
    let out = put(&doc);
    assert_ne!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stderr).contains("joined"));
}

#[test]
fn the_masters_list_names_the_pay_heads() {
    // provenance: derived — the fixture's Basic Pay is ledger 100, an earning.
    let (dir, api) = payroll_file();
    drop(api);
    let list = stdout(&ledgerly(&["payroll", "masters", &path_of(&dir)]));
    assert!(
        list.contains("payroll.pay_head.100\tpay head\tBasic Pay\tEarnings for Employees"),
        "{list}"
    );
}

#[test]
fn the_esi_process_prints_the_contribution() {
    // provenance: derived — ESI wages 16,000: the employer's 3.25% is 520 (sources in `esi.rs`).
    // It printed earnings 16,000 and net 16,000, as if the employee were paid.
    use ledgerly_api::payroll::rules::masters::{
        ComputeOn, PayHeadType, SalaryOwner, StatutoryType,
    };
    let (dir, mut api) = payroll_file();
    ok(api
        .put_employee(&employee(RAVI, "Ravi Patil", FACTORY))
        .unwrap());
    ok(api
        .put_pay_head(&statutory(
            ESI_ER,
            PayHeadType::EmployerStatutoryContributions,
            StatutoryType::EmployeeStateInsurance,
            ComputeOn::CurrentEarningsTotal,
        ))
        .unwrap());
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(FACTORY),
            time::macros::date!(2026 - 04 - 01),
            &[(HRA, Some(16_000)), (ESI_ER, None)],
        ))
        .unwrap());
    drop(api);
    let out = stdout(&ledgerly(&[
        "payroll",
        "process",
        &path_of(&dir),
        "--process",
        "esi",
        "--from",
        "2026-11-01",
        "--to",
        "2026-11-30",
        "--ledger",
        "ESI Payable",
    ]));
    assert!(
        out.contains("employee\tRavi Patil\tEmployer ESI @ 3.25%\t520.00\t"),
        "{out}"
    );
    assert!(!out.contains("net "), "{out}");
}
