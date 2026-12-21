//! Tax on the salary of an employee who has not furnished a PAN.
//!
//! Income-tax Act 2025 s.397(2)(b)(i): where a person entitled to an amount on which tax is
//! deductible does not furnish a PAN, tax is deducted at the higher of the rate in the
//! provision, the rate or rates in force, and 20%. Salary's rate is the average rate of
//! income-tax for the year (s.392(1)). Read 2026-12-21 in the Gazette print of the Act as
//! enacted (resource.cdn.icai.org/87647dtc-aps2139-inceome-tax-act-2025.pdf), and the same in
//! ICAI's chapter on the Act as amended by the Finance Act 2026
//! (resource.cdn.icai.org/94601bos-aps5939-ch13.pdf, 13.8.II). For 2025-26, 1961 Act
//! s.206AA(1), read in round s55, and s.192(1) say the same.
//!
//! What that text settles: income within the slab without tax has no tax to deduct; an average
//! rate that is 20% or more without the cess is the higher on any reading, and is deducted as
//! for an employee with a PAN.
//!
//! What it does not, and is refused: an average rate below 20% (whether the 20% is increased by
//! the health and education cess, and what it is applied to), and a tax the rebate takes to nil.
//! CBDT's yearly circulars on tax on salaries are said to answer these; none could be opened
//! from this machine (incometaxindia.gov.in answered 403 on 2026-12-21).

use ledgerly_core::Decimal;

use super::{overflow, rs};
use crate::error::PayrollError;

/// Why the average rate is not settled as the rate to deduct at without a PAN; `None` when it
/// is. `tax` is the year's tax after the rebate with surcharge, without cess.
pub(super) fn unsettled(
    income: Decimal,
    nil_up_to: Decimal,
    tax: Decimal,
) -> Result<Option<&'static str>, PayrollError> {
    if income <= nil_up_to {
        return Ok(None);
    }
    if tax.is_zero() {
        return Ok(Some(
            "no PAN is furnished and the rebate takes the year's tax to nil: whether 20% is still deducted (s.397(2)) is not settled by the texts read; enter the PAN",
        ));
    }
    let twenty = income
        .checked_mul(rs(20))
        .and_then(|v| v.checked_div(rs(100)))
        .ok_or_else(overflow)?;
    Ok((tax < twenty).then_some(
        "no PAN is furnished and the average rate of tax is below 20%, so 20% applies (s.397(2)); whether the cess is added to it is not settled by the texts read; enter the PAN",
    ))
}
