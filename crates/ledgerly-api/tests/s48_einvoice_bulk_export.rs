//! S48: e-invoices exported for the IRP's bulk upload, from the e-Invoice report's pending list.
//!
//! Source. The accounting product's offline export
//! (<https://help.tallysolutions.com/generate-e-invoice-offline-tallyhelp/>, read 2026-12-07):
//! Send for e-Invoicing lists the transactions "pending for generation", the user selects some,
//! Offline Export shows how many are queued, and the JSON files are saved to a chosen folder for
//! upload on the IRP. The IRP's bulk generation page
//! (<https://einvoice6.gst.gov.in/content/kb/bulk-generation-cancellation/>, read 2026-12-07)
//! takes "valid JSON" files of at most 1 MB.
//!
//! Round s50: the layout of a file holding several invoices is the NIC's own (files from
//! einvoice1.gst.gov.in/Documents/, read 2026-12-07 as data): `EINVOICE_SCHEMA.xlsx`, sheet
//! "Sample JSON", is a JSON array of invoice objects (`[{ "Version":"1.1", ... }]`), and the NIC
//! bulk tool manual (`UserManual_BulkE_invoiceGenerationtool.pdf` v1.01, p. 15) says the prepared
//! file holds "details of the multiple invoices". So the pending invoices go into one array file
//! (split at 1,000,000 bytes), each element the single export's JSON (`Api::einvoice_json`). The
//! file name is Ledgerly's own: `e-invoices-` and the export's time, then the file's number.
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

use ledgerly_api::{Api, EInvoiceExportResult};
use ledgerly_core::{LedgerId, Outcome, VoucherId};
use ledgerly_model::{BaseVoucherKind, ReservedGroup};
use s23_fixture::{KA_BUYER, MH_BUYER, company_file, note_of, ok, party, save_note};
use time::macros::{date, datetime};

const IRN: &str = "11f8ef701fe294d4a14aad0b12457e62775d0fdc41a0acf05b74fbb2ddc47acb";

/// Three October invoices: SI/0001 with an IRN, SI/0002 pending, SI/0003 to a buyer with one
/// address line (missing information), and SI/0005 pending.
fn books() -> (tempfile::TempDir, Api, [VoucherId; 4]) {
    let (dir, mut api) = company_file();
    // Round s50: the export's file name carries its time, so the clock is fixed.
    api.set_clock(ledgerly_core::Clock::Fixed(
        datetime!(2026-10-07 10:15:00 +05:30),
    ));
    let mut short = party(
        LedgerId(13),
        "Short Address",
        ReservedGroup::SundryDebtors,
        "29QRSTU1234V1Z",
        29,
    );
    if let Some(p) = short.party.as_mut() {
        p.address.lines = vec!["Only line".to_owned()];
    }
    ok(api.execute(ledgerly_api::Command::CreateLedger(short)));
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 10 - 01))));
    let next = |n: u64, party, pos| {
        let mut v = note_of(BaseVoucherKind::Sales, party, Some(pos), 10, 1_000_000);
        v.id = VoucherId(n);
        v
    };
    let generated = save_note(&mut api, "SI/0001", next(2, KA_BUYER, 29));
    let pending = save_note(&mut api, "SI/0002", next(3, MH_BUYER, 27));
    let missing = save_note(&mut api, "SI/0003", next(4, LedgerId(13), 29));
    let other = save_note(&mut api, "SI/0005", next(5, KA_BUYER, 29));
    ok(api.record_irn_manual(
        generated,
        IRN,
        112_610_000_002_315,
        datetime!(2026-10-05 15:18:00 +05:30),
    ));
    (dir, api, [generated, pending, missing, other])
}

fn export(
    api: &mut Api,
    ids: &[VoucherId],
    folder: &std::path::Path,
) -> Vec<(String, EInvoiceExportResult)> {
    ok(api.export_einvoices(date!(2026 - 10 - 01), date!(2026 - 10 - 31), ids, folder))
        .into_iter()
        .map(|r| (r.number, r.result))
        .collect()
}

