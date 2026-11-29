//! Payroll for Ledgerly.
//!
//! * [`masters`]: employee groups, employees, attendance and production types, pay heads and
//!   salary details.
//! * [`check`]: checks on those masters, the salary details in force on a date, and rounding.
//! * [`compute`]: one employee's pay for one month, pay head by pay head.
//! * [`statutory`]: the statutory pay types, worked from effective-dated rule packs.
//!
//! Every function answers with a value, [`Outcome::Unsupported`](ledgerly_core::Outcome) or a
//! typed [`PayrollError`]; nothing here guesses a figure.

pub mod check;
pub mod compute;
mod error;
pub mod masters;
pub mod statutory;

pub use check::{check_attendance_type, check_employee, check_pay_head, round, salary_details_for};
pub use compute::{PayInput, PayLine, PayWorking, Process, compute_pay};
pub use error::PayrollError;
