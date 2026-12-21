//! The dated GST registration and mailing details of a party ledger (round s110).
//!
//! From Release 3.0 the product keeps them as dated entries of the ledger, "Led GST Reg Details"
//! (`Applicable From`, `State`, `GSTRegistrationType`, `GSTIN`) and
//! `LedMailingDetails`
//! (`ApplicableFrom`, `State`, `Country`, `PINCode`, `Address`): rows 100 to 121 of "Schema Changes
//! in GST Details", <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read
//! 2026-12-21. The tags `LEDGSTREGDETAILS.LIST` and `LEDMAILINGDETAILS.LIST` are the export's
//! spelling of the other names of that page (`GST Details` is `GSTDETAILS.LIST`); they are derived,
//! not observed in an export (pending an observed capture).
//!
//! The help does not say what applies before the first date, so the first entry is taken as in
//! force from the beginning, and the import names its date unless that is a 1 April.

use ledgerly_core::{Date, Gstin};
use ledgerly_model::party_registration::PartyRegistration;
use ledgerly_model::{Address, PartyDetails};
use ledgerly_tally_xml::masters::RawElement;

use crate::mapping::{MapError, extra_text};
use crate::stock::{self, children, clean, parse_from};

/// The dated registration entries of a ledger.
pub(crate) const REGISTRATIONS: &str = "LEDGSTREGDETAILS.LIST";
/// The undated fields in force from a day (`None`: from the beginning).
type Set = (Option<Date>, Vec<RawElement>);

/// The dated mailing details of a ledger.
pub(crate) const MAILING: &str = "LEDMAILINGDETAILS.LIST";

/// The entries of `tag` in date order. One with no date is the first; two of one date are refused.
fn dated<'a>(
    object: &str,
    extra: &'a [RawElement],
    tag: &'static str,
) -> Result<Vec<(Option<Date>, &'a RawElement)>, MapError> {
    let mut out = Vec::new();
    for entry in children(extra, tag).filter(|e| !e.children.is_empty()) {
        let from = extra_text(&entry.children, "APPLICABLEFROM")
            .map(|t| parse_from(object, t))
            .transpose()?;
        out.push((from, entry));
    }
    out.sort_by_key(|(from, _)| *from);
    if let Some(((twice, _), _)) = out.iter().zip(out.iter().skip(1)).find(|(a, b)| a.0 == b.0) {
        return Err(MapError::BadValue {
            object: object.to_owned(),
            tag: tag.to_owned(),
            value: twice.map_or_else(|| "no date".to_owned(), |d| d.to_string()),
            reason: "two entries apply from the same date, so which is in force is not known"
                .to_owned(),
        });
    }
    Ok(out)
}

/// The dated registration entries that hold a type or a number.
fn registrations<'a>(
    object: &str,
    extra: &'a [RawElement],
) -> Result<Vec<(Option<Date>, &'a RawElement)>, MapError> {
    let mut out = dated(object, extra, REGISTRATIONS)?;
    out.retain(|(_, e)| {
        ["GSTIN", "GSTREGISTRATIONTYPE"]
            .iter()
            .any(|tag| extra_text(&e.children, tag).is_some())
    });
    Ok(out)
}

/// The entry in force on `day` (`None`: from the beginning), the first one before its own date.
fn in_force<'a>(
    entries: &[(Option<Date>, &'a RawElement)],
    day: Option<Date>,
) -> Option<&'a RawElement> {
    entries
        .iter()
        .rev()
        .find(|(from, _)| *from <= day)
        .or_else(|| entries.first())
        .map(|(_, e)| *e)
}

