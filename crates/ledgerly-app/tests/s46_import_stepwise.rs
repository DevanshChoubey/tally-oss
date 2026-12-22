//! Round s46: the import screen's step-by-step path, as the mock's `import.wizard-detected`,
//! `import.wizard-pulling`, `import.wizard-pulled` and `import.wizard-reconcile` show
//! (design/mock-v2/index.html): "Look for a running app" lists the companies of the app at the
//! one-step form's host and port with the period the import uses; Enter on the chosen company
//! hands it to the one-step import (which pulls, maps and commits in one change); Enter after the
//! pull runs the check against the other app as step 5. Esc on the choose step goes back to
//! Detect.
//!
//! The other app is a loopback server answering in the documented formats, as in
//! `s23_import_check.rs` (sources there), plus the list of companies in the shape of the bridge's
//! discover tests (`ledgerly-tally-bridge/tests/b1_discover.rs`). Names are fictional. The period
//! is `derived` from `import_range`: the books' beginning (1 Apr 2026) to 31 March of the financial
//! year that holds today (21 Nov 2026), 31 Mar 2027.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::time::Duration;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::Api;
use ledgerly_app::screens::import::{
    CheckState, DetectState, ImportScreen, ImportWizard, Step, StepPull,
};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, CompanyId, Period, StateCode};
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

fn new_company(name: &str) -> ApiWorker {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let at: OffsetDateTime = datetime!(2026-11-21 10:00 UTC);
    let api = Api::create(&dir.join("books.ledgerly"), &company(), Clock::Fixed(at)).unwrap();
    ApiWorker::spawn(api).unwrap()
}

fn between<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(format!("<{tag}>").as_str())?;
    let (value, _) = rest.split_once(format!("</{tag}>").as_str())?;
    Some(value)
}

fn tb_row(name: &str, debit: &str, credit: &str) -> String {
    format!(
        "<DSPACCNAME><DSPDISPNAME>{name}</DSPDISPNAME></DSPACCNAME><DSPACCINFO>\
         <DSPCLDRAMT><DSPCLDRAMTA>{debit}</DSPCLDRAMTA></DSPCLDRAMT>\
         <DSPCLCRAMT><DSPCLCRAMTA>{credit}</DSPCLCRAMTA></DSPCLCRAMT></DSPACCINFO>"
    )
}

/// The answer of the other app to `request`: a company with Cash (opening Dr 10,000, under
/// Cash-in-Hand under Current Assets) and Capital (opening Cr 10,000, under Capital Account), no
/// vouchers, and `cash` as Cash's closing balance in both its trial balance and its ledger
/// collection, so its own figures agree with each other.
fn answer(request: &str, cash: &str) -> String {
    let collection = |inner: &str| {
        format!(
            "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>1</STATUS></HEADER><BODY><DATA>\
             <COLLECTION>{inner}</COLLECTION></DATA></BODY></ENVELOPE>"
        )
    };
    match between(request, "ID") {
        Some("Trial Balance") => format!(
            "<ENVELOPE>{}{}</ENVELOPE>",
            tb_row("Current Assets", cash, ""),
            tb_row("Capital Account", "", "10000.00")
        ),
        Some("LedgerlyLedgerClosing") => collection(&format!(
            "<LEDGER NAME=\"Cash\"><GUID>l-c</GUID><ALTERID>3</ALTERID><NAME>Cash</NAME>\
             <CLOSINGBALANCE>{cash}</CLOSINGBALANCE></LEDGER>\
             <LEDGER NAME=\"Capital\"><GUID>l-k</GUID><ALTERID>3</ALTERID><NAME>Capital</NAME>\
             <CLOSINGBALANCE>10000.00</CLOSINGBALANCE></LEDGER>"
        )),
        Some("LedgerlyGroups") => collection(
            "<GROUP NAME=\"Current Assets\"><GUID>g-ca</GUID><ALTERID>1</ALTERID>\
             <NAME>Current Assets</NAME></GROUP>\
             <GROUP NAME=\"Cash-in-Hand\"><GUID>g-cih</GUID><ALTERID>2</ALTERID>\
             <NAME>Cash-in-Hand</NAME><PARENT>Current Assets</PARENT></GROUP>",
        ),
        Some("LedgerlyLedgers") => collection(
            "<LEDGER NAME=\"Cash\"><GUID>l-c</GUID><ALTERID>3</ALTERID><NAME>Cash</NAME>\
             <PARENT>Cash-in-Hand</PARENT><OPENINGBALANCE>-10000.00</OPENINGBALANCE></LEDGER>\
             <LEDGER NAME=\"Capital\"><GUID>l-k</GUID><ALTERID>3</ALTERID><NAME>Capital</NAME>\
             <PARENT>Capital Account</PARENT><OPENINGBALANCE>10000.00</OPENINGBALANCE></LEDGER>",
        ),
        Some("LedgerlyVoucherTypes") => collection(
            "<VOUCHERTYPE NAME=\"Journal\"><GUID>vt-j</GUID><ALTERID>4</ALTERID>\
             <NAME>Journal</NAME></VOUCHERTYPE>",
        ),
        Some("LedgerlyCompanies") => collection(
            "<COMPANY NAME=\"Fictional Traders\"><NAME TYPE=\"String\">Fictional Traders</NAME></COMPANY>\
             <COMPANY NAME=\"Old Books\"><NAME TYPE=\"String\">Old Books</NAME></COMPANY>",
        ),
        _ => collection(""),
    }
}

