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

use std::collections::BTreeMap;
use std::time::Duration;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{
    DeductorDetails, DeductorIncomeTax, GovernmentDetails, TdsLedgerRole,
};
use ledgerly_api::tds::rules::{
    DeducteeType, DeductorOffice, DeductorStatus, NonResidentAnswers, PayeeAge, TdsNature,
};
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
    "50000".clone_into(&mut party_row.amount_text);
    if advance {
        party_row.refs = vec![RefDraft {
            kind_text: "Advance".to_owned(),
            name: "ADV-1".to_owned(),
            amount_text: "50000".to_owned(),
            due_text: String::new(),
        }];
    }
    // With no reference typed, the accepted details leave the whole amount On Account.
    party_row.bills_done = true;
    let mut bank_row = DraftRow::empty(DrCr::Cr);
    bank_row.ledger = Some(LedgerRef::Chosen(bank.id));
    bank_row.ledger_text.clone_from(&bank.name);
    "50000".clone_into(&mut bank_row.amount_text);
    // The account is the first line. Its transaction type is typed in the head in single entry
    // and on its own line in double entry.
    if double {
        "NEFT".clone_into(&mut bank_row.bank.mode);
    } else {
        "NEFT".clone_into(&mut s.draft_mut().mode_text);
    }
    s.draft_mut().rows = vec![bank_row, party_row];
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
    // Saving works the tax out first, as `submit::send_voucher` does.
    let v = match api.apply_tax_at_source(saved(&mut s, &books)).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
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

/// Runs frames in one egui context until `until` is painted or `limit` frames have run, pressing
/// Alt+J on the first frame when `press`.
fn frames(
    s: &mut VoucherEntryScreen,
    app: &mut AppCtx,
    until: &str,
    press: bool,
    limit: usize,
) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut painted = Vec::new();
    for i in 0..limit {
        let events = if press && i == 0 {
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
        if i > 0 && painted.iter().any(|p| p == until) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    painted
}

const MISSING_SHUT: &str = "This advance has no TDS answers. Press Alt+J to give them; until then a payment beyond what the party is owed cannot be saved.";
const MISSING_OPEN: &str = "Choose the nature of payment and say whether the amount has GST in it, to deduct tax on this advance.";

/// The sample company with TDS on and its party Shree Ganesh Traders a deductee.
fn tds_company(dir: &tempfile::TempDir) -> Api {
    let mut api = company(dir);
    let books = books_of(&api);
    let party = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name.starts_with("Shree Ganesh"))
        .unwrap()
        .id;
    let details = DeductorDetails {
        tan: "PNEF12345C".to_owned(),
        status: DeductorStatus::NotIndividualHuf,
        office: DeductorOffice::Other,
        responsible_name: "Asha Kulkarni".to_owned(),
        responsible_designation: "Director".to_owned(),
        buyer_years: BTreeMap::new(),
        bank: false,
        government_challan: None,
        government: GovernmentDetails::default(),
        seller_years: BTreeMap::new(),
        statement: Box::default(),
        income_tax: DeductorIncomeTax::default(),
    };
    assert_eq!(
        api.set_deductor_details(TaxKind::Tds, Some(&details))
            .unwrap(),
        Outcome::Value(())
    );
    let role = TdsLedgerRole::Deductee {
        deductee: DeducteeType::Firm,
        certificates: Vec::new(),
        age: PayeeAge::NotRecorded,
        non_filer_years: BTreeMap::new(),
        non_resident: NonResidentAnswers::default(),
    };
    assert_eq!(
        api.set_tds_ledger_role(party, Some(&role)).unwrap(),
        Outcome::Value(())
    );
    api
}

#[test]
fn alt_j_on_a_payment_to_a_deductee_opens_the_card_and_says_what_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let api = tds_company(&dir);
    let books = books_of(&api);
    let mut s = payment(&books, true, false);
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    // Once the engine has said TDS is on and the party is a deductee, the shut card says so.
    let shut = frames(&mut s, &mut app, MISSING_SHUT, false, 2000);
    assert!(shut.iter().any(|p| p == MISSING_SHUT), "{shut:?}");
    let painted = frames(&mut s, &mut app, MISSING_OPEN, true, 2000);
    for text in [
        "TDS on this advance",
        "Without GST",
        "With GST in it",
        MISSING_OPEN,
    ] {
        assert!(
            painted.iter().any(|p| p == text),
            "no \"{text}\" in {painted:?}"
        );
    }
}

#[test]
fn a_payment_where_tds_is_off_shows_no_note_and_alt_j_does_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let api = company(&dir);
    let books = books_of(&api);
    let mut s = payment(&books, true, false);
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let _warm = frames(&mut s, &mut app, MISSING_SHUT, false, 60);
    let painted = frames(&mut s, &mut app, MISSING_OPEN, true, 60);
    for text in [MISSING_SHUT, MISSING_OPEN, "TDS on this advance"] {
        assert!(
            !painted.iter().any(|p| p == text),
            "\"{text}\" painted with TDS off: {painted:?}"
        );
    }
}

#[test]
fn a_payment_to_a_party_that_is_not_a_deductee_shows_no_note_and_alt_j_does_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = tds_company(&dir);
    let books = books_of(&api);
    let party = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name.starts_with("Shree Ganesh"))
        .unwrap()
        .id;
    assert_eq!(
        api.set_tds_ledger_role(party, None).unwrap(),
        Outcome::Value(())
    );
    let mut s = payment(&books, true, false);
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let _warm = frames(&mut s, &mut app, MISSING_SHUT, false, 60);
    let painted = frames(&mut s, &mut app, MISSING_OPEN, true, 60);
    for text in [MISSING_SHUT, MISSING_OPEN, "TDS on this advance"] {
        assert!(
            !painted.iter().any(|p| p == text),
            "\"{text}\" painted for a party that is no deductee: {painted:?}"
        );
    }
}