/// The party details of a ledger as undated fields, one set for each day something changes: the
/// entries' fields under the names the undated ones have. The undated fields fill what an entry
/// does not hold, except the number: an entry with no GSTIN is a party with none.
fn undated_sets(object: &str, extra: &[RawElement]) -> Result<Vec<Set>, MapError> {
    let registrations = registrations(object, extra)?;
    let mailing = dated(object, extra, MAILING)?;
    let mut days: Vec<Option<Date>> = vec![None];
    for entries in [&registrations, &mailing] {
        days.extend(entries.iter().skip(1).map(|(from, _)| *from));
    }
    days.sort_unstable();
    days.dedup();
    let mut out = Vec::new();
    for day in days {
        let mut fields = Vec::new();
        if let Some(entry) = in_force(&registrations, day) {
            for (from, to) in [
                ("GSTIN", "PARTYGSTIN"),
                ("GSTREGISTRATIONTYPE", "GSTREGISTRATIONTYPE"),
                ("STATE", "LEDSTATENAME"),
            ] {
                push(&mut fields, entry, from, to);
            }
        }
        if let Some(entry) = in_force(&mailing, day) {
            for (from, to) in [
                ("STATE", "LEDSTATENAME"),
                ("COUNTRY", "COUNTRYNAME"),
                ("PINCODE", "PINCODE"),
                ("ADDRESS.LIST", "ADDRESS.LIST"),
            ] {
                push(&mut fields, entry, from, to);
            }
        }
        for field in extra {
            let tag = field.name.as_str();
            let dated_here =
                !registrations.is_empty() && matches!(tag, "PARTYGSTIN" | "GSTREGISTRATIONTYPE");
            if stock::PARTY_FIELDS.contains(&tag)
                && !dated_here
                && !fields.iter().any(|f| f.name == field.name)
            {
                fields.push(field.clone());
            }
        }
        out.push((day, fields));
    }
    Ok(out)
}

/// Adds the child `from` of `entry` to `fields` as `to`, unless one is there or it is blank.
fn push(fields: &mut Vec<RawElement>, entry: &RawElement, from: &str, to: &str) {
    if fields.iter().any(|f| f.name == to) {
        return;
    }
    if let Some(found) = entry
        .children
        .iter()
        .find(|c| c.name == from && (!c.children.is_empty() || !clean(&c.text).is_empty()))
    {
        fields.push(RawElement {
            name: to.to_owned(),
            ..found.clone()
        });
    }
}

