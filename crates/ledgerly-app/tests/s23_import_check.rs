//! S23: the import screen pulls again into books that came from a pull, checks the books against
//! the other app's own figures (Alt+R), shows every difference and prints the check (Ctrl+P),
//! as the mock's `import.pulled-again`, `import.checked`, `import.checked-clean`,
//! `import.check-failed` and `import.print-preview` states show.
//!
//! The other app is a loopback server answering in the documented formats: masters as in
//! <https://help.tallysolutions.com/sample-xml/> (read 2026-11-27; a debit amount is negative),
//! the "Trial Balance" report as in the same page's sample (read 2026-11-28: `DSPACCNAME` /
//! `DSPDISPNAME`, then `DSPACCINFO` with `DSPCLDRAMT` / `DSPCLDRAMTA` and `DSPCLCRAMT` /
//! `DSPCLCRAMTA`, a debit written negative and an empty element for nothing on that side), and
//! the closing balances as a collection of ledgers with `CLOSINGBALANCE` (`$ClosingBalance`, TDL
//! appendix, <https://help.tallysolutions.com/developer-reference/tally-definition-language/appendix/>).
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
use ledgerly_app::screens::import::{CheckState, DirectState, ImportScreen};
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

fn imported(screen: &mut ImportScreen, worker: &ApiWorker) {
    screen.start_direct_import(Some(worker));
    wait(screen, |s| *s.direct_state() != DirectState::Running);
    assert!(
        matches!(screen.direct_state(), DirectState::Imported(_)),
        "{:?}",
        screen.direct_state()
    );
}

fn checked(screen: &mut ImportScreen, worker: &ApiWorker) -> String {
    screen.start_check(Some(worker));
    assert_eq!(*screen.check_state(), CheckState::Running);
    wait(screen, |s| *s.check_state() != CheckState::Running);
    screen.check_state().text().unwrap()
}

#[test]
fn the_check_lists_each_figure_that_differs_from_the_other_apps() {
    // derived: the export's Cash opens Dr 10,000.00 (-10000.00, debit negative) and nothing is
    // posted, so the books' Cash and Current Assets close Dr 10,000.00; the other app says
    // -9500.00, Dr 9,500.00, so both differ by 500.00 (ours minus theirs) for 1 Apr 2026 to
    // 31 Mar 2027, the one financial year from the books' start through today (21 Nov 2026).
    let worker = new_company("s23_check_differs");
    let port = serve("-9500.00");
    let mut screen = ImportScreen::new(date!(2026 - 11 - 21)).unwrap();
    screen.set_direct_form("127.0.0.1", &port.to_string(), "Fictional Traders");
    imported(&mut screen, &worker);
    let text = checked(&mut screen, &worker);
    let CheckState::Checked(check) = screen.check_state() else {
        panic!("{text}");
    };
    assert!(!check.is_green(), "{text}");
    for line in [
        "Check against the other program: Fictional Traders",
        "Trial balance: Current Assets: ours Dr 10,000.00, theirs Dr 9,500.00: debit differs by 500.00 (ours minus theirs)",
        "Balance sheet ledgers: Cash: ours Dr 10,000.00, theirs Dr 9,500.00: debit differs by 500.00 (ours minus theirs)",
        "Bill-wise outstanding against party balances: not compared, because the books have no \
         bill-wise ledger under Sundry Debtors or Sundry Creditors",
        "Closing stock value: not compared, because",
        "Bills one by one: not compared, because",
        "GSTR-1: not compared, because",
    ] {
        assert!(text.contains(line), "{line}\n{text}");
    }
    assert!(text.contains("01-04-2026 to 31-03-2027: "), "{text}");
    // derived: no income or expense ledger and no stock, so the net profit is nil on both sides.
    let profit = &check.periods[0].net_profit.as_ref().unwrap().lines;
    assert_eq!(profit.len(), 1, "{profit:?}");
    assert_eq!(profit[0].ours, profit[0].theirs, "{profit:?}");
    assert!(profit[0].ours.is_some(), "{profit:?}");
    assert!(
        check.to_string().matches("Net profit").count() == 0,
        "{check}"
    );
}

