//! S111: the ageing method (F6), the columnar view (F8) and the extract (Alt+F8) of a register, the
//! Cash/Bank Summary, the scenarios (Alt+S) and the half yearly and yearly columns, on the screens.
//!
//! Sources, read 2026-12-25: help.tallysolutions.com/how-to-work-with-sales-register-in-tallyprime/
//! (F8 and Alt+F8 in the Voucher Register), /manage-receivables-outstanding-tally-2/ (F6),
//! /cash-bank-book-tally/ (a ledger opens its Ledger Monthly Summary) and /scenarios/.
//!
//! Provenance: `derived` from the sample company's vouchers
//! (crates/ledgerly-sample/assets/godavari.toml). Its sales of September 2026 are SI/0372, Shree
//! Ganesh Traders Dr 1,20,000.00 / Sales Cr 1,20,000.00, and SI/0381, a customer Dr 96,250.00 /
//! Sales Cr 96,250.00: together 2,16,250.00 on each side.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{AnalysisKind, ColumnSpec, ReportKind};
use ledgerly_app::palette::PaletteTarget;
use ledgerly_app::screens::report_view::auto_column::AutoColumns;
use ledgerly_app::screens::report_view::{Notice, ReportViewScreen, cell_text};
use ledgerly_app::screens::scenarios::ScenariosScreen;
use ledgerly_app::shell::navigate::{SCENARIOS_KEY, open_target, report_screen, screen_entries};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Period};
use ledgerly_model::BaseVoucherKind;
use time::OffsetDateTime;
use time::macros::date;

/// The sample company, its context and one egui context: the focus of a screen lives in it.
struct Desk {
    app: AppCtx,
    ctx: egui::Context,
}

