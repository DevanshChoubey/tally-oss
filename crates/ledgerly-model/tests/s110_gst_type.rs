//! Round s110: a registration's dated type.
//!
//! Provenance: `derived`. The type of a day is the last change on or before it; a change on the
//! first day of a period is not inside the period.
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Date, Gstin, Period, StateCode};
use ledgerly_model::{GstRegistration, GstTypeChange, TypeOver};
use time::macros::date;

fn registration(composition: bool, changes: &[(Date, bool)]) -> GstRegistration {
    GstRegistration {
        gstin: Gstin::parse("29ABCDE1234F1ZW").unwrap(),
        state: StateCode::new(29).unwrap(),
        effective_from: date!(2017 - 07 - 01),
        composition,
        type_changes: changes
            .iter()
            .map(|(from, composition)| GstTypeChange {
                from: *from,
                composition: *composition,
            })
            .collect(),
        address: None,
    }
}

fn period(from: Date, to: Date) -> Period {
    Period::new(from, to).unwrap()
}

#[test]
fn a_registration_stored_before_changes_were_kept_is_one_type_throughout() {
    let old =
        r#"{"gstin":"29ABCDE1234F1ZW","state":29,"effective_from":[2017,182],"composition":true}"#;
    let fresh = registration(true, &[]);
    // What is written now for a registration with no change has no new field.
    let written = serde_json::to_value(&fresh).unwrap();
    assert!(written.get("type_changes").is_none(), "{written}");
    let mut stored: serde_json::Value = serde_json::from_str(old).unwrap();
    // The date and state are written as this build writes them; only the missing field matters.
    stored["effective_from"] = written["effective_from"].clone();
    stored["state"] = written["state"].clone();
    let read: GstRegistration = serde_json::from_value(stored).unwrap();
    assert_eq!(read, fresh);
    assert!(read.composition_on(date!(2017 - 07 - 01)));
    assert!(read.composition_on(date!(2030 - 01 - 01)));
}

#[test]
fn the_last_change_on_or_before_a_day_decides() {
    let r = registration(
        true,
        &[
            (date!(2026 - 02 - 15), false),
            (date!(2027 - 04 - 01), true),
        ],
    );
    assert!(r.composition_on(date!(2026 - 02 - 14)));
    assert!(!r.composition_on(date!(2026 - 02 - 15)));
    assert!(!r.composition_on(date!(2027 - 03 - 31)));
    assert!(r.composition_on(date!(2027 - 04 - 01)));
    assert!(r.latest_composition());
}

#[test]
fn a_period_names_the_change_inside_it_and_not_one_on_its_first_day() {
    let r = registration(true, &[(date!(2026 - 02 - 15), false)]);
    let on = date!(2026 - 02 - 15);
    for (from, to, expected) in [
        (
            date!(2026 - 01 - 01),
            date!(2026 - 01 - 31),
            TypeOver::Composition,
        ),
        (
            date!(2026 - 02 - 01),
            date!(2026 - 02 - 28),
            TypeOver::Changes { on },
        ),
        (on, date!(2026 - 02 - 28), TypeOver::Regular),
        // The last day of the period is the first of the new type.
        (date!(2026 - 02 - 01), on, TypeOver::Changes { on }),
    ] {
        assert_eq!(r.type_over(period(from, to)), expected, "{from} to {to}");
    }
}