#[test]
fn figures_that_agree_are_shown_as_a_clean_check_with_what_was_not_compared() {
    // derived: the other app says -10000.00 for Cash, which is the books' Dr 10,000.00, and Cr
    // 10,000.00 for Capital, the books' too.
    let worker = new_company("s23_check_clean");
    let port = serve("-10000.00");
    let mut screen = ImportScreen::new(date!(2026 - 11 - 21)).unwrap();
    screen.set_direct_form("127.0.0.1", &port.to_string(), "Fictional Traders");
    imported(&mut screen, &worker);
    let text = checked(&mut screen, &worker);
    let CheckState::Checked(check) = screen.check_state() else {
        panic!("{text}");
    };
    assert!(check.is_green(), "{text}");
    assert!(
        text.contains("01-04-2026 to 31-03-2027: 0 difference(s)"),
        "{text}"
    );
    assert!(text.contains("GSTR-1: not compared, because"), "{text}");
}

#[test]
fn importing_again_into_pulled_books_pulls_again_and_forgets_the_check() {
    // derived: the second import finds the books came from a pull (they carry the export's
    // GUIDs), so it pulls again; nothing differs, so nothing is committed and no backup is taken.
    let worker = new_company("s23_check_again");
    let port = serve("-10000.00");
    let mut screen = ImportScreen::new(date!(2026 - 11 - 21)).unwrap();
    screen.set_direct_form("127.0.0.1", &port.to_string(), "Fictional Traders");
    imported(&mut screen, &worker);
    checked(&mut screen, &worker);
    imported(&mut screen, &worker);
    let DirectState::Imported(summary) = screen.direct_state() else {
        panic!("{:?}", screen.direct_state());
    };
    assert!(summary.pulled_again, "{summary}");
    let text = screen.direct_state().text().unwrap();
    assert!(
        text.starts_with(
            "Pulled again from the other program's company \"Fictional Traders\": 0 changes committed."
        ),
        "{text}"
    );
    assert_eq!(*screen.check_state(), CheckState::Idle);
}

#[test]
fn a_check_that_cannot_reach_the_other_app_says_where_it_tried() {
    let worker = new_company("s23_check_closed");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let mut screen = ImportScreen::new(date!(2026 - 11 - 21)).unwrap();
    screen.set_direct_form("127.0.0.1", &port.to_string(), "Fictional Traders");
    let text = checked(&mut screen, &worker);
    let expected = format!(
        "Error: could not check \"Fictional Traders\" against the other app at 127.0.0.1:{port}: "
    );
    assert!(text.starts_with(&expected), "{text}");
    // A bad field is said before anything runs.
    screen.set_direct_form("127.0.0.1", "99999", "Fictional Traders");
    screen.start_check(Some(&worker));
    assert_eq!(
        *screen.check_state(),
        CheckState::Failed("\"99999\" is not a port number (1 to 65535)".to_owned())
    );
}

