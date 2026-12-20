//! Wave 2 item S-F: the bank reconciliation screen against the mock v2 states `bank.default`,
//! `bank.empty`, `bank.import-error` and `bank.brs`, and fix B6.
//!
//! Provenance:
//! * `derived`: the company below is a small fiction. Every expected figure is worked out by hand
//!   in the test that uses it.
//! * `mock`: the wording of the empty state and the import-error state is taken from
//!   `design/mock-v2/index.html` (the `SCREENS.bank` render function, around lines 1732-1746).
//! * B6 (`docs/status/2026-11-22-ui-parity-report.md`, section 5): with no statement loaded the
//!   screen must not say "0 of 0 lines are not matched".

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::Duration;

use egui::epaint::ClippedShape;
use egui::{RawInput, Shape};
use ledgerly_api::{Api, ApiError, Command};
use ledgerly_app::screens::bank::BankScreen;
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, CompanyId, GroupId, LedgerId, Outcome, SignedAmount, StateCode};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, BankDetails, Company, EntityKind, Features, Ledger, NegativeStockPolicy, ReservedGroup,
};
use time::OffsetDateTime;
use time::macros::date;

const BANK: LedgerId = LedgerId(10);

fn group(kind: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Fictional Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(29).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn bank_ledger() -> Ledger {
    let details = BankDetails {
        account_number: "0123456789".to_owned(),
        ifsc: "TEST0000001".to_owned(),
        bank_name: "Test Bank".to_owned(),
        branch: "Main".to_owned(),
    };
    Ledger {
        ineligible_itc: None,
        id: BANK,
        name: "Bank Current Account".to_owned(),
        aliases: Vec::new(),
        group: Some(group(ReservedGroup::BankAccounts)),
        opening: SignedAmount::dr(ledgerly_core::Paise::new(100_000)),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: Some(details),
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

/// A company file with one bank ledger and no imported statement. The file name is unique per
/// test.
fn setup_without_statement(name: &str) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = Api::create(&path, &company(), clock).unwrap();
    let out: Result<Outcome<ledgerly_api::CommandResult>, ApiError> =
        api.execute(Command::CreateLedger(bank_ledger()));
    match out {
        Ok(Outcome::Value(_)) => {}
        other => panic!("the bank ledger was not created: {other:?}"),
    }
    api
}

/// The text every shape of a frame draws, one galley per line.
fn drawn_text(shapes: &[ClippedShape]) -> String {
    let mut out = String::new();
    for clipped in shapes {
        collect_text(&clipped.shape, &mut out);
    }
    out
}

fn collect_text(shape: &Shape, out: &mut String) {
    match shape {
        Shape::Vec(children) => {
            for child in children {
                collect_text(child, out);
            }
        }
        Shape::Text(text) => {
            out.push_str(text.galley.text());
            out.push('\n');
        }
        Shape::Noop
        | Shape::Circle(_)
        | Shape::Ellipse(_)
        | Shape::LineSegment { .. }
        | Shape::Path(_)
        | Shape::Band(_)
        | Shape::Rect(_)
        | Shape::Mesh(_)
        | Shape::QuadraticBezier(_)
        | Shape::CubicBezier(_)
        | Shape::Callback(_) => {}
    }
}

/// Draws one frame of `screen` and returns the text it drew. The frame is run through the
/// screen's own `ui`, which also advances the worker-mode state.
fn frame(ctx: &egui::Context, screen: &mut BankScreen, app: &mut AppCtx) -> String {
    let out = ctx.run_ui(RawInput::default(), |ui| {
        let _action = screen.ui(ui, app);
    });
    let text = drawn_text(&out.shapes);
    out.drop_without_applying_deltas();
    text
}

/// Draws frames until the screen has nothing pending, then returns the text of the last frame.
/// Bounded, with a short sleep between frames.
fn settle(ctx: &egui::Context, screen: &mut BankScreen, app: &mut AppCtx) -> String {
    for _ in 0..2000 {
        let text = frame(ctx, screen, app);
        if !screen.is_loading() {
            return text;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the bank screen did not settle within the bound");
}

/// Bug B6. With no statement loaded the matching tab must not report "0 of 0 lines".
/// Provenance: the parity report, section 5, row B6.
#[test]
fn with_no_statement_loaded_the_screen_does_not_report_zero_of_zero_lines() {
    let worker = ApiWorker::spawn(setup_without_statement("w2_b6_no_statement.ledgerly")).unwrap();
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
    let ctx = egui::Context::default();
    let text = settle(&ctx, &mut screen, &mut app);
    assert!(!screen.is_loading());
    assert!(
        !text.contains("0 of 0"),
        "the screen drew a count with no statement behind it: {text}"
    );
}

/// The empty state of worker mode with no statement loaded: the wording is the mock's
/// `bank.empty` state (`design/mock-v2/index.html`, `SCREENS.bank`, line ~1737), and the import
/// action is offered.
/// Provenance: `mock`.
#[test]
fn with_no_statement_loaded_the_empty_state_offers_the_import() {
    let worker = ApiWorker::spawn(setup_without_statement("w2_empty_state.ledgerly")).unwrap();
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
    let ctx = egui::Context::default();
    let text = settle(&ctx, &mut screen, &mut app);
    assert!(
        text.contains("No statement for this account yet"),
        "the empty heading is missing: {text}"
    );
    assert!(
        text.contains("Download a statement from your bank's website as CSV, XLSX or MT940"),
        "the empty sentence is missing: {text}"
    );
    assert!(
        text.contains("Import statement"),
        "the import action is missing: {text}"
    );
}

/// The width of the first text galley of the frame that starts with `prefix`.
fn text_width(shapes: &[ClippedShape], prefix: &str) -> Option<f32> {
    #[allow(
        clippy::wildcard_enum_match_arm,
        reason = "test helper over egui's non-exhaustive Shape: only text and groups matter"
    )]
    fn walk(shape: &Shape, prefix: &str) -> Option<f32> {
        match shape {
            Shape::Vec(children) => children.iter().find_map(|c| walk(c, prefix)),
            Shape::Text(text) if text.galley.text().starts_with(prefix) => {
                Some(text.galley.size().x)
            }
            _ => None,
        }
    }
    shapes.iter().find_map(|c| walk(&c.shape, prefix))
}

/// Parity round s8: the empty state as the mock draws it. The mock has no tab strip over it
/// (index.html:1737: the head, then one card) and sets its sentence in a column 420 wide
/// (`.empty p{max-width:420px}`, index.html:171).
/// Provenance: `mock`, index.html:1737 and 171.
#[test]
fn the_empty_state_has_no_tabs_and_a_narrow_sentence() {
    let worker = ApiWorker::spawn(setup_without_statement("s8_empty_look.ledgerly")).unwrap();
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
    let ctx = egui::Context::default();
    settle(&ctx, &mut screen, &mut app);
    let out = ctx.run_ui(RawInput::default(), |ui| {
        let _action = screen.ui(ui, &mut app);
    });
    let text = drawn_text(&out.shapes);
    let width = text_width(&out.shapes, "Download a statement");
    out.drop_without_applying_deltas();
    assert!(
        !text.lines().any(|l| l == "All lines"),
        "the empty state still has the tab strip: {text}"
    );
    let width = width.expect("the sentence is drawn");
    assert!(
        width <= 421.0,
        "the sentence runs {width} wide, the mock's column is 420"
    );
}

/// A refused import shows the engine's whole working, not only a sentence.
/// Provenance: `derived`. The statement below opens at 1000,00 (`:60F:`), has two lines, credit
/// 500,00 and debit 100,00, so the lines net +400,00 and the file computes to 1400,00; it prints
/// 1500,00, so the printed closing is 100,00 more. In paise: 100,000, +40,000, 140,000, 150,000,
/// 10,000.
#[test]
fn a_refused_import_draws_the_working_the_engine_found() {
    let statement = "{1:F01TESTINBBAXXX0000000000}{2:O9400000000000TESTINBBXXXX00000000000000000000N}{4:\r\n\
:20:STMT0002\r\n\
:25:0123456789\r\n\
:28C:00001/001\r\n\
:60F:C260401INR1000,00\r\n\
:61:260405C500,00NTRFNONREF//BK1\r\n\
:61:260412D100,00NTRFNONREF//BK2\r\n\
:62F:C260412INR1500,00\r\n\
-}\r\n";
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let file = dir.join("w2_refused_import.mt940");
    std::fs::write(&file, statement).unwrap();
    let worker = ApiWorker::spawn(setup_without_statement("w2_refused_import.ledgerly")).unwrap();
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
    let ctx = egui::Context::default();
    let _first = settle(&ctx, &mut screen, &mut app);
    assert!(screen.import_working().is_none());

    ledgerly_app::ui::dialogs::script_open_file(file);
    let mut input = RawInput::default();
    input.events.push(egui::Event::Key {
        key: egui::Key::O,
        physical_key: Some(egui::Key::O),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    });
    let out = ctx.run_ui(input, |ui| {
        let _action = screen.ui(ui, &mut app);
    });
    out.drop_without_applying_deltas();
    let text = settle(&ctx, &mut screen, &mut app);

    let working = screen.import_working().expect("the refusal has a working");
    assert_eq!(working.opening, ledgerly_core::Paise::new(100_000));
    assert_eq!(working.lines, 2);
    assert_eq!(working.lines_net, ledgerly_core::Paise::new(40_000));
    assert_eq!(working.computed_closing, ledgerly_core::Paise::new(140_000));
    assert_eq!(working.stated_closing, ledgerly_core::Paise::new(150_000));
    assert_eq!(working.difference, ledgerly_core::Paise::new(10_000));
    assert!(
        text.contains("Not imported: the file does not add up."),
        "the refusal title is missing: {text}"
    );
}
