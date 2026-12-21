//! Round s110: while "Discard this voucher?" waits for its answer, nothing saves the voucher.
//!
//! derived: the question's own words are "It has not been saved, and what you typed will be lost"
//! with two answers, Y and N (`ui::ask::ask_discard`). A save is neither, so Ctrl+A must do
//! nothing until the question is answered, and must work again after N. "Did something" is a
//! voucher handed to the host, or the reason a save was refused: before the fix every screen here
//! gave one or the other with the question still up.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use egui::accesskit::TreeUpdate;
use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
use ledgerly_app::screens::item_invoice::ItemInvoiceScreen;
use ledgerly_app::screens::physical_stock::{CountNotice, CountRow, PhysicalStockScreen};
use ledgerly_app::screens::stock_journal::{JournalNotice, JournalRow, StockJournalScreen};
use ledgerly_app::screens::stock_note::{NoteKind, NoteNotice, NoteRow, StockNoteScreen};
use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Date, FinancialYear, Outcome, StockItemId, VoucherTypeId};
use ledgerly_model::{BaseVoucherKind, Books};
use time::OffsetDateTime;
use time::macros::date;

const TODAY: Date = date!(2026 - 11 - 21);

fn sample(name: &str) -> Books {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH))
        .unwrap()
        .books()
        .unwrap()
        .value()
        .unwrap()
}

fn app(books: &Books) -> AppCtx {
    AppCtx {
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
    }
}

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn opened<T>(answer: Outcome<T>) -> T {
    match answer {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn voucher_type(books: &Books, base: BaseVoucherKind) -> VoucherTypeId {
    books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == base)
        .unwrap()
        .id
}

/// The sample's hand sprayer: its id and name.
fn sprayer(books: &Books) -> (StockItemId, String) {
    let item = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with("Hand sprayer"))
        .unwrap();
    (item.id, item.name.clone())
}

/// One frame of `screen` with `events`.
fn frame(
    ctx: &egui::Context,
    screen: &mut dyn Screen,
    app: &mut AppCtx,
    events: Vec<Event>,
) -> TreeUpdate {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        events,
        ..RawInput::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        let _stay = screen.ui(ui, app);
    });
    let tree = out.platform_output.accesskit_update.take().unwrap();
    out.drop_without_applying_deltas();
    tree
}

/// Presses one key, then lets the screen settle.
fn press(
    ctx: &egui::Context,
    screen: &mut dyn Screen,
    app: &mut AppCtx,
    key: Key,
    modifiers: Modifiers,
) -> TreeUpdate {
    let event = Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    frame(ctx, screen, app, vec![event]);
    frame(ctx, screen, app, Vec::new());
    frame(ctx, screen, app, Vec::new())
}

/// Whether the tree has a node called `label`, and whether it is disabled.
fn disabled(tree: &TreeUpdate, label: &str) -> Option<bool> {
    tree.nodes
        .iter()
        .find(|(_, n)| n.label() == Some(label))
        .map(|(_, n)| n.is_disabled())
}

/// Esc asks; Ctrl+A then does nothing; after N, Ctrl+A saves (or says why not) again. `saved`
/// takes what the save came to.
fn check<S: Screen>(mut screen: S, books: &Books, saved: fn(&mut S) -> bool) {
    let mut app = app(books);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    for _ in 0..3 {
        frame(&ctx, &mut screen, &mut app, Vec::new());
    }
    assert!(!saved(&mut screen), "nothing is saved yet");
    let keep = app.tr.t("invoice.keep_editing");
    let tree = press(&ctx, &mut screen, &mut app, Key::Escape, Modifiers::NONE);
    assert!(disabled(&tree, &keep).is_some(), "the question is asked");
    let tree = press(&ctx, &mut screen, &mut app, Key::A, Modifiers::COMMAND);
    assert!(
        !saved(&mut screen),
        "Ctrl+A acted while the question was up"
    );
    assert!(disabled(&tree, &keep).is_some(), "the question is still up");
    let tree = press(&ctx, &mut screen, &mut app, Key::N, Modifiers::NONE);
    assert_eq!(
        disabled(&tree, &keep),
        None,
        "N puts the voucher back as it was"
    );
    press(&ctx, &mut screen, &mut app, Key::A, Modifiers::COMMAND);
    assert!(saved(&mut screen), "Ctrl+A saves again");
}