fn key(key: Key, modifiers: Modifiers) -> RawInput {
    RawInput {
        events: vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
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

#[test]
fn alt_r_checks_ctrl_p_prints_and_the_preview_keeps_enter_and_esc_to_itself() {
    // provenance: the mock's `import.checked` key bar (Enter, Alt+R, Ctrl+P, Ctrl+O, Esc) and its
    // `import.print-preview` (P Print, Ctrl+P Save as PDF, Esc Close; P since round s49),
    // design/mock-v2/index.html.
    let worker = new_company("s23_check_keys");
    let port = serve("-9500.00");
    let mut screen = ImportScreen::new(date!(2026 - 11 - 21)).unwrap();
    screen.set_direct_form("127.0.0.1", &port.to_string(), "Fictional Traders");
    imported(&mut screen, &worker);
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    frame(&mut screen, &mut app, key(Key::R, Modifiers::ALT));
    assert_eq!(*screen.check_state(), CheckState::Running);
    wait(&mut screen, |s| *s.check_state() != CheckState::Running);
    assert_eq!(
        keys(&screen),
        [
            ("Enter".to_owned(), "Import the company".to_owned()),
            ("Alt+R".to_owned(), "Check against the other app".to_owned()),
            ("Ctrl+P".to_owned(), "Print the check".to_owned()),
            ("Ctrl+O".to_owned(), "Choose file".to_owned()),
            ("Esc".to_owned(), "Back".to_owned()),
        ]
    );
    frame(&mut screen, &mut app, key(Key::P, Modifiers::COMMAND));
    for _ in 0..4000 {
        frame(&mut screen, &mut app, RawInput::default());
        if screen.check_preview().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let doc = screen.check_preview().expect("the preview opened");
    assert!(doc.pdf.starts_with(b"%PDF"));
    assert_eq!(
        keys(&screen),
        [
            ("P".to_owned(), "Print".to_owned()),
            ("Ctrl+P".to_owned(), "Save as PDF".to_owned()),
            ("Esc".to_owned(), "Close".to_owned()),
        ]
    );
    // Enter in the preview updates it; it does not import (or pull again) under it.
    frame(&mut screen, &mut app, key(Key::Enter, Modifiers::NONE));
    for _ in 0..4000 {
        frame(&mut screen, &mut app, RawInput::default());
        if !screen.check_printing() && screen.check_preview().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(screen.check_preview().is_some());
    assert!(
        matches!(screen.direct_state(), DirectState::Imported(_)),
        "{:?}",
        screen.direct_state()
    );
    // Esc closes the preview and stays on the screen, with the check still shown.
    let action = frame(&mut screen, &mut app, key(Key::Escape, Modifiers::NONE));
    assert!(matches!(action, ScreenAction::Stay));
    assert!(screen.check_preview().is_none());
    assert!(matches!(screen.check_state(), CheckState::Checked(_)));
}

/// Every text a frame of `screen` paints, on a window tall enough for the whole one-step card.
fn painted(screen: &mut ImportScreen, app: &mut AppCtx) -> Vec<String> {
    fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Vec(items) => items.iter().for_each(|s| walk(s, out)),
            egui::Shape::Text(t) => out.push(t.galley.text().to_owned()),
            egui::Shape::Noop
            | egui::Shape::Circle(_)
            | egui::Shape::Ellipse(_)
            | egui::Shape::LineSegment { .. }
            | egui::Shape::Rect(_)
            | egui::Shape::Path(_)
            | egui::Shape::Band(_)
            | egui::Shape::Mesh(_)
            | egui::Shape::QuadraticBezier(_)
            | egui::Shape::CubicBezier(_)
            | egui::Shape::Callback(_) => {}
        }
    }
    let ctx = egui::Context::default();
    let mut shapes = Vec::new();
    for _ in 0..3 {
        let raw = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 4000.0),
            )),
            ..RawInput::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            let _action = screen.ui(ui, app);
        });
        out.textures_delta.clear();
        shapes = out.shapes;
    }
    let mut texts = Vec::new();
    for clipped in &shapes {
        walk(&clipped.shape, &mut texts);
    }
    texts
}

#[test]
fn a_check_shown_takes_the_place_of_the_import_result_under_the_buttons() {
    // provenance: the mock's `import.imported` shows the import's result under the one-step
    // card's buttons, and its `import.checked` shows the check there instead, with no import
    // result (design/mock-v2/index.html).
    let worker = new_company("s23_check_replaces_note");
    let port = serve("-9500.00");
    let mut screen = ImportScreen::new(date!(2026 - 11 - 21)).unwrap();
    screen.set_direct_form("127.0.0.1", &port.to_string(), "Fictional Traders");
    imported(&mut screen, &worker);
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    let shows = |texts: &[String], needle: &str| texts.iter().any(|t| t.contains(needle));
    let before = painted(&mut screen, &mut app);
    assert!(
        shows(&before, "Imported from the other program's company"),
        "{before:?}"
    );
    let worker = app.api.take().unwrap();
    let _ = checked(&mut screen, &worker);
    app.api = Some(worker);
    let after = painted(&mut screen, &mut app);
    assert!(
        shows(&after, "Check against the other program: Fictional Traders"),
        "{after:?}"
    );
    assert!(
        !shows(&after, "Imported from the other program's company"),
        "{after:?}"
    );
}
