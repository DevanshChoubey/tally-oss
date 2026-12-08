//! S26 cp8: the deductor's other income tax details on the TDS and TCS screen's details tab
//! (mock `tds.details`) and, read-only, in the payroll settings' income tax section.
//!
//! provenance: derived from <https://help.tallysolutions.com/enabling-payroll-in-tallyprime-tally/>
//! (read 2026-11-30), whose income tax section lists the TAN, TAN registration number, income tax
//! circle/ward, deductor type, deductor branch/division, person responsible, son/daughter of,
//! designation and PAN. S27's form keeps the branch/division and the responsible person's PAN
//! under "For the statement file"; the other fields come in the help's order before it.
//!
//! Test first: with `DetailsForm` carrying the three new fields but neither drawing nor seeding
//! them, and the save writing `DeductorIncomeTax::default()`, `cargo nextest run -p ledgerly-app
//! --test s26_payroll_deductor_screen` failed `the_details_tab_shows_the_income_tax_fields`,
//! `an_untouched_details_save_keeps_every_field`, `typed_income_tax_fields_are_saved` and
//! `a_pan_of_the_wrong_shape_shows_the_apis_refusal` on their assertions, and with the payroll
//! settings' income tax line unchanged, `the_payroll_settings_show_the_five_income_tax_fields`
//! and `the_payroll_settings_say_which_income_tax_fields_are_not_recorded` failed on theirs:
//! `$TMPDIR/cp8b2-fail-2.log`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{DeductorDetails, DeductorIncomeTax, StatementContact};
use ledgerly_app::screens::payroll::PayrollScreen;
use ledgerly_app::screens::tds::{TdsFeed, TdsScreen, TdsTab};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Outcome, StateCode};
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

