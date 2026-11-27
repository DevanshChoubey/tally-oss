//! S23: the e-Invoice card of a sales invoice's voucher view, and Alt+N / Alt+W, which record the
//! IRP's and the e-way bill portal's answers from their response files.
//!
//! provenance: derived. The card's words are the mock's `balance-sheet.voucher-irn-recorded`,
//! `-irn-mismatch`, `-irn-cancelled` and `-irn-refused` states (design/mock-v2/index.html,
//! `edocCard`). The status names are the accounting product's e-Invoice report sections ("IRN
//! Generated", "IRN Cancelled", "Voucher Information Mismatch with QR Code",
//! <https://help.tallysolutions.com/how-to-view-e-invoice-report/>, read 2026-11-27). Times are
//! shown in IST: 15:18 +05:30 is "05-Oct-2026 15:18", 09:48 UTC is the same instant.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::time::{Duration, Instant};

use ledgerly_api::{Api, EDocStatus, EwbStatus};
use ledgerly_app::screens::report_view::{EDocCardState, VoucherViewScreen, edoc_card_view};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Outcome, Paise, VoucherId};
use ledgerly_model::BaseVoucherKind;
use ledgerly_model::edoc::{IrnCancelReason, IrnDocument, IrnRecord, IrnSource};
use s23_fixture::{
    COMPANY, IRN, KA_BUYER, KA_BUYER_GSTIN, b64url, company_file, gstin_of, note_of, qr, save_note,
};
use time::macros::{date, datetime};

fn record() -> IrnRecord {
    IrnRecord {
        irn: IRN.to_owned(),
        ack_no: 112_610_000_002_315,
        ack_at: datetime!(2026-10-05 09:48:00 UTC),
        signed_qr: None,
        source: IrnSource::Manual,
        document: IrnDocument {
            doc_type: "INV".to_owned(),
            doc_no: "SI/0001".to_owned(),
            doc_date: date!(2026 - 10 - 05),
            total: Paise::new(1_180_000),
            json: String::new(),
        },
        ewb: None,
    }
}

fn row<'a>(rows: &'a [(String, String)], name: &str) -> Option<&'a str> {
    rows.iter().find(|r| r.0 == name).map(|r| r.1.as_str())
}

#[test]
fn an_invoice_without_an_irn_says_so_and_how_to_export() {
    let view = edoc_card_view(&EDocStatus::default());
    assert_eq!(view.state, EDocCardState::NotRecorded);
    assert_eq!(view.status, "IRN not recorded");
    assert!(view.rows.is_empty(), "{view:?}");
    assert_eq!(
        view.advice.as_deref(),
        Some("Ctrl+E exports the e-invoice JSON for the portal. Nothing is sent from here.")
    );
}

#[test]
fn a_generated_irn_shows_its_ack_in_ist_and_the_e_way_bill() {
    let status = EDocStatus {
        irn: Some(record()),
        ewb: Some(EwbStatus {
            ewb_no: 191_008_688_443,
            generated_at: datetime!(2026-10-05 15:20:00 +05:30),
            valid_until: Some(datetime!(2026-10-06 23:59:00 +05:30)),
            extensions: 0,
            cancelled_at: None,
        }),
        ..EDocStatus::default()
    };
    let view = edoc_card_view(&status);
    assert_eq!(view.state, EDocCardState::Generated);
    assert_eq!(view.status, "IRN generated");
    assert_eq!(row(&view.rows, "IRN"), Some(IRN));
    assert_eq!(row(&view.rows, "Ack No."), Some("112610000002315"));
    assert_eq!(row(&view.rows, "Ack Date"), Some("05-Oct-2026 15:18"));
    assert_eq!(row(&view.rows, "e-Way Bill No."), Some("191008688443"));
    assert_eq!(row(&view.rows, "Valid until"), Some("06-Oct-2026 23:59"));
    assert_eq!(
        view.advice.as_deref(),
        Some("The IRN, the Ack and the QR code print on the invoice (Ctrl+P).")
    );
}

