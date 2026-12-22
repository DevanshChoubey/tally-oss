//! S25: the cheque books screen: the cheque ranges and cheque layouts of the bank accounts, set in
//! the app, and a cheque printed from it.
//!
//! Source, read 2026-11-29: `help.tallysolutions.com/cheque-payments-set-up/` (a cheque range is
//! From Number, To Number and the Name of Cheque Book, set on the bank account; cheque dimensions
//! are set in millimetres) and
//! `help.tallysolutions.com/tally-prime/banking-utilities/cheque-register/` (Available Cheques are
//! the leaves still unused, shown only once a range is set). The words and keys are the mock's
//! `cheque-book.*` states (design/mock-v2/index.html, `SCREENS['cheque-book']`).
//!
//! Provenance: `derived` from the sample company, whose only cheque is 004512 on the Saptagiri
//! account, paid on 20 Nov 2026 by PY/0318 to Kaveri Packaging Pvt Ltd. The range 4501 to 4525 has
//! 25 leaves (4525 - 4501 + 1); with 004512 issued, 24 are available.
//!
//! The tests were written with the screen, before it first compiled. Seen failing (2026-11-29)
//! against one mutation, then restored: `add_range` in `src/screens/cheques.rs` returning `Ok`
//! without calling `Api::add_cheque_range` fails the register test (Available stays unknown) and
//! the overlap test (no refusal).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Key, Modifiers};
use ledgerly_api::{Api, Cell, ChequeLayout, ChequeRange, ReportKind, default_report_params};
use ledgerly_app::screens::cheques::{ChequesScreen, ChequesState, Form, StoredLayout};
use ledgerly_app::shell::navigate::{self, CHEQUES_KEY};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, LedgerId, Outcome};
use time::OffsetDateTime;

const BANK: &str = "Saptagiri Commercial Bank A/c";

/// The CLI test's layout (crates/ledgerly-cli/tests/s25_cli_cheques.rs): an example, not a bank's.
const LAYOUT: &str = "width_mm = 203\nheight_mm = 92\ndate = { x_mm = 160, y_mm = 10, width_mm = 40 }\npayee = { x_mm = 20, y_mm = 25, width_mm = 150 }\namount_words = { x_mm = 20, y_mm = 40, width_mm = 120 }\namount_figures = { x_mm = 160, y_mm = 40, width_mm = 40 }\n";

fn press(key: Key, modifiers: Modifiers) -> egui::RawInput {
    egui::RawInput {
        events: vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..egui::RawInput::default()
    }
}

fn bank_of(api: &Api) -> LedgerId {
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("the sample's books are not readable");
    };
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == BANK)
        .map(|l| l.id)
        .unwrap()
}

/// The sample company after `prepare` ran on the API, and the screen once it has read it.
fn opened_with(
    prepare: impl FnOnce(&mut Api, LedgerId),
) -> (tempfile::TempDir, ChequesScreen, AppCtx, egui::Context) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.ledgerly");
    let mut api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let bank = bank_of(&api);
    prepare(&mut api, bank);
    let worker = ApiWorker::spawn(api).unwrap();
    let mut app = AppCtx {
        books: None,
        api: Some(worker),
        ..AppCtx::default()
    };
    let mut screen = ChequesScreen::new();
    let ctx = egui::Context::default();
    frames_until(&mut screen, &mut app, &ctx, None, "read", settled);
    (dir, screen, app, ctx)
}

fn with_range(api: &mut Api, bank: LedgerId) {
    let range = ChequeRange::new(bank, 4501, 4525, "Book 1").unwrap();
    assert_eq!(api.add_cheque_range(range).unwrap(), Outcome::Value(()));
}

fn with_range_and_layout(api: &mut Api, bank: LedgerId) {
    with_range(api, bank);
    assert_eq!(
        api.set_cheque_layout(bank, Some(LAYOUT)).unwrap(),
        Outcome::Value(())
    );
}

