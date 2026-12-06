//! The `--mode`, `--inst-no` and `--inst-date` flags of the payment commands (`tds pay`,
//! `payroll salary-tax-pay`, round s32): the transaction type, number and date a payment from a
//! bank ledger records in its bank allocation (help.tallysolutions.com/record-payment-transactions/,
//! read 2026-12-06). With no `--mode` the payment names none, and the API refuses one from a bank
//! ledger; no fetched page gives a default.

use anyhow::bail;
use clap::{Args, ValueEnum};
use ledgerly_api::{PaidFrom, PaymentInstrument};
use ledgerly_core::LedgerId;
use ledgerly_model::InstrumentKind;

use crate::parse_date;

/// A transaction type, as the voucher entry screen's Mode field lists them.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum ModeFlag {
    /// Cheque.
    Cheque,
    /// NEFT.
    Neft,
    /// RTGS.
    Rtgs,
    /// IMPS.
    Imps,
    /// UPI.
    Upi,
    /// Card.
    Card,
    /// Another electronic transfer.
    Other,
}

impl ModeFlag {
    fn kind(self) -> InstrumentKind {
        match self {
            Self::Cheque => InstrumentKind::Cheque,
            Self::Neft => InstrumentKind::Neft,
            Self::Rtgs => InstrumentKind::Rtgs,
            Self::Imps => InstrumentKind::Imps,
            Self::Upi => InstrumentKind::Upi,
            Self::Card => InstrumentKind::Card,
            Self::Other => InstrumentKind::Other,
        }
    }
}

/// How a payment leaves a bank ledger.
#[derive(Debug, Args)]
pub(crate) struct InstrumentArgs {
    /// The transaction type, for a payment from a bank ledger.
    #[arg(long, value_enum)]
    mode: Option<ModeFlag>,
    /// The cheque or transfer reference number.
    #[arg(long)]
    inst_no: Option<String>,
    /// The instrument date (YYYY-MM-DD).
    #[arg(long)]
    inst_date: Option<String>,
}

impl InstrumentArgs {
    /// Paid from `ledger` by the instrument the flags name; `Err` for a number or date with no
    /// mode, or a date that does not parse.
    pub(crate) fn paid_from(&self, ledger: LedgerId) -> anyhow::Result<PaidFrom> {
        let Some(mode) = self.mode else {
            if self.inst_no.is_some() || self.inst_date.is_some() {
                bail!("--inst-no and --inst-date need --mode");
            }
            return Ok(PaidFrom::ledger(ledger));
        };
        let date = match &self.inst_date {
            Some(text) => Some(parse_date("--inst-date", text)?),
            None => None,
        };
        Ok(PaidFrom::bank(
            ledger,
            PaymentInstrument {
                kind: mode.kind(),
                number: self.inst_no.clone().filter(|n| !n.trim().is_empty()),
                date,
            },
        ))
    }
}
