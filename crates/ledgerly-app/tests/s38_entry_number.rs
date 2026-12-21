//! Round s38: the Voucher no. box of the accounting voucher screen.
//!
//! Source: help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-07. Manual:
//! "manually enter the voucher number in each voucher". Automatic (Manual Override): the number is
//! automated and can be overridden; after 10, typing 21 makes "The next voucher number that
//! appears prefilled ... 22". Multi-user Auto: the number "appears as 1<Auto>" until saved.
//! Mock states `journal.manual-override` and `journal.multi-user`. Where the cursor starts is our
//! own choice (derived): on the box when a number must be typed (Manual), otherwise on the first
//! line, with the box one Shift+Enter back.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::Duration;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Api, Books, Command};
use ledgerly_app::screens::voucher_entry::{DraftRow, Field, LedgerRef, VoucherEntryScreen};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, DrCr, FinancialYear, VoucherTypeId};
use ledgerly_model::{BaseVoucherKind, NumberingMethod, Renumbering, RestartPeriod, VoucherType};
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

/// The sample company with a journal type "Adjustment Journal" numbered by `method`, bare
/// counters from 10; the screen open on it, and the context holding the worker.
fn open(name: &str, method: NumberingMethod) -> (VoucherEntryScreen, AppCtx, VoucherTypeId) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let mut api: Api =
        ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let journal = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .clone();
    let mut new = VoucherType {
        id: VoucherTypeId(0),
        name: "Adjustment Journal".to_owned(),
        tally: None,
        renumber: Renumbering::Retain,
        ..journal
    };
    new.numbering.method = method;
    new.numbering.prefix.clear();
    new.numbering.suffix.clear();
    new.numbering.width = 0;
    new.numbering.start = 10;
    new.numbering.restart = RestartPeriod::Never;
    let _created = api
        .execute(Command::CreateVoucherType(new))
        .unwrap()
        .value()
        .unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.name == "Adjustment Journal")
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    let s = VoucherEntryScreen::open(&books, type_id, fy, date!(2026 - 11 - 21))
        .unwrap()
        .value()
        .unwrap();
    let app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (s, app, type_id)
}

/// Fills two balancing lines on the sample's first two ledgers of the journal's own choosing.
fn fill(s: &mut VoucherEntryScreen, books: &Books) {
    let mut ledgers = books.masters.ledgers.values().filter(|l| l.bank.is_none());
    let (a, b) = (ledgers.next().unwrap(), ledgers.next().unwrap());
    "21-11-2026".clone_into(&mut s.draft_mut().date_text);
    let row = |ledger: &ledgerly_model::Ledger, side| DraftRow {
        ledger: Some(LedgerRef::Chosen(ledger.id)),
        ledger_text: ledger.name.clone(),
        side,
        amount_text: "100".to_owned(),
        bills: Vec::new(),
        bills_done: true,
        cost: Vec::new(),
        cost_done: true,
        refs: Vec::new(),
        bank: ledgerly_app::screens::voucher_entry::BankText::default(),
        details_of: None,
    };
    s.draft_mut().rows = vec![row(a, DrCr::Dr), row(b, DrCr::Cr)];
}

/// Frames until `done` holds, then asserts it.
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
    panic!("the screen never got there: {:?}", s.info_text());
}

fn save(ctx: &egui::Context, s: &mut VoucherEntryScreen, app: &mut AppCtx) {
    frame(
        ctx,
        s,
        app,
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
    until(ctx, s, app, |s| {
        s.info_text() == Some("Saved. Next voucher.")
    });
}

fn numbers(app: &AppCtx, id: VoucherTypeId) -> Vec<String> {
    books_of(app.api.as_ref().unwrap())
        .vouchers
        .values()
        .filter(|v| v.type_id == id)
        .map(|v| v.number.as_deref().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn manual_override_prefills_the_box_and_saves_a_typed_number() {
    // derived (use-voucher-numbering-methods): 10 prefilled; typing 21 saves 21; the next
    // prefilled number is 22; an untouched prefill saves the allocated number.
    let (mut s, mut app, id) = open(
        "s38_entry_override.ledgerly",
        NumberingMethod::AutomaticManualOverride,
    );
    let ctx = egui::Context::default();
    assert_eq!(s.focus(), Field::Ledger(0));
    until(&ctx, &mut s, &mut app, |s| s.draft().number_text == "10");
    let books = app.books.clone().unwrap();
    fill(&mut s, &books);
    save(&ctx, &mut s, &mut app);
    until(&ctx, &mut s, &mut app, |s| s.draft().number_text == "11");
    fill(&mut s, &books);
    "21".clone_into(&mut s.draft_mut().number_text);
    save(&ctx, &mut s, &mut app);
    until(&ctx, &mut s, &mut app, |s| s.draft().number_text == "22");
    assert_eq!(numbers(&app, id), ["10", "21"]);
    // Shift+Enter from the first line reaches the box.
    s.step_back();
    assert_eq!(s.focus(), Field::Number);
}

#[test]
fn manual_starts_on_the_box_and_saves_the_typed_number() {
    // derived (use-voucher-numbering-methods): Manual has the number typed on each voucher.
    let (mut s, mut app, id) = open("s38_entry_manual.ledgerly", NumberingMethod::Manual);
    let ctx = egui::Context::default();
    assert_eq!(s.focus(), Field::Number);
    assert_eq!(s.draft().number_text, "");
    let books = app.books.clone().unwrap();
    fill(&mut s, &books);
    "M-7".clone_into(&mut s.draft_mut().number_text);
    save(&ctx, &mut s, &mut app);
    assert_eq!(numbers(&app, id), ["M-7"]);
    assert_eq!(s.draft().number_text, "");
}

#[test]
fn multi_user_auto_heads_the_voucher_with_its_auto_number() {
    // derived (use-voucher-numbering-methods): "appears as 1<Auto>"; here the type starts at 10.
    let (mut s, mut app, _id) = open("s38_entry_multi.ledgerly", NumberingMethod::MultiUserAuto);
    let ctx = egui::Context::default();
    until(&ctx, &mut s, &mut app, |s| s.number_heading().is_some());
    assert_eq!(s.number_heading().as_deref(), Some("10<Auto>"));
    assert_eq!(s.focus(), Field::Ledger(0));
}

#[test]
fn the_override_box_says_what_was_prefilled_and_what_comes_next() {
    // derived (round s39): mock `journal.manual-override`'s line under the box, "Prefilled
    // JV/0033. A typed number is kept if no other Journal has it; the next one is prefilled after
    // the highest used.", here with this type's 10; use-voucher-numbering-methods: a typed
    // number is kept and the next is prefilled after it. Manual has no prefill, so no line.
    let (mut s, mut app, _id) = open(
        "s39_entry_hint.ledgerly",
        NumberingMethod::AutomaticManualOverride,
    );
    let ctx = egui::Context::default();
    until(&ctx, &mut s, &mut app, |s| s.draft().number_text == "10");
    let hint = s.number_hint().unwrap();
    assert!(
        hint.starts_with("Prefilled 10. A typed number is kept if no other "),
        "{hint}"
    );
    assert!(
        hint.ends_with(" has it; the next one is prefilled after the highest used."),
        "{hint}"
    );
    let (manual, _app, _id) = open("s39_entry_hint_manual.ledgerly", NumberingMethod::Manual);
    assert_eq!(manual.number_hint(), None);
}
