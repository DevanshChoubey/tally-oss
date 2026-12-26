//! Round s25: the stock journal screen (mock `stock-journal.*`).
//!
//! Sources, read 2026-11-29: the stock journal page (<https://help.tallysolutions.com/stock-journal/>):
//! Alt+F7 opens it; a Source (Consumption) and a Destination (Production) side, each line an item,
//! its godown, quantity, rate and amount. Expected figures are derived by hand next to each one.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Key, RawInput};
use ledgerly_api::{Api, Command};
use ledgerly_app::keymap::{Action, Chord, classic, standard};
use ledgerly_app::palette::PaletteTarget;
use ledgerly_app::permits::action_kind;
use ledgerly_app::screens::stock_journal::{
    JournalField, JournalNotice, JournalRow, StockJournalScreen,
};
use ledgerly_app::shell::sidebar::{CommandRoute, command_route, screen_for};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, FinancialYear, GodownId, Outcome, Paise};
use ledgerly_model::{BaseVoucherKind, Books, JournalSide};
use time::OffsetDateTime;
use time::macros::date;

fn sample(name: &str, store_room: bool) -> (Api, Books) {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let mut api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    if store_room {
        let books = api.books().unwrap().value().unwrap();
        let next = books.masters.godowns.keys().map(|g| g.0).max().unwrap() + 1;
        api.execute(Command::CreateGodown(ledgerly_model::Godown {
            id: GodownId(next),
            name: "Store Room".to_owned(),
            parent: None,
            tally: None,
            gst_place: None,
        }))
        .unwrap();
    }
    let books = api.books().unwrap().value().unwrap();
    (api, books)
}

