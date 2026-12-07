//! Round s47: the step-by-step import from an exported file (spec 6.7 step 5, the offline path),
//! as the mock's `import.wizard-file-chosen`, `-file-reading` and `-file-imported` show
//! (design/mock-v2/index.html): Read exported file lists the file by its name with the period,
//! Enter reads and maps it (nothing written), Enter on the map writes it, and there is no check
//! against a running app afterwards.
//!
//! The file is in the other program's import form (`TALLYMESSAGE` children, the shape of
//! <https://help.tallysolutions.com/sample-xml/>, read 2026-11-27), with the masters of
//! `s46_import_stepwise.rs` and one journal. Names are fictional; counts are `derived` from it.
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
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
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
fn read_exported_file_lists_the_file_by_its_name_with_the_period() {
    let (screen, _app, _path) = file_read("s47_file_lists", Some(&export_text()));
    assert_eq!(screen.wizard().step(), Step::ChooseCompany);
    assert_eq!(screen.wizard().companies(), ["fictional-transactions.xml"]);
    // derived: books from 1 Apr 2026, today 21 Nov 2026, so to 31 Mar 2027.
    let period = screen.found_period().unwrap();
    assert_eq!(
        (period.from(), period.to()),
        (date!(2026 - 04 - 01), date!(2027 - 03 - 31))
    );
    assert_eq!(
        keys(&screen),
        [
            ("Enter".to_owned(), "Read this file".to_owned()),
            ("Up/Down".to_owned(), "Choose".to_owned()),
            ("Esc".to_owned(), "Back".to_owned()),
        ]
    );
}

#[test]
fn a_file_that_cannot_be_opened_says_so_at_detect() {
    let (screen, _app, _path) = file_read("s47_file_missing", None);
    assert_eq!(screen.wizard().step(), Step::Detect);
    let DetectState::Failed(reason) = screen.wizard().detect_state() else {
        panic!("{:?}", screen.wizard().detect_state());
    };
    assert!(
        reason.starts_with("could not open the exported file"),
        "{reason}"
    );
}

#[test]
fn enter_reads_the_file_shows_the_map_and_enter_writes_it_with_no_check_after() {
    let (mut screen, mut app, _path) = file_read("s47_file_import", Some(&export_text()));
    frame(&mut screen, &mut app, key(Key::Enter));
    wait(&mut screen, |s| !matches!(s.step_pull(), StepPull::Reading));
    assert_eq!(screen.wizard().step(), Step::Map);
    let StepPull::Mapped(prepared) = screen.step_pull() else {
        panic!("{:?}", screen.step_pull());
    };
    // derived: two groups, two ledgers, one voucher type and one journal, each a change.
    assert_eq!(prepared.preview().events, 6);
    assert!(screen.read_counts().is_none());
    frame(&mut screen, &mut app, key(Key::Enter));
    wait(&mut screen, |s| !matches!(s.step_pull(), StepPull::Writing));
    let StepPull::Imported(summary) = screen.step_pull() else {
        panic!("{:?}", screen.step_pull());
    };
    assert!(summary.from_file);
    assert_eq!(summary.company, "fictional-transactions.xml");
    assert_eq!(summary.events, 6);
    // The mock's `import.wizard-file-imported`: no running app to check against, only Done.
    assert_eq!(keys(&screen), [("Esc".to_owned(), "Done".to_owned())]);
    frame(&mut screen, &mut app, key(Key::Enter));
    assert_eq!(screen.wizard().step(), Step::Map);
    assert!(matches!(screen.step_pull(), StepPull::Imported(_)));
}
