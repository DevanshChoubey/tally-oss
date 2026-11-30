//! S26: the payroll sample company carries the mock's `payroll.*` figures
//! (design/mock-v2/index.html, `SCREENS.payroll`).
//!
//! Provenance: `derived` by hand, as in `ledgerly-api/tests/s26_payroll_reports.rs`, from the
//! EPF Scheme para 29 (12% of Basic), ESI rule 51 (0.75%, rounded up to the rupee), the
//! Maharashtra professional tax schedule (Rs 200 a month above Rs 10,000) and the Income-tax
//! Act 2025 s.202 slabs (all read 2026-11-30). November 2026 has 30 days.
//! * Ravi: Basic 12,000 (30 of 30 days), HRA 4,000; PF 1,440, ESI 16,000 x 0.75% = 120,
//!   PT 200; net 16,000 - 1,760 = 14,240.
//! * Arjun: Basic 12,000 x 27/30 = 10,800, HRA 4,000; PF 1,296, ESI 14,800 x 0.75% = 111,
//!   PT 200; net 14,800 - 1,607 = 13,193.
//! * Factory November: earnings 30,800, deductions 3,367, net 27,433.
//! * Meera: 1,56,250 a month; the year's tax 1,66,400 (`s26_payroll_reports`, Form 16 test).
//!   April to October each deducted 1,66,400 / 12 = 13,866.67, rounded up to 13,867; seven
//!   months are 97,069. November: (1,66,400 - 97,069) / 5 = 13,866.2, rounded up to 13,867.
//!
//! Seen failing (round s26): with `create_payroll` returning before it posted any payroll
//! voucher, the pay sheet test failed (no rows) and the Office draft test failed (tax 0, as
//! nothing was deducted before November). The not-set test first asserted that the pay sheet
//! is refused and failed: with no payroll settings the engine gives an empty pay sheet, so it
//! now asserts the empty sheet and no employees, and failed on the settings when pointed at the
//! full company.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

use std::collections::BTreeMap;

use ledgerly_api::Api;
use ledgerly_api::payroll::rules::Process;
use ledgerly_core::{Clock, Outcome, Paise};
use ledgerly_sample::payroll::{
    ARJUN, FACTORY, MEERA, OFFICE, OPEN_MONTH, RAVI, TDS, create_payroll, create_payroll_masters,
    fill,
};
use time::OffsetDateTime;
use time::macros::date;

fn rs(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::UNIX_EPOCH)
}

fn sample(dir: &std::path::Path) -> Api {
    create_payroll(&dir.join("krishna.ledgerly"), clock()).unwrap()
}

#[test]
fn the_factory_pay_sheet_for_november_nets_27433() {
    let dir = tempfile::tempdir().unwrap();
    let api = sample(dir.path());
    let Outcome::Value(sheet) = api
        .pay_sheet(date!(2026 - 11 - 01), date!(2026 - 11 - 30), Some(FACTORY))
        .unwrap()
    else {
        panic!("pay sheet refused")
    };
    let nets: Vec<_> = sheet.rows.iter().map(|r| (r.employee, r.net)).collect();
    assert_eq!(nets, vec![(RAVI, rs(14_240)), (ARJUN, rs(13_193))]);
    assert_eq!(sheet.earnings, rs(30_800));
    assert_eq!(sheet.deductions, rs(3_367));
    assert_eq!(sheet.net, rs(27_433));
}

#[test]
fn the_office_salary_left_to_process_deducts_13867_tax() {
    let dir = tempfile::tempdir().unwrap();
    let api = sample(dir.path());
    let Outcome::Value(draft) = api
        .payroll_draft(&fill(Process::Salary, OPEN_MONTH, Some(OFFICE), 99))
        .unwrap()
    else {
        panic!("draft refused")
    };
    let meera = draft
        .record
        .workings
        .iter()
        .find(|w| w.employee == MEERA)
        .unwrap();
    let tax = meera.lines.iter().find(|l| l.pay_head == TDS).unwrap();
    assert_eq!(tax.amount, rs(13_867));
    assert_eq!(meera.net, rs(1_56_250 - 13_867));
}

#[test]
fn the_not_set_company_has_no_payroll_settings() {
    let dir = tempfile::tempdir().unwrap();
    let api = create_payroll_masters(&dir.path().join("krishna.ledgerly"), clock()).unwrap();
    assert_eq!(api.payroll_masters().unwrap().config, None);
    assert_eq!(api.payroll_masters().unwrap().employees, BTreeMap::new());
    let Outcome::Value(sheet) = api
        .pay_sheet(date!(2026 - 11 - 01), date!(2026 - 11 - 30), None)
        .unwrap()
    else {
        panic!("pay sheet refused")
    };
    assert_eq!(sheet.rows, Vec::new());
    assert_eq!(sheet.net, Paise::ZERO);
}

/// Round s26 cp8: the sample was built before the F11 switches existed, so it stores neither.
///
/// provenance: derived, the round's rule that a company already keeping payroll reads with
/// "Maintain Payroll" and "Enable Payroll Statutory" on (the help,
/// <https://help.tallysolutions.com/enabling-payroll-in-tallyprime-tally/>, read 2026-11-30,
/// states no default).
///
/// Seen failing (round s26 cp8): with a company that stores no switches read as both off, the
/// sample was not even built: its first statutory pay head was refused, "payroll is not
/// maintained for this company" (`$TMPDIR/cp8-fail-6.log`).
#[test]
fn the_sample_reads_payroll_on_and_the_switches_survive_reopening() {
    use ledgerly_api::payroll::masters::PayrollFeatures;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("krishna.ledgerly");
    let on = PayrollFeatures {
        maintain: true,
        statutory: true,
    };
    let masters = {
        let api = create_payroll(&path, clock()).unwrap();
        assert_eq!(api.payroll_features().unwrap(), on);
        api.payroll_masters().unwrap()
    };
    let mut api = Api::open(&path).unwrap();
    assert_eq!(api.payroll_features().unwrap(), on);
    let off = PayrollFeatures {
        maintain: false,
        statutory: true,
    };
    assert_eq!(api.set_payroll_features(&off).unwrap(), Outcome::Value(()));
    drop(api);
    let mut api = Api::open(&path).unwrap();
    assert_eq!(api.payroll_features().unwrap(), off);
    assert_eq!(api.payroll_masters().unwrap(), masters);
    assert_eq!(api.set_payroll_features(&on).unwrap(), Outcome::Value(()));
    drop(api);
    let api = Api::open(&path).unwrap();
    assert_eq!(api.payroll_features().unwrap(), on);
    assert_eq!(api.payroll_masters().unwrap(), masters);
}
