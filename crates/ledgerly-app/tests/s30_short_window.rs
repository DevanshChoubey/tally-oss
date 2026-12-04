//! Round s30, UX review F-18: "Below 640px tall, make the totals footer a single 32px line."
//!
//! Provenance: `derived` from that sentence. The sample company's balance sheet has notes, so its
//! footer is taller than one line at 1280 x 800.

#![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Pos2, RawInput, Rect, Vec2};
use ledgerly_api::{ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use ledgerly_app::screens::report_view::{ReportSource, ReportViewScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Period};
use ledgerly_model::Scenario;
use time::OffsetDateTime;
use time::macros::date;

#[test]
fn the_balance_sheets_footer_is_one_line_in_a_short_window() {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("s30_short_window.ledgerly");
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let mut app = AppCtx {
        books: Some(api.books().unwrap().value().unwrap().clone()),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut screen = ReportViewScreen::worker(ReportSource::worker(ReportParams {
        kind: ReportKind::BalanceSheet,
        period: Period::new(date!(2026 - 04 - 01), date!(2026 - 11 - 30)).unwrap(),
        as_of: date!(2026 - 11 - 30),
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }))
    .unwrap();
    let ctx = egui::Context::default();
    let mut height = |size: Vec2| {
        let start = Instant::now();
        let mut settled = 0;
        while settled < 3 {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                ..RawInput::default()
            };
            ctx.run_ui(input, |ui| {
                let _stay: ScreenAction = screen.ui(ui, &mut app);
            })
            .drop_without_applying_deltas();
            if !screen.is_loading() && !screen.report().rows.is_empty() {
                settled += 1;
            }
            assert!(start.elapsed() < Duration::from_secs(30), "no report");
            std::thread::sleep(Duration::from_millis(5));
        }
        screen.footer_rect().unwrap().height()
    };
    let tall = height(Vec2::new(1280.0, 800.0));
    let short = height(Vec2::new(800.0, 520.0));
    assert!(short <= 32.0, "{short}");
    assert!(tall > short, "{tall} and {short}");
}
