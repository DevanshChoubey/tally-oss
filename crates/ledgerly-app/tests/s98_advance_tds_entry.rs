//! Round s98: the nature of payment and the GST answer of an advance payment are entered on the
//! payment (Alt+J), kept with it and shown again when it is altered (mock states
//! `payment.advance-tds`, `payment.advance-tds-below` and `payment.advance-tds-gst`).
//!
//! provenance: derived. The text kept is the JSON of `ledgerly_api::tds::voucher::AdvanceTds`:
//! `{"nature":"contractor","includes_gst":false}` (the nature's stored code is `contractor`,
//! `ledgerly_tds::TdsNature::code`). The payment is 50,000.00 from the Saptagiri bank account to
//! Shree Ganesh Traders of the sample company, the whole amount on an Advance reference ADV-1.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::Duration;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::tds::rules::TdsNature;
use ledgerly_api::tds::voucher::ADVANCE_TDS_KEY;
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::voucher_entry::{DraftRow, LedgerRef, RefDraft, VoucherEntryScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, DrCr, FinancialYear, Outcome};
use ledgerly_model::{BaseVoucherKind, Books, Voucher};
use time::OffsetDateTime;
use time::macros::date;

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn books_of(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn company(dir: &tempfile::TempDir) -> Api {
    ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap()
}

/// A payment screen of 21 Nov 2026 with 50,000.00 to the party, on an Advance reference ADV-1
/// when `advance`; `double` types it in double entry.
fn payment(books: &Books, advance: bool, double: bool) -> VoucherEntryScreen {
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap()
        .id;
    let mut s = VoucherEntryScreen::open(books, type_id, fy(), date!(2026 - 11 - 21))
        .unwrap()
        .value()
        .unwrap();
    let named = |name: &str| {
        books
            .masters
            .ledgers
            .values()
            .find(|l| l.name.starts_with(name))
            .unwrap()
    };
    let (bank, party) = (named("Saptagiri"), named("Shree Ganesh"));
    let mut party_row = DraftRow::empty(DrCr::Dr);
    party_row.ledger = Some(LedgerRef::Chosen(party.id));
    party_row.ledger_text.clone_from(&party.name);
    party_row.amount_text = "50000".to_owned();
    if advance {
        party_row.refs = vec![RefDraft {
            kind_text: "Advance".to_owned(),
            name: "ADV-1".to_owned(),
            amount_text: "50000".to_owned(),
            due_text: String::new(),
        }];
        party_row.bills_done = true;
    }
    let mut bank_row = DraftRow::empty(DrCr::Cr);
    bank_row.ledger = Some(LedgerRef::Chosen(bank.id));
    bank_row.ledger_text.clone_from(&bank.name);
    bank_row.amount_text = "50000".to_owned();
    s.draft_mut().rows = vec![party_row, bank_row];
    s.draft_mut().double_entry = double;
    s
}

/// What saving the screen hands to the engine.
fn saved(s: &mut VoucherEntryScreen, books: &Books) -> Voucher {
    s.save(&books.masters);
    s.take_save_request()
        .unwrap_or_else(|| panic!("not saved: {:?}", s.error_text()))
}

fn kept(v: &Voucher) -> Option<&str> {
    v.rare.extra.get(ADVANCE_TDS_KEY).map(String::as_str)
}

const CONTRACTOR_WITHOUT_GST: &str = r#"{"nature":"contractor","includes_gst":false}"#;

#[test]
fn the_answers_are_kept_with_the_payment_in_single_and_double_entry() {
    let dir = tempfile::tempdir().unwrap();
    let books = books_of(&company(&dir));
    for double in [false, true] {
        let mut s = payment(&books, true, double);
        s.set_advance_tds_nature(TdsNature::Contractor);
        s.set_advance_tds_includes_gst(false);
        assert_eq!(
            kept(&saved(&mut s, &books)),
            Some(CONTRACTOR_WITHOUT_GST),
            "double entry {double}"
        );
    }
}

#[test]
fn answers_not_whole_or_without_an_advance_reference_keep_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let books = books_of(&company(&dir));
    let mut s = payment(&books, true, false);
    s.set_advance_tds_nature(TdsNature::Contractor);
    assert_eq!(kept(&saved(&mut s, &books)), None);
    let mut s = payment(&books, true, false);
    s.set_advance_tds_includes_gst(false);
    assert_eq!(kept(&saved(&mut s, &books)), None);
    let mut s = payment(&books, false, false);
    s.set_advance_tds_nature(TdsNature::Contractor);
    s.set_advance_tds_includes_gst(false);
    assert_eq!(kept(&saved(&mut s, &books)), None);
}

/// A company with no TDS setup keeps no answers about tax on an advance: the engine takes the
/// field off when it posts (`Api::apply_tds`, a voucher with no nature of payment is returned
/// without it), so altering the payment starts from none, and a new pick is kept again.
#[test]
fn altering_a_payment_in_a_company_without_tds_starts_with_no_answers() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let books = books_of(&api);
    let mut s = payment(&books, true, false);
    s.set_advance_tds_nature(TdsNature::Contractor);
    s.set_advance_tds_includes_gst(false);
    let v = saved(&mut s, &books);
    let before: Vec<_> = books.vouchers.keys().copied().collect();
    assert!(matches!(
        api.execute(Command::PostVoucher(v)).unwrap(),
        Outcome::Value(_)
    ));
    let books = books_of(&api);
    let id = *books.vouchers.keys().find(|k| !before.contains(k)).unwrap();
    assert_eq!(kept(books.vouchers.get(&id).unwrap()), None);
    let mut alter = VoucherEntryScreen::alter(&books, id, fy())
        .unwrap()
        .value()
        .unwrap();
    // Untouched, saving gives the stored voucher back.
    assert_eq!(saved(&mut alter, &books), *books.vouchers.get(&id).unwrap());
    alter.set_advance_tds_nature(TdsNature::ProfessionalFees);
    alter.set_advance_tds_includes_gst(false);
    assert_eq!(
        kept(&saved(&mut alter, &books)),
        Some(r#"{"nature":"professional_fees","includes_gst":false}"#)
    );
}

/// The painted texts of one frame.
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

/// Runs frames in one egui context, pressing Alt+J on the second, until `until` is painted.
fn frames(s: &mut VoucherEntryScreen, app: &mut AppCtx, until: &str) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut painted = Vec::new();
    for i in 0..2000 {
        let events = if i == 1 {
            vec![Event::Key {
                key: Key::J,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::ALT,
            }]
        } else {
            Vec::new()
        };
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
            )),
            events,
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _stay: ScreenAction = s.ui(ui, app);
        });
        painted = texts(&out.shapes);
        out.drop_without_applying_deltas();
        if i > 1 && painted.iter().any(|p| p == until) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    painted
}

#[test]
fn alt_j_on_a_payment_opens_the_card_and_says_what_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let api = company(&dir);
    let books = books_of(&api);
    let mut s = payment(&books, true, false);
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let missing = "Choose the nature of payment and say whether the amount has GST in it, to deduct tax on this advance.";
    let painted = frames(&mut s, &mut app, missing);
    for text in [
        "TDS on this advance",
        "Without GST",
        "With GST in it",
        missing,
    ] {
        assert!(
            painted.iter().any(|p| p == text),
            "no \"{text}\" in {painted:?}"
        );
    }
}
