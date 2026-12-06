//! The transaction type, Inst No. and Inst date of a payment drafted from a bank ledger, as the
//! TDS stat payment and the salary tax payment forms read them (round s32; mocks `tds.payment`,
//! `tds.payment-no-mode`, `payroll.salary-tax-pay`, `payroll.salary-tax-pay-no-mode`).
//!
//! A payment from a bank ledger records them in its bank allocation
//! (help.tallysolutions.com/record-payment-transactions/, read 2026-12-06). No fetched page names
//! a default type, so an empty or unknown type reads as missing and the form asks for it. The
//! type is typed as on the voucher entry screen's Mode field ([`parse_mode`]).

use ledgerly_api::PaymentInstrument;
use ledgerly_core::Date;

use crate::screens::voucher_entry::parse_mode;

/// Why the three fields do not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InstrumentProblem {
    /// No transaction type, or one that names none of the seven.
    NoMode,
    /// The Inst date is typed and does not read as a date.
    BadDate,
}

impl InstrumentProblem {
    /// The message key that says what to type.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::NoMode => "paid_from.no_mode",
            Self::BadDate => "paid_from.bad_date",
        }
    }
}

/// The instrument the fields describe; `date` reads the typed Inst date.
pub(crate) fn read_instrument(
    mode: &str,
    number: &str,
    date_text: &str,
    date: impl Fn(&str) -> Option<Date>,
) -> Result<PaymentInstrument, InstrumentProblem> {
    let kind = parse_mode(mode).ok_or(InstrumentProblem::NoMode)?;
    let date = if date_text.trim().is_empty() {
        None
    } else {
        Some(date(date_text).ok_or(InstrumentProblem::BadDate)?)
    };
    let number = number.trim();
    Ok(PaymentInstrument {
        kind,
        number: (!number.is_empty()).then(|| number.to_owned()),
        date,
    })
}
