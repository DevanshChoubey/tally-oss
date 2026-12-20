//! A voucher's place of supply, supplier reference, reference date and reverse-charge mark,
//! read the same way by the file import ([`crate::file_import`]) and the live pull
//! ([`crate::mapping`]).
//!
//! Tags (read 2026-12-20):
//! - `PLACEOFSUPPLY`, `REFERENCE` and `REFERENCEDATE` are the voucher elements of the public
//!   `TallyConnector` model
//!   (<https://raw.githubusercontent.com/Accounting-Companion/TallyConnector/master/src/TallyConnector.Models/Base/Voucher.cs>);
//!   the first is a State name, read as a ledger's `LEDSTATENAME` is, and the date is read as the
//!   voucher's `DATE`, `YYYYMMDD`.
//! - The help page "What are the changes in XML tags"
//!   (<https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>) lists the voucher's
//!   `PlaceOfSupply` and `GSTOvrdnIsRevChargeAppl` (reverse charge applicable, overridden on the
//!   voucher), both as strings. Storage names there are the upper-cased tags elsewhere, so the
//!   reverse-charge tag is read as `GSTOVRDNISREVCHARGEAPPL` with the `Yes` / `No` spelling the
//!   other logical flags use (derived, pending an observed capture).
//!
//! No public page says what an absent tag means, so an absent tag leaves the field empty (reverse
//! charge: not applied); it is never guessed from the party. A value that cannot be read leaves
//! the field empty, is said in [`SupplyRead::notes`] and stays in the voucher's stored extra tags.

use std::collections::BTreeMap;

use ledgerly_core::{Date, StateCode};
use ledgerly_tally_xml::vouchers::{RawNode, parse_tally_date};

use crate::stock::state_named;

const PLACE_TAG: &str = "PLACEOFSUPPLY";
const REFERENCE_TAG: &str = "REFERENCE";
const REFERENCE_DATE_TAG: &str = "REFERENCEDATE";
const REVERSE_CHARGE_TAG: &str = "GSTOVRDNISREVCHARGEAPPL";

/// What the voucher says about its supply, and what was not readable.
#[derive(Debug, Default)]
pub(crate) struct SupplyRead {
    /// The place of supply, when the tag names an Indian State.
    pub(crate) place_of_supply: Option<StateCode>,
    /// Whether the voucher says reverse charge applies.
    pub(crate) reverse_charge: bool,
    /// The supplier's invoice number or other reference.
    pub(crate) reference: Option<Box<str>>,
    /// The date of the reference.
    pub(crate) reference_date: Option<Date>,
    /// Values that could not be read, each said once.
    pub(crate) notes: Vec<String>,
    /// The tags read into a field, which the stored extra tags must not repeat.
    consumed: Vec<&'static str>,
}

impl SupplyRead {
    /// Removes the tags read into a field from the voucher's stored extra tags.
    pub(crate) fn consume(&self, extra: &mut BTreeMap<String, String>) {
        for tag in &self.consumed {
            extra.remove(*tag);
        }
    }
}

fn leaf<'a>(extra: &'a [RawNode], tag: &str) -> Option<&'a str> {
    extra
        .iter()
        .find(|n| n.name == tag)
        .map(|n| n.text.trim())
        .filter(|t| !t.is_empty())
}

/// Reads the four fields from the voucher's unmodelled elements.
pub(crate) fn read_supply(extra: &[RawNode]) -> SupplyRead {
    let mut out = SupplyRead::default();
    if let Some(text) = leaf(extra, PLACE_TAG) {
        match state_named(text) {
            Some(state) => {
                out.place_of_supply = Some(state);
                out.consumed.push(PLACE_TAG);
            }
            None => out.notes.push(format!(
                "place of supply '{text}' is not an Indian state; not imported"
            )),
        }
    }
    if let Some(text) = leaf(extra, REFERENCE_TAG) {
        out.reference = Some(text.into());
        out.consumed.push(REFERENCE_TAG);
    }
    if let Some(text) = leaf(extra, REFERENCE_DATE_TAG) {
        match parse_tally_date(text) {
            Ok(date) => {
                out.reference_date = Some(date);
                out.consumed.push(REFERENCE_DATE_TAG);
            }
            Err(_) => out.notes.push(format!(
                "reference date '{text}' is not a YYYYMMDD date; not imported"
            )),
        }
    }
    if let Some(text) = leaf(extra, REVERSE_CHARGE_TAG) {
        match text {
            "Yes" => {
                out.reverse_charge = true;
                out.consumed.push(REVERSE_CHARGE_TAG);
            }
            "No" => out.consumed.push(REVERSE_CHARGE_TAG),
            other => out.notes.push(format!(
                "reverse charge value '{other}' is not Yes or No; not imported"
            )),
        }
    }
    out
}