/// A party's details with their dated changes, when the ledger carries any, and what was not
/// imported or is to be checked. Changes that cannot be kept (another PAN, another country) leave
/// the details out, so the returns hold the party's vouchers back by name.
pub(crate) fn party_details(
    object: &str,
    extra: &[RawElement],
) -> Result<(Option<PartyDetails>, Vec<String>), MapError> {
    let mut notes: Vec<String> = Vec::new();
    let mut party: Option<PartyDetails> = None;
    for (day, fields) in undated_sets(object, extra)? {
        let (read, said) = stock::undated_party(object, &fields)?;
        for note in said {
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
        let Some(read) = read else {
            return Ok((None, notes));
        };
        match (&mut party, day) {
            (None, _) | (Some(_), None) => party = Some(read),
            (Some(whole), Some(from)) => add_change(whole, from, read),
        }
    }
    if let Some(why) = party.as_ref().and_then(PartyDetails::changes_problem) {
        notes.push(format!(
            "its GST registration changes are not imported, and the party's GST details are left \
             out: {why}"
        ));
        return Ok((None, notes));
    }
    let first = registrations(object, extra)?
        .first()
        .and_then(|(from, _)| *from);
    if let (Some(from), Some(_)) = (first, &party)
        && !(from.month() == time::Month::April && from.day() == 1)
    {
        notes.push(format!(
            "its GST registration is given from {from} only, and is taken as in force before that \
             day too; if the party was not registered so then, set the earlier registration on the \
             ledger and this one as a change from {from}"
        ));
    }
    Ok((party, notes))
}

/// Adds what `read` changes from `from` on.
fn add_change(whole: &mut PartyDetails, from: Date, mut read: PartyDetails) {
    read.state = read
        .state
        .or_else(|| read.gstin.as_ref().and_then(Gstin::state));
    let before = whole.latest().into_owned();
    let address: Option<Address> = (read.address != before.address).then_some(read.address);
    let same = read.registration == before.registration
        && read.gstin == before.gstin
        && read.uin == before.uin
        && read.state == before.state;
    if same && address.is_none() {
        return;
    }
    whole.registration_changes.push(PartyRegistration {
        from,
        registration: read.registration,
        gstin: read.gstin,
        uin: read.uin,
        state: read.state,
        address,
    });
}

/// Whether `kept` has dated changes the undated source `fresh` says nothing against.
fn keeps_changes(kept: &PartyDetails, fresh: &PartyDetails) -> bool {
    let now = kept.latest();
    !kept.registration_changes.is_empty()
        && fresh.registration_changes.is_empty()
        && now.registration == fresh.registration
        && now.gstin == fresh.gstin
        && now.uin == fresh.uin
        && now.state == fresh.state
}

/// What to say when [`merged`] keeps the dated changes entered here and the source gives another
/// address than the latest one: which of the dates it belongs to is not known, so it is not taken.
pub(crate) fn address_not_taken(kept: &PartyDetails, fresh: &PartyDetails) -> Option<String> {
    let given = &fresh.address;
    let now = kept.latest();
    let same = given.lines == now.address.lines && given.pincode == now.address.pincode;
    let blank = given.lines.is_empty() && given.pincode.is_none();
    if same || blank || !keeps_changes(kept, fresh) {
        return None;
    }
    let mut text = given.lines.join(", ");
    if let Some(pin) = &given.pincode {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(pin);
    }
    Some(format!(
        "its address in the source is '{text}', and the ledger here has registration changes by \
         date; the source does not say from when the address holds, so it is not taken. If the \
         party has moved, enter the address on the ledger, on the change it belongs to"
    ))
}

/// `fresh`, read from a source, on a ledger that has `kept`: what the source does not carry stays.
///
/// The price level and the e-commerce mark are never in it (rounds s25 and s99). A source with one
/// undated registration cannot say when it began: while it is the one the ledger has now, the
/// dated changes entered here are kept.
///
/// Its address is then not taken, since it does not say from when: [`address_not_taken`] names it.
pub(crate) fn merged(kept: &PartyDetails, fresh: PartyDetails) -> PartyDetails {
    let base = if keeps_changes(kept, &fresh) {
        PartyDetails {
            pan: fresh.pan.or_else(|| kept.pan.clone()),
            ..kept.clone()
        }
    } else {
        fresh
    };
    PartyDetails {
        price_level: kept.price_level.clone(),
        ecommerce_operator: kept.ecommerce_operator.clone(),
        ..base
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        reason = "test code: rule B2 lets tests unwrap and panic"
    )]

    use ledgerly_model::RegistrationType;
    use time::macros::date;

    use super::*;

    fn party(registration: RegistrationType, gstin: Option<Gstin>) -> PartyDetails {
        PartyDetails {
            registration,
            gstin,
            pan: None,
            state: ledgerly_core::StateCode::new(29).ok(),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }
    }

    // derived: a source with one undated registration does not say since when it holds. While it is
    // the one in force here after the change of 15 October, the change stays; another one from the
    // source is new data and is taken.
    #[test]
    fn an_undated_source_does_not_wipe_the_changes_entered_here() {
        let gstin = Gstin::parse("29ABCDE1234F1ZW").unwrap();
        let mut kept = party(RegistrationType::Unregistered, None);
        kept.registration_changes = vec![PartyRegistration {
            from: date!(2026 - 10 - 15),
            registration: RegistrationType::Regular,
            gstin: Some(gstin.clone()),
            uin: None,
            state: kept.state,
            address: None,
        }];
        let same = party(RegistrationType::Regular, Some(gstin.clone()));
        assert_eq!(merged(&kept, same), kept);
        let other = party(RegistrationType::Composition, Some(gstin));
        assert_eq!(merged(&kept, other.clone()), other);
    }

    // derived: the source's address is not taken, so it is named with its PIN; the same address,
    // none at all, and one that comes with another registration (which is taken) say nothing.
    #[test]
    fn an_address_that_is_not_taken_is_named() {
        let gstin = Gstin::parse("29ABCDE1234F1ZW").unwrap();
        let mut kept = party(RegistrationType::Unregistered, None);
        kept.address.lines = vec!["7 Old Lane".to_owned()];
        kept.registration_changes = vec![PartyRegistration {
            from: date!(2026 - 10 - 15),
            registration: RegistrationType::Regular,
            gstin: Some(gstin.clone()),
            uin: None,
            state: kept.state,
            address: None,
        }];
        let mut fresh = party(RegistrationType::Regular, Some(gstin));
        assert_eq!(address_not_taken(&kept, &fresh), None);
        fresh.address.lines = vec!["7 Old Lane".to_owned()];
        assert_eq!(address_not_taken(&kept, &fresh), None);
        fresh.address.lines = vec!["1 New Road".to_owned()];
        fresh.address.pincode = Some("560002".to_owned());
        let said = address_not_taken(&kept, &fresh).unwrap();
        assert!(said.contains("'1 New Road 560002'"), "{said}");
        assert_eq!(merged(&kept, fresh.clone()), kept);
        fresh.registration = RegistrationType::Composition;
        assert_eq!(address_not_taken(&kept, &fresh), None);
        assert_eq!(merged(&kept, fresh.clone()), fresh);
    }
}
