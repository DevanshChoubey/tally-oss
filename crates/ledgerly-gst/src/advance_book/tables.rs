//! The figures [`crate::advance_book`] gives: the tax of an advance, a row of Table 11A or 11B, and
//! the two tables of a period.

use ledgerly_core::{Date, Decimal, MoneyError, Paise, StateCode, Unsupported, VoucherId};

/// Tax of an advance, or of a part of one, by head. State and union territory tax share a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AdvanceTax {
    /// Integrated tax, for an inter-State supply.
    pub integrated: Paise,
    /// Central tax, for an intra-State supply.
    pub central: Paise,
    /// State or union territory tax, for an intra-State supply.
    pub state_ut: Paise,
}

impl AdvanceTax {
    pub(crate) fn plus(self, other: AdvanceTax) -> Result<AdvanceTax, MoneyError> {
        Ok(AdvanceTax {
            integrated: self.integrated.checked_add(other.integrated)?,
            central: self.central.checked_add(other.central)?,
            state_ut: self.state_ut.checked_add(other.state_ut)?,
        })
    }

    pub(crate) fn minus(self, other: AdvanceTax) -> Result<AdvanceTax, MoneyError> {
        Ok(AdvanceTax {
            integrated: self.integrated.checked_sub(other.integrated)?,
            central: self.central.checked_sub(other.central)?,
            state_ut: self.state_ut.checked_sub(other.state_ut)?,
        })
    }

    /// The three heads added.
    ///
    /// # Errors
    /// [`MoneyError`] on overflow.
    pub fn total(self) -> Result<Paise, MoneyError> {
        self.integrated
            .checked_add(self.central)?
            .checked_add(self.state_ut)
    }
}

/// One row of Table 11A or 11B: the advances at one place of supply and one rate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvanceRow {
    /// The place of supply.
    pub place: StateCode,
    /// The rate in percent (the slab's integrated rate, for example 18).
    pub rate: Decimal,
    /// Whether the supply is inter-State (integrated tax) or intra-State.
    pub inter: bool,
    /// The amount received (11A) or set against invoices (11B), tax included.
    pub gross: Paise,
    /// The same without the tax: the amount less the tax of the row.
    pub taxable: Paise,
    /// The tax of the row.
    pub tax: AdvanceTax,
}

/// Why an advance, or an entry set against one, cannot be put in the tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvanceIssue {
    /// The voucher to correct.
    pub voucher: VoucherId,
    /// Its date, which decides the return it belongs to.
    pub date: Date,
    /// What is wrong and what to do, in plain words.
    pub reason: String,
}

/// Tables 11A and 11B of one period, and what stops them being whole.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AdvanceTables {
    /// Table 11A: advances received in the period and not invoiced in it, by place and rate.
    pub received: Vec<AdvanceRow>,
    /// Table 11B: advances of an earlier period set against invoices of this one.
    pub adjusted: Vec<AdvanceRow>,
    /// The refunds paid in the period on advances of an earlier one, by place and rate, with the
    /// tax that was paid on them. They are in no table of the return: the tax is claimed in FORM
    /// GST RFD-01 (see [`crate::advance_book`]), so they do not make the tables non-empty.
    pub refunded: Vec<AdvanceRow>,
    /// The receipts that make up Table 11A, in voucher order.
    pub received_vouchers: Vec<VoucherId>,
    /// Advances and entries of the period that could not be worked out, in voucher order. While
    /// there are any, the tables are short.
    pub issues: Vec<AdvanceIssue>,
}

impl AdvanceTables {
    /// `true` when there is nothing for the return: no row and no issue.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.received.is_empty() && self.adjusted.is_empty() && self.issues.is_empty()
    }

    /// The tax of [`AdvanceTables::refunded`], to claim in FORM GST RFD-01.
    ///
    /// # Errors
    /// [`MoneyError`] on overflow.
    pub fn refunded_tax(&self) -> Result<AdvanceTax, MoneyError> {
        self.refunded
            .iter()
            .try_fold(AdvanceTax::default(), |sum, row| sum.plus(row.tax))
    }

    /// The refusal for a return that cannot go on while an advance is unsettled, naming the first
    /// voucher; `None` when there is no issue.
    #[must_use]
    pub fn refusal(&self, what: &str) -> Option<Unsupported> {
        let first = self.issues.first()?;
        Some(Unsupported {
            what: what.to_owned(),
            reason: format!(
                "{} advance entries are not worked out; first: {}",
                self.issues.len(),
                first.reason
            ),
        })
    }
}
