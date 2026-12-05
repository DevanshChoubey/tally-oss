//! Round s30, UX review F-24: F4 in the day book lists one voucher type, with its total.
//!
//! Provenance: `derived` from "Day Book > F4 (Voucher Type), and select the Debit Note voucher
//! type. You can also see the Total amount from your debit notes."
//! (<https://help.tallysolutions.com/day-book-tally/>, read 2026-12-05) and the sample company,
//! whose November 2026 holds vouchers of several types.

#![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use ledgerly_app::screens::report_view::{ReportSource, ReportViewScreen, ViewCell};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Period};
use ledgerly_model::Scenario;
use time::OffsetDateTime;
use time::macros::date;

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn wait(screen: &mut ReportViewScreen, frame: &mut dyn FnMut(&mut ReportViewScreen, Vec<Event>)) {
    let start = Instant::now();
    while screen.is_loading() || screen.report().rows.is_empty() {
        frame(screen, Vec::new());
        assert!(start.elapsed() < Duration::from_secs(30), "no report");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn f4_lists_one_voucher_type_and_its_total() {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("s30_day_book_types.ledgerly");
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let mut app = AppCtx {
        books: Some(api.books().unwrap().value().unwrap().clone()),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut screen = ReportViewScreen::worker(ReportSource::worker(ReportParams {
        kind: ReportKind::DayBook,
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
    let mut frame = |screen: &mut ReportViewScreen, events: Vec<Event>| {
        let input = RawInput {
            events,
            ..RawInput::default()
        };
        ctx.run_ui(input, |ui| {
            let _stay: ScreenAction = screen.ui(ui, &mut app);
        })
        .drop_without_applying_deltas();
    };
    let types = |screen: &ReportViewScreen| {
        let at = |c: &str| c == "Voucher type";
        let column = screen.report().columns.iter().position(|c| at(c)).unwrap();
        let mut seen: Vec<String> = screen
            .report()
            .rows
            .iter()
            .filter_map(|r| match r.cells.get(column) {
                Some(ViewCell::Text(name)) => Some(name.clone()),
                Some(_) | None => None,
            })
            .collect();
        seen.sort();
        seen.dedup();
        seen
    };
    wait(&mut screen, &mut frame);
    assert!(types(&screen).len() > 1, "{:?}", types(&screen));
    assert_eq!(screen.report().totals.get(3), Some(&ViewCell::Empty));

    frame(&mut screen, vec![key(Key::F4)]);
    frame(&mut screen, Vec::new());
    frame(&mut screen, Vec::new());
    frame(&mut screen, vec![Event::Text("Sales".to_owned())]);
    frame(&mut screen, vec![key(Key::Enter)]);
    assert_eq!(screen.voucher_type_shown(), Some("Sales"));
    wait(&mut screen, &mut frame);
    assert_eq!(types(&screen), ["Sales"]);
    assert!(matches!(
        screen.report().totals.get(3),
        Some(ViewCell::Amount(_))
    ));
}
