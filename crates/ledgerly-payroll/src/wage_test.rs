//! The half-of-remuneration test on PF and ESI wages.
//!
//! Sources, opened 2026-12-21 on the Ministry of Labour's site:
//! * Code on Social Security 2020 s.2(88)
//!   (<https://www.labour.gov.in/static/uploads/2025/07/b0620548445580767b5c0d18c95c26f7.pdf>):
//!   wages are basic pay, dearness and retaining allowance; what the payments under (a) to (i)
//!   (house rent and conveyance allowance, overtime, the employer's pension and provident fund
//!   contribution and others) come to above one-half of all remuneration is added to the wages.
//! * "Compilation of FAQs on Four Labour Codes & Central Rules (as on 25.10.2026)"
//!   (<https://www.labour.gov.in/static/uploads/2026/11/da640b1558a315e81e22ce5ac12f463f.pdf>):
//!   FAQ 5, the same rule for social security contributions; FAQ 9, on 60,000 with basic pay and
//!   dearness allowance of 20,000 the wages are 30,000; FAQ 24, tested monthly; FAQ 122, PF and ESI
//!   from 21-11-2025.
//! * "Additional FAQs on Labour Codes (as on 16.03.2026)"
//!   (<https://www.labour.gov.in/static/uploads/2026/03/a4ccf4c6d97c4f1f36a6d83f8c64213d.pdf>), FAQ 1:
//!   the employer's PF and pension contributions count in arriving at the 50%; ESI and gratuity do
//!   not.
//!
//! The addition itself is not worked: the employer's contribution both counts in the test and
//! follows from its result, which no text read resolves, and the FAQs do not agree on variable
//! pay (FAQs 4 and 19). A month in which the addition would change the contribution is refused; a
//! month it does not touch is worked.
//!
//! With wages W, pay P (with no contribution of the employer in it) and the employer's
//! provident fund rate r, the payments outside the wages are within half of all remuneration when
//! P - W + rW <= (P + rW) / 2, that is when P <= W (2 - r).

use ledgerly_core::{Decimal, Paise, Rate};

use crate::error::PayrollError;

/// Whether the pay outside `wages` exceeds half of all remuneration. `pf_rate` is the rate
/// of the employer's provident fund contribution, when one is made.
///
/// # Errors
/// [`PayrollError`] on overflow.
pub fn exceeds_half(wages: Paise, pay: Paise, pf_rate: Option<Rate>) -> Result<bool, PayrollError> {
    let share = pf_rate.map_or(Decimal::ZERO, |r| r.0) / Decimal::ONE_HUNDRED;
    let limit = wages
        .to_rupees()
        .checked_mul(Decimal::TWO - share)
        .ok_or(PayrollError::Money(ledgerly_core::MoneyError::Overflow))?;
    Ok(pay.to_rupees() > limit)
}
