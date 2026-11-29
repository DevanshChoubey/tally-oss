//! Statutory pay types: PF (EPF, EPS, EDLI, admin charges), ESI, professional tax and income
//! tax on salary, each worked from an effective-dated rule pack.

use std::collections::BTreeMap;

use ledgerly_core::{LedgerId, Outcome, Paise, Rate};
use serde::{Deserialize, Serialize};

use crate::compute::{PayInput, PayLine};
use crate::error::PayrollError;
use crate::masters::{PayHead, StatutoryType};

/// Income tax already accounted for this tax year, before the month being worked.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TaxToDate {
    /// Taxable salary paid in earlier months of the tax year.
    pub salary: Paise,
    /// Tax deducted in earlier months.
    pub tax_deducted: Paise,
    /// Professional tax deducted in earlier months.
    pub professional_tax: Paise,
}

/// What the statutory pay types need beyond the employee and the month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatutoryContext {
    /// The company's PF rate (10% or 12%).
    pub pf_rate: Rate,
    /// Income tax already accounted for this tax year.
    pub tax_to_date: TaxToDate,
}

/// A statutory pay head's amount and the wages it was worked on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatutoryAmount {
    /// The amount.
    pub amount: Paise,
    /// The wages (or income) it was worked on.
    pub wages: Paise,
    /// How it was worked out, in words.
    pub working: String,
}

/// The amount of a statutory pay head (other than income tax) on `base`.
///
/// # Errors
/// [`PayrollError`] on overflow.
pub fn amount(
    head: &PayHead,
    ty: StatutoryType,
    base: Paise,
    input: &PayInput<'_>,
    worked: &BTreeMap<LedgerId, Paise>,
) -> Result<Outcome<StatutoryAmount>, PayrollError> {
    let _ = (head, base, input, worked);
    Ok(Outcome::unsupported(
        ty.label(),
        "the statutory rule packs are not built yet",
    ))
}

/// The month's income tax on salary.
///
/// # Errors
/// [`PayrollError`] on overflow.
pub fn income_tax(
    input: &PayInput<'_>,
    lines: &[PayLine],
    earnings: Paise,
) -> Result<Outcome<StatutoryAmount>, PayrollError> {
    let _ = (input, lines, earnings);
    Ok(Outcome::unsupported(
        "Income Tax",
        "the income-tax rule pack is not built yet",
    ))
}