#[test]
fn an_altered_invoice_is_flagged_as_a_mismatch_with_the_qr_code() {
    let status = EDocStatus {
        irn: Some(record()),
        qr_mismatch: vec!["TotInvVal".to_owned()],
        ..EDocStatus::default()
    };
    let view = edoc_card_view(&status);
    assert_eq!(view.state, EDocCardState::Mismatch);
    assert_eq!(view.status, "Voucher Information Mismatch with QR Code");
    assert!(
        view.advice
            .as_deref()
            .is_some_and(|a| a.contains("within 24 hours of the Ack Date")),
        "{view:?}"
    );
}

#[test]
fn a_cancelled_irn_shows_when_and_why_and_the_cancelled_e_way_bill() {
    let status = EDocStatus {
        irn: Some(record()),
        irn_cancelled_at: Some(datetime!(2026-10-05 18:05:00 +05:30)),
        irn_cancel_reason: Some(IrnCancelReason::DataEntryMistake),
        ewb: Some(EwbStatus {
            ewb_no: 191_008_688_443,
            generated_at: datetime!(2026-10-05 15:20:00 +05:30),
            valid_until: Some(datetime!(2026-10-06 23:59:00 +05:30)),
            extensions: 0,
            cancelled_at: Some(datetime!(2026-10-05 18:01:00 +05:30)),
        }),
        ..EDocStatus::default()
    };
    let view = edoc_card_view(&status);
    assert_eq!(view.state, EDocCardState::Cancelled);
    assert_eq!(view.status, "IRN cancelled");
    assert_eq!(row(&view.rows, "Cancelled"), Some("05-Oct-2026 18:05"));
    assert_eq!(row(&view.rows, "Reason"), Some("Data entry mistake"));
    assert_eq!(
        row(&view.rows, "e-Way Bill No."),
        Some("191008688443, cancelled 05-Oct-2026 18:01")
    );
    assert_eq!(row(&view.rows, "Valid until"), None);
}

// ---- Alt+N on the screen ---------------------------------------------------------------------

fn books_of(worker: &ApiWorker) -> ledgerly_model::Books {
    let mut ticket = worker.run(|api: &mut Api| match api.books() {
        Ok(Outcome::Value(b)) => Some(b.clone()),
        Ok(Outcome::Unsupported(_)) | Err(_) => None,
    });
    let start = Instant::now();
    loop {
        if let ledgerly_app::worker::Poll::Ready(books) = ticket.poll() {
            return books.unwrap();
        }
        assert!(start.elapsed() < Duration::from_secs(10), "no books");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn alt(key: egui::Key) -> egui::RawInput {
    let mods = egui::Modifiers::ALT;
    egui::RawInput {
        events: vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: mods,
        }],
        ..egui::RawInput::default()
    }
}

/// A saved SI/0001 in a company the worker holds, and a screen showing it.
fn opened() -> (tempfile::TempDir, VoucherViewScreen, AppCtx, VoucherId) {
    let (dir, mut api) = company_file();
    let id = save_note(
        &mut api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    );
    let worker = ApiWorker::spawn(api).unwrap();
    let books = books_of(&worker);
    let app = AppCtx {
        books: Some(books),
        api: Some(worker),
        lock_date: None,
        ai_tier: None,
        tr: ledgerly_app::i18n::Tr::default(),
    };
    (dir, VoucherViewScreen::new(id), app, id)
}

