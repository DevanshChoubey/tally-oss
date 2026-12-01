//! S27: the TDS screen's Form 27Q / Form 144 view (mock `tds.return-abroad`,
//! `tds.statement-abroad`, `tds.statement-27q`, design/mock-v2/index.html `SCREENS.tds`): N on
//! the return tab shows the quarter's rows for parties outside India, and Ctrl+E there asks the
//! questions the non-resident file needs.
//!
//! Provenance: `derived`, as in `ledgerly-api/tests/s27_non_resident_statement.rs`: Shah
//! Builders (a firm) in the United Arab Emirates, other income, 1,00,000.00 x 30% = 30,000.00
//! income-tax, surcharge nil, cess 4% = 1,200.00 (Part II of the First Schedule to the Finance
//! Act 2025, read 2026-12-01 on incometaxindia.gov.in). 14 Aug 2025 is quarter 2 of 2025-26, the
//! quarter the tab shows on 21 Nov 2025, under the 1961 Act, so the form is Form 27Q and its
//! challan record carries the challan's own split (Protean's 27Q format version 7.5, CD fields 22
//! to 24, read 2026-12-01). The second test uses the sample's Form 144 quarter (crates/
//! ledgerly-sample/src/tds.rs `create_tds_abroad_return`), whose challan record has no split.
//!
//! Written with the screen code, so break-checked rather than seen failing first (each check
//! listed in the commit message).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s25_tds_fixture/mod.rs"]
mod s25_tds_fixture;

use std::collections::BTreeMap;
use std::path::PathBuf;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{DeductorDetails, StatementContact};
use ledgerly_api::tds::rules::{NonResidentAnswers, NonResidentIncome};
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::tds::{TdsScreen, TdsTab};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Outcome, Pan, StateCode, VoucherId};
use ledgerly_model::{Address, Company};
use s25_tds_fixture::*;
use time::macros::{date, datetime};

fn texts(shapes: &[ClippedShape]) -> Vec<String> {
    fn walk(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(t) => out.push(t.galley.text().to_owned()),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            Shape::Noop
            | Shape::Circle(_)
            | Shape::Ellipse(_)
            | Shape::LineSegment { .. }
            | Shape::Path(_)
            | Shape::Rect(_)
            | Shape::Mesh(_)
            | Shape::QuadraticBezier(_)
            | Shape::CubicBezier(_)
            | Shape::Band(_)
            | Shape::Callback(_) => {}
        }
    }
    let mut out = Vec::new();
    for clipped in shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

fn app(api: Api) -> AppCtx {
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    }
}

fn key(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn plain(k: Key) -> Event {
    key(k, Modifiers::NONE)
}

fn ctrl(k: Key) -> Event {
    key(k, Modifiers::COMMAND)
}

/// Runs frames until the screen has its figures; `events` go in one frame, then frames run until
/// the screen is settled again. Returns what the last frame painted.
fn settle(screen: &mut TdsScreen, app: &mut AppCtx, events: &[Event]) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut painted = Vec::new();
    let mut delivered = events.is_empty();
    for _ in 0..2000 {
        let send = !delivered && !screen.busy();
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 2000.0),
            )),
            events: if send { events.to_vec() } else { Vec::new() },
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _stay = screen.ui(ui, app);
        });
        painted = texts(&out.shapes);
        out.drop_without_applying_deltas();
        if send {
            delivered = true;
            continue;
        }
        if delivered && !screen.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    painted
}

fn has(painted: &[String], text: &str) -> bool {
    painted.iter().any(|p| p == text)
}

fn full_company() -> Company {
    let mut c = company();
    c.pan = Some(Pan::parse("AABCF1234E").unwrap());
    c.address = Address {
        lines: vec!["Plot 4, MIDC Bhosari".to_owned()],
        pincode: Some("411026".to_owned()),
        state: Some(StateCode::new(27).unwrap()),
        country: String::new(),
    };
    c
}

