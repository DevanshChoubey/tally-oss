use ledgerly_core::{MoneyError, PeriodError};
use thiserror::Error;

/// TDS and TCS errors. Cases Ledgerly does not handle are `Outcome::Unsupported`, not errors.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TdsError {
    /// Arithmetic overflow.
    #[error(transparent)]
    Money(#[from] MoneyError),
    /// A date outside the calendar or a bad period.
    #[error(transparent)]
    Period(#[from] PeriodError),
    /// An input that can never be right (for example a negative amount).
    #[error("{field}: {reason}")]
    Invalid {
        /// The input at fault.
        field: String,
        /// What is wrong with it.
        reason: String,
    },
}
