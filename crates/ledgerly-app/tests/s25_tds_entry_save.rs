//! S25: a journal saved from the entry screen gets its TDS, as the mock's `journal.tds` shows
//! (design/mock-v2/index.html, `tdsJournal`).
//!
//! Provenance: `derived` by hand from the Income-tax Act 2025 s.393(1) Table Sl. 6(i)
//! (incometaxindia.gov.in, read 2026-11-29): the TDS sample's contract bills for the year are
//! 45,000 + 25,000 + 40,000 = 1,10,000, already over Rs 1,00,000 and caught up, so a further bill
//! of 20,000 to the firm (PAN given) suffers 2% = 400.00, credited to "TDS on contracts"; the
//! contractor is credited 20,000 - 400 = 19,600.00. The voucher shape follows the product's TDS
//! page (help.tallysolutions.com/tally/record-tds-on-expenses/, read 2026-11-29).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::Duration;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::Books;
use ledgerly_app::screens::voucher_entry::{DraftRow, LedgerRef, VoucherEntryScreen};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, DrCr, FinancialYear, LedgerId, Paise, SignedAmount};
use ledgerly_model::BaseVoucherKind;
use ledgerly_sample::tds::{CONTRACT_CHARGES, CONTRACTOR, TDS_ON_CONTRACTS};
use time::OffsetDateTime;
use time::macros::date;

fn frame(ctx: &egui::Context, s: &mut VoucherEntryScreen, app: &mut AppCtx, input: RawInput) {
    let out = ctx.run_ui(input, |ui| {
        let _stay: ScreenAction = s.ui(ui, app);
    });
    out.drop_without_applying_deltas();
}

fn books_of(worker: &ApiWorker) -> Books {
    let mut ticket = worker.run(|api| api.books().unwrap().value().unwrap().clone());
    for _ in 0..2000 {
        if let Poll::Ready(b) = ticket.poll() {
            return b;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the worker did not answer")
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one save, from opening the screen to reading the stored voucher"
)]
fn a_journal_on_contract_charges_is_saved_with_its_tds() {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("s25_tds_entry_save.ledgerly");
    let _removed = std::fs::remove_file(&path);
    let api =
        ledgerly_sample::tds::create_tds(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    let mut s = VoucherEntryScreen::open(&books, type_id, fy, date!(2026 - 11 - 21))
        .unwrap()
        .value()
        .unwrap();
    "21-11-2026".clone_into(&mut s.draft_mut().date_text);
    let row = |ledger: LedgerId, side, text: &str| DraftRow {
        ledger: Some(LedgerRef::Chosen(ledger)),
        ledger_text: text.to_owned(),
        side,
        amount_text: "20000".to_owned(),
        bills: Vec::new(),
        bills_done: false,
        cost: Vec::new(),
        cost_done: false,
        refs: Vec::new(),
        bank: ledgerly_app::screens::voucher_entry::BankText::default(),
        details_of: None,
    };
    s.draft_mut().rows = vec![
        row(CONTRACT_CHARGES, DrCr::Dr, "Contract charges"),
        row(CONTRACTOR, DrCr::Cr, "Deccan Civil Contractors"),
    ];
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    frame(&ctx, &mut s, &mut app, RawInput::default());
    frame(
        &ctx,
        &mut s,
        &mut app,
        RawInput {
            events: vec![Event::Key {
                key: Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }],
            ..RawInput::default()
        },
    );
    for _ in 0..2000 {
        frame(&ctx, &mut s, &mut app, RawInput::default());
        if s.info_text() == Some("Saved. Next voucher.") {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(s.info_text(), Some("Saved. Next voucher."));
    let after = books_of(app.api.as_ref().unwrap());
    let saved = after
        .vouchers
        .values()
        .find(|v| v.date == date!(2026 - 11 - 21))
        .unwrap();
    let on = |ledger: LedgerId| {
        saved
            .ledger_lines
            .iter()
            .find(|l| l.ledger == ledger)
            .map(|l| l.amount)
    };
    assert_eq!(
        on(TDS_ON_CONTRACTS),
        Some(SignedAmount::cr(Paise::new(40_000)))
    );
    assert_eq!(
        on(CONTRACTOR),
        Some(SignedAmount::cr(Paise::new(1_960_000)))
    );
}
