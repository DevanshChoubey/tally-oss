//! Which schema version FORM GST INV-01 has on a date (round s110).
//!
//! Notification 05/2026-Central Tax of 26 October 2026 (F. No. CBIC-20001/1/2026-GST), rule 67,
//! read 2026-12-21 at <https://tutorial.gst.gov.in/einvoice/files/Notification_No._05_2026.pdf>:
//! "in FORM GST INV-01 with effect from 1st day of January, 2027, (i) in the heading, for [...]
//! 'Schema (Version 1.1)' [...] 'Schema (Version 1.2)'; (ii) in the row with serial number 1.0,
//! in the entry under column with description 'Sample Value of the Field', for the figure '1.1',
//! the figure '1.2' shall be substituted". Row 1.0 of the form is the `Version` field. The rest
//! of the rule adds `SEZWPA`, `SEZWPNA`, `RCMDOM` and `RCMIMP` to the supply type (row 1.2).
//!
//! The version follows the document's date. The rule says nothing of a document dated before the
//! change and sent after it; that a portal accepts either version in that case is not observed.

use time::{Date, Month};

/// The day version 1.2 of the form takes effect.
const VERSION_1_2_FROM: Date = match Date::from_calendar_date(2027, Month::January, 1) {
    Ok(d) => d,
    Err(_) => Date::MAX,
};

/// The value of `Version` for a document dated `date`.
#[must_use]
pub fn schema_version(date: Date) -> &'static str {
    if date >= VERSION_1_2_FROM {
        "1.2"
    } else {
        "1.1"
    }
}