fn full_details() -> DeductorDetails {
    DeductorDetails {
        buyer_years: BTreeMap::new(),
        bank: false,
        statement: Box::new(StatementContact {
            branch: "Pune works".to_owned(),
            email: "accounts@fictional.example".to_owned(),
            phone_country: "91".to_owned(),
            phone: "2027120000".to_owned(),
            responsible_pan: "ABCPK1234D".to_owned(),
            responsible_address: vec!["7 Lake View".to_owned()],
            responsible_state: Some(StateCode::new(27).unwrap()),
            responsible_pin: "411001".to_owned(),
            responsible_email: "asha@fictional.example".to_owned(),
            responsible_country: String::new(),
            responsible_phone_country: "91".to_owned(),
            responsible_mobile: "9800000001".to_owned(),
        }),
        ..deductor()
    }
}

/// Shah Builders in the United Arab Emirates, answered for s.195: a contract bill of 1,00,000.00
/// on 14 Aug 2025, paid with challan 00123 at BSR 0510308 on 6 Sep 2025.
fn abroad_2025() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file_with(&full_company(), &full_details());
    let books = api.books().unwrap().value().unwrap().clone();
    let mut ledger = books.masters.ledgers.get(&BUILDER).unwrap().clone();
    "United Arab Emirates".clone_into(&mut ledger.party.as_mut().unwrap().address.country);
    match api.execute(Command::AlterLedger(ledger)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let answers = NonResidentAnswers {
        income: Some(NonResidentIncome::OtherIncome),
        treaty_claimed: Some(false),
        within_surcharge_threshold: Some(true),
    };
    assert_eq!(
        api.set_tds_non_resident(BUILDER, answers).unwrap(),
        Outcome::Value(())
    );
    let on = date!(2025 - 08 - 14);
    let paid = date!(2025 - 09 - 06);
    let v = applied(&api, journal(1, on, CONTRACT, BUILDER, 100_000));
    post(&mut api, v);
    let Outcome::Value(payment) = api
        .stat_payment_draft(TaxKind::Tds, on, on, BANK, paid, VoucherId(2))
        .unwrap()
    else {
        panic!()
    };
    post(&mut api, payment);
    api.set_challan(VoucherId(2), "0510308", "00123", paid)
        .unwrap();
    api.set_clock(Clock::Fixed(datetime!(2025-11-21 04:30 UTC)));
    (dir, api)
}

/// Answers every yes or no of the open form: no earlier statement, no address changed, the
/// opting-out answers given, and the one deductee opted out.
fn answered(s: &mut TdsScreen) -> &mut ledgerly_app::screens::tds::StatementQuestions {
    let f = s.statement_form_mut().unwrap();
    f.earlier_regular = Some(false);
    f.address_changed = Some(false);
    f.responsible_address_changed = Some(false);
    f.collectees_confirmed = Some(true);
    f.opted_out[0].2 = Some(true);
    f
}

/// The written file's records, each split into its fields.
fn records(path: &std::path::Path) -> Vec<Vec<String>> {
    std::fs::read_to_string(path)
        .unwrap()
        .split("\r\n")
        .filter(|l| !l.is_empty())
        .map(|l| l.split('^').map(str::to_owned).collect())
        .collect()
}

