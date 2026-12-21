//! Round s25: the delivery note, receipt note and rejection screen (mock `stock-note.*`).
//!
//! Sources, read 2026-11-29: the delivery note page (<https://help.tallysolutions.com/delivery-note/>)
//! and the receipt note page (<https://help.tallysolutions.com/receipt-note/>): the party, then
//! each item line with its godown, quantity, rate and amount and a Tracking No. (a New Number, or
//! Not Applicable). The purchases FAQ (<https://help.tallysolutions.com/purchases-faq/>): a
//! Rejection Out returns goods against a receipt note. Keys Alt+F8 Delivery Note, Alt+F9 Receipt
//! Note, Ctrl+F6 Rejection In and Ctrl+F5 Rejection Out: the product's keyboard shortcut page,
//! read 2026-11-23 (docs/research/02-ux-keyboard.md section 3.2). Expected figures are derived by
//! hand next to each one.
//!
//! Seen failing (round s25): every test failed to compile before `screens::stock_note` and the
//! four actions existed.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Key, RawInput};
use ledgerly_api::{Api, Command, TrackingPending};
use ledgerly_app::keymap::{Action, Chord, classic, standard};
use ledgerly_app::palette::PaletteTarget;
use ledgerly_app::permits::action_kind;
use ledgerly_app::screens::stock_note::{
    NOT_APPLICABLE, NoteField, NoteKind, NoteNotice, NoteRow, StockNoteScreen,
};
use ledgerly_app::shell::sidebar::{CommandRoute, command_route, screen_for};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Decimal, FinancialYear, Outcome, Paise, Qty};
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

fn screen(books: &Books, kind: NoteKind) -> StockNoteScreen {
    match StockNoteScreen::open(books, kind, fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn party(s: &mut StockNoteScreen, books: &Books, name: &str) {
    let l = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap();
    s.draft.party = Some(l.id);
    s.draft.party_text.clone_from(&l.name);
}

fn row(books: &Books, item: &str, tracking: &str, qty: &str, rate: &str) -> NoteRow {
    let item = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with(item))
        .unwrap();
    NoteRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        tracking_text: tracking.to_owned(),
        qty_text: qty.to_owned(),
        rate_text: rate.to_owned(),
        ..NoteRow::default()
    }
}

#[test]
fn the_four_keys_open_the_four_notes() {
    // provenance: the keyboard shortcut page (read 2026-11-23, docs/research/02-ux-keyboard.md
    // section 3.2): Alt+F8 Delivery Note, Alt+F9 Receipt Note, Ctrl+F6 Rejection In, Ctrl+F5
    // Rejection Out.
    let alt = |key| Chord {
        alt: true,
        ..Chord::key(key)
    };
    let ctrl = |key| Chord {
        command: true,
        ..Chord::key(key)
    };
    for km in [classic(), standard()] {
        assert_eq!(km.action_for(alt(Key::F8)), Some(Action::NewDeliveryNote));
        assert_eq!(km.action_for(alt(Key::F9)), Some(Action::NewReceiptNote));
        assert_eq!(km.action_for(ctrl(Key::F6)), Some(Action::NewRejectionIn));
        assert_eq!(km.action_for(ctrl(Key::F5)), Some(Action::NewRejectionOut));
    }
    for (action, kind) in [
        (Action::NewDeliveryNote, BaseVoucherKind::DeliveryNote),
        (Action::NewReceiptNote, BaseVoucherKind::ReceiptNote),
        (Action::NewRejectionIn, BaseVoucherKind::RejectionIn),
        (Action::NewRejectionOut, BaseVoucherKind::RejectionOut),
    ] {
        assert_eq!(command_route(action), CommandRoute::Screen);
        assert_eq!(action_kind(action), Some(kind));
    }
}

#[test]
fn each_command_opens_its_note_of_the_company() {
    // provenance: the seeded voucher type names (ledgerly-model seed_voucher_types.rs).
    let (_api, books) = sample("s25_sn_open.ledgerly");
    for (action, title) in [
        (Action::NewDeliveryNote, "Delivery Note"),
        (Action::NewReceiptNote, "Receipt Note"),
        (Action::NewRejectionIn, "Rejection In"),
        (Action::NewRejectionOut, "Rejection Out"),
    ] {
        let screen = screen_for(&PaletteTarget::Command(action), &ctx(&books)).unwrap();
        assert_eq!(screen.title(&ledgerly_app::i18n::Tr::default()), title);
    }
}

