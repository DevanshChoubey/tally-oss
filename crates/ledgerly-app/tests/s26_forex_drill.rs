//! S26: from the Unadjusted Forex Gain/Loss statement to one ledger's statement and its vouchers.
//!
//! Source, read 2026-11-30:
//! <https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>: the
//! Ledger Forex Gain/Loss Statement is opened for a selected ledger, and a ledger's vouchers show
//! their forex details ("Show Forex details" set to Yes in Ledger Vouchers). Here Enter on a
//! ledger of the statement of all ledgers opens that ledger's statement, and Enter on the ledger
//! in its own statement opens its vouchers with their forex details.
//!
//! Provenance: `derived` from the sample's two vouchers (`ledgerly-sample/src/forex.rs`).
//!
//! Seen failing (2026-11-30): before the drill was placed, Enter on Gulf Agro Imports in either
//! statement opened the plain Ledger Vouchers report (titled "Gulf Agro Imports"), with no forex
//! columns; both tests failed.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use ledgerly_api::{ForexReport, ReportKind};
use ledgerly_app::screens::report_view::{ReportViewScreen, ViewKey};
use ledgerly_app::shell::navigate;
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Outcome};
use time::OffsetDateTime;

fn opened() -> (tempfile::TempDir, ApiWorker, ledgerly_model::Books) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("forex.ledgerly");
    let api =
        ledgerly_sample::forex::create_with_forex(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH))
            .unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books unsupported")
    };
    (dir, ApiWorker::spawn(api).unwrap(), books)
}

fn settle(screen: &mut ReportViewScreen, worker: &ApiWorker) {
    let start = Instant::now();
    loop {
        screen.tick(Some(worker));
        if !screen.is_loading() {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "the report did not arrive"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Draws a drilled screen until it has asked for its report and the answer came; its title.
fn drilled_title(mut screen: Box<dyn Screen>, worker: ApiWorker) -> String {
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    let start = Instant::now();
    loop {
        let o = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _action = screen.ui(ui, &mut app);
        });
        o.drop_without_applying_deltas();
        let title = screen.title(&ledgerly_app::i18n::Tr::default());
        if title != "Report" {
            return title;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn enter_on(screen: &mut ReportViewScreen, label: &str) -> Box<dyn Screen> {
    let index = screen
        .report()
        .rows
        .iter()
        .position(|r| r.label == label && matches!(r.key, Some(ViewKey::Ledger(_))))
        .unwrap_or_else(|| panic!("no ledger row {label}: {:?}", screen.report().rows));
    screen.select(index);
    match screen.drill() {
        ScreenAction::Push(next) => next,
        ScreenAction::Stay | ScreenAction::Replace(_) | ScreenAction::Pop => {
            panic!("the drill opened nothing: {:?}", screen.notice())
        }
    }
}

fn party(books: &ledgerly_model::Books) -> ledgerly_core::LedgerId {
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Gulf Agro Imports")
        .unwrap()
        .id
}

#[test]
fn enter_on_a_ledger_of_the_statement_opens_that_ledgers_forex_statement() {
    let (_dir, worker, books) = opened();
    let mut top =
        navigate::report_screen(ReportKind::Forex(ForexReport::Unadjusted), &books).unwrap();
    settle(&mut top, &worker);
    let next = enter_on(&mut top, "Gulf Agro Imports");
    assert_eq!(
        drilled_title(next, worker),
        "Ledger Forex Gain/Loss Statement: Gulf Agro Imports"
    );
}

#[test]
fn enter_on_the_ledger_of_its_statement_opens_its_vouchers_with_forex_details() {
    let (_dir, worker, books) = opened();
    let kind = ReportKind::Forex(ForexReport::Ledger(party(&books)));
    let mut statement = navigate::report_screen(kind, &books).unwrap();
    settle(&mut statement, &worker);
    let next = enter_on(&mut statement, "Gulf Agro Imports");
    let title = drilled_title(next, worker);
    assert!(
        title.contains("Gulf Agro Imports") && title.ends_with("(forex details)"),
        "{title}"
    );
}
