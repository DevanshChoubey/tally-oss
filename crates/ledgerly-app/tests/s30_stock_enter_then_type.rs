//! Round s30, UX review F-23: on the stock vouchers and the Bill of materials, the keys typed with
//! the Enter that moves on reach the next field, as on the other vouchers
//! (`s29_enter_then_type.rs`).
//!
//! Provenance: behaviour, `derived` from DESIGN.md section 4 (Enter moves to the next field) and
//! the keyboard-first rule that no keystroke is dropped.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
use ledgerly_app::screens::bom::{BomField, BomScreen};
use ledgerly_app::screens::physical_stock::{CountField, PhysicalStockScreen};
use ledgerly_app::screens::stock_journal::{JournalField, StockJournalScreen};
use ledgerly_app::screens::stock_note::{NoteField, NoteKind, StockNoteScreen};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Date, FinancialYear, Outcome};
use ledgerly_model::Books;
use time::OffsetDateTime;
use time::macros::date;

const TODAY: Date = date!(2026 - 11 - 21);

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn books(name: &str) -> Books {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    api.books().unwrap().value().unwrap()
}

fn opened<T, E: std::fmt::Debug>(out: Result<Outcome<T>, E>) -> T {
    match out.unwrap() {
        Outcome::Value(screen) => screen,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

/// Draws `screen` on the sample company until its field has the keyboard, then sends Enter and the
/// digits 123 in one frame.
fn enter_then_digits(screen: &mut dyn Screen, books: &Books) {
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books.clone()),
        api: None,
        lock_date: None,
        ai_tier: None,
        signed_in: None,
        company_file: None,
        recent_dir: None,
        reset_to_home: false,
        books_serial: 0,
        books_at: None,
        opening: None,
        shared: None,
        joined: None,
    };
    let ctx = egui::Context::default();
    let mut frame = |events| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
            events,
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _stay = screen.ui(ui, &mut app);
        });
        out.drop_without_applying_deltas();
    };
    for _ in 0..4 {
        frame(Vec::new());
    }
    let mut events = vec![Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }];
    events.extend(["1", "2", "3"].map(|t| Event::Text(t.to_owned())));
    frame(events);
    for _ in 0..4 {
        frame(Vec::new());
    }
}

#[test]
fn the_stock_journal_takes_them() {
    let books = books("s30_ahead_journal.ledgerly");
    let mut s = opened(StockJournalScreen::open(&books, fy(), TODAY));
    s.go(JournalField::Date);
    enter_then_digits(&mut s, &books);
    assert_eq!(s.draft.source[0].item_text, "123");
}

#[test]
fn the_physical_stock_count_takes_them() {
    let books = books("s30_ahead_count.ledgerly");
    let mut s = opened(PhysicalStockScreen::open(&books, fy(), TODAY));
    s.go(CountField::Date);
    enter_then_digits(&mut s, &books);
    assert_eq!(s.draft.rows[0].item_text, "123");
}

#[test]
fn the_stock_note_takes_them() {
    let books = books("s30_ahead_note.ledgerly");
    let mut s = opened(StockNoteScreen::open(
        &books,
        NoteKind::DeliveryNote,
        fy(),
        TODAY,
    ));
    s.go(NoteField::Date);
    enter_then_digits(&mut s, &books);
    assert_eq!(s.draft.party_text, "123");
}

#[test]
fn the_bill_of_materials_takes_them() {
    let books = books("s30_ahead_bom.ledgerly");
    let mut s = BomScreen::new();
    s.go(BomField::Unit);
    enter_then_digits(&mut s, &books);
    assert_eq!(s.draft.rows[0].item_text, "123");
}
