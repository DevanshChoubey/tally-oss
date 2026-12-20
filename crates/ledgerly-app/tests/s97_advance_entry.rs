//! Round s97: the GST details of an advance are entered on the receipt (Alt+J), kept with it and
//! shown again when it is altered (mock states `receipt.advance-details`, `receipt.advance-goods`,
//! `receipt.advance-rate-unknown`, `receipt.advance-missing`).
//!
//! provenance: derived. The text kept is `services;<rate>;<state code>`, `goods` or `none`
//! (`ledgerly_gst::advance`). Karnataka is state code 29 in the state table (`ledgerly-core`
//! `state.rs`). The receipt is 11,800.00 from Shree Ganesh Traders into the Saptagiri bank
//! account of the sample company, with the whole amount on an Advance reference ADV-1.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::Duration;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::{ADVANCE_KEY, Api, Command};
use ledgerly_app::screens::voucher_entry::{
    AdvanceSupply, AdvanceTaxChoice, DraftRow, LedgerRef, RefDraft, VoucherEntryScreen,
};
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

/// A receipt screen of 21 Nov 2026 with 11,800.00 on an Advance reference when `advance`, else On Account.
fn receipt(books: &Books, advance: bool) -> VoucherEntryScreen {
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Receipt)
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
    let mut bank_row = DraftRow::empty(DrCr::Dr);
    bank_row.ledger = Some(LedgerRef::Chosen(bank.id));
    bank_row.ledger_text.clone_from(&bank.name);
    "11800".clone_into(&mut bank_row.amount_text);
    let mut party_row = DraftRow::empty(DrCr::Cr);
    party_row.ledger = Some(LedgerRef::Chosen(party.id));
    party_row.ledger_text.clone_from(&party.name);
    "11800".clone_into(&mut party_row.amount_text);
    // A bill-wise party asks how the credit is settled: an advance, or On Account (no name).
    let (kind, name) = if advance {
        ("Advance", "ADV-1")
    } else {
        ("On Account", "")
    };
    party_row.refs = vec![RefDraft {
        kind_text: kind.to_owned(),
        name: name.to_owned(),
        amount_text: "11800".to_owned(),
        due_text: String::new(),
    }];
    party_row.bills_done = true;
    s.draft_mut().rows = vec![bank_row, party_row];
    "NEFT".clone_into(&mut s.draft_mut().mode_text);
    s
}

/// What saving the screen hands to the engine.
fn saved(s: &mut VoucherEntryScreen, books: &Books) -> Voucher {
    s.save(&books.masters);
    s.take_save_request()
        .unwrap_or_else(|| panic!("not saved: {:?}", s.error_text()))
}

fn kept(v: &Voucher) -> Option<&str> {
    v.rare.extra.get(ADVANCE_KEY).map(String::as_str)
}

#[test]
fn details_of_services_at_a_rate_are_kept_with_the_receipt() {
    let dir = tempfile::tempdir().unwrap();
    let books = books_of(&company(&dir));
    let mut s = receipt(&books, true);
    s.set_advance_tax(AdvanceTaxChoice::AtRate);
    s.set_advance_rate_text("18");
    s.set_advance_place_text("Karnataka");
    assert_eq!(kept(&saved(&mut s, &books)), Some("services;18;29"));
    // The code works as well as the name.
    let mut s = receipt(&books, true);
    s.set_advance_rate_text("5");
    s.set_advance_place_text("29");
    assert_eq!(kept(&saved(&mut s, &books)), Some("services;5;29"));
}

#[test]
fn goods_and_an_unknown_rate_and_no_tax_are_kept_as_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let books = books_of(&company(&dir));
    let mut s = receipt(&books, true);
    s.set_advance_supply(AdvanceSupply::Goods);
    assert_eq!(kept(&saved(&mut s, &books)), Some("goods"));
    let mut s = receipt(&books, true);
    s.set_advance_tax(AdvanceTaxChoice::NotKnown);
    s.set_advance_place_text("Karnataka");
    assert_eq!(kept(&saved(&mut s, &books)), Some("services;unknown;29"));
    let mut s = receipt(&books, true);
    s.set_advance_tax(AdvanceTaxChoice::NotTaxable);
    assert_eq!(kept(&saved(&mut s, &books)), Some("none"));
}

#[test]
fn details_not_entered_or_not_whole_keep_nothing_and_the_receipt_still_saves() {
    let dir = tempfile::tempdir().unwrap();
    let books = books_of(&company(&dir));
    let mut s = receipt(&books, true);
    assert_eq!(kept(&saved(&mut s, &books)), None);
    // A rate that is not between 0 and 100, or a place that is no state, is not kept.
    for (rate, place) in [("0", "Karnataka"), ("100", "Karnataka"), ("18", "Nowhere")] {
        let mut s = receipt(&books, true);
        s.set_advance_rate_text(rate);
        s.set_advance_place_text(place);
        assert_eq!(kept(&saved(&mut s, &books)), None, "{rate} {place}");
    }
}

#[test]
fn a_receipt_with_no_advance_reference_keeps_no_details() {
    let dir = tempfile::tempdir().unwrap();
    let books = books_of(&company(&dir));
    let mut s = receipt(&books, false);
    s.set_advance_supply(AdvanceSupply::Goods);
    assert_eq!(kept(&saved(&mut s, &books)), None);
}

#[test]
fn altering_a_receipt_shows_its_details_and_a_new_pick_replaces_them() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let books = books_of(&api);
    let mut s = receipt(&books, true);
    s.set_advance_rate_text("18");
    s.set_advance_place_text("Karnataka");
    let v = saved(&mut s, &books);
    let before: Vec<_> = books.vouchers.keys().copied().collect();
    assert!(matches!(
        api.execute(Command::PostVoucher(v)).unwrap(),
        Outcome::Value(_)
    ));
    let books = books_of(&api);
    let id = *books.vouchers.keys().find(|k| !before.contains(k)).unwrap();
    let mut alter = VoucherEntryScreen::alter(&books, id, fy())
        .unwrap()
        .value()
        .unwrap();
    // Untouched, saving gives the stored voucher back.
    assert_eq!(saved(&mut alter, &books), *books.vouchers.get(&id).unwrap());
    alter.set_advance_rate_text("5");
    assert_eq!(kept(&saved(&mut alter, &books)), Some("services;5;29"));
    // Half-typed details do not leave the stored ones behind: the return asks for them again.
    let mut alter = VoucherEntryScreen::alter(&books, id, fy())
        .unwrap()
        .value()
        .unwrap();
    alter.set_advance_rate_text("");
    assert_eq!(kept(&saved(&mut alter, &books)), None);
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
fn alt_j_on_a_receipt_opens_the_card_and_says_what_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let api = company(&dir);
    let books = books_of(&api);
    let mut s = receipt(&books, true);
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let missing =
        "Until these are entered, the tax on this advance is missing from GSTR-1 and GSTR-3B.";
    let painted = frames(&mut s, &mut app, missing);
    for text in ["GST on this advance", "Services", "Goods", missing] {
        assert!(
            painted.iter().any(|p| p == text),
            "no \"{text}\" in {painted:?}"
        );
    }
}
