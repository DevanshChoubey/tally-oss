//! Round s25: the physical stock screen (Ctrl+F7, mock `physical-stock.*`).
//!
//! Sources, read 2026-11-29: the physical stock page (<https://help.tallysolutions.com/physical-stock/>):
//! the item, its godown and batch and the quantity counted, and the inventory in the books is
//! adjusted to the count. Key Ctrl+F7: the keyboard shortcut page, read 2026-11-23
//! (docs/research/02-ux-keyboard.md section 3.2). The Book column is the engine's quantity held
//! (`Api::stock_positions`); the screen works out no difference. Expected figures are derived by
//! hand next to each one.
//!
//! Written before `screens::physical_stock` and `Action::NewPhysicalStock` existed, but first run
//! after the code was in, so checked by mutation (round s25): a Book column that always shows 0
//! fails the engine test, and a voucher of the count plus one fails the build and engine tests.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::Duration;

use egui::{Key, RawInput};
use ledgerly_api::{Api, Command};
use ledgerly_app::keymap::{Action, Chord, classic, standard};
use ledgerly_app::palette::PaletteTarget;
use ledgerly_app::permits::action_kind;
use ledgerly_app::screens::physical_stock::{
    Book, CountField, CountNotice, CountRow, PhysicalStockScreen,
};
use ledgerly_app::shell::sidebar::{CommandRoute, command_route, screen_for};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Decimal, FinancialYear, Outcome, Paise, Qty, Rate};
use ledgerly_model::{BaseVoucherKind, Books};
use time::OffsetDateTime;
use time::macros::date;

fn sample(name: &str) -> (Api, Books) {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap();
    (api, books)
}

fn ctx(books: &Books, api: Option<ApiWorker>) -> AppCtx {
    AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books.clone()),
        api,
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

fn screen(books: &Books, on: time::Date) -> PhysicalStockScreen {
    match PhysicalStockScreen::open(books, fy(), on).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn row(books: &Books, item: &str, counted: &str) -> CountRow {
    let item = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with(item))
        .unwrap();
    CountRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        counted_text: counted.to_owned(),
        ..CountRow::default()
    }
}

