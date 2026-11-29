//! Payroll for Ledgerly.
//!
//! * [`masters`]: employee groups, employees, attendance and production types, pay heads and
//!   salary details.
//! * [`check`]: checks on those masters, the salary details in force on a date, and rounding.
//!
//! Every function answers with a value, [`Outcome::Unsupported`](ledgerly_core::Outcome) or a
//! typed [`PayrollError`]; nothing here guesses a figure.

pub mod check;
mod error;
pub mod masters;

pub use check::{check_attendance_type, check_employee, check_pay_head, round, salary_details_for};
pub use error::PayrollError;