fn path(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    path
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

/// Runs frames until the screen is settled; `events` go in one frame. Returns what the last
/// frame painted.
fn settle(screen: &mut TdsScreen, app: &mut AppCtx, events: &[Event]) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut painted = Vec::new();
    let mut delivered = events.is_empty();
    for _ in 0..2000 {
        let send = !delivered && !screen.busy();
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 2400.0),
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

/// Every field recorded, S27's statement contact included (the responsible person's country,
/// which the form does not show, too). The values are fictional; the PAN has a PAN's shape.
fn recorded(base: DeductorDetails) -> DeductorDetails {
    DeductorDetails {
        statement: Box::new(StatementContact {
            branch: "Satara works".to_owned(),
            email: "accounts@fictional.example".to_owned(),
            phone_country: "91".to_owned(),
            phone: "2027120000".to_owned(),
            responsible_pan: "ABCPP1234D".to_owned(),
            responsible_address: vec!["7 Lake View".to_owned(), "Satara".to_owned()],
            responsible_state: Some(StateCode::new(27).unwrap()),
            responsible_pin: "415001".to_owned(),
            responsible_email: "meera@fictional.example".to_owned(),
            responsible_country: "India".to_owned(),
            responsible_phone_country: "91".to_owned(),
            responsible_mobile: "9800000002".to_owned(),
        }),
        income_tax: DeductorIncomeTax {
            tan_registration: "PNE/2026/0451".to_owned(),
            circle_ward: "Ward 3(1), Pune".to_owned(),
            responsible_parent: "Vasant Patwardhan".to_owned(),
        },
        ..base
    }
}

/// The TDS sample with every detail recorded, on the details tab.
fn on_details(name: &str) -> (TdsScreen, AppCtx, Vec<String>) {
    let mut api = ledgerly_sample::tds::create_tds(
        &path(name),
        Clock::Fixed(datetime!(2026-11-21 04:30 UTC)),
    )
    .unwrap();
    let d = recorded(api.deductor_details(TaxKind::Tds).unwrap().unwrap());
    assert_eq!(
        api.set_deductor_details(TaxKind::Tds, Some(&d)).unwrap(),
        Outcome::Value(())
    );
    let mut app = app(api);
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    assert_eq!(s.tab(), TdsTab::Details);
    (s, app, painted)
}

fn details(s: &TdsScreen) -> DeductorDetails {
    match s.feed() {
        TdsFeed::Ready(data) => data.details.clone(),
        other @ (TdsFeed::Loading | TdsFeed::NotEnabled { .. } | TdsFeed::Failed(_)) => {
            panic!("no details: {other:?}")
        }
    }
}

#[test]
fn the_details_tab_shows_the_income_tax_fields() {
    let (_s, _app, painted) = on_details("s26_deductor_shown.ledgerly");
    for text in [
        "TAN registration number",
        "PNE/2026/0451",
        "Income tax circle/ward",
        "Ward 3(1), Pune",
        "Son/daughter of",
        "Vasant Patwardhan",
        "Branch or division",
        "Satara works",
        "Responsible person's PAN",
        "ABCPP1234D",
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    // provenance: derived, the help's order, with S27's statement section (branch/division
    // and PAN) after the person responsible's designation.
    let order = [
        "TAN",
        "TAN registration number",
        "Income tax circle/ward",
        "Deductor type",
        "Person responsible",
        "Son/daughter of",
        "Designation",
        "For the statement file",
        "Branch or division",
        "Responsible person's PAN",
    ];
    let at: Vec<Option<usize>> = order
        .iter()
        .map(|label| painted.iter().position(|p| p == label))
        .collect();
    assert!(
        at.iter().all(Option::is_some) && at.windows(2).all(|w| w[0] < w[1]),
        "labels out of order: {:?} in {painted:?}",
        order.iter().zip(&at).collect::<Vec<_>>()
    );
}

#[test]
fn an_untouched_details_save_keeps_every_field() {
    let (mut s, mut app, _) = on_details("s26_deductor_untouched.ledgerly");
    let before = details(&s);
    assert_eq!(before.income_tax.circle_ward, "Ward 3(1), Pune");
    assert_eq!(before.statement.responsible_country, "India");
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Details saved."));
    settle(&mut s, &mut app, &[]);
    assert_eq!(details(&s), before);
}

#[test]
fn typed_income_tax_fields_are_saved() {
    let (mut s, mut app, _) = on_details("s26_deductor_typed.ledgerly");
    let before = details(&s);
    " PNE/2026/0999 ".clone_into(&mut s.details_mut().tan_registration);
    "Ward 5(2), Satara".clone_into(&mut s.details_mut().circle_ward);
    "Ramesh Patwardhan".clone_into(&mut s.details_mut().parent);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Details saved."));
    settle(&mut s, &mut app, &[]);
    // provenance: derived, the typed text trimmed; every other field as stored.
    let expected = DeductorDetails {
        income_tax: DeductorIncomeTax {
            tan_registration: "PNE/2026/0999".to_owned(),
            circle_ward: "Ward 5(2), Satara".to_owned(),
            responsible_parent: "Ramesh Patwardhan".to_owned(),
        },
        ..before
    };
    assert_eq!(details(&s), expected);
}

#[test]
fn a_pan_of_the_wrong_shape_shows_the_apis_refusal() {
    let (mut s, mut app, _) = on_details("s26_deductor_bad_pan.ledgerly");
    let before = details(&s);
    "ABCPP12345".clone_into(&mut s.details_mut().responsible_pan);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    // provenance: derived, the API's refusal (`Api::set_deductor_details`), the shape of a
    // PAN, in the screen's words for a refusal (`unsupported_message`).
    assert_eq!(
        s.notice(),
        Some(
            "Not supported yet: Responsible person's PAN (a PAN is 5 capital letters, 4 digits and 1 capital letter)"
        )
    );
    settle(&mut s, &mut app, &[]);
    assert_eq!(details(&s), before);
}

/// The payroll sample with `d` as its TDS details, on the Masters tab (payroll settings), and
/// then on the settings form (Ctrl+Enter). Returns what each painted.
fn payroll_settings(name: &str, d: &DeductorDetails) -> (Vec<String>, Vec<String>) {
    let clock = Clock::Fixed(time::OffsetDateTime::UNIX_EPOCH);
    let mut api = ledgerly_sample::payroll::create_payroll(&path(name), clock).unwrap();
    assert_eq!(
        api.set_deductor_details(TaxKind::Tds, Some(d)).unwrap(),
        Outcome::Value(())
    );
    let mut app = app(api);
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle_payroll(&mut s, &mut app, &[]);
    let list = settle_payroll(&mut s, &mut app, &[key(Key::Num7, Modifiers::NONE)]);
    let form = settle_payroll(&mut s, &mut app, &[key(Key::Enter, Modifiers::COMMAND)]);
    (list, form)
}

/// As [`settle`], for the payroll screen.
fn settle_payroll(s: &mut PayrollScreen, app: &mut AppCtx, events: &[Event]) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut painted = Vec::new();
    let mut delivered = events.is_empty();
    for _ in 0..2000 {
        let send = !delivered && !s.busy();
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 2400.0),
            )),
            events: if send { events.to_vec() } else { Vec::new() },
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _stay = s.ui(ui, app);
        });
        painted = texts(&out.shapes);
        out.drop_without_applying_deltas();
        if send {
            delivered = true;
            continue;
        }
        if delivered && !s.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    painted
}