fn settled(s: &ChequesScreen) -> bool {
    !matches!(s.state(), ChequesState::Loading) && !s.is_busy()
}

/// Runs frames, the first with `input`, until `done`.
fn frames_until(
    screen: &mut ChequesScreen,
    app: &mut AppCtx,
    ctx: &egui::Context,
    mut input: Option<egui::RawInput>,
    what: &str,
    done: impl Fn(&ChequesScreen) -> bool,
) {
    let start = Instant::now();
    loop {
        let o = ctx.run_ui(input.take().unwrap_or_default(), |ui| {
            let _action = screen.ui(ui, app);
        });
        o.drop_without_applying_deltas();
        if done(screen) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "timed out: {what}; state {:?}, note {:?}, form {:?}, error {:?}",
            screen.state(),
            screen.note(),
            screen.form(),
            screen.form_error()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn on_worker<R: Send + 'static>(
    app: &AppCtx,
    job: impl FnOnce(&mut Api) -> R + Send + 'static,
) -> R {
    let mut ticket = app.api.as_ref().unwrap().run(job);
    let start = Instant::now();
    loop {
        if let Poll::Ready(v) = ticket.poll() {
            return v;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "no answer");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The Saptagiri row of the Cheque Register for the sample's year, as text.
fn register_row(app: &AppCtx) -> Vec<String> {
    on_worker(app, |api: &mut Api| {
        let Outcome::Value(books) = api.books().unwrap() else {
            panic!("no books");
        };
        let params = default_report_params(ReportKind::ChequeRegister, &books).unwrap();
        let Outcome::Value(report) = api.report(&params).unwrap() else {
            panic!("no register");
        };
        let row = report.rows.iter().find(|r| r.label == BANK).unwrap();
        row.cells
            .iter()
            .map(|c| match c {
                Cell::Text(t) => t.clone(),
                other @ (Cell::Amount(_)
                | Cell::Signed(_)
                | Cell::Qty(_)
                | Cell::Date(_)
                | Cell::Empty
                | Cell::Provisional { .. }
                | Cell::Unsupported(_)) => format!("{other:?}"),
            })
            .collect()
    })
}

fn open_form(
    screen: &mut ChequesScreen,
    app: &mut AppCtx,
    ctx: &egui::Context,
    key: Key,
    modifiers: Modifiers,
) {
    frames_until(screen, app, ctx, Some(press(key, modifiers)), "form", |s| {
        s.form().is_some()
    });
}

fn save(screen: &mut ChequesScreen, app: &mut AppCtx, ctx: &egui::Context, what: &str) {
    frames_until(
        screen,
        app,
        ctx,
        Some(press(Key::A, Modifiers::COMMAND)),
        what,
        settled,
    );
}

#[test]
fn the_screen_lists_each_cheque_book_with_the_engines_leaf_count() {
    let (_dir, screen, _app, _ctx) = opened_with(with_range);
    let books = screen.books();
    assert_eq!(books.len(), 1);
    assert_eq!(
        (
            books[0].bank_name.as_str(),
            books[0].name.as_str(),
            books[0].from,
            books[0].to,
            books[0].leaves
        ),
        (BANK, "Book 1", 4501, 4525, 25)
    );
    let banks: Vec<(&str, bool)> = screen
        .banks()
        .iter()
        .map(|b| {
            (
                b.name.as_str(),
                matches!(b.layout, Ok(StoredLayout::Set(_))),
            )
        })
        .collect();
    assert_eq!(
        banks,
        [
            (BANK, false),
            ("Mula Valley Co-op Bank, current A/c", false)
        ]
    );
}

#[test]
fn a_cheque_book_set_in_the_app_makes_the_registers_available_count_work() {
    let (_dir, mut screen, mut app, ctx) = opened_with(|_, _| {});
    assert_eq!(screen.books(), []);
    // With no range the register cannot count the unused leaves.
    let before = register_row(&app);
    assert!(before[0].contains("no cheque range"), "{before:?}");
    open_form(&mut screen, &mut app, &ctx, Key::C, Modifiers::ALT);
    let Some(Form::Range(form)) = screen.form_mut() else {
        panic!("no range form: {:?}", screen.form());
    };
    // No cheque book is on the cursor, so the bank is not filled in.
    assert_eq!(form.bank, "");
    form.bank = BANK.to_owned();
    form.from = "4501".to_owned();
    form.to = "4525".to_owned();
    form.name = "Book 1".to_owned();
    save(&mut screen, &mut app, &ctx, "saved");
    assert_eq!(screen.form(), None, "{:?}", screen.form_error());
    assert_eq!(
        screen.note(),
        Some("Saved the cheque book 4501 to 4525 on Saptagiri Commercial Bank A/c.")
    );
    assert_eq!(screen.books().len(), 1);
    assert_eq!(register_row(&app), ["24", "1", "0", "0", "0"]);
}

#[test]
fn a_range_sharing_leaves_is_refused_with_the_engines_reason_and_the_form_stays_open() {
    let (_dir, mut screen, mut app, ctx) = opened_with(with_range);
    open_form(&mut screen, &mut app, &ctx, Key::C, Modifiers::ALT);
    let Some(Form::Range(form)) = screen.form_mut() else {
        panic!("no range form");
    };
    // The cheque book on the cursor gives the bank.
    assert_eq!(form.bank, BANK);
    form.from = "4520".to_owned();
    form.to = "4530".to_owned();
    save(&mut screen, &mut app, &ctx, "refused");
    assert!(screen.form().is_some());
    assert_eq!(
        screen.form_error(),
        Some(
            "Not saved: 4520 to 4530 shares leaves with the range 4501 to 4525 already set for Saptagiri Commercial Bank A/c."
        )
    );
    assert_eq!(screen.books().len(), 1);
}

#[test]
fn leaf_numbers_that_are_not_whole_numbers_save_nothing() {
    let (_dir, mut screen, mut app, ctx) = opened_with(|_, _| {});
    open_form(&mut screen, &mut app, &ctx, Key::C, Modifiers::ALT);
    let Some(Form::Range(form)) = screen.form_mut() else {
        panic!("no range form");
    };
    form.bank = BANK.to_owned();
    form.from = "45O1".to_owned();
    form.to = "4525".to_owned();
    save(&mut screen, &mut app, &ctx, "refused");
    assert_eq!(
        screen.form_error(),
        Some("Not saved: From number and To number are whole numbers.")
    );
    assert_eq!(screen.books(), []);
}

#[test]
fn alt_d_removes_the_cheque_book_on_the_cursor() {
    let (_dir, mut screen, mut app, ctx) = opened_with(with_range);
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::D, Modifiers::ALT)),
        "removed",
        |s| s.note().is_some() && settled(s),
    );
    assert_eq!(
        screen.note(),
        Some("Removed the cheque book 4501 to 4525 of Saptagiri Commercial Bank A/c.")
    );
    assert_eq!(screen.books(), []);
    let left = on_worker(&app, |api: &mut Api| api.cheque_ranges().unwrap());
    assert_eq!(left, []);
}

