//! S111: the e-Invoice card of a voucher exported for IRN generation says when and to which file.
//!
//! provenance: derived: the export time 7 Oct 2026 10:15 IST as the card writes times
//! (`07-Oct-2026 10:15`), and the file's name; the state stays "IRN not recorded", because an
//! export is not an IRN.

use ledgerly_api::{EDocStatus, EInvoiceExported};
use ledgerly_app::screens::report_view::{EDocCardState, edoc_card_view};
use time::macros::datetime;

#[test]
fn the_card_names_the_last_export_until_the_irn_is_recorded() {
    let status = EDocStatus {
        exported: Some(EInvoiceExported {
            json_sha256: "0".repeat(64),
            file: "e-invoices-20261007-101500-1.json".to_owned(),
            at: datetime!(2026-10-07 10:15:00 +05:30),
        }),
        ..EDocStatus::default()
    };
    let view = edoc_card_view(&status);
    assert_eq!(view.state, EDocCardState::NotRecorded);
    assert_eq!(
        view.rows,
        vec![(
            "Exported".to_owned(),
            "07-Oct-2026 10:15 (e-invoices-20261007-101500-1.json)".to_owned()
        )]
    );
}
