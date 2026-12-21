//! Round s110: a payroll voucher or salary tax payment posted from the command line does not take
//! the id of a deleted voucher that a kept record still names.
//!
//! Provenance: `derived`. Rule D-02's answer "not a duplicate" is kept under the two vouchers' ids,
//! so a new voucher must be numbered above them. The next id is the highest id named plus one.
//!
//! Written before the fix, when both subcommands took the highest id left in the books plus one,
//! which is the deleted voucher's.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s26_payroll_fixture/mod.rs"]
mod s26_payroll_fixture;

use std::process::Command as Process;

use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, Outcome, SignedAmount, VoucherId};
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{BaseVoucherKind, LedgerLine, Voucher, VoucherMode, VoucherStatus};
use s26_payroll_fixture::*;
use time::macros::date;

fn stdout(args: &[&str]) -> String {
    let out = Process::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// 500 paid from the bank against the salary payable, dated `on`.
fn payment(id: u64, on: Date) -> Voucher {
    let type_id = default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap()
        .id;
    let line = |ledger, amount| LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    };
    Voucher {
        id: VoucherId(id),
        type_id,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: "Paid to staff".to_owned().into(),
        ledger_lines: vec![
            line(SALARY_PAYABLE, SignedAmount::dr(rs(500))),
            line(BANK, SignedAmount::cr(rs(500))),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

/// Posts two like payments `first` and `first + 1`, answers that they are not duplicates, and
/// deletes the second.
fn answered_then_deleted(api: &mut Api, first: u64) {
    let second = VoucherId(first + 1);
    for (id, on) in [
        (first, date!(2026 - 06 - 01)),
        (second.0, date!(2026 - 06 - 02)),
    ] {
        let r = api.execute(Command::PostVoucher(payment(id, on)));
        assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
    }
    assert_eq!(
        api.mark_not_duplicate(VoucherId(first), second, date!(2026 - 07 - 20))
            .unwrap(),
        Outcome::Value(())
    );
    let r = api.execute(Command::DeleteVoucher(second));
    assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
}

#[test]
fn a_salary_tax_payment_does_not_take_a_deleted_vouchers_id() {
    // The salaries are 9101 and 9102, the payments 9103 and 9104 (deleted). The answer names 9104,
    // so the next id is 9104 + 1 = 9105. The tax is as in `s26_form_138_cli`: 2 x 13,867 = 27,734.
    let (dir, mut api) = form_138_books();
    salary_month(&mut api, 2026, 4, date!(2026 - 04 - 30), 9101);
    salary_month(&mut api, 2026, 5, date!(2026 - 05 - 31), 9102);
    answered_then_deleted(&mut api, 9103);
    drop(api);
    let file = dir.path().join("company.ledgerly");
    let paid = stdout(&[
        "payroll",
        "salary-tax-pay",
        &file.to_string_lossy(),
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
    ]);
    assert_eq!(paid, "posted\t9105\t27734.00\n");
}

#[test]
fn a_payroll_voucher_does_not_take_a_deleted_vouchers_id() {
    // The payments are 1 and 2 (deleted). The answer names 2, so the next id is 2 + 1 = 3.
    let (dir, mut api) = form_138_books();
    answered_then_deleted(&mut api, 1);
    drop(api);
    let file = dir.path().join("company.ledgerly");
    let out = stdout(&[
        "payroll",
        "process",
        &file.to_string_lossy(),
        "--process",
        "salary",
        "--from",
        "2026-04-01",
        "--to",
        "2026-04-30",
        "--ledger",
        "Salary Payable",
        "--post",
    ]);
    assert_eq!(out.lines().last(), Some("posted\t3"), "{out}");
}