#[test]
fn ctrl_enter_opens_the_stored_layout_and_ctrl_a_stores_the_change() {
    let (_dir, mut screen, mut app, ctx) = opened_with(with_range_and_layout);
    open_form(&mut screen, &mut app, &ctx, Key::Enter, Modifiers::COMMAND);
    let Some(Form::Layout(form)) = screen.form_mut() else {
        panic!("no layout form");
    };
    assert_eq!(form.bank, BANK);
    assert_eq!((form.width.as_str(), form.height.as_str()), ("203", "92"));
    assert_eq!(form.spots[2], ["20", "40", "120"]);
    form.spots[2][2] = "130".to_owned();
    save(&mut screen, &mut app, &ctx, "saved");
    assert_eq!(screen.form(), None, "{:?}", screen.form_error());
    assert_eq!(
        screen.note(),
        Some("Saved the cheque layout of Saptagiri Commercial Bank A/c.")
    );
    let stored = on_worker(&app, |api: &mut Api| {
        let bank = bank_of(api);
        api.cheque_layout(bank).unwrap().unwrap()
    });
    let want = LAYOUT.replace(
        "x_mm = 20, y_mm = 40, width_mm = 120",
        "x_mm = 20, y_mm = 40, width_mm = 130",
    );
    assert_eq!(
        ChequeLayout::from_toml(&stored).unwrap(),
        ChequeLayout::from_toml(&want).unwrap()
    );
}

