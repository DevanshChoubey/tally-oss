//! S111: an invoice exported for IRN generation is recorded, and listed under Exported.
//!
//! provenance: derived. The product's offline page
//! (<https://help.tallysolutions.com/generate-e-invoice-offline-tallyhelp/>, read 2026-12-25)
//! exports the files, then drills down "from the For IRN generation section under Exported" to
//! type the IRN in; its report page
//! (<https://help.tallysolutions.com/how-to-view-e-invoice-report-and-get-irn-information-tallyhelp/>,
//! read 2026-12-25) lists Exported after Pending and before Voucher Information Mismatch, and
//! puts a voucher corrected after a refusal under "Pending > For IRN Generation" again. That an
//! invoice altered after its export is Pending again is Ledgerly's own rule from that
//! (`ledgerly-api/src/einvoice_exported.rs`). The clock is fixed at 7 Oct 2026 10:15:00 IST, so
//! the first file is `e-invoices-20261007-101500-1.json`.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::path::{Path, PathBuf};

use ledgerly_api::security::{Access, Facility, Rule, SecurityLevel};
use ledgerly_api::{Api, ApiError, Command, EInvoiceExportResult, EInvoiceSection, Password};
use ledgerly_core::{Clock, LedgerId, Outcome, VoucherId};
use ledgerly_model::{BaseVoucherKind, ReservedGroup, Voucher};
use s23_fixture::{IRN, KA_BUYER, company_file, note_of, ok, party, save_note};
use time::macros::{date, datetime};

const FILE: &str = "e-invoices-20261007-101500-1.json";

/// SI/0001 (10,000.00) and SI/0002 (4,000.00) of 5 October, both pending generation, and an empty
/// folder.
fn books() -> (tempfile::TempDir, Api, [VoucherId; 2], PathBuf) {
    let (dir, mut api) = company_file();
    api.set_clock(Clock::Fixed(datetime!(2026-10-07 10:15:00 +05:30)));
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 10 - 01))));
    let first = save_note(
        &mut api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    );
    let mut draft = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 4, 400_000);
    draft.id = VoucherId(first.0 + 1);
    let second = save_note(&mut api, "SI/0002", draft);
    let folder = dir.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    (dir, api, [first, second], folder)
}

fn export(api: &mut Api, ids: &[VoucherId], folder: &Path) -> Vec<EInvoiceExportResult> {
    ok(api.export_einvoices(date!(2026 - 10 - 01), date!(2026 - 10 - 31), ids, folder))
        .into_iter()
        .map(|r| r.result)
        .collect()
}

/// Number, section and detail of each row of October's report.
fn listed(api: &Api) -> Vec<(String, EInvoiceSection, String)> {
    ok(api.einvoice_report(date!(2026 - 10 - 01), date!(2026 - 10 - 31)))
        .rows
        .into_iter()
        .map(|r| (r.number, r.section, r.detail))
        .collect()
}

fn sections(api: &Api) -> Vec<(String, EInvoiceSection)> {
    listed(api).into_iter().map(|(n, s, _)| (n, s)).collect()
}

fn voucher(api: &Api, id: VoucherId) -> Voucher {
    ok(api.books()).vouchers.get(&id).unwrap().clone()
}

#[test]
fn an_exported_invoice_leaves_pending_until_its_irn_is_recorded() {
    let (_dir, mut api, [first, _], folder) = books();
    export(&mut api, &[first], &folder);
    // derived: SI/0002 was not exported, so it is Pending; Exported comes after Pending.
    assert_eq!(
        listed(&api),
        vec![
            (
                "SI/0002".to_owned(),
                EInvoiceSection::Pending,
                String::new()
            ),
            (
                "SI/0001".to_owned(),
                EInvoiceSection::Exported,
                format!("exported 07-10-2026 10:15 to {FILE}")
            ),
        ]
    );
    assert_eq!(EInvoiceSection::Exported.label(), "Exported");
    ok(api.record_irn_manual(
        first,
        IRN,
        112_610_000_002_315,
        datetime!(2026-10-07 12:00:00 +05:30),
    ));
    assert_eq!(
        sections(&api),
        vec![
            ("SI/0002".to_owned(), EInvoiceSection::Pending),
            ("SI/0001".to_owned(), EInvoiceSection::IrnGenerated),
        ]
    );
    assert_eq!(ok(api.edoc_status(first)).exported, None);
}

#[test]
fn an_invoice_altered_after_its_export_is_pending_again_until_it_reads_as_exported() {
    let (_dir, mut api, [first, _], folder) = books();
    export(&mut api, &[first], &folder);
    let before = voucher(&api, first);

    // A narration is not in the e-invoice: the file still states the invoice.
    let mut noted = before.clone();
    noted.narration = "Sent by road".into();
    ok(api.execute(Command::AlterVoucher(noted)));
    assert_eq!(
        sections(&api)[1],
        ("SI/0001".to_owned(), EInvoiceSection::Exported)
    );

    // The quantity and value are (20 Widgets for 20,000.00): no file states the invoice as it is.
    let draft = Voucher {
        id: first,
        ..note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 20, 2_000_000)
    };
    let built = ok(api.invoice_gst(&draft));
    let mut more = draft;
    more.ledger_lines = built.ledger_lines.into();
    more.gst = Some(Box::new(built.stored));
    more.number = Some("SI/0001".to_owned().into());
    ok(api.execute(Command::AlterVoucher(more)));
    let rows = listed(&api);
    let row = rows.iter().find(|r| r.0 == "SI/0001").unwrap();
    assert_eq!(row.1, EInvoiceSection::Pending);
    assert_eq!(
        row.2,
        format!("changed since it was exported 07-10-2026 10:15 to {FILE}; export it again")
    );

    // Altered back, the file states it again.
    ok(api.execute(Command::AlterVoucher(before)));
    assert_eq!(
        sections(&api)[1],
        ("SI/0001".to_owned(), EInvoiceSection::Exported)
    );
}

