//! Round s30, UX review F-10: Save opens when the engine would take the voucher, never before.
//!
//! Provenance: `derived` from the finding ("Disable Save ... until the engine reports the voucher
//! as saveable") and the sample company: its books are locked to 31 October 2026
//! (design/mock-v2/index.html `CO.lock`), so the engine refuses a payment dated in October.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::RawInput;
use ledgerly_app::screens::voucher_entry::{DraftRow, LedgerRef, VoucherEntryScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, DrCr, FinancialYear};
use ledgerly_model::BaseVoucherKind;
use time::OffsetDateTime;
use time::macros::date;

fn settle(
    ctx: &egui::Context,
    s: &mut VoucherEntryScreen,
    app: &mut AppCtx,
    done: impl Fn(Option<&str>) -> bool,
) {
    let from = Instant::now();
    while from.elapsed() < Duration::from_secs(30) {
        let out = ctx.run_ui(RawInput::default(), |ui| {
            let _stay: ScreenAction = s.ui(ui, app);
        });
        out.drop_without_applying_deltas();
        if done(s.save_blocked()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("Save stayed {:?}", s.save_blocked());
}

#[test]
fn save_follows_the_engines_answer() {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("s30_save_gate.ledgerly");
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .id;
    let ledger = |name: &str| {
        books
            .masters
            .ledgers
            .values()
            .find(|l| l.name == name)
            .unwrap()
            .id
    };
    let (rent, cash) = (ledger("Rent"), ledger("Electricity"));
    let fy = FinancialYear::april(2026).unwrap();
    let mut s = VoucherEntryScreen::open(&books, type_id, fy, date!(2026 - 11 - 21))
        .unwrap()
        .value()
        .unwrap();
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();

    // Nothing entered: Save is shut and says what is missing.
    settle(&ctx, &mut s, &mut app, |why| {
        why.is_some_and(|w| !w.is_empty())
    });

    let row = |ledger, side, text: &str| DraftRow {
        ledger: Some(LedgerRef::Chosen(ledger)),
        ledger_text: text.to_owned(),
        amount_text: "1000".to_owned(),
        ..DraftRow::empty(side)
    };
    s.draft_mut().rows = vec![
        row(rent, DrCr::Dr, "Rent"),
        row(cash, DrCr::Cr, "Electricity"),
    ];
    settle(&ctx, &mut s, &mut app, |why| why.is_none());

    // In the locked period the draft is whole, and the engine would refuse it.
    "15-10-2026".clone_into(&mut s.draft_mut().date_text);
    settle(&ctx, &mut s, &mut app, |why| {
        why.is_some_and(|w| w.contains("lock"))
    });
}

/// Round s32: an alteration that changes the amount of a voucher with a confirmed bank match
/// keeps Save open, so a mouse user reaches the Retain or Remove question as Ctrl+A does
/// (help.tallysolutions.com/bank-status-during-voucher-entry/, read 2026-12-06: the question is
/// asked on saving). The engine would refuse the voucher with its bank date retained, but Remove
/// is one of the answers and the engine takes that one. Seen failing: Save stayed shut with the
/// engine's "matched to statement line" reason.
#[test]
fn save_stays_open_on_an_altered_matched_voucher_so_the_question_can_be_asked() {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("s32_save_gate_matched.ledgerly");
    let _removed = std::fs::remove_file(&path);
    let mut api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let id = books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some("PY/0316"))
        .unwrap()
        .id;
    let bank = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Saptagiri Commercial Bank A/c")
        .unwrap()
        .id;
    let statement = api.bank_statements(bank).first().unwrap().0;
    let pick = api
        .bank_suggestions(statement, &[])
        .unwrap()
        .value()
        .unwrap()
        .into_iter()
        .find(|c| c.vouchers == vec![id])
        .unwrap();
    assert!(
        api.confirm_bank_match(statement, &pick)
            .unwrap()
            .value()
            .is_some()
    );
    let books = api.books().unwrap().value().unwrap().clone();
    let fy = FinancialYear::april(2026).unwrap();
    let mut s = VoucherEntryScreen::alter(&books, id, fy)
        .unwrap()
        .value()
        .unwrap();
    let masters = books.masters.clone();
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    s.set_amount_text(1, "14900");
    settle(&ctx, &mut s, &mut app, |why| why.is_none());
    s.save(&masters);
    assert!(s.asking_reconciled().is_some());
}
