//! Surcharge on income-tax on salary, with marginal relief.
//!
//! The First Schedule (Part III, Paragraph A, "Surcharge on income-tax") to the Finance Act of
//! the year, for an individual whose income is salary alone (no dividend or capital gain):
//! 10% above 50,00,000 to 1,00,00,000; 15% above that to 2,00,00,000; 25% above that to
//! 5,00,00,000; above 5,00,00,000 37%, or 25% where the tax is under s.202(1) of the 2025 Act
//! (s.115BAC(1A) of the 1961 Act). Marginal relief: the tax and surcharge are not to exceed the
//! tax and surcharge on the threshold passed by more than the income above that threshold.
//! Health and education cess is worked on the tax and surcharge after the relief.
//!
//! Sources:
//! * the 10% and 15% bands: First Schedules to the Finance Act 2025 and the Finance Act 2026,
//!   read 2026-12-08 in round s54 (wm.incometaxindia.gov.in/w/first-schedule-100 and -104);
//! * every band in both regimes, the relief and the cess on what is left, for 2026-27: ICAI's
//!   chapter 9 on the 2025 Act (resource.cdn.icai.org/93405bos-aps5909-ch9.pdf, 9.13 to 9.16 and
//!   the worked relief on 1,01,50,000 at 9.42), and for 2025-26 its chapter for A.Y. 2026-27
//!   (resource.cdn.icai.org/88211bos-aps2299-m1-ch1.pdf, 1.46 to 1.52), both read 2026-12-21.
//!   They reproduce the First Schedules, which could not be opened that day (403).

use ledgerly_core::Decimal;

use super::{overflow, rs};
use crate::error::PayrollError;
use crate::masters::TaxRegime;

/// The surcharge on a year's tax, in rupees before rounding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Surcharge {
    /// The surcharge after marginal relief.
    pub net: Decimal,
    /// The marginal relief taken off it.
    pub relief: Decimal,
}

/// `(income above, rate %)`, lowest first.
const BANDS: [(i64, i64); 3] = [(50_00_000, 10), (1_00_00_000, 15), (2_00_00_000, 25)];
/// The further band outside s.202.
const REGULAR_TOP: (i64, i64) = (5_00_00_000, 37);

fn with_percent(tax: Decimal, percent: i64) -> Result<Decimal, PayrollError> {
    tax.checked_mul(rs(100 + percent))
        .and_then(|v| v.checked_div(rs(100)))
        .ok_or_else(overflow)
}

/// The surcharge on `tax`, the slab tax on `income`; `tax_on` gives the slab tax on another
/// income, for the relief. (No rebate reaches an income that bears surcharge.)
pub(super) fn surcharge(
    income: Decimal,
    tax: Decimal,
    regime: TaxRegime,
    tax_on: impl Fn(Decimal) -> Result<Decimal, PayrollError>,
) -> Result<Surcharge, PayrollError> {
    let top = match regime {
        TaxRegime::Section202 => None,
        TaxRegime::Regular => Some(REGULAR_TOP),
    };
    // The band the income is in, and the rate of the band below it.
    let mut band = None;
    let mut below = 0;
    for (above, rate) in BANDS.into_iter().chain(top) {
        if income > rs(above) {
            below = band.map_or(0, |(_, r)| r);
            band = Some((above, rate));
        }
    }
    let Some((above, rate)) = band else {
        return Ok(Surcharge {
            net: Decimal::ZERO,
            relief: Decimal::ZERO,
        });
    };
    let threshold = rs(above);
    let full = with_percent(tax, rate)?;
    let limit = with_percent(tax_on(threshold)?, below)?
        .checked_add(income.checked_sub(threshold).ok_or_else(overflow)?)
        .ok_or_else(overflow)?;
    let relief = full
        .checked_sub(limit)
        .ok_or_else(overflow)?
        .max(Decimal::ZERO);
    let net = full
        .checked_sub(tax)
        .and_then(|s| s.checked_sub(relief))
        .ok_or_else(overflow)?;
    Ok(Surcharge { net, relief })
}