#[test]
fn a_delivery_note_takes_its_own_number_and_the_engine_posts_it() {
    let (mut api, books) = sample("s25_sn_delivery.ledgerly");
    let mut s = screen(&books, NoteKind::DeliveryNote);
    s.set_predicted_number(Some("DlvN/0001".to_owned()));
    party(&mut s, &books, "Kisan Seva Kendra");
    s.draft.rows[0] = row(&books, "Hand sprayer", "", "4", "1080");
    // Enter on the picked item fills the tracking box with the note's own New Number.
    s.submit(&books.masters, NoteField::Item(0));
    assert_eq!(s.focus(), NoteField::Tracking(0));
    assert_eq!(s.draft.rows[0].tracking_text, "DlvN/0001");
    let v = s.draft.build(&books.masters, fy()).unwrap();
    assert_eq!(v.party, s.draft.party);
    assert!(v.ledger_lines.is_empty(), "{:?}", v.ledger_lines);
    let line = &v.inventory_lines[0];
    assert_eq!(line.refs.tracking.as_deref(), Some("DlvN/0001"));
    // provenance: derived. 4 x 1,080.00 = 4,320.00 = 432000 paise.
    assert_eq!(line.amount, Paise::new(432_000));
    let out = api.execute(Command::PostVoucher(v)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}

#[test]
fn not_applicable_carries_no_tracking_number() {
    let (_api, books) = sample("s25_sn_na.ledgerly");
    let mut s = screen(&books, NoteKind::ReceiptNote);
    party(&mut s, &books, "Rupa Polymers");
    s.draft.rows[0] = row(&books, "Hand sprayer", NOT_APPLICABLE, "6", "1080");
    let v = s.draft.build(&books.masters, fy()).unwrap();
    assert_eq!(v.inventory_lines[0].refs.tracking, None);
}

#[test]
fn a_note_without_a_party_or_a_tracking_number_is_refused() {
    let (_api, books) = sample("s25_sn_refuse.ledgerly");
    let mut s = screen(&books, NoteKind::ReceiptNote);
    s.draft.rows[0] = row(&books, "Hand sprayer", "", "6", "1080");
    assert_eq!(
        s.draft.build(&books.masters, fy()).unwrap_err().to_string(),
        "party: choose the party"
    );
    party(&mut s, &books, "Rupa Polymers");
    assert_eq!(
        s.draft.build(&books.masters, fy()).unwrap_err().to_string(),
        "inventory line 1: choose a tracking number, or Not Applicable"
    );
}

#[test]
fn a_rejection_offers_the_party_s_pending_numbers_from_the_engine() {
    let (_api, books) = sample("s25_sn_list.ledgerly");
    let mut s = screen(&books, NoteKind::RejectionIn);
    party(&mut s, &books, "Kisan Seva Kendra");
    let ksk = s.draft.party.unwrap();
    let other = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Shree Ganesh Traders")
        .unwrap()
        .id;
    let sprayer = row(&books, "Hand sprayer", "", "", "");
    let pending = |tracking: &str, party, qty: i64| TrackingPending {
        tracking: tracking.to_owned(),
        party,
        item: sprayer.item.unwrap(),
        first_date: date!(2026 - 11 - 20),
        noted: Qty(Decimal::from(qty)),
        billed: Qty(Decimal::ZERO),
        pending: Qty(Decimal::from(qty)),
    };
    s.set_pending(
        date!(2026 - 11 - 21),
        vec![pending("DlvN/0002", other, 3), pending("DlvN/0001", ksk, 4)],
    );
    s.draft.rows[0] = sprayer;
    s.submit(&books.masters, NoteField::Item(0));
    assert_eq!(s.focus(), NoteField::Tracking(0));
    // A rejection takes no number of its own: the box stays empty until one is picked.
    assert_eq!(s.draft.rows[0].tracking_text, "");
    // Enter picks the first of the list: the party's own pending number, not the other party's.
    s.submit(&books.masters, NoteField::Tracking(0));
    assert_eq!(s.draft.rows[0].tracking_text, "DlvN/0001");
}

#[test]
fn the_engine_refusal_of_another_party_s_number_is_the_reason_shown() {
    let (mut api, books) = sample("s25_sn_refused.ledgerly");
    let mut d = screen(&books, NoteKind::DeliveryNote);
    party(&mut d, &books, "Kisan Seva Kendra");
    d.draft.rows[0] = row(&books, "Hand sprayer", "DlvN/0001", "4", "1080");
    let mut v = d.draft.build(&books.masters, fy()).unwrap();
    // Posted straight to the API, which takes the id as given (the worker's voucher save
    // assigns one); the rejection below then keeps id 0.
    v.id = ledgerly_core::VoucherId(books.vouchers.keys().map(|k| k.0).max().unwrap() + 1);
    v.number = Some("DlvN/0001".to_owned().into());
    assert!(matches!(
        api.execute(Command::PostVoucher(v)).unwrap(),
        Outcome::Value(_)
    ));
    let mut s = screen(&books, NoteKind::RejectionIn);
    party(&mut s, &books, "Shree Ganesh Traders");
    s.draft.rows[0] = row(&books, "Hand sprayer", "DlvN/0001", "1", "1080");
    let v = s.draft.build(&books.masters, fy()).unwrap();
    let reply = match api.execute(Command::PostVoucher(v)) {
        Err(e) => ledgerly_app::shell::submit::CommandReply::Failed(e.to_string()),
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    };
    s.finish_post(reply);
    match s.notice() {
        Some(NoteNotice::Error(text)) => {
            assert!(text.contains("DlvN/0001"), "{text}");
            assert!(text.contains("another party"), "{text}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn enter_on_an_empty_item_ends_the_list() {
    let (_api, books) = sample("s25_sn_keys.ledgerly");
    let mut s = screen(&books, NoteKind::DeliveryNote);
    assert_eq!(s.focus(), NoteField::Party);
    party(&mut s, &books, "Kisan Seva Kendra");
    s.submit(&books.masters, NoteField::Party);
    assert_eq!(s.focus(), NoteField::Item(0));
    s.submit(&books.masters, NoteField::Item(0));
    assert_eq!(s.focus(), NoteField::Narration);
}

#[test]
fn the_screen_draws_with_and_without_books() {
    let (_api, books) = sample("s25_sn_draw.ledgerly");
    let mut s = screen(&books, NoteKind::RejectionOut);
    party(&mut s, &books, "Rupa Polymers");
    s.draft.rows[0] = row(&books, "Hand sprayer", "RN/0001", "2", "1080");
    s.draft.keep_tail();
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
fn the_palette_opens_both_bills_pending_lists() {
    // provenance: the Purchase Bills Pending page (read 2026-11-29) names the purchase list; the
    // delivery note page names the sales side. Titles as the mock's `bills-pending.*`.
    let (_api, books) = sample("s25_bp_open.ledgerly");
    for (key, title) in [
        ("sales-bills-pending", "Sales bills pending"),
        ("purchase-bills-pending", "Purchase bills pending"),
    ] {
        let screen = screen_for(&PaletteTarget::Report(key.to_owned()), &ctx(&books)).unwrap();
        assert_eq!(screen.title(&ledgerly_app::i18n::Tr::default()), title);
    }
}

#[test]
fn the_bills_pending_list_draws_the_engine_rows_and_moves_with_j() {
    use ledgerly_app::screens::bills_pending::{BillsPendingScreen, PendingFeed};
    let (_api, books) = sample("s25_bp_draw.ledgerly");
    let sprayer = row(&books, "Hand sprayer", "", "", "").item.unwrap();
    let ksk = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Kisan Seva Kendra")
        .unwrap()
        .id;
    let pending = |tracking: &str| TrackingPending {
        tracking: tracking.to_owned(),
        party: ksk,
        item: sprayer,
        first_date: date!(2026 - 11 - 21),
        noted: Qty(Decimal::from(4)),
        billed: Qty(Decimal::ZERO),
        pending: Qty(Decimal::from(4)),
    };
    let mut s = BillsPendingScreen::new(ledgerly_api::TrackingSide::Sales, date!(2026 - 11 - 21));
    s.set_feed(PendingFeed::Rows(vec![
        pending("DlvN/0001"),
        pending("DlvN/0002"),
    ]));
    let egui_ctx = egui::Context::default();
    let mut app = ctx(&books);
    let mut input = RawInput::default();
    input.events.push(egui::Event::Key {
        key: Key::J,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    let out = egui_ctx.run_ui(input, |ui| {
        assert!(matches!(s.ui(ui, &mut app), ScreenAction::Stay));
    });
    out.drop_without_applying_deltas();
    assert_eq!(s.selected(), 1);
    // A second J stays on the last row.
    let mut input = RawInput::default();
    input.events.push(egui::Event::Key {
        key: Key::J,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    let out = egui_ctx.run_ui(input, |ui| {
        let _ = s.ui(ui, &mut app);
    });
    out.drop_without_applying_deltas();
    assert_eq!(s.selected(), 1);
}
