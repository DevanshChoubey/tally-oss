//! Round s35: "Print voucher after saving", the voucher-type option that opens the voucher printing
//! screen once a voucher of the type is saved (help.tallysolutions.com/voucher-types-tally/, read
//! 2026-12-06: the option opens the Voucher Printing screen "once it is saved").
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::Duration;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::Api;
use ledgerly_app::i18n::Tr;
use ledgerly_app::screens::voucher_entry::{DraftRow, LedgerRef, VoucherEntryScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, DrCr, FinancialYear};
use ledgerly_model::BaseVoucherKind;
use time::OffsetDateTime;
use time::macros::date;

fn sample(name: &str) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

fn key(key: Key, modifiers: Modifiers) -> RawInput {
    RawInput {
        events: vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..RawInput::default()
    }
}

fn frame(ctx: &egui::Context, s: &mut VoucherEntryScreen, app: &mut AppCtx, input: RawInput) {
    let out = ctx.run_ui(input, |ui| {
        let _stay: ScreenAction = s.ui(ui, app);
    });
    out.drop_without_applying_deltas();
}

fn until(
    ctx: &egui::Context,
    s: &mut VoucherEntryScreen,
    app: &mut AppCtx,
    done: impl Fn(&VoucherEntryScreen) -> bool,
) {
    for _ in 0..2000 {
        frame(ctx, s, app, RawInput::default());
        if done(s) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the screen did not settle within the bound");
}

/// A journal screen on the sample company, with the worker, and the two ledgers it will use.
fn journal(
    name: &str,
    print_after_save: bool,
) -> (
    VoucherEntryScreen,
    AppCtx,
    ledgerly_core::LedgerId,
    ledgerly_core::LedgerId,
) {
    let mut api = sample(name);
    let mut vt = api
        .books()
        .unwrap()
        .value()
        .unwrap()
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .clone();
    vt.print_after_save = print_after_save;
    let _altered = api
        .execute(ledgerly_api::Command::AlterVoucherType(vt))
        .unwrap()
        .value()
        .unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .id;
    let by_name = |n: &str| {
        books
            .masters
            .ledgers
            .values()
            .find(|l| l.name == n)
            .unwrap()
            .id
    };
    let (dep, plant) = (by_name("Depreciation"), by_name("Plant and machinery"));
    let fy = FinancialYear::april(2026).unwrap();
    let mut screen = VoucherEntryScreen::open(&books, type_id, fy, date!(2026 - 11 - 20))
        .unwrap()
        .value()
        .unwrap();
    "20-11-2026".clone_into(&mut screen.draft_mut().date_text);
    let app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (screen, app, dep, plant)
}

fn fill(
    screen: &mut VoucherEntryScreen,
    dep: ledgerly_core::LedgerId,
    plant: ledgerly_core::LedgerId,
) {
    let row = |ledger, side, text: &str| DraftRow {
        ledger: Some(LedgerRef::Chosen(ledger)),
        ledger_text: text.to_owned(),
        side,
        amount_text: "100".to_owned(),
        bills: Vec::new(),
        bills_done: false,
        cost: Vec::new(),
        cost_done: false,
        refs: Vec::new(),
        bank: ledgerly_app::screens::voucher_entry::BankText::default(),
        details_of: None,
    };
    screen.draft_mut().rows = vec![
        row(dep, DrCr::Dr, "Depreciation"),
        row(plant, DrCr::Cr, "Plant and machinery"),
    ];
}

#[test]
fn a_type_set_to_print_after_saving_opens_the_preview_on_save() {
    // derived: the page above: once saved, the printing screen opens for that voucher, with no
    // Ctrl+P. Its head is the one Ctrl+P gives (s18): "Journal <number>", "Saved · 20 Nov 2026".
    let (mut s, mut app, dep, plant) = journal("s35_print_after_save_on.ledgerly", true);
    fill(&mut s, dep, plant);
    let ctx = egui::Context::default();
    frame(&ctx, &mut s, &mut app, RawInput::default());
    frame(&ctx, &mut s, &mut app, key(Key::A, Modifiers::COMMAND));
    until(&ctx, &mut s, &mut app, |s| s.print_preview().is_some());
    let head = s.page_title(&Tr::default());
    assert!(head.starts_with("Journal JV/"), "head is {head}");
    assert_eq!(
        s.subtitle(&Tr::default()).as_deref(),
        Some("Saved \u{b7} 20 Nov 2026")
    );
    frame(&ctx, &mut s, &mut app, key(Key::Escape, Modifiers::NONE));
    assert!(s.print_preview().is_none());
    assert_eq!(s.title(&Tr::default()), "Journal");
}

#[test]
fn a_type_without_the_option_stays_on_the_entry_screen_after_save() {
    // derived: the option is off unless enabled; then a save only starts the next voucher (s18).
    let (mut s, mut app, dep, plant) = journal("s35_print_after_save_off.ledgerly", false);
    fill(&mut s, dep, plant);
    let ctx = egui::Context::default();
    frame(&ctx, &mut s, &mut app, RawInput::default());
    frame(&ctx, &mut s, &mut app, key(Key::A, Modifiers::COMMAND));
    until(&ctx, &mut s, &mut app, |s| {
        s.info_text() == Some("Saved. Next voucher.")
    });
    for _ in 0..20 {
        frame(&ctx, &mut s, &mut app, RawInput::default());
    }
    assert!(s.print_preview().is_none());
}