/// Draws `s` until `done` holds, with the engine answering on its worker.
fn run_until(
    s: &mut PhysicalStockScreen,
    app: &mut AppCtx,
    done: impl Fn(&PhysicalStockScreen) -> bool,
) {
    let egui_ctx = egui::Context::default();
    for _ in 0..2000 {
        let out = egui_ctx.run_ui(RawInput::default(), |ui| {
            let _stay = s.ui(ui, app);
        });
        out.drop_without_applying_deltas();
        if done(s) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the engine did not answer");
}

#[test]
fn ctrl_f7_opens_the_physical_stock_voucher() {
    // provenance: the keyboard shortcut page (read 2026-11-23, docs/research/02-ux-keyboard.md
    // section 3.2): Ctrl+F7 Physical Stock. The title is the seeded voucher type's name.
    let ctrl = Chord {
        command: true,
        ..Chord::key(Key::F7)
    };
    for km in [classic(), standard()] {
        assert_eq!(km.action_for(ctrl), Some(Action::NewPhysicalStock));
    }
    assert_eq!(
        command_route(Action::NewPhysicalStock),
        CommandRoute::Screen
    );
    assert_eq!(
        action_kind(Action::NewPhysicalStock),
        Some(BaseVoucherKind::PhysicalStock)
    );
    let (_api, books) = sample("s25_ps_open.ledgerly");
    let s = screen_for(
        &PaletteTarget::Command(Action::NewPhysicalStock),
        &ctx(&books, None),
    )
    .unwrap();
    assert_eq!(
        s.title(&ledgerly_app::i18n::Tr::default()),
        "Physical Stock"
    );
}

#[test]
fn a_count_builds_a_physical_stock_voucher_of_the_counted_quantity() {
    let (_api, books) = sample("s25_ps_build.ledgerly");
    let mut s = screen(&books, date!(2026 - 11 - 23));
    s.draft.rows[0] = row(&books, "Hand sprayer", "11");
    let v = s.draft.build(&books.masters, fy()).unwrap();
    let kind = books.masters.voucher_types[&v.type_id].base;
    assert_eq!(kind, BaseVoucherKind::PhysicalStock);
    assert_eq!(v.id.0, 0);
    assert_eq!(v.number, None);
    assert_eq!(v.party, None);
    assert_eq!(*v.ledger_lines, [] as [ledgerly_model::LedgerLine; 0]);
    assert_eq!(v.date, date!(2026 - 11 - 23));
    let line = &v.inventory_lines[0];
    // provenance: derived. The line's quantity, and its godown's, is the quantity counted.
    assert_eq!(line.qty, Qty(Decimal::from(11)));
    assert_eq!(line.godowns.len(), 1);
    assert_eq!(line.godowns[0].qty, Qty(Decimal::from(11)));
    assert_eq!(line.godowns[0].batch, None);
    assert!(line.refs.is_empty(), "{:?}", line.refs);
    // The store ignores a count's value (stock_load: the shortage is valued at the item's
    // costing method), so the screen asks for no rate and sends none.
    assert_eq!(line.rate, Rate(Decimal::ZERO));
    assert_eq!(line.amount, Paise::ZERO);
    // A count of nothing is a count.
    s.draft.rows[0] = row(&books, "Hand sprayer", "0");
    let v = s.draft.build(&books.masters, fy()).unwrap();
    assert_eq!(v.inventory_lines[0].qty, Qty(Decimal::ZERO));
}

#[test]
fn a_count_that_does_not_read_is_refused_by_the_draft() {
    let (_api, books) = sample("s25_ps_refuse.ledgerly");
    let mut s = screen(&books, date!(2026 - 11 - 23));
    assert_eq!(
        s.draft.build(&books.masters, fy()).unwrap_err().to_string(),
        "enter at least one item"
    );
    s.draft.rows[0] = row(&books, "Hand sprayer", "");
    assert_eq!(
        s.draft.build(&books.masters, fy()).unwrap_err().to_string(),
        "line 1: counted quantity is missing"
    );
    s.draft.rows[0] = row(&books, "Hand sprayer", "-3");
    assert!(
        s.draft
            .build(&books.masters, fy())
            .unwrap_err()
            .to_string()
            .starts_with("line 1: counted quantity: '-3' is not a plain number"),
    );
}

#[test]
fn enter_moves_from_the_item_to_the_count_and_ends_the_list_on_an_empty_item() {
    let (_api, books) = sample("s25_ps_keys.ledgerly");
    let mut s = screen(&books, date!(2026 - 11 - 23));
    assert_eq!(s.focus(), CountField::Item(0));
    s.draft.rows[0] = row(&books, "Hand sprayer", "");
    // The sample has one godown, so the line asks none.
    s.submit(&books.masters, CountField::Item(0));
    assert_eq!(s.focus(), CountField::Counted(0));
    s.draft.rows[0].counted_text = "4".to_owned();
    s.submit(&books.masters, CountField::Counted(0));
    assert_eq!(s.focus(), CountField::Item(1));
    s.submit(&books.masters, CountField::Item(1));
    assert_eq!(s.focus(), CountField::Narration);
}

#[test]
fn the_book_column_is_the_engine_s_quantity_and_the_engine_refuses_an_excess() {
    let (mut api, books) = sample("s25_ps_engine.ledgerly");
    // A count of 5 hand sprayers on 22 Nov, posted through the API: from then on the book of
    // the item in the one godown is the count.
    let mut first = screen(&books, date!(2026 - 11 - 22));
    first.draft.rows[0] = row(&books, "Hand sprayer", "5");
    let v = first.draft.build(&books.masters, fy()).unwrap();
    let out = api.execute(Command::PostVoucher(v)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    let books = api.books().unwrap().value().unwrap();

    let mut s = screen(&books, date!(2026 - 11 - 23));
    s.draft.rows[0] = row(&books, "Hand sprayer", "6");
    // Before the engine answers, the book is not known: it is asked, not shown as nothing.
    assert_eq!(s.book(&books.masters, 0), Some(Book::Asking));
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    run_until(&mut s, &mut app, |s| {
        s.book(&books.masters, 0) != Some(Book::Asking)
    });
    // provenance: derived. The count of 5 on 22 Nov set the book to 5, and nothing moved the
    // item on 23 Nov or between.
    assert_eq!(
        s.book(&books.masters, 0),
        Some(Book::Held(Qty(Decimal::from(5))))
    );

    // 6 counted against a book of 5 is an excess: Ctrl+A posts through the worker, and the
    // engine's refusal is the reason shown.
    s.save(&books.masters);
    run_until(&mut s, &mut app, |s| {
        matches!(s.notice(), Some(CountNotice::Error(_)))
    });
    match s.notice() {
        Some(CountNotice::Error(text)) => {
            assert!(text.contains("excess"), "{text}");
            assert!(text.contains("book quantity 5"), "{text}");
        }
        other => panic!("{other:?}"),
    }
    // A count of 4 is a shortage the engine posts; the screen starts a fresh count.
    s.draft.rows[0].counted_text = "4".to_owned();
    s.save(&books.masters);
    run_until(
        &mut s,
        &mut app,
        |s| matches!(s.notice(), Some(CountNotice::Info(t)) if t.starts_with("Saved")),
    );
    assert!(s.draft.rows.iter().all(CountRow::is_blank));
}
