//! S50: the IRP's bulk IRN cancellation file, written from the e-Invoice report's IRNs.
//!
//! Sources.
//! - The accounting product (<https://help.tallysolutions.com/generate-e-invoice-offline-tallyhelp/>
//!   and <https://help.tallysolutions.com/cancel-irn-e-invoice-offline-tallyhelp/>, both read
//!   2026-12-07): Send for e-Invoicing lists the transactions "pending for generation and
//!   cancellation", Offline Export writes JSON files to a folder, and the user uploads the
//!   cancellations on the IRP under e-Invoice > Bulk IRN Cancel.
//! - The NIC's layout (files from einvoice1.gst.gov.in/Documents/, read 2026-12-07 as data):
//!   `EINVOICE_CANCEL_SCHEMA.xlsx`, sheet "Schema" ("E-Invoice Bulk Cancel Schema"): an object
//!   with `Version` (string, 4 to 10 characters) and `Canceldtls`, an array of `{Irn, CnlRsn,
//!   CnlRem}`, `Irn` and `CnlRsn` required; sheet "E-Invoice Attributes": `CnlRsn` String(1),
//!   `CnlRem` String(100) optional (0..1), `Version` sample data "1.01"; sheet "Master Codes":
//!   1 Duplicate, 2 Data Entry Mistake; sheet "Validations": no cancel with an active e-way bill,
//!   nor beyond 24 hours, and the reason code must be one of the Master Codes. (The workbook's
//!   "Sample JSON" sheet shows one bare request, without `Version` or `Canceldtls`: the single
//!   request, not the bulk file.) The bulk tool manual (`UserManual_BulkE_invoiceGenerationtool.pdf`
//!   v1.01, p. 19) allows 2 MB an upload; the IRP's page allows 1 MB, so files split at 1,000,000
//!   bytes.
//!
//! Every company and figure here is a fictional fixture; expected values are `derived`, with the
//! working in each test.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, EInvoiceExportResult, IrnCancelReason};
use ledgerly_core::{Clock, Outcome, VoucherId};
use ledgerly_model::BaseVoucherKind;
use s23_fixture::{KA_BUYER, MH_BUYER, company_file, note_of, ok, save_note};
use time::macros::{date, datetime};

const IRN: &str = "11f8ef701fe294d4a14aad0b12457e62775d0fdc41a0acf05b74fbb2ddc47acb";
const IRN_2: &str = "22a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f";

/// SI/0001 and SI/0004 with IRNs acknowledged on 5 Oct 2026 at 15:18 IST, SI/0002 pending; the
/// clock at `now`.
fn books(
    now: time::OffsetDateTime,
) -> (tempfile::TempDir, Api, [VoucherId; 3], std::path::PathBuf) {
    let (dir, mut api) = company_file();
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 10 - 01))));
    let next = |n: u64, party, pos| {
        let mut v = note_of(BaseVoucherKind::Sales, party, Some(pos), 10, 1_000_000);
        v.id = VoucherId(n);
        v
    };
    let first = save_note(&mut api, "SI/0001", next(2, KA_BUYER, 29));
    let pending = save_note(&mut api, "SI/0002", next(3, MH_BUYER, 27));
    let second = save_note(&mut api, "SI/0004", next(4, KA_BUYER, 29));
    for (id, irn, ack) in [
        (first, IRN, 112_610_000_002_315),
        (second, IRN_2, 112_610_000_002_316),
    ] {
        ok(api.record_irn_manual(id, irn, ack, datetime!(2026-10-05 15:18:00 +05:30)));
    }
    api.set_clock(Clock::Fixed(now));
    let folder = dir.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    (dir, api, [first, pending, second], folder)
}

fn cancel(
    api: &Api,
    ids: &[VoucherId],
    reason: IrnCancelReason,
    remark: &str,
    folder: &std::path::Path,
) -> Vec<(String, EInvoiceExportResult)> {
    ok(api.export_irn_cancellations(
        date!(2026 - 10 - 01),
        date!(2026 - 10 - 31),
        ids,
        reason,
        remark,
        folder,
    ))
    .into_iter()
    .map(|r| (r.number, r.result))
    .collect()
}