#[test]
fn an_exported_invoice_is_written_again_when_asked() {
    let (_dir, mut api, [first, _], folder) = books();
    export(&mut api, &[first], &folder);
    api.set_clock(Clock::Fixed(datetime!(2026-10-08 09:05:00 +05:30)));
    let again = export(&mut api, &[first], &folder);
    // derived: the file name carries the time of the second export; the last export is shown.
    let name = "e-invoices-20261008-090500-1.json";
    assert_eq!(
        again,
        vec![EInvoiceExportResult::Written(folder.join(name))]
    );
    assert_eq!(
        listed(&api)[1].2,
        format!("exported 08-10-2026 09:05 to {name}")
    );
}

#[test]
fn an_export_that_writes_nothing_records_nothing() {
    let (dir, mut api, [first, second], folder) = books();
    // A file of that name is there: it is kept, and nothing is written.
    std::fs::write(folder.join(FILE), "kept").unwrap();
    let got = export(&mut api, &[first, second], &folder);
    assert!(
        got.iter()
            .all(|r| matches!(r, EInvoiceExportResult::NotWritten(_))),
        "{got:?}"
    );
    // A folder that does not exist is refused.
    let nowhere = dir.path().join("nowhere");
    let refused = api.export_einvoices(
        date!(2026 - 10 - 01),
        date!(2026 - 10 - 31),
        &[first],
        &nowhere,
    );
    assert!(
        matches!(refused, Ok(Outcome::Unsupported(_))),
        "{refused:?}"
    );
    for id in [first, second] {
        assert_eq!(ok(api.edoc_status(id)).exported, None);
    }
    assert_eq!(
        sections(&api),
        vec![
            ("SI/0001".to_owned(), EInvoiceSection::Pending),
            ("SI/0002".to_owned(), EInvoiceSection::Pending),
        ]
    );
}

#[test]
fn only_the_invoices_written_are_recorded() {
    let (_dir, mut api, [first, _], folder) = books();
    // A buyer with one address line does not map (missing information), so it is left out.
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
    ok(api.execute(Command::CreateLedger(short)));
    let mut draft = note_of(BaseVoucherKind::Sales, LedgerId(13), Some(29), 1, 100_000);
    draft.id = VoucherId(first.0 + 2);
    let third = save_note(&mut api, "SI/0003", draft);
    export(&mut api, &[first, third], &folder);
    assert_eq!(
        sections(&api),
        vec![
            ("SI/0003".to_owned(), EInvoiceSection::MissingInformation),
            ("SI/0002".to_owned(), EInvoiceSection::Pending),
            ("SI/0001".to_owned(), EInvoiceSection::Exported),
        ]
    );
    assert_eq!(ok(api.edoc_status(third)).exported, None);
}

#[test]
fn a_single_export_is_recorded_once_its_file_is_written() {
    let (_dir, mut api, [first, second], folder) = books();
    let json = ok(api.einvoice_json(first));
    assert!(ok(api.record_einvoice_exported(
        first,
        &json,
        &folder.join("e-invoice-SI-0001.json")
    )));
    assert_eq!(
        listed(&api)[1],
        (
            "SI/0001".to_owned(),
            EInvoiceSection::Exported,
            "exported 07-10-2026 10:15 to e-invoice-SI-0001.json".to_owned()
        )
    );
    // Another invoice's JSON is not this voucher's export.
    let other = api.record_einvoice_exported(second, &json, &folder.join("x.json"));
    match other {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("changed"), "{u:?}"),
        other => panic!("expected Unsupported, got {other:?}"),
    }
    // With an IRN there is nothing to wait for: nothing is recorded.
    ok(api.record_irn_manual(
        first,
        IRN,
        112_610_000_002_315,
        datetime!(2026-10-07 12:00:00 +05:30),
    ));
    assert!(!ok(api.record_einvoice_exported(
        first,
        &json,
        &folder.join("again.json")
    )));
    assert_eq!(ok(api.edoc_status(first)).exported, None);
}

// provenance: derived: the record of an export is GST return work (`Facility::GstReturns`, as an
// IRN's record is), so a level that may look at the returns' records but not add to them is
// refused before anything is written.
#[test]
fn a_user_who_may_not_record_the_export_writes_no_file() {
    let (_dir, mut api, [first, _], folder) = books();
    api.enable_security("Meera", &Password::new("admin-pass"))
        .unwrap();
    api.save_security_level(&SecurityLevel {
        name: "GST viewer".to_owned(),
        base: Some("Owner".to_owned()),
        disallow: vec![Rule {
            access: Access::Create,
            facility: Facility::GstReturns,
        }],
        allow: Vec::new(),
        back_dated_days: 0,
        cut_off: None,
    })
    .unwrap();
    api.create_user("Sunil", "GST viewer", &Password::new("s"))
        .unwrap();
    api.sign_out();
    api.sign_in("Sunil", &Password::new("s")).unwrap();
    let refused = api.export_einvoices(
        date!(2026 - 10 - 01),
        date!(2026 - 10 - 31),
        &[first],
        &folder,
    );
    assert!(
        matches!(refused, Err(ApiError::AccessDenied(_))),
        "{refused:?}"
    );
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
    assert_eq!(sections(&api)[0].1, EInvoiceSection::Pending);
}