fn ctx(books: &Books) -> AppCtx {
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

fn screen(books: &Books) -> StockJournalScreen {
    match StockJournalScreen::open(books, fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn item_row(books: &Books, name: &str, godown: Option<&str>, qty: &str, rate: &str) -> JournalRow {
    let item = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with(name))
        .unwrap();
    let godown = godown.map(|g| {
        books
            .masters
            .godowns
            .values()
            .find(|d| d.name == g)
            .unwrap()
    });
    JournalRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        godown: godown.map(|g| g.id),
        godown_text: godown.map_or_else(String::new, |g| g.name.clone()),
        qty_text: qty.to_owned(),
        rate_text: rate.to_owned(),
        ..JournalRow::default()
    }
}

#[test]
fn alt_f7_is_the_stock_journal_and_f7_stays_the_journal() {
    // provenance: the stock journal page (read 2026-11-29): Alt+F7 opens the stock journal; the
    // keyboard shortcut page gives F7 to Journal.
    for km in [classic(), standard()] {
        let alt_f7 = Chord {
            alt: true,
            ..Chord::key(Key::F7)
        };
        assert_eq!(km.action_for(alt_f7), Some(Action::NewStockJournal));
        assert_eq!(km.action_for(Chord::key(Key::F7)), Some(Action::NewJournal));
    }
    assert_eq!(command_route(Action::NewStockJournal), CommandRoute::Screen);
    assert_eq!(
        action_kind(Action::NewStockJournal),
        Some(BaseVoucherKind::StockJournal)
    );
}

#[test]
fn the_command_opens_the_stock_journal_of_the_company() {
    // provenance: the seeded voucher type name (ledgerly-model seed_voucher_types.rs).
    let (_api, books) = sample("s25_sj_open.ledgerly", false);
    let screen = screen_for(
        &PaletteTarget::Command(Action::NewStockJournal),
        &ctx(&books),
    )
    .unwrap();
    assert_eq!(
        screen.title(&ledgerly_app::i18n::Tr::default()),
        "Stock Journal"
    );
}

#[test]
fn a_transfer_builds_one_line_on_each_side_and_the_engine_posts_it() {
    let (mut api, books) = sample("s25_sj_transfer.ledgerly", true);
    let mut s = screen(&books);
    // 4 hand sprayers leave Main Location and arrive in the Store Room at 1,080.00.
    s.draft.source[0] = item_row(&books, "Hand sprayer", Some("Main Location"), "4", "1080");
    s.draft.destination[0] = item_row(&books, "Hand sprayer", Some("Store Room"), "4", "1080");
    s.draft.keep_tails();
    let v = s.draft.build(&books.masters, fy()).unwrap();
    assert_eq!(v.inventory_lines.len(), 2);
    let sides: Vec<_> = v.inventory_lines.iter().map(|l| l.refs.side).collect();
    assert_eq!(
        sides,
        [Some(JournalSide::Source), Some(JournalSide::Destination)]
    );
    // provenance: derived. 4 x 1,080.00 = 4,320.00 = 432000 paise on each line.
    for line in &v.inventory_lines {
        assert_eq!(line.amount, Paise::new(432_000));
        assert_eq!(line.godowns.len(), 1);
        assert_eq!(line.ledger, None);
    }
    let out = api.execute(Command::PostVoucher(v)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}

#[test]
fn the_engine_refusal_is_the_reason_shown() {
    let (mut api, books) = sample("s25_sj_refused.ledgerly", true);
    let mut s = screen(&books);
    // 4 leave and 3 arrive: the engine refuses a stock discrepancy (ledgerly-stock journal.rs).
    s.draft.source[0] = item_row(&books, "Hand sprayer", Some("Main Location"), "4", "1080");
    s.draft.destination[0] = item_row(&books, "Hand sprayer", Some("Store Room"), "3", "1080");
    let v = s.draft.build(&books.masters, fy()).unwrap();
    let reply = match api.execute(Command::PostVoucher(v)) {
        Err(e) => ledgerly_app::shell::submit::CommandReply::Failed(e.to_string()),
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    };
    s.finish_post(reply);
    match s.notice() {
        Some(JournalNotice::Error(text)) => {
            assert!(text.contains("stock discrepancy"), "{text}");
            assert!(text.contains("Hand sprayer"), "{text}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_line_without_a_godown_is_refused_when_the_company_has_two() {
    let (_api, books) = sample("s25_sj_godown.ledgerly", true);
    let mut s = screen(&books);
    s.draft.source[0] = item_row(&books, "Hand sprayer", None, "4", "1080");
    let err = s.draft.build(&books.masters, fy()).unwrap_err();
    assert_eq!(
        err.to_string(),
        "Source (Consumption) line 1: choose a godown"
    );
}

#[test]
fn enter_on_an_empty_item_ends_the_side() {
    let (_api, books) = sample("s25_sj_keys.ledgerly", false);
    let mut s = screen(&books);
    assert_eq!(s.focus(), JournalField::Item(JournalSide::Source, 0));
    s.submit(&books.masters, JournalField::Item(JournalSide::Source, 0));
    assert_eq!(s.focus(), JournalField::Item(JournalSide::Destination, 0));
    s.submit(
        &books.masters,
        JournalField::Item(JournalSide::Destination, 0),
    );
    assert_eq!(s.focus(), JournalField::Narration);
}

#[test]
fn the_screen_draws_with_and_without_books() {
    let (_api, books) = sample("s25_sj_draw.ledgerly", true);
    let mut s = screen(&books);
    s.draft.source[0] = item_row(&books, "Hand sprayer", Some("Main Location"), "4", "1080");
    s.draft.keep_tails();
    let egui_ctx = egui::Context::default();
    for mut app in [AppCtx::default(), ctx(&books)] {
        let mut action = ScreenAction::Stay;
        let out = egui_ctx.run_ui(RawInput::default(), |ui| {
            action = s.ui(ui, &mut app);
        });
        out.drop_without_applying_deltas();
        assert!(matches!(action, ScreenAction::Stay));
    }
}

#[test]
fn the_screen_posts_through_the_voucher_save_of_the_worker() {
    use ledgerly_app::shell::submit::{CommandReply, send_voucher};
    use ledgerly_app::worker::{ApiWorker, Poll};
    let (api, books) = sample("s25_sj_worker.ledgerly", true);
    let mut s = screen(&books);
    s.draft.source[0] = item_row(&books, "Hand sprayer", Some("Main Location"), "4", "1080");
    s.draft.destination[0] = item_row(&books, "Hand sprayer", Some("Store Room"), "4", "1080");
    let v = s.draft.build(&books.masters, fy()).unwrap();
    let worker = ApiWorker::spawn(api).unwrap();
    let mut ticket = send_voucher(&worker, Vec::new(), v);
    let mut reply = None;
    for _ in 0..2000 {
        if let Poll::Ready(r) = ticket.poll() {
            reply = Some(r);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // provenance: derived. A stock journal has no ledger line, so no TDS or TCS applies and the
    // voucher save posts it as it is.
    assert!(matches!(reply, Some(CommandReply::Booked(_))), "{reply:?}");
}

// derived: the project's rule that every text on screen is in the language chosen (round s111). The
// two sides are headed with the words the voucher card uses for them.
#[test]
fn the_heading_and_the_two_sides_are_in_hindi() {
    let (_api, books) = sample("s111_journal_hindi.ledgerly", false);
    let hindi = ledgerly_app::i18n::Catalog::builtin().unwrap().tr("hi");
    let title = screen(&books).title(&hindi);
    assert_eq!(title, "स्टॉक जर्नल");
    for (side, words) in [
        (JournalSide::Source, "स्रोत (खपत)"),
        (JournalSide::Destination, "गंतव्य (उत्पादन)"),
    ] {
        let label = ledgerly_app::screens::stock_journal::side_label(side);
        assert_eq!(hindi.lit(label), words);
    }
}