fn payroll_deductor() -> DeductorDetails {
    DeductorDetails {
        tan: "PNEK04512E".to_owned(),
        status: ledgerly_api::tds::rules::DeductorStatus::NotIndividualHuf,
        office: ledgerly_api::tds::rules::DeductorOffice::Other,
        responsible_name: "Meera Shah".to_owned(),
        responsible_designation: "Accounts Manager".to_owned(),
        statement: Box::default(),
        buyer_years: std::collections::BTreeMap::new(),
        seller_years: std::collections::BTreeMap::new(),
        bank: false,
        government_challan: None,
        government: ledgerly_api::tds::masters::GovernmentDetails::default(),
        income_tax: DeductorIncomeTax::default(),
    }
}

#[test]
fn the_payroll_settings_show_the_five_income_tax_fields() {
    let d = recorded(payroll_deductor());
    let (list, form) = payroll_settings("s26_deductor_payroll.ledgerly", &d);
    // provenance: derived, the fields above under the TDS details form's labels, in the help's
    // order (TAN registration number, circle/ward, branch/division, son/daughter of, PAN).
    let also = "Also recorded there: TAN registration number PNE/2026/0451 · Income tax circle/ward Ward 3(1), Pune · Branch or division Satara works · Son/daughter of Vasant Patwardhan · Responsible person's PAN ABCPP1234D.";
    assert!(
        form.iter().any(|p| p == "Company account group code"),
        "Ctrl+Enter did not open the settings form: {form:?}"
    );
    for (what, painted) in [("list", &list), ("form", &form)] {
        assert!(
            painted.iter().any(|p| p.contains(also)),
            "no \"{also}\" on the {what}: {painted:?}"
        );
    }
}

#[test]
fn the_payroll_settings_say_which_income_tax_fields_are_not_recorded() {
    let mut d = recorded(payroll_deductor());
    d.income_tax.circle_ward = String::new();
    d.statement.responsible_pan = String::new();
    let (list, _form) = payroll_settings("s26_deductor_payroll_empty.ledgerly", &d);
    // provenance: derived, an empty field named as not recorded, never left out or filled.
    let also = "Also recorded there: TAN registration number PNE/2026/0451 · Income tax circle/ward not recorded · Branch or division Satara works · Son/daughter of Vasant Patwardhan · Responsible person's PAN not recorded.";
    assert!(
        list.iter().any(|p| p.contains(also)),
        "no \"{also}\" in {list:?}"
    );
}
