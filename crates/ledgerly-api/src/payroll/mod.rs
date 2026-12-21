//! Payroll over a company file (round S26).
//!
//! * [`masters`]: employee groups, employees, attendance and production types, pay heads and
//!   salary details, and the company's payroll settings.
//! * [`pay_heads`]: a pay head created, altered and deleted with its ledger.
//! * [`vouchers`]: attendance vouchers and payroll vouchers, with their auto-fill.
//! * [`form138`]: the salary tax deposit with its challan and the Form 138 (24Q) statement file.
//! * [`reports`]: pay slip, pay sheet, attendance sheet, payroll statement, PF, ESI and
//!   professional tax statements, and Form 24Q and Form 16 data.
//!
//! The behaviour follows the accounting product's public payroll help pages
//! (help.tallysolutions.com/tally-prime/payroll/..., read 2026-11-30); the statutory figures come
//! from the Acts, schemes, rules and notifications cited in `ledgerly-payroll`.
//!
//! Storage: every master is a `SettingChanged` event holding JSON (an empty value removes it).

pub mod alter;
pub mod form138;
pub mod masters;
mod month_checks;
mod multi_create;
pub mod pay_heads;
pub mod reports;
pub mod vouchers;

use ledgerly_core::Unsupported;
use ledgerly_model::Books;

use crate::command::Command;
use crate::error::ApiError;
use crate::facade::Api;

pub use ledgerly_payroll as rules;

/// What the posted payroll vouchers and salary tax payments hold against a command: a month
/// posted twice, and a salary voucher taken away while a payment pays its tax or another payroll
/// voucher was worked from it.
pub(crate) fn posting_guard(
    api: &Api,
    cmd: &Command,
    books: &Books,
) -> Result<Option<Unsupported>, ApiError> {
    if let Command::PostVoucher(v) | Command::InsertVoucher { voucher: v, .. } = cmd {
        return vouchers::repeated_refusal(books, v);
    }
    if let Command::CancelVoucher(id)
    | Command::DeleteVoucher(id)
    | Command::DeleteVoucherKeepingNumbers(id) = cmd
    {
        if let Some(u) = form138::paid_tax_refusal(books, *id) {
            return Ok(Some(u));
        }
        return alter::worked_from_refusal(api, books, *id);
    }
    Ok(None)
}
