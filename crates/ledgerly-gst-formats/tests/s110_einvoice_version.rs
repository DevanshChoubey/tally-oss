//! Round s110: the INV-01 schema version by date.
//!
//! provenance: derived. Notification 05/2026-Central Tax, rule 67, read 2026-12-21 at
//! <https://tutorial.gst.gov.in/einvoice/files/Notification_No._05_2026.pdf>: "with effect from
//! 1st day of January, 2027 [...] in the row with serial number 1.0 [...] for the figure '1.1',
//! the figure '1.2' shall be substituted".

use ledgerly_gst_formats::einvoice_version::schema_version;
use time::macros::date;

#[test]
fn the_version_changes_on_1_january_2027() {
    assert_eq!(schema_version(date!(2026 - 12 - 31)), "1.1");
    assert_eq!(schema_version(date!(2027 - 01 - 01)), "1.2");
    assert_eq!(schema_version(date!(2027 - 04 - 01)), "1.2");
}