impl Desk {
    fn new(name: &str) -> Self {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("s111_choices_{name}.ledgerly"));
        let _removed = std::fs::remove_file(&path);
        let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
        let books = api.books().unwrap().value().unwrap().clone();
        Desk {
            app: AppCtx {
                books: Some(books),
                api: Some(ApiWorker::spawn(api).unwrap()),
                ..AppCtx::default()
            },
            ctx: egui::Context::default(),
        }
    }

    fn frame(&mut self, screen: &mut dyn Screen, key: Option<(Key, Modifiers)>) -> ScreenAction {
        let events = key.map(|(key, modifiers)| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        });
        let input = RawInput {
            events: events.into_iter().collect(),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
            )),
            ..RawInput::default()
        };
        let mut action = ScreenAction::Stay;
        let app = &mut self.app;
        let output = self.ctx.run_ui(input, |ui| action = screen.ui(ui, app));
        output.drop_without_applying_deltas();
        action
    }

    /// Frames of `screen` until `done`.
    fn until<S: Screen>(&mut self, screen: &mut S, what: &str, done: impl Fn(&S) -> bool) {
        let start = Instant::now();
        while !done(screen) {
            let _stay = self.frame(screen, None);
            assert!(start.elapsed() < Duration::from_secs(30), "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn settled(&mut self, screen: &mut ReportViewScreen) {
        self.until(screen, "the report never came", |s| !s.is_loading());
        assert!(
            !matches!(screen.notice(), Some(Notice::Error(_))),
            "{:?}",
            screen.notice()
        );
    }

    fn report(&mut self, kind: ReportKind) -> ReportViewScreen {
        let mut screen = report_screen(kind, self.app.books.as_ref().unwrap()).unwrap();
        self.settled(&mut screen);
        screen
    }

    /// The Sales Register's vouchers of September 2026.
    fn september(&mut self) -> ReportViewScreen {
        let mut months = self.report(ReportKind::Register(BaseVoucherKind::Sales));
        // The year starts in April, so September is the sixth month.
        months.select(5);
        let params = months.selected_drill_params().unwrap().unwrap();
        let source = ledgerly_app::screens::report_view::ReportSource::worker(params);
        let mut screen = ReportViewScreen::worker(source).unwrap();
        self.settled(&mut screen);
        screen
    }
}

fn row_texts(screen: &ReportViewScreen, label: &str) -> Vec<String> {
    let rows = &screen.report().rows;
    let row = rows.iter().find(|r| r.label == label);
    let row = row.unwrap_or_else(|| panic!("no row {label}"));
    row.cells.iter().map(cell_text).collect()
}

fn total_texts(screen: &ReportViewScreen) -> Vec<String> {
    screen.report().totals.iter().map(cell_text).collect()
}

#[test]
fn f8_shows_the_ledgers_of_a_register_in_columns() {
    let mut desk = Desk::new("columnar");
    let mut screen = desk.september();
    let _stay = desk.frame(&mut screen, Some((Key::F8, Modifiers::NONE)));
    assert!(screen.columnar_form_mut().is_some(), "F8 opens the form");
    let _stay = desk.frame(&mut screen, Some((Key::A, Modifiers::COMMAND)));
    assert!(screen.columnar_form_mut().is_none());
    desk.settled(&mut screen);
    assert_eq!(
        screen.report().columns,
        [
            "Date",
            "Voucher type",
            "Voucher no.",
            "Amount",
            "Sales",
            "CGST",
            "SGST",
            "IGST",
            "Status"
        ]
    );
    let cells = row_texts(&screen, "Shree Ganesh Traders");
    // SI/0372, within the State: 1,01,694.92 + 9,152.54 + 9,152.54 = 1,20,000.00. SI/0381, outside
    // it: 81,567.80 + 14,682.20 = 96,250.00 (the sample's own working, in godavari.toml).
    assert_eq!(
        cells[3..7],
        [
            "1,20,000.00 Dr",
            "1,01,694.92 Cr",
            "9,152.54 Cr",
            "9,152.54 Cr"
        ]
    );
    let totals = total_texts(&screen);
    assert_eq!(
        totals[3..8],
        [
            "2,16,250.00 Dr",
            "1,83,262.72 Cr",
            "9,152.54 Cr",
            "9,152.54 Cr",
            "14,682.20 Cr"
        ]
    );
}

#[test]
fn alt_f8_shows_the_extract_and_the_vouchers_again() {
    let mut desk = Desk::new("extract");
    let mut screen = desk.september();
    let _stay = desk.frame(&mut screen, Some((Key::F8, Modifiers::ALT)));
    assert!(screen.is_extract());
    desk.settled(&mut screen);
    assert_eq!(screen.report().columns, ["Debit", "Credit"]);
    // Three groups: the customers' debits, and the credits of the sales and of the taxes.
    assert_eq!(screen.report().rows.len(), 3);
    assert_eq!(total_texts(&screen), ["2,16,250.00 Dr", "2,16,250.00 Cr"]);
    let _stay = desk.frame(&mut screen, Some((Key::F8, Modifiers::ALT)));
    assert!(!screen.is_extract());
    desk.settled(&mut screen);
    assert_eq!(screen.report().columns[2], "Voucher no.");
}

#[test]
fn the_months_of_a_register_have_no_columnar_view() {
    let mut desk = Desk::new("months");
    let mut screen = desk.report(ReportKind::Register(BaseVoucherKind::Sales));
    let _stay = desk.frame(&mut screen, Some((Key::F8, Modifiers::NONE)));
    assert!(screen.columnar_form_mut().is_none());
}

#[test]
fn f6_ages_the_bills_from_their_bill_date() {
    let mut desk = Desk::new("ageing");
    let mut screen = desk.report(ReportKind::Outstanding { receivable: true });
    let heading = |s: &ReportViewScreen| s.shown_report().columns.last().cloned().unwrap();
    assert_eq!(heading(&screen), "Overdue");
    let bills = screen.shown_report().rows.len();
    let _stay = desk.frame(&mut screen, Some((Key::F6, Modifiers::NONE)));
    assert!(screen.ageing_list_open());
    let _stay = desk.frame(&mut screen, Some((Key::Escape, Modifiers::NONE)));
    screen.set_ageing(true);
    desk.settled(&mut screen);
    assert!(screen.aged_by_bill_date());
    assert_eq!(heading(&screen), "Age");
    // The same bills, every one with an age.
    let shown = &screen.shown_report().rows;
    assert_eq!(shown.len(), bills);
    let aged = shown.iter().filter(|r| r.label != "On account");
    for row in aged {
        let age = cell_text(row.cells.last().unwrap());
        assert!(age != "Not yet due" && age != "No due date", "{age}");
    }
}

#[test]
fn a_ledger_of_the_cash_and_bank_book_opens_its_months() {
    let mut desk = Desk::new("cash");
    let entries = screen_entries(desk.app.books.as_ref());
    let entry = entries
        .iter()
        .find(|e| e.title == "Cash/Bank Book")
        .unwrap();
    assert!(open_target(&entry.target, &desk.app).is_ok());
    let mut screen = desk.report(ReportKind::Analysis(AnalysisKind::CashBankBook));
    let rows = &screen.report().rows;
    // The first group and then its first ledger.
    assert!(rows.len() > 1);
    screen.select(1);
    let params = screen.selected_drill_params().unwrap().unwrap();
    assert!(matches!(params.kind, ReportKind::LedgerVouchers(_)));
    assert_eq!(params.columns, ColumnSpec::Monthly);
}

#[test]
fn a_scenario_is_made_and_a_report_opened_under_it() {
    let mut desk = Desk::new("scenario");
    let target = PaletteTarget::Report(SCENARIOS_KEY.to_owned());
    assert!(open_target(&target, &desk.app).is_ok());
    let mut screen = ScenariosScreen::new();
    desk.until(&mut screen, "the scenarios were not read", |s| !s.is_busy());
    let _stay = desk.frame(&mut screen, Some((Key::C, Modifiers::ALT)));
    let types = &desk.app.books.as_ref().unwrap().masters.voucher_types;
    let memorandum = types
        .values()
        .find(|t| t.base == BaseVoucherKind::Memorandum);
    let memorandum = memorandum.unwrap().id;
    let form = screen.form_mut().unwrap();
    "With memos".clone_into(&mut form.name);
    form.types.push(memorandum);
    let _stay = desk.frame(&mut screen, Some((Key::A, Modifiers::COMMAND)));
    desk.until(&mut screen, "the scenario was not saved", |s| {
        s.scenarios().len() == 1 && !s.is_busy()
    });
    assert!(screen.form_mut().is_none(), "{:?}", screen.form_error());
    let action = desk.frame(&mut screen, Some((Key::T, Modifiers::NONE)));
    let ScreenAction::Push(report) = action else {
        panic!("T opens the trial balance");
    };
    assert_eq!(
        report.title(&ledgerly_app::i18n::Tr::default()),
        "Trial balance"
    );

    // Alt+S on a report lists it, and choosing it names it.
    let mut trial = desk.report(ReportKind::TrialBalance);
    assert_eq!(trial.scenario_name(), None);
    let _stay = desk.frame(&mut trial, Some((Key::S, Modifiers::ALT)));
    desk.until(&mut trial, "the scenarios did not open", |s| {
        s.scenario_list_open()
    });
    trial.set_scenario(screen.scenarios()[0].scenario());
    desk.settled(&mut trial);
    assert_eq!(trial.scenario_name().as_deref(), Some("With memos"));
    let notes = &trial.report().notes;
    assert!(notes.iter().any(|n| n.contains("Memorandum")), "{notes:?}");
}

#[test]
fn auto_column_has_halves_and_years() {
    let period = Period::new(date!(2026 - 04 - 01), date!(2026 - 11 - 20)).unwrap();
    let span = |from, to| Period::new(from, to).unwrap();
    assert_eq!(
        AutoColumns::HalfYearly.spec(period).unwrap(),
        ColumnSpec::Comparative(vec![
            span(date!(2026 - 04 - 01), date!(2026 - 09 - 30)),
            span(date!(2026 - 10 - 01), date!(2026 - 11 - 20)),
        ])
    );
    assert_eq!(
        AutoColumns::Yearly.spec(period).unwrap(),
        ColumnSpec::Comparative(vec![period])
    );
    let mut desk = Desk::new("halves");
    let mut screen = desk.report(ReportKind::ProfitAndLoss);
    let _stay = desk.frame(&mut screen, Some((Key::N, Modifiers::ALT)));
    desk.until(&mut screen, "the Auto Column list did not open", |s| {
        s.auto_column_list_open()
    });
    let offered = screen.auto_column_choices();
    assert!(offered.contains(&AutoColumns::HalfYearly));
    assert!(offered.contains(&AutoColumns::Yearly));
}
