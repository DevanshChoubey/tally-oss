//! Round s67: the step-by-step import's last year (mock `import.wizard-last-year`). Books that
//! begin before the current financial year offer an earlier last year with Left and Right on
//! the choose step; the period shown and the read both end on its 31 March, and vouchers after
//! it are left out. The file and helpers are those of `s47_import_file.rs`, with books from
//! 1 April 2025. Names are fictional; figures are `derived`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::Duration;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::Api;
use ledgerly_app::screens::import::{DetectState, ImportScreen, Step, StepPull};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, CompanyId, StateCode};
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
        fy_start: date!(2025 - 04 - 01),
        books_begin: date!(2025 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

/// A new company and a folder for the file.
fn new_company(name: &str) -> (ApiWorker, PathBuf) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let at: OffsetDateTime = datetime!(2026-11-21 10:00 UTC);
    let api = Api::create(&dir.join("books.ledgerly"), &company(), Clock::Fixed(at)).unwrap();
    (ApiWorker::spawn(api).unwrap(), dir)
}

/// Two groups, Cash and Capital with openings of 10,000 each side, the Journal type, and one
/// journal of 500.00 from Capital into Cash on 15 June 2026.
fn export_text() -> String {
    "<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY><IMPORTDATA>\
     <REQUESTDATA><TALLYMESSAGE>\
     <GROUP NAME=\"Current Assets\"><GUID>g-ca</GUID><ALTERID>1</ALTERID>\
     <NAME>Current Assets</NAME></GROUP>\
     <GROUP NAME=\"Cash-in-Hand\"><GUID>g-cih</GUID><ALTERID>2</ALTERID>\
     <NAME>Cash-in-Hand</NAME><PARENT>Current Assets</PARENT></GROUP>\
     <LEDGER NAME=\"Cash\"><GUID>l-c</GUID><ALTERID>3</ALTERID><NAME>Cash</NAME>\
     <PARENT>Cash-in-Hand</PARENT><OPENINGBALANCE>-10000.00</OPENINGBALANCE></LEDGER>\
     <LEDGER NAME=\"Capital\"><GUID>l-k</GUID><ALTERID>3</ALTERID><NAME>Capital</NAME>\
     <PARENT>Capital Account</PARENT><OPENINGBALANCE>10000.00</OPENINGBALANCE></LEDGER>\
     <VOUCHERTYPE NAME=\"Journal\"><GUID>vt-j</GUID><ALTERID>4</ALTERID>\
     <NAME>Journal</NAME></VOUCHERTYPE>\
     </TALLYMESSAGE><TALLYMESSAGE>\
     <VOUCHER VCHTYPE=\"Journal\" ACTION=\"Create\"><GUID>v-1</GUID><ALTERID>9</ALTERID>\
     <DATE>20260615</DATE><VOUCHERTYPENAME>Journal</VOUCHERTYPENAME>\
     <VOUCHERNUMBER>J-1</VOUCHERNUMBER>\
     <ALLLEDGERENTRIES.LIST><LEDGERNAME>Cash</LEDGERNAME>\
     <ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-500.00</AMOUNT></ALLLEDGERENTRIES.LIST>\
     <ALLLEDGERENTRIES.LIST><LEDGERNAME>Capital</LEDGERNAME>\
     <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>500.00</AMOUNT></ALLLEDGERENTRIES.LIST>\
     <ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>\
     <ISINVOICE>No</ISINVOICE></VOUCHER>\
     </TALLYMESSAGE></REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"
        .to_owned()
}

