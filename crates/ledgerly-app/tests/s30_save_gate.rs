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