#[test]
fn n_on_the_return_tab_shows_the_form_27q_rows() {
    let (_dir, api) = abroad_2025();
    let mut app = app(api);
    let mut s = TdsScreen::new(date!(2025 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let residents = settle(&mut s, &mut app, &[plain(Key::Num3)]);
    assert_eq!(s.tab(), TdsTab::Return);
    assert!(!s.abroad());
    assert!(
        has(
            &residents,
            "N shows Form 27Q: TDS on sums to parties outside India."
        ),
        "{residents:?}"
    );
    assert!(!has(&residents, "United Arab Emirates"), "{residents:?}");

    let abroad = settle(&mut s, &mut app, &[plain(Key::N)]);
    assert!(s.abroad());
    for text in [
        "United Arab Emirates",
        "30,000.00",
        "1,200.00",
        "Form 27Q holds TDS on sums to parties outside India; Form 26Q holds the rest.",
        "N shows Form 26Q.",
    ] {
        assert!(has(&abroad, text), "no \"{text}\" in {abroad:?}");
    }
}

/// The one test of this file that answers a save dialog, so no other test takes its answer.
#[test]
fn ctrl_e_on_form_27q_asks_the_challan_split() {
    let (dir, api) = abroad_2025();
    let mut app = app(api);
    let mut s = TdsScreen::new(date!(2025 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[plain(Key::Num3)]);
    settle(&mut s, &mut app, &[plain(Key::N)]);
    let form = settle(&mut s, &mut app, &[ctrl(Key::E)]);
    for text in [
        "Statement file, Form 27Q, July to September 2025",
        "The opting-out answers below are given for every deductee of the quarter",
        "Challan 00123 of 6 Sep 2025: as the challan shows it, in whole rupees",
    ] {
        assert!(has(&form, text), "no \"{text}\" in {form:?}");
    }
    let f = s.statement_form_mut().unwrap();
    assert_eq!(f.opted_out.len(), 1);
    assert_eq!(f.opted_out[0].1, "Shah Builders");
    assert_eq!(f.splits.len(), 1);
    assert_eq!(f.splits[0].payment, VoucherId(2));
    // Nothing is filled in from the rows: the split is what the challan shows.
    assert_eq!(
        (
            f.splits[0].income_tax.as_str(),
            f.splits[0].surcharge.as_str(),
            f.splits[0].cess.as_str()
        ),
        ("", "", "")
    );

    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(s.notice(), Some("Answer each question first."));

    let f = answered(&mut s);
    "30000".clone_into(&mut f.splits[0].income_tax);
    "nil".clone_into(&mut f.splits[0].surcharge);
    "1200".clone_into(&mut f.splits[0].cess);
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(
        s.notice(),
        Some(
            "Type each challan's income-tax, surcharge and cess in rupees, as the challan shows \
             them."
        )
    );

    "0".clone_into(&mut s.statement_form_mut().unwrap().splits[0].surcharge);
    let target = dir.path().join("s27_27q_screen.txt");
    ledgerly_app::ui::dialogs::script_save_file(target.clone());
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    let shown = ledgerly_app::ui::shown_path::shown_path(&target);
    assert_eq!(
        s.notice(),
        Some(
            format!(
                "Statement file written to {shown}. Check it with the file validation utility \
                 before filing."
            )
            .as_str()
        )
    );
    let records = records(&target);
    let cd = records.iter().find(|r| r[1] == "CD").unwrap();
    // CD fields 22 to 24: the split as typed.
    assert_eq!(
        (cd[21].as_str(), cd[22].as_str(), cd[23].as_str()),
        ("30000.00", "0.00", "1200.00")
    );
    let dd = records.iter().find(|r| r[1] == "DD").unwrap();
    // DD field 33: the section, 195; field 38: the country, 264 for the UAE.
    assert_eq!((dd[32].as_str(), dd[37].as_str()), ("195", "264"));
}

#[test]
fn form_144_asks_the_confirmation_but_no_challan_split() {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("s27_144_screen.ledgerly");
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::tds::create_tds_abroad_return(
        &path,
        Clock::Fixed(datetime!(2026-11-21 04:30 UTC)),
    )
    .unwrap();
    let mut app = app(api);
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[plain(Key::Num3)]);
    let abroad = settle(&mut s, &mut app, &[plain(Key::N)]);
    for text in [
        "Al Noor Fabrication LLC",
        "United Arab Emirates",
        "15,000.00",
        "600.00",
        "Form 144 holds TDS on sums to parties outside India; Form 140 holds the rest.",
    ] {
        assert!(has(&abroad, text), "no \"{text}\" in {abroad:?}");
    }
    let form = settle(&mut s, &mut app, &[ctrl(Key::E)]);
    assert!(
        has(&form, "Statement file, Form 144, July to September 2026"),
        "{form:?}"
    );
    assert!(
        has(
            &form,
            "The opting-out answers below are given for every deductee of the quarter"
        ),
        "{form:?}"
    );
    let f = s.statement_form_mut().unwrap();
    assert!(
        f.splits.is_empty(),
        "Form 144's challan record has no split"
    );
    assert_eq!(f.opted_out.len(), 1);
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(s.notice(), Some("Answer each question first."));

    // T toggles TDS and TCS; back on TDS the residents' list shows again.
    let painted = settle(&mut s, &mut app, &[plain(Key::Escape)]);
    assert!(s.statement_form_mut().is_none(), "{painted:?}");
    settle(&mut s, &mut app, &[plain(Key::N)]);
    assert!(!s.abroad());
}
