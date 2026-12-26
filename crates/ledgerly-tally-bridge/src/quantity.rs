//! Quantities and rates as the other program writes them, in an item's units (round s111).
//!
//! # What an export writes
//!
//! - One quantity: ` 10.000 Kgs`, with `30.00/Kgs` as a rate.
//! - An item with an alternate unit: the quantity in the item's own unit, `=`, and the same in the
//!   alternate unit (` 30 Nos =  3 Box`), observed on a stock item's closing balance in TallyPrime
//!   7.2 (section 12a.23 of
//!   `docs/tally/TALLY_PROTOCOL_REFERENCE_MEASUREMENTS_AND_OPEN_QUESTIONS.md` in
//!   github.com/ComplyEaze/bridge at `3b34a8dd`, read 2026-12-25). How a voucher line writes it was
//!   not seen; it is read in either order.
//! - How a quantity in a compound unit is written was not seen in any source. A number with the
//!   compound unit's name (`2 Doz of 12 nos`) and numbers each with its own unit (`2 Doz 5 nos`) can be
//!   read in one way only, so they are; any other text (`2-5 Doz`) is refused.
//!
//! # What is held
//!
//! A line holds one quantity in the item's own unit or its alternate unit. The line keeps the unit
//! its rate is written in when that is one of the two, as the document has it; otherwise the
//! quantity goes to the item's own unit. A quantity or rate is converted only when the result is
//! exact, checked by multiplying back; one that is not is refused, never rounded.
//!
//! The conversion can be changed on a voucher, and the second quantity may be shown rounded. A
//! second quantity that is not the first by the item's own conversion is left out and said; the
//! first, in the item's own unit, is the one the stock is kept in.

use std::str::FromStr;

use ledgerly_core::{Decimal, Qty, Rate, UnitId};
use ledgerly_model::{Masters, StockItem, UnitKind};
use ledgerly_stock::units::to_base_units;
use ledgerly_tally_xml::vouchers::{TQty, TRate};

use crate::stock::unit_named;

/// A quantity read against the units of its item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ItemQty {
    /// In the item's own unit.
    pub(crate) base: Decimal,
    /// In the item's alternate unit, when it is written so and agrees with `base`.
    alt: Option<Decimal>,
    /// The unit it is written in first: the item's own or its alternate unit.
    first: UnitId,
    /// What of the text was not taken.
    pub(crate) note: Option<String>,
}

/// `a / b` when it is exact.
///
/// A quotient that does not end is cut at 28 digits, and multiplying it back can round to `a` again
/// (100 / 12), so the product has to be exact too: it then has all the decimals of its two factors.
pub(crate) fn exact_div(a: Decimal, b: Decimal) -> Option<Decimal> {
    let (q, b) = (a.checked_div(b)?.normalize(), b.normalize());
    let back = q.checked_mul(b)?;
    let whole = back.is_zero() || back.scale() == q.scale().checked_add(b.scale())?;
    (whole && back == a).then_some(q)
}

fn symbol(m: &Masters, id: UnitId) -> &str {
    m.units.get(&id).map_or("", |u| u.symbol.as_str())
}

/// The numbers of `number rest`, each with its unit: one, or several when a unit is followed by
/// another number (`2 Doz 5 nos`).
fn parts(m: &Masters, number: Decimal, rest: &str) -> Vec<(Decimal, String)> {
    let rest = rest.trim();
    if rest.is_empty() || unit_named(m, rest).is_some() {
        return vec![(number, rest.to_owned())];
    }
    let words: Vec<&str> = rest.split_whitespace().collect();
    for at in (1..words.len()).rev() {
        let (name, tail) = words.split_at(at);
        let name = name.join(" ");
        if let Some((next, after)) = tail.split_first()
            && let Ok(next) = Decimal::from_str(next)
            && unit_named(m, &name).is_some()
        {
            let mut out = vec![(number, name)];
            out.extend(parts(m, next, &after.join(" ")));
            return out;
        }
    }
    vec![(number, rest.to_owned())]
}

/// `qty` of the unit called `name`, in the own unit of `item`.
fn one_in_base(qty: Decimal, name: &str, item: &StockItem, m: &Masters) -> Result<Decimal, String> {
    if name.is_empty() {
        return Ok(qty);
    }
    let unit = unit_named(m, name)
        .ok_or_else(|| format!("it is in '{name}', which is not a unit of the company"))?;
    if let Ok(base) = to_base_units(Qty(qty), unit, item, m) {
        return Ok(base.0);
    }
    // An item kept in a compound unit counts its first unit: 5 nos of `Doz of 12 nos` are 5/12.
    if let Some(UnitKind::Compound {
        first,
        factor,
        second,
    }) = m.units.get(&item.unit).map(|u| &u.kind)
    {
        if *first == unit {
            return Ok(qty);
        }
        if *second == unit {
            return exact_div(qty, *factor).ok_or_else(|| {
                format!(
                    "{qty} {name} is not an exact number of '{}', the item's unit",
                    symbol(m, item.unit)
                )
            });
        }
    }
    Err(format!(
        "it is in '{name}', which does not convert to the item's unit '{}'",
        symbol(m, item.unit)
    ))
}