/// A loopback server answering as [`answer`]; returns its port.
fn serve(cash: &'static str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut raw = Vec::new();
            let mut buf = [0_u8; 4096];
            while let Ok(n) = stream.read(&mut buf) {
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(buf.get(..n).unwrap_or_default());
                let text = String::from_utf8_lossy(&raw).into_owned();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let want = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    if body.len() >= want {
                        break;
                    }
                }
            }
            let body = answer(&String::from_utf8_lossy(&raw), cash);
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len()
            );
            let _written = stream.write_all(reply.as_bytes());
        }
    });
    port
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
        // egui may run the frame twice: what the first run asked for stands.
        let said = screen.ui(ui, app);
        if matches!(action, ScreenAction::Stay) {
            action = said;
        }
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

/// A screen whose step-by-step path has found the loopback app's two companies.
fn detected(name: &str) -> (ImportScreen, AppCtx) {
    let worker = new_company(name);
    let port = serve("-10000.00");
    let mut screen = ImportScreen::new(date!(2026 - 11 - 21)).unwrap();
    screen.set_direct_form("127.0.0.1", &port.to_string(), "");
    screen.look_for_app(Some(&worker));
    assert_eq!(*screen.wizard().detect_state(), DetectState::Checking);
    wait(&mut screen, |s| {
        *s.wizard().detect_state() != DetectState::Checking
    });
    let app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    (screen, app)
}

#[test]
fn looking_for_the_app_lists_its_companies_with_the_period_the_import_uses() {
    let (screen, _app) = detected("s46_detect_lists");
    assert_eq!(screen.wizard().step(), Step::ChooseCompany);
    assert_eq!(
        screen.wizard().companies(),
        ["Fictional Traders".to_owned(), "Old Books".to_owned()]
    );
    // The mock's `import.wizard-detected`: the first company is picked.
    assert_eq!(screen.wizard().selected(), Some(0));
    assert_eq!(
        screen.found_period(),
        Some(Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap())
    );
}

#[test]
fn a_port_with_nothing_listening_says_the_app_is_not_running() {
    let worker = new_company("s46_detect_not_running");
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let mut screen = ImportScreen::new(date!(2026 - 11 - 21)).unwrap();
    screen.set_direct_form("127.0.0.1", &port.to_string(), "");
    screen.look_for_app(Some(&worker));
    wait(&mut screen, |s| {
        *s.wizard().detect_state() != DetectState::Checking
    });
    assert_eq!(
        *screen.wizard().detect_state(),
        DetectState::NotRunning { port }
    );
    assert_eq!(screen.wizard().step(), Step::Detect);
}

#[test]
fn the_choose_step_offers_enter_up_down_and_esc() {
    let (screen, _app) = detected("s46_choose_keys");
    assert_eq!(
        keys(&screen),
        [
            ("Enter".to_owned(), "Pull this company".to_owned()),
            ("Up/Down".to_owned(), "Choose".to_owned()),
            ("Esc".to_owned(), "Back".to_owned()),
        ]
    );
}

#[test]
fn down_and_up_move_the_choice() {
    let (mut screen, mut app) = detected("s46_choose_arrows");
    frame(&mut screen, &mut app, key(Key::ArrowDown));
    assert_eq!(screen.wizard().selected(), Some(1));
    frame(&mut screen, &mut app, key(Key::ArrowDown));
    assert_eq!(screen.wizard().selected(), Some(1));
    frame(&mut screen, &mut app, key(Key::ArrowUp));
    assert_eq!(screen.wizard().selected(), Some(0));
}

#[test]
fn esc_on_the_choose_step_goes_back_to_detect_and_stays_on_the_screen() {
    let (mut screen, mut app) = detected("s46_choose_esc");
    let action = frame(&mut screen, &mut app, key(Key::Escape));
    assert!(matches!(action, ScreenAction::Stay));
    assert_eq!(screen.wizard().step(), Step::Detect);
}

