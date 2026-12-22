//! Round s110: the import screen checks the books against a masters file the other app exported,
//! on the API worker, and the check can be cancelled.
//!
//! The file is a fictional, hand-built fixture in the import form of
//! <https://help.tallysolutions.com/sample-xml/> (read 2026-11-27; a debit amount is negative),
//! with each closing balance written as `OPENINGBALANCE`, which is what the export option "Export
//! closing balance as opening balance" does (<https://help.tallysolutions.com/export-data-in-tally/>,
//! read 2026-11-28). Expected values are `derived`, with the working in each test.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::Duration;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Api, MasterBehaviour, XmlImport};
use ledgerly_app::screens::import::{DirectState, FileCheckState, ImportScreen};
use ledgerly_app::ui::note::NoteKind;
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, CompanyId, Outcome, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use time::OffsetDateTime;
use time::macros::{date, datetime};

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Fictional Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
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

/// A masters file of three ledgers with `cash` as Petty Cash's balance.
fn masters(cash: &str) -> String {
    let ledger = |name: &str, parent: &str, balance: &str| {
        format!(
            "<TALLYMESSAGE><LEDGER NAME=\"{name}\"><NAME>{name}</NAME><PARENT>{parent}</PARENT>\
             <OPENINGBALANCE>{balance}</OPENINGBALANCE></LEDGER></TALLYMESSAGE>"
        )
    };
    format!(
        "<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY><IMPORTDATA>\
         <REQUESTDESC><REPORTNAME>All Masters</REPORTNAME></REQUESTDESC><REQUESTDATA>{}{}{}\
         </REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>",
        ledger("Petty Cash", "Cash-in-Hand", cash),
        ledger("Capital", "Capital Account", "1000.00"),
        ledger("Commission", "Indirect Incomes", "0"),
    )
}

/// A company that opens with Petty Cash Dr 1,000 and Capital Cr 1,000, and a masters file with
/// `cash` as Petty Cash's balance to check it against.
fn set_up(name: &str, cash: &str) -> (AppCtx, PathBuf) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let at: OffsetDateTime = datetime!(2026-11-21 10:00 UTC);
    let mut api = Api::create(&dir.join("books.ledgerly"), &company(), Clock::Fixed(at)).unwrap();
    let opening = dir.join("opening.xml");
    std::fs::write(&opening, masters("-1000.00")).unwrap();
    let Outcome::Value(summary) = api
        .import_tally_xml_file(
            XmlImport::Masters(MasterBehaviour::IgnoreDuplicates),
            &opening,
        )
        .unwrap()
    else {
        panic!("the masters were refused");
    };
    assert_eq!(summary.errors, 0, "{summary:?}");
    let file = dir.join("closing.xml");
    std::fs::write(&file, masters(cash)).unwrap();
    let app = AppCtx {
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (app, file)
}

fn screen(file: &std::path::Path, as_of: &str) -> ImportScreen {
    let mut screen = ImportScreen::new(date!(2026 - 11 - 21)).unwrap();
    screen.set_file_check_form(&file.display().to_string(), as_of);
    screen
}

