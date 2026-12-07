//! Round s47: the step-by-step import's read shows what it has read and can be cancelled, as the
//! mock's `import.wizard-pulling`, `-pull-cancelling` and `-pull-cancelled` show
//! (design/mock-v2/index.html): one row per master part with the count read, then the vouchers
//! read so far; Esc cancels between requests, the request already sent finishes first, and
//! nothing is written to the books.
//!
//! The other app is a loopback server in the shape of `s46_import_stepwise.rs` (sources there).
//! It holds every voucher request while the test says so, so the read is seen half way with no
//! timing guess. Names are fictional. Every expected count is `derived` from the server's own
//! answers below.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Api, MASTER_PARTS, PartCount, PullCounts};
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

fn new_company(name: &str) -> (ApiWorker, PathBuf) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let at: OffsetDateTime = datetime!(2026-11-21 10:00 UTC);
    let path = dir.join("books.ledgerly");
    let api = Api::create(&path, &company(), Clock::Fixed(at)).unwrap();
    (ApiWorker::spawn(api).unwrap(), path)
}

fn between<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(format!("<{tag}>").as_str())?;
    let (value, _) = rest.split_once(format!("</{tag}>").as_str())?;
    Some(value)
}

/// The other app's answer: two groups, Cash and Capital with openings of 10,000 each side, the
/// Journal voucher type, no vouchers, and two companies.
fn answer(request: &str) -> String {
    let inner = match between(request, "ID") {
        Some("LedgerlyGroups") => {
            "<GROUP NAME=\"Current Assets\"><GUID>g-ca</GUID><ALTERID>1</ALTERID>\
             <NAME>Current Assets</NAME></GROUP>\
             <GROUP NAME=\"Cash-in-Hand\"><GUID>g-cih</GUID><ALTERID>2</ALTERID>\
             <NAME>Cash-in-Hand</NAME><PARENT>Current Assets</PARENT></GROUP>"
        }
        Some("LedgerlyLedgers") => {
            "<LEDGER NAME=\"Cash\"><GUID>l-c</GUID><ALTERID>3</ALTERID><NAME>Cash</NAME>\
             <PARENT>Cash-in-Hand</PARENT><OPENINGBALANCE>-10000.00</OPENINGBALANCE></LEDGER>\
             <LEDGER NAME=\"Capital\"><GUID>l-k</GUID><ALTERID>3</ALTERID><NAME>Capital</NAME>\
             <PARENT>Capital Account</PARENT><OPENINGBALANCE>10000.00</OPENINGBALANCE></LEDGER>"
        }
        Some("LedgerlyVoucherTypes") => {
            "<VOUCHERTYPE NAME=\"Journal\"><GUID>vt-j</GUID><ALTERID>4</ALTERID>\
             <NAME>Journal</NAME></VOUCHERTYPE>"
        }
        Some("LedgerlyCompanies") => {
            "<COMPANY NAME=\"Fictional Traders\"><NAME TYPE=\"String\">Fictional Traders</NAME></COMPANY>"
        }
        _ => "",
    };
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>1</STATUS></HEADER><BODY><DATA>\
         <COLLECTION>{inner}</COLLECTION></DATA></BODY></ENVELOPE>"
    )
}

/// The server's gate: while `hold` is set, the `hold_at`th voucher request (counting the checks
/// for vouchers outside the period) waits; `held` counts the voucher requests that arrived.
#[derive(Default)]
struct Gate {
    hold: AtomicBool,
    hold_at: usize,
    held: AtomicUsize,
}