#[test]
fn enter_reads_the_company_shows_the_map_then_enter_imports_and_enter_checks() {
    let (mut screen, mut app) = detected("s46_pull_and_check");
    frame(&mut screen, &mut app, key(Key::Enter));
    assert_eq!(screen.wizard().step(), Step::Pull);
    assert!(screen.wizard().handed_over());
    assert!(matches!(screen.step_pull(), StepPull::Reading));
    wait(&mut screen, |s| !matches!(s.step_pull(), StepPull::Reading));
    // The map step: read and mapped, nothing written yet.
    assert_eq!(screen.wizard().step(), Step::Map);
    let StepPull::Mapped(prepared) = screen.step_pull() else {
        panic!("{:?}", screen.step_pull());
    };
    // derived: the loopback app's two groups, two ledgers and one voucher type, each a change.
    assert_eq!(prepared.preview().events, 5);
    assert_eq!(
        keys(&screen),
        [
            ("Enter".to_owned(), "Import".to_owned()),
            ("Esc".to_owned(), "Back".to_owned()),
        ]
    );
    frame(&mut screen, &mut app, key(Key::Enter));
    wait(&mut screen, |s| !matches!(s.step_pull(), StepPull::Writing));
    let StepPull::Imported(summary) = screen.step_pull() else {
        panic!("{:?}", screen.step_pull());
    };
    assert_eq!(summary.company, "Fictional Traders");
    assert_eq!(summary.events, 5);
    assert_eq!(
        keys(&screen),
        [
            ("Enter".to_owned(), "Check against the other app".to_owned()),
            ("Esc".to_owned(), "Done".to_owned()),
        ]
    );
    frame(&mut screen, &mut app, key(Key::Enter));
    assert_eq!(screen.wizard().step(), Step::Reconcile);
    assert_eq!(*screen.check_state(), CheckState::Running);
    wait(&mut screen, |s| *s.check_state() != CheckState::Running);
    let CheckState::Checked(check) = screen.check_state() else {
        panic!("{:?}", screen.check_state());
    };
    assert_eq!(check.company, "Fictional Traders");
}

#[test]
fn esc_on_the_map_goes_back_to_the_choice_and_writes_nothing() {
    let (mut screen, mut app) = detected("s46_map_esc");
    frame(&mut screen, &mut app, key(Key::Enter));
    wait(&mut screen, |s| !matches!(s.step_pull(), StepPull::Reading));
    assert_eq!(screen.wizard().step(), Step::Map);
    frame(&mut screen, &mut app, key(Key::Escape));
    assert_eq!(screen.wizard().step(), Step::ChooseCompany);
    // Nothing was written, so the same company reads and maps again into the empty books.
    frame(&mut screen, &mut app, key(Key::Enter));
    wait(&mut screen, |s| !matches!(s.step_pull(), StepPull::Reading));
    assert!(
        matches!(screen.step_pull(), StepPull::Mapped(_)),
        "{:?}",
        screen.step_pull()
    );
}

// ---- the wizard's hand-over, without a screen ----

fn at_choose() -> ImportWizard {
    let mut w = ImportWizard::new(date!(2026 - 11 - 21)).unwrap();
    w.start_detect(ledgerly_app::screens::import::ImportSource::Live { port: 9000 })
        .unwrap();
    w.detect_result(Ok(vec!["A".to_owned(), "B".to_owned()]))
        .unwrap();
    w
}

#[test]
fn the_hand_over_needs_a_chosen_company_and_asks_for_no_pull_of_its_own() {
    let mut w = at_choose();
    assert!(w.hand_over_pull().is_err());
    assert_eq!(w.step(), Step::ChooseCompany);
    w.select_company(1).unwrap();
    assert_eq!(w.hand_over_pull().unwrap(), "B");
    assert_eq!(w.step(), Step::Pull);
    assert!(w.handed_over());
    assert!(
        w.take_requests()
            .iter()
            .all(|r| !matches!(r, ledgerly_app::screens::import::ImportRequest::Pull { .. }))
    );
}

#[test]
fn after_a_refused_pull_the_hand_back_returns_to_the_choice() {
    let mut w = at_choose();
    w.select_company(0).unwrap();
    w.hand_over_pull().unwrap();
    w.hand_back().unwrap();
    assert_eq!(w.step(), Step::ChooseCompany);
    assert!(!w.handed_over());
    assert!(w.hand_back().is_err());
}

#[test]
fn the_check_follows_only_a_handed_over_pull() {
    let mut w = at_choose();
    assert!(w.hand_over_reconcile().is_err());
    w.select_company(0).unwrap();
    w.hand_over_pull().unwrap();
    assert!(w.hand_over_reconcile().is_err());
    w.hand_over_map().unwrap();
    assert_eq!(w.step(), Step::Map);
    w.hand_over_reconcile().unwrap();
    assert_eq!(w.step(), Step::Reconcile);
    assert!(w.hand_over_reconcile().is_err());
}

#[test]
fn the_cursor_names_the_chosen_company() {
    let (mut screen, mut app) = detected("s46_choose_cursor");
    assert_eq!(
        screen.cursor_label(&app).as_deref(),
        Some("Fictional Traders")
    );
    frame(&mut screen, &mut app, key(Key::ArrowDown));
    assert_eq!(screen.cursor_label(&app).as_deref(), Some("Old Books"));
}
