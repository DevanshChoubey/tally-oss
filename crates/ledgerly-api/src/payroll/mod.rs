//! Payroll over a company file (round S26).
//!
//! * [`masters`]: employee groups, employees, attendance and production types, pay heads and
//!   salary details, and the company's payroll settings.
//!
//! The behaviour follows the accounting product's public payroll help pages
//! (help.tallysolutions.com/tally-prime/payroll/..., read 2026-11-30); the statutory figures come
//! from the Acts, schemes, rules and notifications cited in `ledgerly-payroll`.
//!
//! Storage: every master is a `SettingChanged` event holding JSON (an empty value removes it).

pub mod masters;

pub use ledgerly_payroll as rules;
