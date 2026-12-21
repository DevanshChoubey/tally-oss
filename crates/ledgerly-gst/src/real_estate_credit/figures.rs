//! Arithmetic of [`super`]: carpet areas as whole numbers, exact shares, and tax heads.

use ledgerly_core::{Decimal, MoneyError, Outcome, Paise};

use crate::GstError;
use crate::gstr3b::Gstr3bTaxAmounts;

/// Decimal places of a carpet area that are read.
const AREA_PLACES: u32 = 6;

/// A carpet area in millionths of its unit.
pub(super) fn units(area: Decimal) -> Result<i128, GstError> {
    let area = area.normalize();
    if area.is_sign_negative() && !area.is_zero() {
        return Err(invalid("carpet area", "a carpet area cannot be negative"));
    }
    let Some(missing) = AREA_PLACES.checked_sub(area.scale()) else {
        return Err(invalid(
            "carpet area",
            "a carpet area has at most six decimal places",
        ));
    };
    10_i128
        .checked_pow(missing)
        .and_then(|m| area.mantissa().checked_mul(m))
        .ok_or(GstError::Money(MoneyError::Overflow))
}

pub(super) fn add_units(a: i128, b: i128) -> Result<i128, GstError> {
    a.checked_add(b)
        .ok_or(GstError::Money(MoneyError::Overflow))
}

pub(super) fn part_of_whole(part: i128, whole: i128) -> Result<(), GstError> {
    if whole <= 0 {
        return Err(invalid(
            "carpet area",
            "the total carpet area must be above zero",
        ));
    }
    if part > whole {
        return Err(invalid(
            "carpet area",
            "the areas are parts of the total carpet area and cannot exceed it",
        ));
    }
    Ok(())
}

pub(super) fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Every head times `num / den` (`num` not negative, `den` above zero), when each is whole paise.
pub(super) fn portion(
    amounts: Gstr3bTaxAmounts,
    num: i128,
    den: i128,
    what: &str,
) -> Result<Outcome<Gstr3bTaxAmounts>, GstError> {
    let common = gcd(num, den).max(1);
    let (num, den) = (num / common, den / common);
    if den <= 0 {
        return Err(invalid(
            "proportion",
            "the whole of a proportion must be above zero",
        ));
    }
    let mut out = [Paise::ZERO; 4];
    for (slot, head) in out.iter_mut().zip(heads(amounts)) {
        let product = i128::from(head.get())
            .checked_mul(num)
            .ok_or(MoneyError::Overflow)?;
        if product % den != 0 {
            return Ok(Outcome::unsupported(
                what,
                format!(
                    "{num}/{den} of {} paise is not a whole number of paise, and the rule does \
                     not say how the share is rounded",
                    head.get()
                ),
            ));
        }
        *slot = Paise::new(i64::try_from(product / den).map_err(|_| MoneyError::Overflow)?);
    }
    Ok(Outcome::Value(from_heads(out)))
}

pub(super) fn heads(a: Gstr3bTaxAmounts) -> [Paise; 4] {
    [a.integrated, a.central, a.state_ut, a.cess]
}

pub(super) fn from_heads([integrated, central, state_ut, cess]: [Paise; 4]) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated,
        central,
        state_ut,
        cess,
    }
}

pub(super) fn plus(a: Paise, b: Paise) -> Result<Paise, MoneyError> {
    a.checked_add(b)
}

pub(super) fn minus(a: Paise, b: Paise) -> Result<Paise, MoneyError> {
    a.checked_sub(b)
}

/// Head by head.
pub(super) fn combine(
    a: Gstr3bTaxAmounts,
    b: Gstr3bTaxAmounts,
    op: fn(Paise, Paise) -> Result<Paise, MoneyError>,
) -> Result<Gstr3bTaxAmounts, GstError> {
    Ok(Gstr3bTaxAmounts {
        integrated: op(a.integrated, b.integrated)?,
        central: op(a.central, b.central)?,
        state_ut: op(a.state_ut, b.state_ut)?,
        cess: op(a.cess, b.cess)?,
    })
}

pub(super) fn times(a: Gstr3bTaxAmounts, by: u32) -> Result<Gstr3bTaxAmounts, GstError> {
    let mut out = [Paise::ZERO; 4];
    for (slot, head) in out.iter_mut().zip(heads(a)) {
        *slot = Paise::new(
            head.get()
                .checked_mul(i64::from(by))
                .ok_or(MoneyError::Overflow)?,
        );
    }
    Ok(from_heads(out))
}

pub(super) fn any_negative(a: Gstr3bTaxAmounts) -> bool {
    heads(a).iter().any(|p| p.is_negative())
}

pub(super) fn not_negative(field: &str, a: Gstr3bTaxAmounts) -> Result<(), GstError> {
    if any_negative(a) {
        return Err(invalid(field, "an amount of credit cannot be negative"));
    }
    Ok(())
}

pub(super) fn invalid(field: &str, reason: &str) -> GstError {
    GstError::Invalid {
        field: field.to_owned(),
        reason: reason.to_owned(),
    }
}
