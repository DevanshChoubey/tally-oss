//! A stock item's alternate unit and batch settings from its export (round s111).
//!
//! The tags are the storage names of the import sheet's fields
//! (<https://help.tallysolutions.com/download-sample-excel-files-with-data-for-import/>, read
//! 2026-12-25: "Alternate units", alias "Additional Units"; "Track date of manufacturing", "Has
//! Mfg Date"; "Use expiry dates", "Is Perishable on"; "Maintain in Batches", "Is Batchwise on"; its
//! sample workbook lists Conversion and Denominator beside Alternate Units), spelt as an export
//! has them: `ADDITIONALUNITS` (`Not Applicable` for none), `DENOMINATOR` (1), `CONVERSION` (0),
//! `HASMFGDATE`, `ISPERISHABLEON` and `ISBATCHWISEON` (TallyPrime 7.2, 2026-12-16, the capture
//! `master-feature-data/stock-items-every-field` of github.com/ComplyEaze/bridge at `3b34a8dd`,
//! read 2026-12-25).
//!
//! # Which way the conversion goes
//!
//! The units page (<https://help.tallysolutions.com/units-of-measurement/>, read 2026-12-25) says
//! only "Provide the conversion factor between the simple or compound unit and the alternate unit",
//! and no source read shows an item with a conversion and says which of the two numbers counts the
//! item's own unit. 10 and 1 with Nos and Box may be 1 Box = 10 Nos or 10 Box = 1 Nos. The item's
//! own quantities say it: they are written in both units (` 30 Nos =  3 Box`, see
//! [`crate::quantity`]). So the conversion is taken only when the item's opening or closing
//! quantity fits exactly one of the two readings; otherwise the alternate unit is left out and
//! said. Its quantities still come in, in the item's own unit.

use std::str::FromStr;

use ledgerly_core::{Decimal, UnitId};
use ledgerly_model::{AltUnit, Masters};
use ledgerly_tally_xml::masters::RawElement;

use crate::mapping::{MapError, element_flag, extra_text};
use crate::quantity::exact_div;
use crate::stock::{children, clean, unit_named};

/// The fields of a stock item this module reads.
pub(crate) const FIELDS: [&str; 7] = [
    "ADDITIONALUNITS",
    "DENOMINATOR",
    "CONVERSION",
    "CLOSINGBALANCE",
    "HASMFGDATE",
    "ISPERISHABLEON",
    "ISBATCHWISEON",
];

/// What the export writes for a choice that was not made.
const NOT_APPLICABLE: &str = "Not Applicable";

/// Whether `text` of a tag says nothing: empty, or `Not Applicable`.
pub(crate) fn says_nothing(text: &str) -> bool {
    let text = clean(text);
    text.is_empty() || text == NOT_APPLICABLE
}

/// The quantity `30 Nos =  3 Box` as `(30, 3)`, when its units are `own` and `other`.
fn both(text: &str, m: &Masters, own: UnitId, other: UnitId) -> Option<(Decimal, Decimal)> {
    let read = |side: &str, unit: UnitId| {
        let (number, name) = side.trim().split_once(char::is_whitespace)?;
        let number = Decimal::from_str(number).ok()?;
        (unit_named(m, name) == Some(unit) && !number.is_zero()).then_some(number)
    };
    let (left, right) = text.split_once('=')?;
    match (read(left, own), read(right, other)) {
        (Some(x), Some(y)) => Some((x, y)),
        (Some(_) | None, _) => Some((read(right, own)?, read(left, other)?)),
    }
}

/// The alternate unit of an item kept in `own`, and what of it was not imported.
///
/// # Errors
/// [`MapError::UnknownMaster`] for a unit that is not in the export or the company.
pub(crate) fn alternate(
    object: &str,
    extra: &[RawElement],
    m: &Masters,
    own: UnitId,
) -> Result<(Option<AltUnit>, Option<String>), MapError> {
    let Some(name) = extra_text(extra, "ADDITIONALUNITS").filter(|t| !says_nothing(t)) else {
        return Ok((None, None));
    };
    let name = clean(name);
    let unit = unit_named(m, &name).ok_or_else(|| MapError::UnknownMaster {
        object: object.to_owned(),
        kind: "unit",
        name: name.clone(),
    })?;
    let number = |tag: &str| {
        extra_text(extra, tag)
            .and_then(|t| Decimal::from_str(t.trim()).ok())
            .filter(|n| *n > Decimal::ZERO)
    };
    let left_out = |why: &str| {
        Ok((
            None,
            Some(format!(
                "its alternate unit '{name}' is not imported: {why}. Its quantities are imported \
                 in the item's own unit"
            )),
        ))
    };
    if unit == own {
        return left_out("it is the item's own unit");
    }
    let (Some(conversion), Some(denominator)) = (number("CONVERSION"), number("DENOMINATOR"))
    else {
        return left_out("the export gives no conversion above zero for it");
    };
    let candidates: Vec<Decimal> = [(conversion, denominator), (denominator, conversion)]
        .into_iter()
        .filter_map(|(a, b)| exact_div(a, b))
        .collect();
    let texts = extra_text(extra, "OPENINGBALANCE")
        .into_iter()
        .chain(extra_text(extra, "CLOSINGBALANCE"))
        .chain(
            children(extra, "BATCHALLOCATIONS.LIST")
                .filter_map(|b| extra_text(&b.children, "OPENINGBALANCE")),
        );
    let seen: Vec<(Decimal, Decimal)> = texts.filter_map(|t| both(t, m, own, unit)).collect();
    let fits = |per: Decimal| {
        seen.iter()
            .all(|(x, y)| y.checked_mul(per).is_some_and(|b| b == *x))
    };
    let found: Vec<Decimal> = candidates.into_iter().filter(|c| fits(*c)).collect();
    match found.as_slice() {
        [one] if !seen.is_empty() => Ok((
            Some(AltUnit {
                unit,
                base_per_alt: *one,
            }),
            None,
        )),
        [one, other] if one == other => Ok((
            Some(AltUnit {
                unit,
                base_per_alt: *one,
            }),
            None,
        )),
        [] | [..] => left_out(&format!(
            "the export has {conversion} and {denominator} for it, and no quantity of the item \
             shows which of them counts the item's own unit"
        )),
    }
}

/// An item's batch settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BatchSettings {
    /// "Maintain in Batches".
    pub(crate) batches: bool,
    /// "Track date of manufacturing".
    pub(crate) mfg: bool,
    /// "Use expiry dates".
    pub(crate) expiry: bool,
}

/// The batch settings an item's export gives; a setting it does not give is off.
///
/// # Errors
/// [`MapError::BadValue`] for a value other than Yes or No.
pub(crate) fn batch_settings(
    object: &str,
    extra: &[RawElement],
) -> Result<BatchSettings, MapError> {
    let on = |tag: &str| {
        if extra_text(extra, tag).is_none() {
            return Ok(false);
        }
        element_flag(object, extra, tag).map(|f| f.unwrap_or(false))
    };
    Ok(BatchSettings {
        batches: on("ISBATCHWISEON")?,
        mfg: on("HASMFGDATE")?,
        expiry: on("ISPERISHABLEON")?,
    })
}