#[test]
fn with_no_layout_stored_the_layout_form_is_empty_and_does_not_clear_one_stored_since() {
    let (_dir, mut screen, mut app, ctx) = opened_with(with_range);
    open_form(&mut screen, &mut app, &ctx, Key::Enter, Modifiers::COMMAND);
    let Some(Form::Layout(form)) = screen.form_mut() else {
        panic!("no layout form");
    };
    // Nothing has a default.
    assert_eq!(form.width, "");
    assert!(form.spots.iter().flatten().all(String::is_empty));
    // A partly filled layout is refused before any call.
    form.width = "203".to_owned();
    save(&mut screen, &mut app, &ctx, "refused");
    assert_eq!(
        screen.form_error(),
        Some(
            "Not saved: each size and position is a whole number of millimetres; leave every field empty to clear the layout."
        )
    );
    // A position off the cheque is refused by the engine.
    let Some(Form::Layout(form)) = screen.form_mut() else {
        panic!("no layout form");
    };
    form.height = "92".to_owned();
    for (spot, values) in form.spots.iter_mut().zip([
        ["190", "10", "40"],
        ["20", "25", "150"],
        ["20", "40", "120"],
        ["160", "40", "40"],
    ]) {
        *spot = values.map(str::to_owned);
    }
    save(&mut screen, &mut app, &ctx, "refused by the engine");
    assert_eq!(
        screen.form_error(),
        Some(
            "Not saved: template is not valid: date must lie on the cheque: x_mm + width_mm at most 203 and y_mm from 1 to 92, width_mm more than zero."
        )
    );
    // A layout stored by someone else since the form opened is not cleared by it.
    on_worker(&app, |api: &mut Api| {
        let bank = bank_of(api);
        assert_eq!(
            api.set_cheque_layout(bank, Some(LAYOUT)).unwrap(),
            Outcome::Value(())
        );
    });
    let Some(Form::Layout(form)) = screen.form_mut() else {
        panic!("no layout form");
    };
    form.width.clear();
    form.height.clear();
    form.spots = Default::default();
    save(&mut screen, &mut app, &ctx, "refused: changed since");
    // provenance: derived: `cheques.not_saved` around `record.changed.this`, with one full stop.
    assert_eq!(
        screen.form_error(),
        Some(
            "Not saved: Cheque layout was changed after it was opened here. Nothing was saved. Open it again to see it as it is now."
        )
    );
    let stored = on_worker(&app, |api: &mut Api| {
        let bank = bank_of(api);
        api.cheque_layout(bank).unwrap()
    });
    assert_eq!(stored.as_deref(), Some(LAYOUT));
}

#[test]
fn a_stored_layout_is_cleared_by_leaving_every_field_empty() {
    let (_dir, mut screen, mut app, ctx) = opened_with(with_range_and_layout);
    open_form(&mut screen, &mut app, &ctx, Key::Enter, Modifiers::COMMAND);
    let Some(Form::Layout(form)) = screen.form_mut() else {
        panic!("no layout form");
    };
    assert_eq!(form.width, "203");
    form.width.clear();
    form.height.clear();
    form.spots = Default::default();
    save(&mut screen, &mut app, &ctx, "cleared");
    assert_eq!(
        screen.note(),
        Some("Cleared the cheque layout of Saptagiri Commercial Bank A/c.")
    );
    let stored = on_worker(&app, |api: &mut Api| {
        let bank = bank_of(api);
        api.cheque_layout(bank).unwrap()
    });
    assert_eq!(stored, None);
}

