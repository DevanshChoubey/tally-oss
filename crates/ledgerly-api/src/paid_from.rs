//! The ledger a payment drafted by the API is paid from, with the bank details its line takes
//! (round s32).
//!
//! A payment voucher from a bank ledger records, in its Bank Allocations, the Transaction Type
//! (a cheque or an electronic transfer), the instrument number and the instrument date
//! (help.tallysolutions.com/record-payment-transactions/, read 2026-12-06). No fetched page names
//! a default transaction type, so a draft paid from a bank ledger takes the one the person chose
//! and is refused without one; a ledger outside the bank groups (cash, say) takes none. The
//! kinds are the ones the voucher entry screen's Mode field offers.

use ledgerly_core::{Date, LedgerId, SignedAmount};
use ledgerly_model::{BankAllocation, Books, InstrumentKind, LedgerLine};

/// How a payment leaves a bank ledger: the transaction type, with its number and date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentInstrument {
    /// The transaction type.
    pub kind: InstrumentKind,
    /// The cheque or transfer reference number.
    pub number: Option<String>,
    /// The instrument date.
    pub date: Option<Date>,
}

/// The ledger a drafted payment is paid from, and the instrument when it is a bank ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaidFrom {
    /// The ledger credited.
    pub ledger: LedgerId,
    /// The instrument; required for a bank (a ledger under Bank Accounts or Bank OD, or one with
    /// bank account details), refused otherwise.
    pub instrument: Option<PaymentInstrument>,
}

impl PaidFrom {
    /// Paid from `ledger` with no instrument (a cash ledger, say).
    #[must_use]
    pub fn ledger(ledger: LedgerId) -> Self {
        Self {
            ledger,
            instrument: None,
        }
    }

    /// Paid from the bank ledger `ledger` by `instrument`.
    #[must_use]
    pub fn bank(ledger: LedgerId, instrument: PaymentInstrument) -> Self {
        Self {
            ledger,
            instrument: Some(instrument),
        }
    }

    /// The credit line of `amount` on the ledger paid from, with its bank details; `Err` with
    /// the reason when the ledger does not exist, a bank ledger has no instrument or another
    /// ledger has one.
    pub(crate) fn line(&self, books: &Books, amount: SignedAmount) -> Result<LedgerLine, String> {
        let Some(ledger) = books.masters.ledgers.get(&self.ledger) else {
            return Err(format!("there is no ledger with id {}", self.ledger.0));
        };
        // A bank: under Bank Accounts or Bank OD, or holding bank account details, as the TDS
        // and payroll forms list the banks paid from.
        let bank = ledger.bank.is_some() || crate::cheque_print::is_bank(books, self.ledger);
        let allocation = match (&self.instrument, bank) {
            (Some(i), true) => Some(BankAllocation {
                instrument: i.kind,
                instrument_number: i.number.clone(),
                instrument_date: i.date,
                bank_date: None,
                favouring: None,
            }),
            (None, false) => None,
            (None, true) => {
                return Err(
                    "a payment from a bank ledger needs its transaction type (cheque or a \
                     transfer), as its bank allocation records"
                        .to_owned(),
                );
            }
            (Some(_), false) => {
                return Err(
                    "the ledger paid from is not a bank ledger, so it takes no transaction type"
                        .to_owned(),
                );
            }
        };
        Ok(LedgerLine {
            ledger: self.ledger,
            amount,
            bills: Vec::new().into(),
            cost: Vec::new().into(),
            rare: ledgerly_model::LineRareFields {
                bank: allocation,
                ..ledgerly_model::LineRareFields::EMPTY
            }
            .into(),
        })
    }
}