fn read(path: &std::path::Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn irns_within_24_hours_go_into_one_bulk_cancel_file() {
    // derived: 6 Oct 10:00 IST is 18 h 42 min after the Ack Date, within 24 hours; neither has an
    // e-way bill. Both IRNs go into one file named by the clock, in the Schema sheet's layout:
    // Version "1.01" (the Attributes sheet's sample data, the only value the NIC gives; the
    // generation file's "1.1" is 3 characters, under the Schema's minLength 4), Canceldtls with
    // CnlRsn "1" (Master Codes: Duplicate) and the remark as CnlRem.
    let (_dir, api, [first, _, second], folder) = books(datetime!(2026-10-06 10:00:00 +05:30));
    let got = cancel(
        &api,
        &[first, second],
        IrnCancelReason::Duplicate,
        "Entered twice",
        &folder,
    );
    let file = folder.join("irn-cancel-20261006-100000-1.json");
    assert_eq!(
        got,
        vec![
            (
                "SI/0001".to_owned(),
                EInvoiceExportResult::Written(file.clone())
            ),
            (
                "SI/0004".to_owned(),
                EInvoiceExportResult::Written(file.clone())
            ),
        ]
    );
    let expected = serde_json::json!({
        "Version": "1.01",
        "Canceldtls": [
            {"Irn": IRN, "CnlRsn": "1", "CnlRem": "Entered twice"},
            {"Irn": IRN_2, "CnlRsn": "1", "CnlRem": "Entered twice"},
        ]
    });
    assert_eq!(read(&file), expected);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
}

#[test]
fn an_empty_remark_leaves_cnlrem_out() {
    // derived: CnlRem is optional (Attributes sheet, 0..1), so an empty remark is not written;
    // code 2 is Data Entry Mistake (Master Codes).
    let (_dir, api, [first, _, _], folder) = books(datetime!(2026-10-06 10:00:00 +05:30));
    let got = cancel(
        &api,
        &[first],
        IrnCancelReason::DataEntryMistake,
        "",
        &folder,
    );
    let file = folder.join("irn-cancel-20261006-100000-1.json");
    assert_eq!(got[0].1, EInvoiceExportResult::Written(file.clone()));
    assert_eq!(
        read(&file),
        serde_json::json!({"Version": "1.01", "Canceldtls": [{"Irn": IRN, "CnlRsn": "2"}]})
    );
}

#[test]
fn reasons_the_bulk_master_codes_do_not_list_are_refused() {
    // derived: the bulk file's Master Codes are 1 and 2 only, and Validations 4 says the reason
    // code must be one of them; Order cancelled (3) and Others (4) are refused, nothing written.
    let (_dir, api, [first, _, _], folder) = books(datetime!(2026-10-06 10:00:00 +05:30));
    for reason in [IrnCancelReason::OrderCancelled, IrnCancelReason::Others] {
        match api.export_irn_cancellations(
            date!(2026 - 10 - 01),
            date!(2026 - 10 - 31),
            &[first],
            reason,
            "",
            &folder,
        ) {
            Ok(Outcome::Unsupported(u)) => {
                assert!(u.reason.contains("1 Duplicate"), "{u:?}");
            }
            other => panic!("expected Unsupported, got {other:?}"),
        }
    }
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
}

#[test]
fn an_irn_past_24_hours_or_an_invoice_without_one_is_left_out_with_the_reason() {
    // derived: 6 Oct 15:19 IST is 24 h 1 min after the Ack Date (Validations 3); SI/0002 has no
    // IRN to cancel. No row is written, so no file is.
    let (_dir, api, [first, pending, _], folder) = books(datetime!(2026-10-06 15:19:00 +05:30));
    let got = cancel(
        &api,
        &[first, pending],
        IrnCancelReason::Duplicate,
        "",
        &folder,
    );
    match &got[0].1 {
        EInvoiceExportResult::NotWritten(why) => assert!(why.contains("24 hours"), "{why}"),
        other @ EInvoiceExportResult::Written(_) => panic!("SI/0001: {other:?}"),
    }
    match &got[1].1 {
        EInvoiceExportResult::NotWritten(why) => assert!(why.contains("no IRN"), "{why}"),
        other @ EInvoiceExportResult::Written(_) => panic!("SI/0002: {other:?}"),
    }
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
}

#[test]
fn writing_the_file_does_not_record_the_cancellation() {
    // derived: the IRN is cancelled only once the IRP has done it; the file is the request.
    let (_dir, api, [first, _, _], folder) = books(datetime!(2026-10-06 10:00:00 +05:30));
    let got = cancel(&api, &[first], IrnCancelReason::Duplicate, "", &folder);
    assert!(
        matches!(got[0].1, EInvoiceExportResult::Written(_)),
        "{got:?}"
    );
    let status = ok(api.edoc_status(first));
    assert!(status.irn.is_some());
    assert_eq!(status.irn_cancelled_at, None);
}

#[test]
fn a_cancel_file_already_in_the_folder_is_kept() {
    // derived: as the generation export: the file there may not be uploaded yet.
    let (_dir, api, [first, _, _], folder) = books(datetime!(2026-10-06 10:00:00 +05:30));
    let name = folder.join("irn-cancel-20261006-100000-1.json");
    std::fs::write(&name, "kept").unwrap();
    let got = cancel(&api, &[first], IrnCancelReason::Duplicate, "", &folder);
    match &got[0].1 {
        EInvoiceExportResult::NotWritten(why) => assert!(why.contains("already"), "{why}"),
        other @ EInvoiceExportResult::Written(_) => panic!("{other:?}"),
    }
    assert_eq!(std::fs::read_to_string(&name).unwrap(), "kept");
}