fn wait(screen: &mut ImportScreen, done: impl Fn(&ImportScreen) -> bool) {
    for _ in 0..4000 {
        screen.tick();
        if done(screen) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the screen did not settle within the bound");
}

fn key(key: Key) -> RawInput {
    RawInput {
        events: vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        ..RawInput::default()
    }
}

fn frame(screen: &mut ImportScreen, app: &mut AppCtx, input: RawInput) -> ScreenAction {
    let ctx = egui::Context::default();
    let mut action = ScreenAction::Stay;
    let out = ctx.run_ui(input, |ui| {
        action = screen.ui(ui, app);
    });
    out.drop_without_applying_deltas();
    action
}

fn keys(screen: &ImportScreen) -> Vec<(String, String)> {
    screen
        .keys(&ledgerly_app::i18n::Tr::default())
        .into_iter()
        .map(|k| (k.keys, k.label))
        .collect()
}

/// A screen that read the file field once, with its app context.
fn file_read(name: &str, file: Option<&str>) -> (ImportScreen, AppCtx, PathBuf) {
    let (worker, dir) = new_company(name);
    let path = dir.join("fictional-transactions.xml");
    if let Some(text) = file {
        std::fs::write(&path, text).unwrap();
    }
    let mut screen = ImportScreen::new(date!(2026 - 11 - 21)).unwrap();
    screen.set_export_path(&path.display().to_string());
    screen.read_export_file(Some(&worker));
    wait(&mut screen, |s| {
        *s.wizard().detect_state() != DetectState::Checking
    });
    let app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    (screen, app, path)
}

#[test]
fn left_chooses_an_earlier_last_year_and_the_read_ends_on_its_31_march() {
    let (mut screen, mut app, _path) = file_read("s67_last_year", Some(&export_text()));
    assert_eq!(screen.wizard().step(), Step::ChooseCompany);
    // derived: books from 1 Apr 2025, today 21 Nov 2026: the whole period runs to 31 Mar 2027,
    // and 2025-26 or 2026-27 can be the last year, so Left/Right is offered.
    let whole = screen.found_period().unwrap();
    assert_eq!(
        (whole.from(), whole.to()),
        (date!(2025 - 04 - 01), date!(2027 - 03 - 31))
    );
    assert_eq!(
        keys(&screen),
        [
            ("Enter".to_owned(), "Read this file".to_owned()),
            ("Up/Down".to_owned(), "Choose".to_owned()),
            ("Left/Right".to_owned(), "Last year".to_owned()),
            ("Esc".to_owned(), "Back".to_owned()),
        ]
    );
    frame(&mut screen, &mut app, key(Key::ArrowLeft));
    let earlier = screen.found_period().unwrap();
    assert_eq!(
        (earlier.from(), earlier.to()),
        (date!(2025 - 04 - 01), date!(2026 - 03 - 31))
    );
    // Left again stays on the first year; Right goes back to the whole period, and Left again.
    frame(&mut screen, &mut app, key(Key::ArrowLeft));
    assert_eq!(screen.found_period().unwrap(), earlier);
    frame(&mut screen, &mut app, key(Key::ArrowRight));
    assert_eq!(screen.found_period().unwrap(), whole);
    frame(&mut screen, &mut app, key(Key::ArrowLeft));
    frame(&mut screen, &mut app, key(Key::Enter));
    wait(&mut screen, |s| !matches!(s.step_pull(), StepPull::Reading));
    let StepPull::Mapped(prepared) = screen.step_pull() else {
        panic!("{:?}", screen.step_pull());
    };
    // derived: the read asked for 1 Apr 2025 to 31 Mar 2026, so the journal of 15 June 2026 is
    // outside it: two groups, two ledgers and one voucher type, 5 changes, no voucher.
    let preview = prepared.preview();
    assert_eq!(preview.period, earlier);
    assert_eq!(preview.vouchers.get("Journal"), None);
    assert_eq!(preview.events, 5);
}

#[test]
fn a_new_detect_forgets_the_last_year_chosen_before() {
    let (mut screen, mut app, path) = file_read("s67_last_year_reset", Some(&export_text()));
    frame(&mut screen, &mut app, key(Key::ArrowLeft));
    assert_eq!(screen.found_period().unwrap().to(), date!(2026 - 03 - 31));
    // Esc back to Detect, then the same file read again: the whole period, and the read after it
    // takes the journal of 15 June 2026 (derived: inside 1 Apr 2025 to 31 Mar 2027).
    frame(&mut screen, &mut app, key(Key::Escape));
    assert_eq!(screen.wizard().step(), Step::Detect);
    screen.set_export_path(&path.display().to_string());
    screen.read_export_file(app.api.as_ref());
    wait(&mut screen, |s| {
        *s.wizard().detect_state() != DetectState::Checking
    });
    assert_eq!(screen.wizard().step(), Step::ChooseCompany);
    let whole = screen.found_period().unwrap();
    assert_eq!(
        (whole.from(), whole.to()),
        (date!(2025 - 04 - 01), date!(2027 - 03 - 31))
    );
    frame(&mut screen, &mut app, key(Key::Enter));
    wait(&mut screen, |s| !matches!(s.step_pull(), StepPull::Reading));
    let StepPull::Mapped(prepared) = screen.step_pull() else {
        panic!("{:?}", screen.step_pull());
    };
    assert_eq!(prepared.preview().period, whole);
    assert_eq!(prepared.preview().events, 6);
}
