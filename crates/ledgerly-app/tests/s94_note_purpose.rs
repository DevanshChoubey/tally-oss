//! Round s94: the delivery note screen picks what the goods move for, an alteration keeps it, and
//! a note saved without one opens and saves back as it was (mock state `stock-note.purpose`).
//!
//! provenance: derived. The four purposes are the rows 9 to 12 of GSTR-1 Table 13 (the form
//! GSTR-1, CGST Rules Part B, read 2026-12-20). An untouched alteration is the stored voucher
//! exactly (`s33_stock_alteration.rs`); amounts are quantity times rate: 2 x 1,450.00 =
//! 2,900.00 = 290000 paise, and 1 x 1,450.00 = 145000 paise.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::stock_note::{NoteKind, NoteRow, StockNoteScreen};
use ledgerly_core::{Clock, FinancialYear, GodownId, Outcome, Paise, VoucherId};
use ledgerly_model::{Books, DeliveryPurpose, Voucher};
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

/// The sample company with a second godown, the Store Room.
fn company(dir: &tempfile::TempDir) -> Api {
    let mut api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let books = books_of(&api);
    let next = books.masters.godowns.keys().map(|g| g.0).max().unwrap() + 1;
    api.execute(Command::CreateGodown(ledgerly_model::Godown {
        id: GodownId(next),
        name: "Store Room".to_owned(),
        parent: None,
        tally: None,
        gst_place: None,
    }))
    .unwrap();
    api
}

/// Posts `v` and gives the id the engine stored it under.
fn post(api: &mut Api, v: Voucher) -> VoucherId {
    let before: Vec<VoucherId> = books_of(api).vouchers.keys().copied().collect();
    let out = api.execute(Command::PostVoucher(v)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    *books_of(api)
        .vouchers
        .keys()
        .find(|id| !before.contains(id))
        .unwrap()
}

fn note_screen(books: &Books, kind: NoteKind) -> StockNoteScreen {
    match StockNoteScreen::open(books, kind, fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn note_row(books: &Books, item: &str, tracking: &str, qty: &str, rate: &str) -> NoteRow {
    let item = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with(item))
        .unwrap();
    let godown = books
        .masters
        .godowns
        .values()
        .find(|d| d.name == "Main Location")
        .unwrap();
    NoteRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        tracking_text: tracking.to_owned(),
        godown: Some(godown.id),
        godown_text: godown.name.clone(),
        qty_text: qty.to_owned(),
        rate_text: rate.to_owned(),
        ..NoteRow::default()
    }
}

fn with_party(s: &mut StockNoteScreen, books: &Books, name: &str) {
    let party = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap();
    s.draft.party = Some(party.id);
    s.draft.party_text.clone_from(&party.name);
}

fn open_note(books: &Books, id: VoucherId) -> StockNoteScreen {
    match StockNoteScreen::alter(books, id, fy()).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("refused: {}", u.reason),
    }
}

/// Alters `v` through the engine: `Ok` when it took the change, otherwise the engine's reason.
fn alter_through(api: &mut Api, v: Voucher) -> Result<(), String> {
    match api.execute(Command::AlterVoucher(v)) {
        Ok(Outcome::Value(r)) if r.receipt.is_some() => Ok(()),
        Ok(Outcome::Value(_)) => Err("the engine recorded no change".to_owned()),
        Ok(Outcome::Unsupported(u)) => Err(format!("{} ({})", u.what, u.reason)),
        Err(e) => Err(e.to_string()),
    }
}

/// Posts a delivery note of 2 hand sprayers numbered `tracking`, with `purpose` picked on the screen.
fn post_note(api: &mut Api, tracking: &str, purpose: Option<DeliveryPurpose>) -> VoucherId {
    let books = books_of(api);
    let mut s = note_screen(&books, NoteKind::DeliveryNote);
    with_party(&mut s, &books, "Shree Ganesh Traders");
    s.draft.rows[0] = note_row(&books, "Hand sprayer", tracking, "2", "1450");
    s.draft.keep_tail();
    s.pick_purpose(purpose);
    post(api, s.draft.build(&books.masters, fy()).unwrap())
}

#[test]
fn the_purpose_picked_on_the_screen_is_saved_with_the_note() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    for (n, purpose) in DeliveryPurpose::ALL.into_iter().enumerate() {
        let id = post_note(&mut api, &format!("DN-P{n}"), Some(purpose));
        let books = books_of(&api);
        assert_eq!(
            books.vouchers.get(&id).unwrap().rare.delivery_purpose,
            Some(purpose)
        );
    }
}

#[test]
fn a_note_with_no_pick_is_saved_with_no_purpose_and_a_receipt_note_takes_none() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = post_note(&mut api, "DN-P5", None);
    let books = books_of(&api);
    assert_eq!(books.vouchers.get(&id).unwrap().rare.delivery_purpose, None);
    let mut receipt = note_screen(&books, NoteKind::ReceiptNote);
    receipt.pick_purpose(Some(DeliveryPurpose::JobWork));
    assert_eq!(receipt.draft.purpose, None);
}

#[test]
fn altering_a_note_keeps_its_purpose_and_a_new_pick_replaces_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = post_note(&mut api, "DN-P6", Some(DeliveryPurpose::Other));
    let books = books_of(&api);
    let mut s = open_note(&books, id);
    assert_eq!(s.draft.purpose, Some(DeliveryPurpose::Other));
    s.save(&books.masters);
    assert_eq!(s.take_save_request().as_ref(), books.vouchers.get(&id));
    s.draft.rows[0].qty_text = "1".to_owned();
    s.save(&books.masters);
    let v = s.take_save_request().unwrap();
    assert_eq!(v.inventory_lines[0].amount, Paise::new(145_000));
    assert_eq!(v.rare.delivery_purpose, Some(DeliveryPurpose::Other));
    alter_through(&mut api, v).unwrap();
    let books = books_of(&api);
    assert_eq!(
        books.vouchers.get(&id).unwrap().rare.delivery_purpose,
        Some(DeliveryPurpose::Other)
    );
    let mut s = open_note(&books, id);
    s.pick_purpose(Some(DeliveryPurpose::LiquidGas));
    s.save(&books.masters);
    let v = s.take_save_request().unwrap();
    alter_through(&mut api, v).unwrap();
    let books = books_of(&api);
    assert_eq!(
        books.vouchers.get(&id).unwrap().rare.delivery_purpose,
        Some(DeliveryPurpose::LiquidGas)
    );
}

#[test]
fn a_note_saved_without_a_purpose_opens_with_none_and_saves_back_as_stored() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = post_note(&mut api, "DN-P7", None);
    let books = books_of(&api);
    let mut s = open_note(&books, id);
    assert_eq!(s.draft.purpose, None);
    s.save(&books.masters);
    assert_eq!(s.take_save_request().as_ref(), books.vouchers.get(&id));
}