/// A loopback server answering as [`answer`], holding voucher requests while the gate says so.
fn serve(gate: Arc<Gate>) -> u16 {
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
            let request = String::from_utf8_lossy(&raw).into_owned();
            if request.contains("SVFROMDATE") {
                let n = gate.held.fetch_add(1, Ordering::SeqCst) + 1;
                while n == gate.hold_at && gate.hold.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            let body = answer(&request);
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

/// A screen at the choose step, its company file, and the gate of the server it found.
fn chosen(name: &str, hold_at: usize) -> (ImportScreen, AppCtx, Arc<Gate>, PathBuf) {
    let (worker, path) = new_company(name);
    let gate = Arc::new(Gate {
        hold: AtomicBool::new(true),
        hold_at,
        held: AtomicUsize::new(0),
    });
    let port = serve(Arc::clone(&gate));
    let mut screen = ImportScreen::new(date!(2026 - 11 - 21)).unwrap();
    screen.set_direct_form("127.0.0.1", &port.to_string(), "");
    screen.look_for_app(Some(&worker));
    wait(&mut screen, |s| {
        *s.wizard().detect_state() != DetectState::Checking
    });
    assert_eq!(screen.wizard().step(), Step::ChooseCompany);
    let app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    (screen, app, gate, path)
}

/// Waits until the read is held at the gate's voucher request.
fn held_at_vouchers(screen: &mut ImportScreen, gate: &Gate) {
    for _ in 0..4000 {
        screen.tick();
        if gate.held.load(Ordering::SeqCst) >= gate.hold_at {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the read never reached the vouchers");
}

/// derived from [`answer`]: every master part is read before the first voucher request; 2
/// groups, 2 ledgers, 1 voucher type, nothing else.
fn masters_read() -> Vec<PartCount> {
    MASTER_PARTS
        .iter()
        .map(|part| {
            let n = match *part {
                "Groups" | "Ledgers" => 2,
                "Voucher types" => 1,
                _ => 0,
            };
            PartCount {
                part,
                read: n,
                warnings: 0,
            }
        })
        .collect()
}

#[test]
fn the_read_shows_each_part_read_while_it_runs() {
    let (mut screen, mut app, gate, _path) = chosen("s47_read_counts", 1);
    frame(&mut screen, &mut app, key(Key::Enter));
    assert!(matches!(screen.step_pull(), StepPull::Reading));
    held_at_vouchers(&mut screen, &gate);
    assert_eq!(
        screen.read_counts(),
        Some(PullCounts {
            masters: masters_read(),
            ..PullCounts::default()
        })
    );
    // The mock's key bar while reading: Esc cancels.
    assert_eq!(keys(&screen), [("Esc".to_owned(), "Cancel".to_owned())]);
    gate.hold.store(false, Ordering::SeqCst);
    wait(&mut screen, |s| !matches!(s.step_pull(), StepPull::Reading));
    assert!(
        matches!(screen.step_pull(), StepPull::Mapped(_)),
        "{:?}",
        screen.step_pull()
    );
    // derived: the period's 12 windows of 31 days (1 Apr 2026 to 31 Mar 2027), no vouchers,
    // then the check for vouchers outside the period.
    let counts = screen.read_counts().unwrap();
    assert_eq!(counts.windows, 12);
    assert_eq!(counts.vouchers, 0);
    assert_eq!(counts.through, Some(date!(2027 - 03 - 31)));
    assert!(counts.vouchers_done && counts.outside_checked);
}

#[test]
fn esc_while_reading_cancels_writes_nothing_and_esc_goes_back_to_the_choice() {
    let (mut screen, mut app, gate, path) = chosen("s47_read_cancel", 1);
    frame(&mut screen, &mut app, key(Key::Enter));
    held_at_vouchers(&mut screen, &gate);
    let action = frame(&mut screen, &mut app, key(Key::Escape));
    assert!(matches!(action, ScreenAction::Stay));
    assert!(
        matches!(screen.step_pull(), StepPull::Cancelling),
        "{:?}",
        screen.step_pull()
    );
    // The request already sent finishes first; nothing else is offered meanwhile.
    assert_eq!(keys(&screen), Vec::<(String, String)>::new());
    gate.hold.store(false, Ordering::SeqCst);
    wait(&mut screen, |s| {
        !matches!(s.step_pull(), StepPull::Cancelling)
    });
    let StepPull::Cancelled(capture) = screen.step_pull() else {
        panic!("{:?}", screen.step_pull());
    };
    // The replies read so far stay beside the company file.
    assert_eq!(
        capture,
        &path.with_file_name("books.ledgerly.tally-capture")
    );
    assert!(capture.join("masters-01-groups.xml").exists());
    // derived: the first window was answered, then the read stopped: 1 accepted window.
    assert_eq!(screen.read_counts().map(|c| c.windows), Some(1));
    assert_eq!(keys(&screen), [("Esc".to_owned(), "Back".to_owned())]);
    frame(&mut screen, &mut app, key(Key::Escape));
    assert_eq!(screen.wizard().step(), Step::ChooseCompany);
    // Nothing was written, so the same company reads and maps again into the empty books.
    frame(&mut screen, &mut app, key(Key::Enter));
    wait(&mut screen, |s| !matches!(s.step_pull(), StepPull::Reading));
    let StepPull::Mapped(prepared) = screen.step_pull() else {
        panic!("{:?}", screen.step_pull());
    };
    // derived: two groups, two ledgers and one voucher type, each a change (as s46's test).
    assert_eq!(prepared.preview().events, 5);
}

#[test]
fn a_read_that_ends_after_esc_is_not_shown_as_the_map() {
    // Esc is pressed while the last request is out, so the read ends with a map anyway (no
    // request is left to stop before). derived: 12 voucher windows, then the checks before and
    // after the period; the 14th voucher request is the last. The map is dropped: the user asked
    // to cancel, so the screen says cancelled and nothing is written.
    let (mut screen, mut app, gate, _path) = chosen("s47_read_late", 14);
    frame(&mut screen, &mut app, key(Key::Enter));
    held_at_vouchers(&mut screen, &gate);
    frame(&mut screen, &mut app, key(Key::Escape));
    gate.hold.store(false, Ordering::SeqCst);
    wait(&mut screen, |s| {
        !matches!(s.step_pull(), StepPull::Cancelling)
    });
    assert!(
        matches!(screen.step_pull(), StepPull::Cancelled(_)),
        "{:?}",
        screen.step_pull()
    );
    assert_ne!(screen.wizard().step(), Step::Map);
    frame(&mut screen, &mut app, key(Key::Escape));
    assert_eq!(screen.wizard().step(), Step::ChooseCompany);
    // Nothing was written: the books still take the whole company (5 changes, as above).
    frame(&mut screen, &mut app, key(Key::Enter));
    wait(&mut screen, |s| !matches!(s.step_pull(), StepPull::Reading));
    let StepPull::Mapped(prepared) = screen.step_pull() else {
        panic!("{:?}", screen.step_pull());
    };
    assert_eq!(prepared.preview().events, 5);
}