fn in_base(all: &[(Decimal, String)], item: &StockItem, m: &Masters) -> Result<Decimal, String> {
    let mut total = Decimal::ZERO;
    for (qty, name) in all {
        if all.len() > 1 && qty.is_sign_negative() {
            return Err("a negative quantity in several units is not read".to_owned());
        }
        total = total
            .checked_add(one_in_base(*qty, name, item, m)?)
            .ok_or_else(|| "its quantity is too large".to_owned())?;
    }
    Ok(total)
}

/// The number of one quantity written in the alternate unit of `item` alone.
fn in_alt(all: &[(Decimal, String)], item: &StockItem, m: &Masters) -> Option<Decimal> {
    let alt = item.alt_unit?;
    match all {
        [(qty, name)] if !name.is_empty() && unit_named(m, name) == Some(alt.unit) => Some(*qty),
        [] | [..] => None,
    }
}

/// Reads `written` as a quantity of `item`.
///
/// # Errors
/// Why it cannot be read: a unit that is not one of the item's, a mixed quantity that is not exact
/// in its unit, more than two quantities.
pub(crate) fn read_qty(written: &TQty, item: &StockItem, m: &Masters) -> Result<ItemQty, String> {
    let sides: Vec<&str> = written.unit.split('=').map(str::trim).collect();
    let (own, second) = match sides.as_slice() {
        [own] => (*own, None),
        [own, second] => (*own, Some(*second)),
        [] | [..] => return Err("it has more than two quantities".to_owned()),
    };
    let first = parts(m, written.qty.0, own);
    let alt_unit = item.alt_unit.map(|a| a.unit);
    let Some(second) = second else {
        let alt = in_alt(&first, item, m);
        return Ok(ItemQty {
            base: in_base(&first, item, m)?,
            alt,
            first: alt.and(alt_unit).unwrap_or(item.unit),
            note: None,
        });
    };
    let (number, name) = second
        .split_once(char::is_whitespace)
        .unwrap_or((second, ""));
    let number = Decimal::from_str(number).map_err(|_| format!("'{second}' is not a quantity"))?;
    let other = parts(m, number, name);
    let (own, other, first_unit) = match (in_alt(&first, item, m), alt_unit) {
        (Some(_), Some(alt)) => (other, first, alt),
        (Some(_) | None, _) => (first, other, item.unit),
    };
    let base = in_base(&own, item, m)?;
    let alt = in_alt(&other, item, m);
    let agrees = in_base(&other, item, m).is_ok_and(|b| b == base);
    let note = (!agrees).then(|| {
        let text: Vec<String> = other.iter().map(|(q, n)| format!("{q} {n}")).collect();
        format!(
            "its second quantity {} is not {} {} by the units set on the item here, so it is not \
             imported",
            text.join(" "),
            base.normalize(),
            symbol(m, item.unit)
        )
    });
    Ok(ItemQty {
        base,
        alt: alt.filter(|_| agrees),
        first: if agrees { first_unit } else { item.unit },
        note,
    })
}

impl ItemQty {
    /// The unit a line of this quantity is held in, given the unit its rate is written per.
    pub(crate) fn held_in(&self, rate: Option<&TRate>, item: &StockItem, m: &Masters) -> UnitId {
        let per = rate.map_or("", |r| r.unit.trim());
        if per.is_empty() {
            return self.first;
        }
        match (self.alt, item.alt_unit) {
            (Some(_), Some(alt)) if unit_named(m, per) == Some(alt.unit) => alt.unit,
            (Some(_) | None, _) => item.unit,
        }
    }

    /// The quantity in `unit`, the item's own or its alternate unit; `None` when it is not exact.
    pub(crate) fn in_unit(&self, unit: UnitId, item: &StockItem) -> Option<Decimal> {
        if unit == item.unit {
            return Some(self.base);
        }
        let alt = item.alt_unit.filter(|a| a.unit == unit)?;
        self.alt.or_else(|| exact_div(self.base, alt.base_per_alt))
    }
}

/// `written` as a rate per `unit`, the own or the alternate unit of `item`.
///
/// # Errors
/// Why it cannot be held: a unit that is not one of the item's, or a rate that is not exact there.
pub(crate) fn read_rate(
    written: &TRate,
    unit: UnitId,
    item: &StockItem,
    m: &Masters,
) -> Result<Rate, String> {
    let per = written.unit.trim();
    if per.is_empty() || unit_named(m, per) == Some(unit) {
        return Ok(Rate(written.rate.0));
    }
    let one = one_in_base(Decimal::ONE, per, item, m)?;
    let held = item
        .alt_unit
        .filter(|a| a.unit == unit)
        .map_or(Decimal::ONE, |a| a.base_per_alt);
    written
        .rate
        .0
        .checked_mul(held)
        .and_then(|r| exact_div(r, one))
        .map(Rate)
        .ok_or_else(|| {
            format!(
                "{} per '{per}' is not an exact rate per '{}'",
                written.rate.0,
                symbol(m, unit)
            )
        })
}