fn settle(screen: &mut ImportScreen) {
    for _ in 0..4000 {
        screen.tick();
        if !matches!(
            screen.file_check_state(),
            FileCheckState::Running | FileCheckState::Cancelling
        ) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the check did not finish within the bound");
}

/// Presses `key` on one frame. The frame can be drawn in several passes and the key is used up in
/// the first, so the first answer that is not to stay is the frame's.
fn press(screen: &mut ImportScreen, app: &mut AppCtx, key: Key) -> ScreenAction {
    let ctx = egui::Context::default();
    let input = RawInput {
        events: vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        ..RawInput::default()
    };
    let mut action = ScreenAction::Stay;
    let out = ctx.run_ui(input, |ui| {
        let answer = screen.ui(ui, app);
        if matches!(action, ScreenAction::Stay) {
            action = answer;
        }
    });
    out.drop_without_applying_deltas();
    action
}

#[test]
fn a_balance_that_differs_from_the_file_is_listed_on_the_screen() {
    // derived: the books hold Petty Cash Dr 1,000 (no voucher moves it); the file says Dr 1,500;
    // ours minus theirs is -500 on the debit side. Capital agrees.
    let (app, file) = set_up("s110_check_differs", "-1500.00");
    let mut screen = screen(&file, "31-03-2027");
    screen.start_file_check(app.api.as_ref());
    assert_eq!(*screen.file_check_state(), FileCheckState::Running);
    settle(&mut screen);
    let state = screen.file_check_state();
    let text = state.text().unwrap();
    assert!(
        text.contains("Petty Cash: ours Dr 1,000.00, theirs Dr 1,500.00"),
        "{text}"
    );
    assert!(text.contains("31-03-2027"), "{text}");
    assert_eq!(state.note_kind(), NoteKind::Warn);
}

#[test]
fn a_check_with_no_difference_says_what_it_left_out_and_is_not_shown_as_all_good() {
    // derived: every compared balance agrees, and Commission is an income ledger, which the file
    // check does not compare, so the check is not complete.
    let (app, file) = set_up("s110_check_agrees", "-1000.00");
    let mut screen = screen(&file, "31-03-2027");
    screen.start_file_check(app.api.as_ref());
    settle(&mut screen);
    let state = screen.file_check_state();
    let text = state.text().unwrap();
    assert!(
        text.contains("0 difference(s) in what was compared; not complete, 1 ledger(s)"),
        "{text}"
    );
    assert!(text.contains("Ledgers: Commission"), "{text}");
    assert_eq!(state.note_kind(), NoteKind::Info);
}

#[test]
fn a_form_not_filled_in_or_a_file_that_is_not_there_is_said_in_words() {
    let (app, file) = set_up("s110_check_form", "-1000.00");
    let worker = app.api.as_ref();
    let failed = |s: &ImportScreen| {
        let FileCheckState::Failed(text) = s.file_check_state() else {
            panic!("{:?}", s.file_check_state());
        };
        text.clone()
    };
    let mut s = screen(std::path::Path::new(""), "31-03-2027");
    s.start_file_check(worker);
    assert!(failed(&s).contains("path of the masters file"));
    // No day is filled in for the user: the file does not state it.
    let mut s = screen(&file, "");
    s.start_file_check(worker);
    assert!(failed(&s).contains("the day the file's balances are for"));
    let mut s = screen(&file, "31-02-2027");
    s.start_file_check(worker);
    assert!(failed(&s).contains("31-02-2027"));
    let mut s = screen(&file, "31-03-2027");
    s.start_file_check(None);
    assert!(failed(&s).contains("no company is open"));
    let mut s = screen(&file.with_file_name("missing.xml"), "31-03-2027");
    s.start_file_check(worker);
    settle(&mut s);
    assert!(failed(&s).contains("missing.xml"));
}

#[test]
fn esc_cancels_the_running_check_and_does_not_leave_the_screen() {
    let (mut app, file) = set_up("s110_check_cancel", "-1500.00");
    // The worker is held by another job, so the check is surely still running when Esc comes.
    let (release, held) = std::sync::mpsc::channel::<()>();
    let _hold = app.api.as_ref().unwrap().run(move |_| held.recv().is_ok());
    let mut screen = screen(&file, "31-03-2027");
    screen.start_file_check(app.api.as_ref());
    assert_eq!(
        screen
            .keys(&ledgerly_app::i18n::Tr::default())
            .into_iter()
            .map(|k| (k.keys, k.label))
            .collect::<Vec<_>>(),
        [("Esc".to_owned(), "Cancel the check".to_owned())]
    );
    let action = press(&mut screen, &mut app, Key::Escape);
    assert!(matches!(action, ScreenAction::Stay));
    assert_eq!(*screen.file_check_state(), FileCheckState::Cancelling);
    release.send(()).unwrap();
    settle(&mut screen);
    assert_eq!(*screen.file_check_state(), FileCheckState::Cancelled);
    // Stopped, so the next Esc leaves.
    let action = press(&mut screen, &mut app, Key::Escape);
    assert!(matches!(action, ScreenAction::Pop));
}

#[test]
fn an_import_forgets_the_check_and_enter_does_not_start_the_check_unasked() {
    // Enter with the check's form not in use is still the one-step import, which refuses an empty
    // company name; a check shown before the books change is no longer true of them.
    let (mut app, file) = set_up("s110_check_forgotten", "-1000.00");
    let mut screen = screen(&file, "31-03-2027");
    screen.start_file_check(app.api.as_ref());
    settle(&mut screen);
    assert!(matches!(
        screen.file_check_state(),
        FileCheckState::Checked(_)
    ));
    let _action = press(&mut screen, &mut app, Key::Enter);
    assert!(
        matches!(screen.direct_state(), DirectState::Failed(_)),
        "{:?}",
        screen.direct_state()
    );
    assert_eq!(*screen.file_check_state(), FileCheckState::Idle);
}
