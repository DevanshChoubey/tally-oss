//! Round s32: from a report, Enter on a voucher opens it for alteration and Ctrl+Enter opens it
//! for display.
//!
//! Provenance (`derived`): the product opens a voucher from the Day Book with Enter ("Press Enter
//! to open the transaction", <https://help.tallysolutions.com/day-book-tally/>, read 2026-12-06)
//! in alteration mode (<https://help.tallysolutions.com/edit-log-for-masters-transactions/>, read
//! 2026-12-06), and Ctrl+Enter opens a voucher for display
//! (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-11-21). JV/0032
//! of the sample (assets/godavari.toml) is the November depreciation journal.
//!
//! Seen failing: with the report's Enter made to open the voucher for display (a mutation of
//! `drill_worker`), the Enter test got a view that stayed a view; with it made to open every
//! voucher for alteration, the Ctrl+Enter test got the entry screen.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use ledgerly_app::screens::report_view::{ReportSource, ReportViewScreen, ViewKey};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Period};
use ledgerly_model::Scenario;
use time::OffsetDateTime;
use time::macros::date;

fn press(key: Key, modifiers: Modifiers) -> Vec<Event> {
    vec![Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }]
}

/// The screen a key on JV/0032's Day Book row opens, after one frame of its own.
fn opened_by(name: &str, modifiers: Modifiers) -> ScreenAction {
    opened_from(name, modifiers, "JV/0032", None).1
}

/// The title of the screen a key on `number`'s row pushes, after one frame of its own, and what
/// that screen does on that frame: from the Day Book, or from the drill of the ledger named `ledger` (which has its
/// side card).
fn opened_from(
    name: &str,
    modifiers: Modifiers,
    number: &str,
    ledger: Option<&str>,
) -> (String, ScreenAction) {
    let path =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("s32_report_{name}.ledgerly"));
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let id = books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some(number))
        .unwrap()
        .id;
    let kind = match ledger {
        None => ReportKind::DayBook,
        Some(ledger) => ReportKind::LedgerVouchers(
            books
                .masters
                .ledgers
                .values()
                .find(|l| l.name == ledger)
                .unwrap()
                .id,
        ),
    };
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut screen = ReportViewScreen::worker(ReportSource::worker(ReportParams {
        kind,
        period: Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap(),
        as_of: date!(2026 - 11 - 30),
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }))
    .unwrap();
    let ctx = egui::Context::default();
    let mut frame = |screen: &mut dyn Screen, events: Vec<Event>| {
        let input = RawInput {
            events,
            ..RawInput::default()
        };
        let mut action = ScreenAction::Stay;
        ctx.run_ui(input, |ui| action = screen.ui(ui, &mut app))
            .drop_without_applying_deltas();
        action
    };
    let start = Instant::now();
    while screen.is_loading() || screen.report().rows.is_empty() {
        let _stay = frame(&mut screen, Vec::new());
        assert!(start.elapsed() < Duration::from_secs(30), "no report");
        std::thread::sleep(Duration::from_millis(5));
    }
    let row = screen
        .report()
        .rows
        .iter()
        .position(|r| r.key == Some(ViewKey::Voucher(id)))
        .unwrap();
    screen.select(row);
    let mut pushed = match frame(&mut screen, press(Key::Enter, modifiers)) {
        ScreenAction::Push(view) => view,
        ScreenAction::Stay | ScreenAction::Replace(_) | ScreenAction::Pop => {
            panic!("the key opens the voucher")
        }
    };
    let action = frame(pushed.as_mut(), Vec::new());
    (pushed.title(&ledgerly_app::i18n::Tr::default()), action)
}

#[test]
fn enter_on_a_day_book_voucher_opens_it_for_alteration() {
    match opened_by("enter", Modifiers::NONE) {
        ScreenAction::Replace(screen) => assert_eq!(
            screen.title(&ledgerly_app::i18n::Tr::default()),
            "Journal alteration JV/0032"
        ),
        ScreenAction::Stay | ScreenAction::Push(_) | ScreenAction::Pop => {
            panic!("Enter hands the voucher to the entry screen's alteration")
        }
    }
}

#[test]
fn ctrl_enter_on_a_day_book_voucher_opens_it_for_display() {
    assert!(matches!(
        opened_by("ctrl_enter", Modifiers::COMMAND),
        ScreenAction::Stay
    ));
}

/// Round s42. The ledger drill has a side card whose Alter ledger takes Ctrl+Enter ("To alter a
/// master ... from drill-down of a report"), but on a voucher row the shortcuts page's own row for
/// vouchers applies: Ctrl+Enter is "To drill-down and open a voucher for display"
/// (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-12-07, section
/// Reports). SI/0412 is the sample's sale to Shree Ganesh Traders (assets/godavari.toml); the mock
/// state `balance-sheet.voucher` is that voucher read-only, reached from the ledger.
#[test]
fn ctrl_enter_on_a_voucher_in_a_ledger_drill_opens_it_for_display() {
    let (title, action) = opened_from(
        "ledger_ctrl_enter",
        Modifiers::COMMAND,
        "SI/0412",
        Some("Shree Ganesh Traders"),
    );
    assert_eq!(title, "SI/0412");
    assert!(matches!(action, ScreenAction::Stay));
}

/// Round s42: Enter on the same row still opens SI/0412 for alteration on the invoice screen
/// (mock `sales-invoice.alter`).
#[test]
fn enter_on_a_voucher_in_a_ledger_drill_opens_it_for_alteration() {
    match opened_from(
        "ledger_enter",
        Modifiers::NONE,
        "SI/0412",
        Some("Shree Ganesh Traders"),
    )
    .1
    {
        ScreenAction::Replace(screen) => assert_eq!(
            screen.title(&ledgerly_app::i18n::Tr::default()),
            "Sales alteration SI/0412"
        ),
        ScreenAction::Stay | ScreenAction::Push(_) | ScreenAction::Pop => {
            panic!("Enter hands the voucher to the invoice screen's alteration")
        }
    }
}