// Round s50 changed this test (it was `each_pending_invoice_is_written_to_its_own_file`, one
// `SI_0002.json` and one `SI_0005.json`): the NIC's bulk layout is now read (module docs), so the
// invoices go into one array file.
#[test]
fn the_pending_invoices_are_written_to_one_bulk_file() {
    let (dir, mut api, [_, pending, _, other]) = books();
    let folder = dir.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    let got = export(&mut api, &[pending, other], &folder);
    // derived: both are pending generation and map, and two invoices are far under 1,000,000
    // bytes, so both go into the export's first file, named by the clock (7 Oct 2026 10:15:00
    // IST); the file is a JSON array (EINVOICE_SCHEMA.xlsx, "Sample JSON") whose elements are the
    // invoices in the order given, each the single export's object.
    let file = folder.join("e-invoices-20261007-101500-1.json");
    assert_eq!(
        got,
        vec![
            (
                "SI/0002".to_owned(),
                EInvoiceExportResult::Written(file.clone())
            ),
            (
                "SI/0005".to_owned(),
                EInvoiceExportResult::Written(file.clone())
            ),
        ]
    );
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let serde_json::Value::Array(items) = written else {
        panic!("not an array: {written}");
    };
    assert_eq!(items.len(), 2);
    for (item, id) in items.iter().zip([pending, other]) {
        let Outcome::Value(json) = api.einvoice_json(id).unwrap() else {
            panic!("{id:?} does not map");
        };
        let one: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(item, &one);
    }
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
}

#[test]
fn an_invoice_not_pending_is_left_out_with_its_reason_and_the_rest_written() {
    let (dir, mut api, [generated, pending, missing, _]) = books();
    let folder = dir.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    let got = export(&mut api, &[generated, missing, pending], &folder);
    // derived: SI/0001 already has an IRN (exporting it again would ask the IRP for a second
    // one); SI/0003 is under Missing/Invalid Information with the report's reason; SI/0002 is
    // still written.
    assert_eq!(got.len(), 3, "{got:?}");
    match &got[0].1 {
        EInvoiceExportResult::NotWritten(why) => assert!(why.contains("IRN"), "{why}"),
        other @ EInvoiceExportResult::Written(_) => panic!("SI/0001: {other:?}"),
    }
    match &got[1].1 {
        EInvoiceExportResult::NotWritten(why) => assert!(why.contains("address"), "{why}"),
        other @ EInvoiceExportResult::Written(_) => panic!("SI/0003: {other:?}"),
    }
    // Round s50 changed this assertion (it was `SI_0002.json`): the bulk file (module docs).
    let file = folder.join("e-invoices-20261007-101500-1.json");
    assert_eq!(got[2].1, EInvoiceExportResult::Written(file.clone()));
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(written.as_array().map(Vec::len), Some(1));
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
}

#[test]
fn a_file_already_in_the_folder_is_not_overwritten() {
    let (dir, mut api, [_, pending, _, _]) = books();
    let folder = dir.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    // Round s50 changed this file's name (it was `SI_0002.json`): the bulk file (module docs).
    std::fs::write(folder.join("e-invoices-20261007-101500-1.json"), "kept").unwrap();
    let got = export(&mut api, &[pending], &folder);
    // derived: the file there may be another export the user has not uploaded yet: it is kept,
    // and nothing of this export is written.
    match &got[0].1 {
        EInvoiceExportResult::NotWritten(why) => {
            assert!(why.contains("already"), "{why}");
        }
        other @ EInvoiceExportResult::Written(_) => panic!("{other:?}"),
    }
    assert_eq!(
        std::fs::read_to_string(folder.join("e-invoices-20261007-101500-1.json")).unwrap(),
        "kept"
    );
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
}

#[test]
fn a_folder_that_does_not_exist_is_refused() {
    let (dir, mut api, [_, pending, _, _]) = books();
    let folder = dir.path().join("nowhere");
    // Round s111: an export records itself on the vouchers, so the API is taken mutably here and in
    // the other tests; what each asserts is unchanged.
    match api.export_einvoices(
        date!(2026 - 10 - 01),
        date!(2026 - 10 - 31),
        &[pending],
        &folder,
    ) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("folder"), "{u:?}"),
        other => panic!("expected Unsupported, got {other:?}"),
    }
    assert!(!folder.exists());
}
