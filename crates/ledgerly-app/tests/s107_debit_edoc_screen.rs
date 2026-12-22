//! Round s107: the e-Invoice card of a debit note raised on a customer, driven by its keys.
//!
//! provenance: derived. A debit note is an e-invoice document of type `DBN` (NIC schema 1.1,
//! <https://einv-apisandbox.nic.in/version1.03/generate-irn.html>, read 2026-12-21), so its
//! voucher view records the IRP's answer on Alt+N as a credit note's does. The note `DN/0001` of
//! 10 November 2026 raises the Repair service (SAC 9987, 18 per cent) of the sale `INV/0001` by
//! Rs 1,000.00: CGST 90.00 and SGST 90.00 intra-State, so the note is worth Rs 1,180.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::time::{Duration, Instant};

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::report_view::{EDocCardState, VoucherViewScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Decimal, Hsn, Outcome, Paise, Qty, Rate, StockItemId, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, GodownAllocation, InventoryLine, StockItem, Voucher, VoucherMode,
};
use s23_fixture::{
    COMPANY, IRN, KA_BUYER, KA_BUYER_GSTIN, MAIN, SALES, UNIT, b64url, company_file, gstin_of,
    invoice, note_of, ok, save_note,
};
use time::macros::date;

const SERVICE: StockItemId = StockItemId(2);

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
    egui::RawInput {
        events: vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::ALT,
        }],
        ..egui::RawInput::default()
    }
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
        let out = ctx.run_ui(input.take().unwrap_or_default(), |ui| {
            let _stay = view.ui(ui, app);
        });
        out.drop_without_applying_deltas();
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

/// The signed QR code of the note: DBN, `DN/0001`, 10 November 2026, Rs 1,180.00.
fn note_qr() -> String {
    let data = format!(
        "{{\"SellerGstin\":\"{}\",\"BuyerGstin\":\"{}\",\"DocNo\":\"DN/0001\",\"DocTyp\":\"DBN\",\
         \"DocDt\":\"10/11/2026\",\"TotInvVal\":1180,\"ItemCnt\":1,\"MainHsnCode\":\"9987\",\
         \"Irn\":\"{IRN}\"}}",
        gstin_of(COMPANY).as_str(),
        gstin_of(KA_BUYER_GSTIN).as_str(),
    );
    let payload = serde_json::json!({ "data": data, "iss": "NIC" }).to_string();
    format!(
        "{}.{}.c2lnbmF0dXJl",
        b64url(br#"{"alg":"RS256","typ":"JWT"}"#),
        b64url(payload.as_bytes())
    )
}

/// The saved debit note in a company the worker holds.
fn opened() -> (tempfile::TempDir, AppCtx, VoucherId) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::CreateStockItem(StockItem {
        id: SERVICE,
        name: "Repair".to_owned(),
        hsn: Some(Hsn::parse("9987").unwrap()),
        ..s23_fixture::widget()
    })));
    save_note(
        &mut api,
        "INV/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    );
    let base = invoice(
        BaseVoucherKind::DebitNote,
        VoucherMode::ItemInvoice,
        KA_BUYER,
        Some(29),
        Vec::new(),
    );
    let mut note = Voucher {
        id: VoucherId(2),
        date: date!(2026 - 11 - 10),
        reference: Some("INV/0001".into()),
        reference_date: Some(date!(2026 - 10 - 05)),
        inventory_lines: vec![InventoryLine {
            refs: ledgerly_model::LineRefs::default(),
            item: SERVICE,
            qty: Qty(Decimal::ZERO),
            unit: UNIT,
            rate: Rate(Decimal::ZERO),
            discount_percent: None,
            amount: Paise::new(100_000),
            ledger: Some(SALES),
            godowns: vec![GodownAllocation {
                godown: MAIN,
                batch: None,
                qty: Qty(Decimal::ZERO),
                amount: Paise::new(100_000),
            }],
        }]
        .into(),
        ..base
    };
    note.rare.customer_debit_note = true;
    let id = save_note(&mut api, "DN/0001", note);
    let worker = ApiWorker::spawn(api).unwrap();
    let books = books_of(&worker);
    let app = AppCtx {
        books: Some(books),
        api: Some(worker),
        ..AppCtx::default()
    };
    (dir, app, id)
}

// Alt+N on the saved debit note reads the IRP's response file and records its IRN, as it does on
// a credit note.
#[test]
fn alt_n_records_the_irn_of_a_debit_note() {
    let (dir, mut app, id) = opened();
    let file = dir.path().join("irn-response-DN-0001.json");
    std::fs::write(
        &file,
        format!(
            r#"{{"AckNo":112610000002399,"AckDt":"2026-11-10 11:00:00","Irn":"{IRN}","SignedQRCode":"{}","Status":"ACT"}}"#,
            note_qr()
        ),
    )
    .unwrap();
    let mut view = VoucherViewScreen::new(id);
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
        note.starts_with("Recorded the IRN of DN/0001 from "),
        "{note}"
    );
}

// No goods move with a debit note, so its card lists neither Alt+B (Part B) nor Alt+W (the
// portal's e-way bill response), before the IRN is recorded; pressing one says why, asks for no
// file and opens no form.
#[test]
fn the_card_of_a_debit_note_offers_no_e_way_bill() {
    let (_dir, mut app, id) = opened();
    let mut view = VoucherViewScreen::new(id);
    view.set_response_picker(Box::new(|| panic!("no file is asked for")));
    run_until(&mut view, &mut app, None, "status read", |v| {
        v.edoc_view().is_some()
    });
    let keys: Vec<&str> = view
        .edoc_view()
        .unwrap()
        .keys
        .iter()
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(keys, ["Alt+N", "Alt+S"]);
    for key in [egui::Key::B, egui::Key::W] {
        let mut view = VoucherViewScreen::new(id);
        view.set_response_picker(Box::new(|| panic!("no file is asked for")));
        run_until(&mut view, &mut app, None, "status read", |v| {
            v.edoc_view().is_some()
        });
        run_until(&mut view, &mut app, Some(alt(key)), "refused", |v| {
            v.edoc_note().is_some()
        });
        assert_eq!(
            view.edoc_note().unwrap().text(),
            "Not made: debit note DN/0001 moves no goods, so it has no e-way bill."
        );
        assert!(view.edoc_form().is_none());
    }
}