#[test]
fn a_sales_invoice_is_not_saved_under_the_question() {
    let books = sample("s110_discard_sale.ledgerly");
    let id = voucher_type(&books, BaseVoucherKind::Sales);
    let mut s = opened(ItemInvoiceScreen::open(&books, id, fy(), TODAY).unwrap());
    "for the May fair".clone_into(&mut s.draft_mut().narration);
    check(s, &books, |s| {
        s.take_save_request().is_some() || s.error_text().is_some()
    });
}

#[test]
fn a_journal_is_not_saved_under_the_question() {
    let books = sample("s110_discard_journal.ledgerly");
    let id = voucher_type(&books, BaseVoucherKind::Journal);
    let mut s = opened(VoucherEntryScreen::open(&books, id, fy(), TODAY).unwrap());
    s.set_amount_text(0, "500");
    check(s, &books, |s| {
        s.take_save_request().is_some() || s.error_text().is_some()
    });
}

#[test]
fn a_count_of_stock_is_not_saved_under_the_question() {
    let books = sample("s110_discard_count.ledgerly");
    let mut s = opened(PhysicalStockScreen::open(&books, fy(), TODAY).unwrap());
    let (item, item_text) = sprayer(&books);
    s.draft.rows[0] = CountRow {
        item: Some(item),
        item_text,
        counted_text: "11".to_owned(),
        ..CountRow::default()
    };
    check(s, &books, |s| {
        s.take_save_request().is_some() || matches!(s.notice(), Some(CountNotice::Error(_)))
    });
}

#[test]
fn a_delivery_note_is_not_saved_under_the_question() {
    let books = sample("s110_discard_note.ledgerly");
    let kind = NoteKind::DeliveryNote;
    let mut s = opened(StockNoteScreen::open(&books, kind, fy(), TODAY).unwrap());
    let (item, item_text) = sprayer(&books);
    s.draft.rows[0] = NoteRow {
        item: Some(item),
        item_text,
        qty_text: "4".to_owned(),
        rate_text: "1080".to_owned(),
        ..NoteRow::default()
    };
    check(s, &books, |s| {
        s.take_save_request().is_some() || matches!(s.notice(), Some(NoteNotice::Error(_)))
    });
}

#[test]
fn a_stock_journal_is_not_saved_under_the_question() {
    let books = sample("s110_discard_stock_journal.ledgerly");
    let mut s = opened(StockJournalScreen::open(&books, fy(), TODAY).unwrap());
    let (item, item_text) = sprayer(&books);
    s.draft.source[0] = JournalRow {
        item: Some(item),
        item_text,
        qty_text: "4".to_owned(),
        rate_text: "1080".to_owned(),
        ..JournalRow::default()
    };
    check(s, &books, |s| {
        s.take_save_request().is_some() || matches!(s.notice(), Some(JournalNotice::Error(_)))
    });
}

// derived: the head's buttons are behind the question like the sheet, so none of them can be
// pressed from the keyboard or by a screen reader. Save is one of them; it is also shut while the
// tax of an unfinished invoice is not worked out, so "More details", which is never shut
// otherwise, shows that the whole head waits.
#[test]
fn the_buttons_of_a_sales_invoice_wait_with_the_sheet() {
    let books = sample("s110_discard_buttons.ledgerly");
    let id = voucher_type(&books, BaseVoucherKind::Sales);
    let mut s = opened(ItemInvoiceScreen::open(&books, id, fy(), TODAY).unwrap());
    "for the May fair".clone_into(&mut s.draft_mut().narration);
    let mut app = app(&books);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    frame(&ctx, &mut s, &mut app, Vec::new());
    let tree = frame(&ctx, &mut s, &mut app, Vec::new());
    assert_eq!(disabled(&tree, "More details"), Some(false));
    let tree = press(&ctx, &mut s, &mut app, Key::Escape, Modifiers::NONE);
    assert_eq!(disabled(&tree, "More details"), Some(true));
    assert_eq!(disabled(&tree, "Save"), Some(true));
}