fn run_until(
    view: &mut VoucherViewScreen,
    app: &mut AppCtx,
    mut input: Option<egui::RawInput>,
    what: &str,
    done: impl Fn(&VoucherViewScreen) -> bool,
) {
    let ctx = egui::Context::default();
    let start = Instant::now();
    loop {
        let o = ctx.run_ui(input.take().unwrap_or_default(), |ui| {
            let _stay = view.ui(ui, app);
        });
        o.drop_without_applying_deltas();
        if done(view) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out: {what}; note {:?}, card {:?}",
            view.edoc_note(),
            view.edoc_view()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn alt_n_records_the_irp_response_file_and_the_card_shows_the_irn() {
    let (dir, mut view, mut app, _id) = opened();
    let file = dir.path().join("irn-response-SI-0001.json");
    std::fs::write(
        &file,
        format!(
            r#"{{"AckNo":112610000002315,"AckDt":"2026-10-05 15:18:00","Irn":"{IRN}","SignedQRCode":"{}","Status":"ACT"}}"#,
            qr("SI/0001", "11800")
        ),
    )
    .unwrap();
    let target = file.clone();
    view.set_response_picker(Box::new(move || Some(target.clone())));
    run_until(&mut view, &mut app, None, "status read", |v| {
        v.edoc_view().is_some()
    });
    assert_eq!(view.edoc_view().unwrap().state, EDocCardState::NotRecorded);
    run_until(
        &mut view,
        &mut app,
        Some(alt(egui::Key::N)),
        "recorded",
        |v| {
            v.edoc_view()
                .is_some_and(|c| c.state == EDocCardState::Generated)
        },
    );
    let note = view.edoc_note().unwrap().text().to_owned();
    assert!(
        note.starts_with("Recorded the IRN of SI/0001 from "),
        "{note}"
    );
    assert!(note.contains("irn-response-SI-0001.json"), "{note}");
}

#[test]
fn a_response_for_another_invoice_is_not_recorded_and_says_why() {
    let (dir, mut view, mut app, _id) = opened();
    let file = dir.path().join("irn-response-SI-0002.json");
    std::fs::write(
        &file,
        format!(
            r#"{{"AckNo":1,"AckDt":"2026-10-05 15:18:00","Irn":"{IRN}","SignedQRCode":"{}","Status":"ACT"}}"#,
            qr("SI/0002", "11800")
        ),
    )
    .unwrap();
    let target = file.clone();
    view.set_response_picker(Box::new(move || Some(target.clone())));
    run_until(
        &mut view,
        &mut app,
        Some(alt(egui::Key::N)),
        "refused",
        |v| v.edoc_note().is_some(),
    );
    let note = view.edoc_note().unwrap().text().to_owned();
    assert!(note.starts_with("Not recorded: "), "{note}");
    assert!(note.ends_with("Nothing was recorded."), "{note}");
    assert!(note.contains("SI/0002"), "{note}");
    run_until(&mut view, &mut app, None, "status", |v| {
        v.edoc_view().is_some()
    });
    assert_eq!(view.edoc_view().unwrap().state, EDocCardState::NotRecorded);
}

#[test]
fn alt_w_records_the_e_way_bill_response_file() {
    let (dir, mut view, mut app, _id) = opened();
    let file = dir.path().join("ewb-SI-0001.json");
    std::fs::write(
        &file,
        r#"{"ewayBillNo":191008688443,"ewayBillDate":"05/10/2026 03:20:00 PM","validUpto":"06/10/2026 11:59:00 PM"}"#,
    )
    .unwrap();
    let target = file.clone();
    view.set_response_picker(Box::new(move || Some(target.clone())));
    run_until(&mut view, &mut app, Some(alt(egui::Key::W)), "ewb", |v| {
        v.edoc_view()
            .is_some_and(|c| c.rows.iter().any(|r| r.0 == "e-Way Bill No."))
    });
    let note = view.edoc_note().unwrap().text().to_owned();
    assert!(
        note.starts_with("Recorded e-way bill 191008688443 of SI/0001 from "),
        "{note}"
    );
}

// provenance: derived: a credit note is an e-invoice document (`CRN`, NIC schema 1.1 `DocDtls.Typ`),
// so its voucher view records the IRP's answer the same way. 10 Widgets for 10,000.00 at 18 per
// cent intra-state is 11,800.00 (module docs of `s23_eway_bill.rs`).
#[test]
fn alt_n_records_the_irn_of_a_credit_note() {
    let (dir, mut api) = company_file();
    let id = save_note(
        &mut api,
        "CN/0001",
        note_of(
            BaseVoucherKind::CreditNote,
            KA_BUYER,
            Some(29),
            10,
            1_000_000,
        ),
    );
    let worker = ApiWorker::spawn(api).unwrap();
    let books = books_of(&worker);
    let mut app = AppCtx {
        books: Some(books),
        api: Some(worker),
        lock_date: None,
        ai_tier: None,
        tr: ledgerly_app::i18n::Tr::default(),
    };
    let data = format!(
        "{{\"SellerGstin\":\"{}\",\"BuyerGstin\":\"{}\",\"DocNo\":\"CN/0001\",\"DocTyp\":\"CRN\",\
         \"DocDt\":\"05/10/2026\",\"TotInvVal\":11800,\"ItemCnt\":1,\"MainHsnCode\":\"8501\",\
         \"Irn\":\"{IRN}\"}}",
        gstin_of(COMPANY).as_str(),
        gstin_of(KA_BUYER_GSTIN).as_str(),
    );
    let payload = serde_json::json!({ "data": data, "iss": "NIC" }).to_string();
    let signed = format!(
        "{}.{}.c2lnbmF0dXJl",
        b64url(br#"{"alg":"RS256","typ":"JWT"}"#),
        b64url(payload.as_bytes())
    );
    let file = dir.path().join("irn-response-CN-0001.json");
    std::fs::write(
        &file,
        format!(
            r#"{{"AckNo":112610000002316,"AckDt":"2026-10-05 15:30:00","Irn":"{IRN}","SignedQRCode":"{signed}","Status":"ACT"}}"#
        ),
    )
    .unwrap();
    let mut view = VoucherViewScreen::new(id);
    let target = file.clone();
    view.set_response_picker(Box::new(move || Some(target.clone())));
    run_until(&mut view, &mut app, None, "status read", |v| {
        v.edoc_view().is_some()
    });
    run_until(
        &mut view,
        &mut app,
        Some(alt(egui::Key::N)),
        "recorded",
        |v| {
            v.edoc_view()
                .is_some_and(|c| c.state == EDocCardState::Generated)
        },
    );
}

// provenance: derived: one extension of the e-way bill is said "once", two "2 times".
#[test]
fn an_extended_e_way_bill_says_how_often() {
    let ewb = |extensions| EDocStatus {
        ewb: Some(EwbStatus {
            ewb_no: 191_008_688_443,
            generated_at: datetime!(2026-10-05 15:20:00 +05:30),
            valid_until: Some(datetime!(2026-10-07 23:59:00 +05:30)),
            extensions,
            cancelled_at: None,
        }),
        ..EDocStatus::default()
    };
    assert_eq!(row(&edoc_card_view(&ewb(1)).rows, "Extended"), Some("once"));
    assert_eq!(
        row(&edoc_card_view(&ewb(2)).rows, "Extended"),
        Some("2 times")
    );
}

#[test]
fn the_recorded_note_names_a_capture_file_without_its_local_folder() {
    // The capture tool's documents folder under this company's folder (on the second disk here).
    let (dir, mut view, mut app, _id) = opened();
    ledgerly_app::ui::capture::show_capture_paths(dir.path());
    let docs = dir
        .path()
        .join(ledgerly_app::ui::capture::CAPTURE_DOCUMENTS);
    std::fs::create_dir_all(&docs).unwrap();
    let file = docs.join("irn-response-SI-0001.json");
    std::fs::write(
        &file,
        format!(
            r#"{{"AckNo":112610000002315,"AckDt":"2026-10-05 15:18:00","Irn":"{IRN}","SignedQRCode":"{}","Status":"ACT"}}"#,
            qr("SI/0001", "11800")
        ),
    )
    .unwrap();
    let target = file.clone();
    view.set_response_picker(Box::new(move || Some(target.clone())));
    run_until(&mut view, &mut app, None, "status read", |v| {
        v.edoc_view().is_some()
    });
    run_until(
        &mut view,
        &mut app,
        Some(alt(egui::Key::N)),
        "recorded",
        |v| v.edoc_note().is_some(),
    );
    let note = view.edoc_note().unwrap().text().to_owned();
    // provenance: derived: the capture's documents folder shows as `~/Documents`, the mock's
    // `balance-sheet.voucher-irn-recorded` note ("from ~/Documents/irn-response-SI-0412.json").
    assert!(
        note.contains("from ~/Documents/irn-response-SI-0001.json."),
        "{note}"
    );
    assert_eq!(
        ledgerly_app::ui::shown_path::first_local_path([note.as_str()]),
        None,
        "{note}"
    );
}