#[test]
fn ctrl_p_prints_the_cheque_of_a_payment_where_the_save_dialog_says() {
    let (dir, mut screen, mut app, ctx) = opened_with(with_range_and_layout);
    let out = dir.path().join("cheque.pdf");
    let chosen = out.clone();
    let asked = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let seen = std::rc::Rc::clone(&asked);
    screen.set_picker(Box::new(move |suggested: &str| -> Option<PathBuf> {
        suggested.clone_into(&mut seen.borrow_mut());
        Some(chosen.clone())
    }));
    open_form(&mut screen, &mut app, &ctx, Key::P, Modifiers::COMMAND);
    let Some(Form::Print(form)) = screen.form_mut() else {
        panic!("no print form");
    };
    form.voucher = "PY/0318".to_owned();
    save(&mut screen, &mut app, &ctx, "printed");
    assert_eq!(screen.form(), None, "{:?}", screen.form_error());
    assert_eq!(asked.borrow().as_str(), "cheque-PY-0318.pdf");
    let note = screen.note().unwrap();
    assert!(
        note.starts_with("Printed the cheque of PY/0318 to "),
        "{note}"
    );
    let text = String::from_utf8_lossy(&std::fs::read(&out).unwrap()).into_owned();
    assert!(text.starts_with("%PDF"));
    for want in ["(20-11-2026)", "(Kaveri Packaging Pvt Ltd)", "(50,000.00)"] {
        assert!(text.contains(want), "{want} not in the PDF");
    }
}

#[test]
fn a_cheque_with_no_layout_or_no_such_voucher_is_not_printed_and_the_form_says_why() {
    let (dir, mut screen, mut app, ctx) = opened_with(with_range);
    let out = dir.path().join("cheque.pdf");
    let chosen = out.clone();
    screen.set_picker(Box::new(move |_: &str| Some(chosen.clone())));
    open_form(&mut screen, &mut app, &ctx, Key::P, Modifiers::COMMAND);
    let Some(Form::Print(form)) = screen.form_mut() else {
        panic!("no print form");
    };
    form.voucher = "PY/0318".to_owned();
    save(&mut screen, &mut app, &ctx, "refused");
    assert_eq!(
        screen.form_error(),
        Some("Not printed: no cheque layout is set for Saptagiri Commercial Bank A/c.")
    );
    let Some(Form::Print(form)) = screen.form_mut() else {
        panic!("no print form");
    };
    form.voucher = "PY/9999".to_owned();
    save(&mut screen, &mut app, &ctx, "refused");
    assert_eq!(
        screen.form_error(),
        Some("Not printed: there is no voucher numbered PY/9999.")
    );
    assert!(!out.exists());
}

#[test]
fn esc_closes_a_form_and_the_palette_opens_the_screen() {
    let (_dir, mut screen, mut app, ctx) = opened_with(with_range);
    open_form(&mut screen, &mut app, &ctx, Key::P, Modifiers::COMMAND);
    assert_eq!(
        screen.key_bar_name(&ledgerly_app::i18n::Tr::default()),
        "Print cheque"
    );
    frames_until(
        &mut screen,
        &mut app,
        &ctx,
        Some(press(Key::Escape, Modifiers::NONE)),
        "closed",
        |s| s.form().is_none(),
    );
    assert_eq!(
        screen.key_bar_name(&ledgerly_app::i18n::Tr::default()),
        "Cheque books"
    );

    let books = on_worker(&app, |api: &mut Api| match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    });
    let entries = navigate::screen_entries(Some(&books));
    assert!(entries.iter().any(|e| e.title == "Cheque books"));
    let app = AppCtx {
        books: Some(books),
        ..AppCtx::default()
    };
    let opened = navigate::screen_for_key(CHEQUES_KEY, &app)
        .unwrap()
        .unwrap();
    assert_eq!(
        opened.title(&ledgerly_app::i18n::Tr::default()),
        "Cheque books"
    );
}
