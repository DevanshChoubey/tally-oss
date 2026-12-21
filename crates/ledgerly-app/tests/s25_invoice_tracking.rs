//! Round s25: a sales invoice against a delivery note (mock `sales-invoice.tracking`).
//!
//! Source: the delivery note page (<https://help.tallysolutions.com/delivery-note/>, read
//! 2026-11-29): the invoice is made against the note's tracking number, and the stock moved with
//! the note. The numbers offered are the party's rows of the engine's bills pending list; the one
//! picked goes on every stock line of the invoice. Expected figures are derived by hand next to
//! each one.
//!
//! Written after the code (round s25); checked by mutation instead: dropping the tracking number
//! from the stock lines, dropping the party filter, and dropping the engine's answer each made a
//! test fail.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::Duration;

use egui::RawInput;
use ledgerly_api::{Api, Command, TrackingPending};
use ledgerly_app::screens::item_invoice::{InvoiceMode, ItemInvoiceScreen};
use ledgerly_app::screens::stock_note::{NoteKind, NoteRow, StockNoteScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Decimal, FinancialYear, LedgerId, Outcome, Qty, StockItemId};
use ledgerly_model::{BaseVoucherKind, Books};
use time::OffsetDateTime;
use time::macros::date;

fn sample(name: &str) -> (Api, Books) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let Ok(Outcome::Value(books)) = api.books() else {
        panic!("the books did not load");
    };
    (api, books)
}

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn ledger(books: &Books, name: &str) -> LedgerId {
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap()
        .id
}

fn item(books: &Books, prefix: &str) -> (StockItemId, String) {
    let it = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with(prefix))
        .unwrap();
    (it.id, it.name.clone())
}

fn sales_invoice(books: &Books) -> ItemInvoiceScreen {
    let id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    match ItemInvoiceScreen::open_in(books, id, fy(), date!(2026 - 11 - 21), InvoiceMode::Item)
        .unwrap()
    {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn the_invoice_offers_the_party_s_numbers_and_its_lines_carry_the_one_picked() {
    let (_api, books) = sample("s25_inv_tracking.ledgerly");
    let ksk = ledger(&books, "Kisan Seva Kendra");
    let other = ledger(&books, "Shree Ganesh Traders");
    let (sprayer, sprayer_name) = item(&books, "Hand sprayer");
    let pending = |tracking: &str, party, qty: i64| TrackingPending {
        tracking: tracking.to_owned(),
        party,
        item: sprayer,
        first_date: date!(2026 - 11 - 20),
        noted: Qty(Decimal::from(qty)),
        billed: Qty(Decimal::ZERO),
        pending: Qty(Decimal::from(qty)),
    };
    let mut s = sales_invoice(&books);
    s.set_tracking_pending(
        date!(2026 - 11 - 21),
        vec![
            pending("DlvN/0002", other, 3),
            pending("DlvN/0001", ksk, 4),
            pending("DlvN/0003", ksk, 0),
        ],
    );
    // No party yet: nothing is offered.
    assert!(
        s.tracking_choices().is_empty(),
        "{:?}",
        s.tracking_choices()
    );
    s.draft_mut().party = Some(ksk);
    "Kisan Seva Kendra".clone_into(&mut s.draft_mut().party_text);
    "27".clone_into(&mut s.draft_mut().place_text);
    s.draft_mut().account = Some(ledger(&books, "Sales"));
    "Sales".clone_into(&mut s.draft_mut().account_text);
    // Only the party's number with something still pending.
    let offered: Vec<&str> = s
        .tracking_choices()
        .iter()
        .map(|p| p.tracking.as_str())
        .collect();
    assert_eq!(offered, vec!["DlvN/0001"]);

    s.set_tracking(Some("DlvN/0001".to_owned()));
    let row = &mut s.draft_mut().rows[0];
    row.item = Some(sprayer);
    row.item_text = sprayer_name;
    "4".clone_into(&mut row.qty_text);
    "1080".clone_into(&mut row.rate_text);
    let v = s.draft().build_voucher(&books.masters, fy()).unwrap();
    assert_eq!(v.inventory_lines.len(), 1);
    assert_eq!(
        v.inventory_lines[0].refs.tracking.as_deref(),
        Some("DlvN/0001")
    );

    s.set_tracking(None);
    let v = s.draft().build_voucher(&books.masters, fy()).unwrap();
    assert_eq!(v.inventory_lines[0].refs.tracking, None);
}

#[test]
fn the_invoice_asks_the_engine_for_the_pending_list() {
    let (mut api, books) = sample("s25_inv_tracking_engine.ledgerly");
    let ksk = ledger(&books, "Kisan Seva Kendra");
    let (sprayer, sprayer_name) = item(&books, "Hand sprayer");
    // A delivery note of 4 sprayers to the party under DlvN/0001, posted through the engine.
    let mut note =
        match StockNoteScreen::open(&books, NoteKind::DeliveryNote, fy(), date!(2026 - 11 - 20))
            .unwrap()
        {
            Outcome::Value(s) => s,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        };
    note.draft.party = Some(ksk);
    "Kisan Seva Kendra".clone_into(&mut note.draft.party_text);
    note.draft.rows[0] = NoteRow {
        item: Some(sprayer),
        item_text: sprayer_name,
        tracking_text: "DlvN/0001".to_owned(),
        qty_text: "4".to_owned(),
        rate_text: "1080".to_owned(),
        ..NoteRow::default()
    };
    let out = api
        .execute(Command::PostVoucher(
            note.draft.build(&books.masters, fy()).unwrap(),
        ))
        .unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    let books = api.books().unwrap().value().unwrap();

    let mut s = sales_invoice(&books);
    s.draft_mut().party = Some(ksk);
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books.clone()),
        api: Some(ApiWorker::spawn(api).unwrap()),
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
    for _ in 0..2000 {
        let out = ctx.run_ui(RawInput::default(), |ui| {
            let _stay = s.ui(ui, &mut app);
        });
        out.drop_without_applying_deltas();
        if !s.tracking_choices().is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let offered: Vec<(&str, Qty)> = s
        .tracking_choices()
        .iter()
        .map(|p| (p.tracking.as_str(), p.pending))
        .collect();
    // provenance: derived. 4 delivered under DlvN/0001, nothing billed: 4 pending.
    assert_eq!(offered, vec![("DlvN/0001", Qty(Decimal::from(4)))]);
}
