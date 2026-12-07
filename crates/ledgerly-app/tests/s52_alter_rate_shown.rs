//! S52: a stock journal or note opened for alteration shows its rates as the mock writes a rate
//! that is not being typed, `5,400.00`, not the stored figure's plain text `5400`.
//!
//! Provenance: derived from the mock. `stock-journal.alter` and `stock-note.alter`
//! (design/mock-v2/index.html, the stock journal and note tables) write each line's rate with
//! `inr()`: Indian grouping and two decimals. 1080 grouped is `1,080` and the decimals are `.00`;
//! 1450 is `1,450.00`. The draft keeps the plain text, which the rate box reads back when the
//! keyboard is on it (the parser takes no commas).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test code: rule B2 lets tests unwrap and panic; the test posts two vouchers and reads both"
)]

use egui::accesskit::{Role, TreeUpdate};
use egui::{Context, Pos2, RawInput, Rect, Ui, Vec2};
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::stock_journal::{JournalRow, StockJournalScreen};
use ledgerly_app::screens::stock_note::{NoteKind, NoteRow, StockNoteScreen};
use ledgerly_app::theme::{self, ThemeKind};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, FinancialYear, Outcome, VoucherId};
use ledgerly_model::{Books, Voucher};
use time::OffsetDateTime;
use time::macros::date;

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn books(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn post(api: &mut Api, v: Voucher) -> VoucherId {
    let before: Vec<VoucherId> = books(api).vouchers.keys().copied().collect();
    let out = api.execute(Command::PostVoucher(v)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    *books(api)
        .vouchers
        .keys()
        .find(|id| !before.contains(id))
        .unwrap()
}

/// Runs `frames` frames of `body` with AccessKit on, and returns the last frame's tree.
fn tree(frames: usize, mut body: impl FnMut(&mut Ui)) -> TreeUpdate {
    let ctx = Context::default();
    ctx.enable_accesskit();
    theme::apply(&ctx, ThemeKind::Light);
    let mut last = None;
    for _ in 0..frames {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
            ..RawInput::default()
        };
        let mut out = ctx.run_ui(input, &mut body);
        last = out.platform_output.accesskit_update.take();
        out.drop_without_applying_deltas();
    }
    last.expect("AccessKit is enabled")
}

/// The values of the text boxes named "Rate".
fn rates(update: &TreeUpdate) -> Vec<String> {
    update
        .nodes
        .iter()
        .map(|(_, n)| n)
        .filter(|n| n.role() == Role::TextInput && n.label() == Some("Rate"))
        .filter_map(|n| n.value().map(str::to_owned))
        .collect()
}

fn shown(screen: &mut dyn Screen, b: &Books) -> Vec<String> {
    let mut app = AppCtx {
        books: Some(b.clone()),
        ..AppCtx::default()
    };
    let update = tree(3, |ui| {
        let _ = screen.ui(ui, &mut app);
    });
    rates(&update)
}

#[test]
fn an_altered_stock_journal_and_note_show_their_rates_grouped() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let b = books(&api);
    let item = b
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with("Hand sprayer"))
        .unwrap();
    let main = b
        .masters
        .godowns
        .values()
        .find(|d| d.name == "Main Location")
        .unwrap();
    let party = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Shree Ganesh Traders")
        .unwrap();
    let mut s = match StockJournalScreen::open(&b, fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let row = JournalRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        godown: Some(main.id),
        godown_text: main.name.clone(),
        qty_text: "1".to_owned(),
        rate_text: "1080".to_owned(),
        ..JournalRow::default()
    };
    s.draft.source[0] = row.clone();
    s.draft.destination[0] = row;
    s.draft.keep_tails();
    let journal = post(&mut api, s.draft.build(&b.masters, fy()).unwrap());
    let mut n = match StockNoteScreen::open(&b, NoteKind::DeliveryNote, fy(), date!(2026 - 11 - 21))
        .unwrap()
    {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    n.draft.party = Some(party.id);
    n.draft.party_text.clone_from(&party.name);
    n.draft.rows[0] = NoteRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        tracking_text: "DN-T1".to_owned(),
        godown: Some(main.id),
        godown_text: main.name.clone(),
        qty_text: "1".to_owned(),
        rate_text: "1450".to_owned(),
        ..NoteRow::default()
    };
    n.draft.keep_tail();
    let note = post(&mut api, n.draft.build(&b.masters, fy()).unwrap());

    let b = books(&api);
    let Ok(Outcome::Value(mut s)) = StockJournalScreen::alter(&b, journal, fy()) else {
        panic!("the journal opens");
    };
    let shown_journal = shown(&mut s, &b);
    assert!(
        shown_journal.iter().filter(|r| *r == "1,080.00").count() == 2,
        "{shown_journal:?}"
    );
    // The draft keeps what the rate box reads back.
    assert_eq!(s.draft.source[0].rate_text, "1080");
    let Ok(Outcome::Value(mut n)) = StockNoteScreen::alter(&b, note, fy()) else {
        panic!("the note opens");
    };
    let shown_note = shown(&mut n, &b);
    assert!(
        shown_note.contains(&"1,450.00".to_owned()),
        "{shown_note:?}"
    );
    assert_eq!(n.draft.rows[0].rate_text, "1450");
}
