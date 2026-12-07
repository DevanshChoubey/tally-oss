//! S48: e-invoices exported for the IRP's bulk upload, from the e-Invoice report's pending list.
//!
//! Source. The accounting product's offline export
//! (<https://help.tallysolutions.com/generate-e-invoice-offline-tallyhelp/>, read 2026-12-07):
//! Send for e-Invoicing lists the transactions "pending for generation", the user selects some,
//! Offline Export shows how many are queued, and the JSON files are saved to a chosen folder for
//! upload on the IRP. The IRP's bulk generation page
//! (<https://einvoice6.gst.gov.in/content/kb/bulk-generation-cancellation/>, read 2026-12-07)
//! takes "valid JSON" files of at most 1 MB. Neither page gives the layout of a file holding
//! several invoices, so each invoice is its own file, the same JSON the single export writes
//! (`Api::einvoice_json`); the file name is Ledgerly's own (the number, `/` and other characters
//! a file name cannot hold made `_`).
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
    api: &Api,
    ids: &[VoucherId],
    folder: &std::path::Path,
) -> Vec<(String, EInvoiceExportResult)> {
    ok(api.export_einvoices(date!(2026 - 10 - 01), date!(2026 - 10 - 31), ids, folder))
        .into_iter()
        .map(|r| (r.number, r.result))
        .collect()
}

#[test]
fn each_pending_invoice_is_written_to_its_own_file() {
    let (dir, api, [_, pending, _, other]) = books();
    let folder = dir.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    let got = export(&api, &[pending, other], &folder);
    // derived: both are pending generation and map, so each is written, named by its number
    // with `/` made `_`, holding exactly the single export's JSON.
    assert_eq!(
        got,
        vec![
            (
                "SI/0002".to_owned(),
                EInvoiceExportResult::Written(folder.join("SI_0002.json"))
            ),
            (
                "SI/0005".to_owned(),
                EInvoiceExportResult::Written(folder.join("SI_0005.json"))
            ),
        ]
    );
    for (id, name) in [(pending, "SI_0002.json"), (other, "SI_0005.json")] {
        let Outcome::Value(json) = api.einvoice_json(id).unwrap() else {
            panic!("{name} does not map");
        };
        assert_eq!(std::fs::read_to_string(folder.join(name)).unwrap(), json);
    }
}

#[test]
fn an_invoice_not_pending_is_left_out_with_its_reason_and_the_rest_written() {
    let (dir, api, [generated, pending, missing, _]) = books();
    let folder = dir.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    let got = export(&api, &[generated, missing, pending], &folder);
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
    assert_eq!(
        got[2].1,
        EInvoiceExportResult::Written(folder.join("SI_0002.json"))
    );
    assert!(!folder.join("SI_0001.json").exists());
    assert!(!folder.join("SI_0003.json").exists());
}

#[test]
fn a_file_already_in_the_folder_is_not_overwritten() {
    let (dir, api, [_, pending, _, _]) = books();
    let folder = dir.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("SI_0002.json"), "kept").unwrap();
    let got = export(&api, &[pending], &folder);
    // derived: the file there may be another export the user has not uploaded yet: it is kept.
    match &got[0].1 {
        EInvoiceExportResult::NotWritten(why) => {
            assert!(why.contains("already"), "{why}");
        }
        other @ EInvoiceExportResult::Written(_) => panic!("{other:?}"),
    }
    assert_eq!(
        std::fs::read_to_string(folder.join("SI_0002.json")).unwrap(),
        "kept"
    );
}

#[test]
fn a_folder_that_does_not_exist_is_refused() {
    let (dir, api, [_, pending, _, _]) = books();
    let folder = dir.path().join("nowhere");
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
