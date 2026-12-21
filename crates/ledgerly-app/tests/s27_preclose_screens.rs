//! Round s27: pre-closing orders from the order outstandings (Alt+W, mock
//! `order-outstanding.preclose` and `.preclosed`), from a delivery note line against an order
//! (`stock-note.preclose`) and from the saved order (`balance-sheet.voucher-preclose`).
//!
//! Source: the pre-close sales order page (<https://help.tallysolutions.com/pre-close-sales-order/>,
//! read 2026-12-01): in Sales Orders (Due Only), select orders (Space selects several), Alt+W
//! (Preclose Orders), the Pre-Close Quantity and the Reason for Pre-Close; Alt+W again (Set
//! Quantity) fills the quantity, "Verify or modify"; "The Nett Balance column will display the
//! balance quantity". A delivery note against a sales order takes a Pre-Close Quantity and Reason
//! on its line. The order itself: Alt+W, the Reason and the Closed on date. Expected figures are
//! derived by hand next to each one.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::Duration;

use egui::{Key, RawInput};
use ledgerly_api::{Api, Command, TrackingSide};
use ledgerly_app::screens::order_outstanding::{OrderFeed, OrderOutstandingScreen};
use ledgerly_app::screens::report_view::{ItemPreclose, Notice, VoucherViewScreen, voucher_view};
use ledgerly_app::screens::stock_note::{
    NOT_APPLICABLE, NoteField, NoteKind, NoteNotice, NoteRow, StockNoteScreen,
};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Clock, Decimal, FinancialYear, LedgerId, Outcome, Qty, StockItemId, VoucherId,
};
use ledgerly_model::Books;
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
        .find(|i| i.name.starts_with(prefix) && !i.batches_enabled)
        .unwrap();
    (it.id, it.name.clone())
}

fn screen(books: &Books, kind: NoteKind, on: time::Date) -> StockNoteScreen {
    match StockNoteScreen::open(books, kind, fy(), on).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn row(books: &Books, prefix: &str, qty: &str, rate: &str) -> NoteRow {
    let (id, name) = item(books, prefix);
    NoteRow {
        item: Some(id),
        item_text: name,
        qty_text: qty.to_owned(),
        rate_text: rate.to_owned(),
        ..NoteRow::default()
    }
}

/// Draws `s` until `done` holds, with the engine answering on its worker.
fn run_until<S: Screen>(s: &mut S, app: &mut AppCtx, done: impl Fn(&S) -> bool) {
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

fn press(key: Key, modifiers: egui::Modifiers) -> RawInput {
    RawInput {
        events: vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..RawInput::default()
    }
}

fn q(n: i64) -> Qty {
    Qty(Decimal::from(n))
}

/// The sample with SO/1 (10 hand sprayers for Kisan Seva Kendra on 18 Nov) and a delivery note
/// of 4 against it on 21 Nov. Returns the API, the books and the order's id.
fn ordered(name: &str) -> (Api, Books, VoucherId) {
    let (mut api, books) = sample(name);
    let mut order = screen(&books, NoteKind::SalesOrder, date!(2026 - 11 - 18));
    order.draft.party = Some(ledger(&books, "Kisan Seva Kendra"));
    "Kisan Seva Kendra".clone_into(&mut order.draft.party_text);
    order.draft.rows[0] = row(&books, "Hand sprayer", "10", "1080");
    "SO/1".clone_into(&mut order.draft.rows[0].order_text);
    let out = api
        .execute(Command::PostVoucher(
            order.draft.build(&books.masters, fy()).unwrap(),
        ))
        .unwrap();
    let Outcome::Value(posted) = out else {
        panic!("{out:?}");
    };
    let id = posted.posted.unwrap().id;
    let books = api.books().unwrap().value().unwrap();
    let mut note = screen(&books, NoteKind::DeliveryNote, date!(2026 - 11 - 21));
    note.draft.party = Some(ledger(&books, "Kisan Seva Kendra"));
    "Kisan Seva Kendra".clone_into(&mut note.draft.party_text);
    note.draft.rows[0] = row(&books, "Hand sprayer", "4", "1080");
    "SO/1".clone_into(&mut note.draft.rows[0].order_text);
    NOT_APPLICABLE.clone_into(&mut note.draft.rows[0].tracking_text);
    note.draft.rows[0].godown_text = String::new();
    let built = note.draft.build(&books.masters, fy()).unwrap();
    let out = api.execute(Command::PostVoucher(built)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    let books = api.books().unwrap().value().unwrap();
    (api, books, id)
}

fn rows_of(s: &OrderOutstandingScreen) -> Vec<(String, Qty, Qty, Qty, Vec<String>)> {
    let OrderFeed::Rows(rows) = s.feed() else {
        panic!("{:?}", s.feed());
    };
    rows.iter()
        .map(|r| {
            (
                r.order.clone(),
                r.fulfilled,
                r.preclosed,
                r.pending,
                r.reasons.clone(),
            )
        })
        .collect()
}

#[test]
fn alt_w_on_the_outstandings_precloses_the_row_with_its_reason() {
    let (api, books, _) = ordered("s27_pc_list.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut list = OrderOutstandingScreen::new(TrackingSide::Sales, date!(2026 - 11 - 23));
    run_until(&mut list, &mut app, |s| {
        !matches!(s.feed(), OrderFeed::Loading)
    });
    // Alt+W opens the pre-close panel on the selected row, quantity blank.
    let egui_ctx = egui::Context::default();
    let out = egui_ctx.run_ui(press(Key::W, egui::Modifiers::ALT), |ui| {
        let _stay = list.ui(ui, &mut app);
    });
    out.drop_without_applying_deltas();
    let panel = list.preclose_panel().expect("Alt+W opens the panel");
    assert_eq!(panel.rows.len(), 1);
    assert_eq!(panel.rows[0].order, "SO/1");
    // provenance: derived. 10 ordered, 4 delivered: the Nett Balance is 6.
    assert_eq!(panel.rows[0].balance, q(6));
    assert_eq!(panel.rows[0].qty_text, "");
    // Alt+W again sets the quantity to the Nett Balance (Set Quantity).
    let out = egui_ctx.run_ui(press(Key::W, egui::Modifiers::ALT), |ui| {
        let _stay = list.ui(ui, &mut app);
    });
    out.drop_without_applying_deltas();
    assert_eq!(list.preclose_panel().unwrap().rows[0].qty_text, "6");
    // Verify or modify: 2, with a reason.
    {
        let panel = list.preclose_panel_mut().unwrap();
        "2".clone_into(&mut panel.rows[0].qty_text);
        "Season over".clone_into(&mut panel.rows[0].reason_text);
    }
    list.save_preclose();
    run_until(&mut list, &mut app, |s| {
        s.preclose_panel().is_none() && !matches!(s.feed(), OrderFeed::Loading)
    });
    // provenance: derived. 10 - 4 - 2 = 4 left; the reason is kept.
    assert_eq!(
        rows_of(&list),
        vec![(
            "SO/1".to_owned(),
            q(4),
            q(2),
            q(4),
            vec!["Season over".to_owned()]
        )]
    );
}

#[test]
fn the_engine_s_refusal_of_a_preclose_keeps_the_panel_open_with_the_reason() {
    let (api, books, _) = ordered("s27_pc_refuse.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut list = OrderOutstandingScreen::new(TrackingSide::Sales, date!(2026 - 11 - 23));
    run_until(&mut list, &mut app, |s| {
        !matches!(s.feed(), OrderFeed::Loading)
    });
    list.open_preclose();
    {
        let panel = list.preclose_panel_mut().unwrap();
        // 7 is more than the 6 pending.
        "7".clone_into(&mut panel.rows[0].qty_text);
        "Too many".clone_into(&mut panel.rows[0].reason_text);
    }
    list.save_preclose();
    run_until(&mut list, &mut app, |s| s.preclose_note().is_some());
    let note = list.preclose_note().unwrap();
    assert!(note.starts_with("Not saved: "), "{note}");
    assert!(note.contains("pre-close"), "{note}");
    assert!(list.preclose_panel().is_some());
}

#[test]
fn space_marks_rows_and_alt_w_takes_every_marked_row() {
    let (api, books, _) = ordered("s27_pc_space.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut list = OrderOutstandingScreen::new(TrackingSide::Sales, date!(2026 - 11 - 23));
    run_until(&mut list, &mut app, |s| {
        !matches!(s.feed(), OrderFeed::Loading)
    });
    let egui_ctx = egui::Context::default();
    let out = egui_ctx.run_ui(press(Key::Space, egui::Modifiers::NONE), |ui| {
        let _stay = list.ui(ui, &mut app);
    });
    out.drop_without_applying_deltas();
    assert_eq!(list.marked(), vec![0]);
    let out = egui_ctx.run_ui(press(Key::Space, egui::Modifiers::NONE), |ui| {
        let _stay = list.ui(ui, &mut app);
    });
    out.drop_without_applying_deltas();
    assert_eq!(list.marked(), Vec::<usize>::new());
}

/// A delivery note on 23 Nov for Kisan Seva Kendra of `qty` hand sprayers against SO/1.
fn against_so1(books: &Books, qty: &str) -> StockNoteScreen {
    let mut note = screen(books, NoteKind::DeliveryNote, date!(2026 - 11 - 23));
    note.draft.party = Some(ledger(books, "Kisan Seva Kendra"));
    "Kisan Seva Kendra".clone_into(&mut note.draft.party_text);
    note.draft.rows[0] = row(books, "Hand sprayer", qty, "1080");
    "SO/1".clone_into(&mut note.draft.rows[0].order_text);
    NOT_APPLICABLE.clone_into(&mut note.draft.rows[0].tracking_text);
    note
}

#[test]
fn a_delivery_note_line_against_an_order_keeps_its_pre_close() {
    let (_api, books, _) = ordered("s27_pc_note_draft.ledgerly");
    let mut note = against_so1(&books, "4");
    "2".clone_into(&mut note.draft.rows[0].preclose_text);
    "Rest not needed".clone_into(&mut note.draft.rows[0].reason_text);
    let v = note.draft.build(&books.masters, fy()).unwrap();
    assert_eq!(
        v.inventory_lines[0].refs.preclose,
        Some(ledgerly_model::Preclose {
            qty: q(2),
            reason: "Rest not needed".to_owned(),
            on: None,
        })
    );
    // A reason with no quantity, or a quantity on a line against no order, is said at once.
    note.draft.rows[0].preclose_text.clear();
    let err = note
        .draft
        .build(&books.masters, fy())
        .unwrap_err()
        .to_string();
    assert!(err.contains("Pre-Close Qty"), "{err}");
    "2".clone_into(&mut note.draft.rows[0].preclose_text);
    note.draft.rows[0].order_text = NOT_APPLICABLE.to_owned();
    let err = note
        .draft
        .build(&books.masters, fy())
        .unwrap_err()
        .to_string();
    assert!(err.contains("Order No."), "{err}");
}

#[test]
fn the_pre_close_cells_follow_the_quantity_on_a_line_against_an_order() {
    let (_api, books, _) = ordered("s27_pc_note_cells.ledgerly");
    let mut note = screen(&books, NoteKind::DeliveryNote, date!(2026 - 11 - 23));
    assert!(!note.shows_preclose());
    let mut note2 = against_so1(&books, "4");
    assert!(note2.shows_preclose());
    note2.submit(&books.masters, NoteField::Qty(0));
    assert_eq!(note2.focus(), NoteField::Preclose(0));
    note2.submit(&books.masters, NoteField::Preclose(0));
    assert_eq!(note2.focus(), NoteField::Reason(0));
    note2.submit(&books.masters, NoteField::Reason(0));
    assert_eq!(note2.focus(), NoteField::Rate(0));
    // A line against no order has nothing to pre-close.
    note.draft.rows[0] = row(&books, "Hand sprayer", "4", "1080");
    note.submit(&books.masters, NoteField::Qty(0));
    assert_eq!(note.focus(), NoteField::Rate(0));
}

#[test]
fn a_delivery_note_that_precloses_the_rest_clears_the_order_from_the_list() {
    let (api, books, _) = ordered("s27_pc_note_save.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut note = against_so1(&books, "4");
    "2".clone_into(&mut note.draft.rows[0].preclose_text);
    "Rest not needed".clone_into(&mut note.draft.rows[0].reason_text);
    note.save(&books.masters);
    run_until(&mut note, &mut app, |s| match s.notice() {
        Some(NoteNotice::Info(t)) => t.starts_with("Saved"),
        Some(NoteNotice::Error(_)) => true,
        None => false,
    });
    assert!(
        matches!(note.notice(), Some(NoteNotice::Info(t)) if t.starts_with("Saved")),
        "{:?}",
        note.notice()
    );
    let mut list = OrderOutstandingScreen::new(TrackingSide::Sales, date!(2026 - 11 - 23));
    run_until(&mut list, &mut app, |s| {
        !matches!(s.feed(), OrderFeed::Loading)
    });
    // provenance: derived. 10 ordered, 4 + 4 delivered, 2 pre-closed: 10 - 8 - 2 = 0, so SO/1
    // leaves the list.
    assert_eq!(rows_of(&list), Vec::new());
}

/// The books as the worker's API now holds them.
fn books_of(app: &AppCtx) -> Books {
    let mut ticket = app
        .api
        .as_ref()
        .unwrap()
        .run(|api| api.books().unwrap().value().unwrap());
    for _ in 0..2000 {
        if let ledgerly_app::worker::Poll::Ready(books) = ticket.poll() {
            return books;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the engine did not answer");
}

fn frame<S: Screen>(s: &mut S, app: &mut AppCtx, input: RawInput) {
    let egui_ctx = egui::Context::default();
    let out = egui_ctx.run_ui(input, |ui| {
        let _stay = s.ui(ui, app);
    });
    out.drop_without_applying_deltas();
}

#[test]
fn alt_w_on_the_saved_order_precloses_what_is_pending_on_the_closed_on_date() {
    let (api, books, id) = ordered("s27_pc_order.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut view = VoucherViewScreen::new(id);
    frame(&mut view, &mut app, RawInput::default());
    assert!(view.preclose_form().is_none());
    // Alt+W on the order asks the Reason and the Closed on date.
    frame(&mut view, &mut app, press(Key::W, egui::Modifiers::ALT));
    let form = view
        .preclose_form_mut()
        .expect("Alt+W opens the pre-close form");
    "Customer closed the season".clone_into(&mut form.reason);
    "23-11-2026".clone_into(&mut form.closed_on);
    frame(&mut view, &mut app, press(Key::A, egui::Modifiers::COMMAND));
    run_until(&mut view, &mut app, |s| s.preclose_note().is_some());
    assert!(
        // The voucher's own number (the sample numbers orders 1, 2, ...), not the line's Order No.
        matches!(
            view.preclose_note(),
            Some(Notice::Info(t)) if t == "Pre-closed 1: what was pending is closed on 23 Nov 2026."
        ),
        "{:?}",
        view.preclose_note()
    );
    assert!(view.preclose_form().is_none());
    let books = books_of(&app);
    let shown = voucher_view(&books, id).unwrap();
    // provenance: derived. 10 ordered, 4 delivered by 23 Nov: the 6 still pending are
    // pre-closed on the Closed on date, with the reason.
    assert_eq!(
        shown.items[0].preclosed,
        Some(ItemPreclose {
            qty: q(6),
            reason: "Customer closed the season".to_owned(),
            on: date!(2026 - 11 - 23),
        })
    );
    let mut list = OrderOutstandingScreen::new(TrackingSide::Sales, date!(2026 - 11 - 23));
    run_until(&mut list, &mut app, |s| {
        !matches!(s.feed(), OrderFeed::Loading)
    });
    // provenance: derived. 10 - 4 - 6 = 0, so SO/1 leaves the list.
    assert_eq!(rows_of(&list), Vec::new());
}

#[test]
fn a_closed_on_before_the_order_keeps_the_form_open_with_the_engine_s_reason() {
    let (api, books, id) = ordered("s27_pc_order_early.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut view = VoucherViewScreen::new(id);
    frame(&mut view, &mut app, press(Key::W, egui::Modifiers::ALT));
    let form = view.preclose_form_mut().unwrap();
    "Customer closed the season".clone_into(&mut form.reason);
    "10-11-2026".clone_into(&mut form.closed_on);
    frame(&mut view, &mut app, press(Key::A, egui::Modifiers::COMMAND));
    run_until(&mut view, &mut app, |s| s.preclose_note().is_some());
    assert!(
        matches!(view.preclose_note(), Some(Notice::Error(t)) if t.contains("pre-close")),
        "{:?}",
        view.preclose_note()
    );
    assert!(view.preclose_form().is_some());
    assert_eq!(
        voucher_view(&books_of(&app), id).unwrap().items[0].preclosed,
        None
    );
}

#[test]
fn alt_w_on_a_voucher_that_is_not_an_order_opens_no_form() {
    let (api, books, _) = ordered("s27_pc_order_not.ledgerly");
    let note = books
        .vouchers
        .values()
        .find(|v| {
            books.masters.voucher_types[&v.type_id].base
                == ledgerly_model::BaseVoucherKind::DeliveryNote
        })
        .unwrap()
        .id;
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut view = VoucherViewScreen::new(note);
    frame(&mut view, &mut app, press(Key::W, egui::Modifiers::ALT));
    assert!(view.preclose_form().is_none());
}

fn shell_frame(
    ctx: &egui::Context,
    shell: &mut ledgerly_app::shell::Shell,
    events: Vec<egui::Event>,
) {
    let out = ctx.run_ui(
        RawInput {
            events,
            ..RawInput::default()
        },
        |ui| shell.show(ui),
    );
    out.drop_without_applying_deltas();
}

/// Draws the shell until `done` holds for its books (bounded).
fn shell_until(
    ctx: &egui::Context,
    shell: &mut ledgerly_app::shell::Shell,
    done: impl Fn(&Books) -> bool,
) {
    for _ in 0..2000 {
        shell_frame(ctx, shell, Vec::new());
        if shell.app_ctx_mut().books.as_ref().is_some_and(&done) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the shell's books never showed the change");
}

fn key_event(key: Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn the_shell_reads_the_books_again_after_the_order_is_pre_closed() {
    let (api, _, id) = ordered("s27_pc_order_shell.ledgerly");
    let mut shell = ledgerly_app::shell::Shell::new(Box::new(VoucherViewScreen::new(id)));
    shell.app_ctx_mut().api = Some(ApiWorker::spawn(api).unwrap());
    ledgerly_app::shell::submit::note_changed();
    let ctx = egui::Context::default();
    shell_until(&ctx, &mut shell, |b| b.vouchers.contains_key(&id));
    // Alt+W opens the form with the Reason focused; the reason, Tab, the Closed on date, Ctrl+A.
    shell_frame(
        &ctx,
        &mut shell,
        vec![key_event(Key::W, egui::Modifiers::ALT)],
    );
    shell_frame(&ctx, &mut shell, Vec::new());
    shell_frame(
        &ctx,
        &mut shell,
        vec![egui::Event::Text("Customer closed the season".to_owned())],
    );
    shell_frame(
        &ctx,
        &mut shell,
        vec![key_event(Key::Tab, egui::Modifiers::NONE)],
    );
    shell_frame(
        &ctx,
        &mut shell,
        vec![egui::Event::Text("23-11-2026".to_owned())],
    );
    shell_frame(
        &ctx,
        &mut shell,
        vec![key_event(Key::A, egui::Modifiers::COMMAND)],
    );
    // provenance: derived. 10 ordered less 4 delivered: 6 pre-closed, and the shell's copy of the
    // books (what every screen reads) shows it.
    shell_until(&ctx, &mut shell, |b| {
        b.vouchers.get(&id).unwrap().inventory_lines[0]
            .refs
            .preclose
            .as_ref()
            .is_some_and(|p| p.qty == q(6))
    });
}

#[test]
fn the_shell_reads_the_books_again_after_the_outstandings_pre_close() {
    let (api, _, id) = ordered("s27_pc_list_shell.ledgerly");
    let list = OrderOutstandingScreen::new(TrackingSide::Sales, date!(2026 - 11 - 23));
    let mut shell = ledgerly_app::shell::Shell::new(Box::new(list));
    shell.app_ctx_mut().api = Some(ApiWorker::spawn(api).unwrap());
    ledgerly_app::shell::submit::note_changed();
    let ctx = egui::Context::default();
    shell_until(&ctx, &mut shell, |b| b.vouchers.contains_key(&id));
    for _ in 0..50 {
        shell_frame(&ctx, &mut shell, Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
    // Alt+W opens the panel, Alt+W again sets the Nett Balance, Tab, the reason, Ctrl+A.
    shell_frame(
        &ctx,
        &mut shell,
        vec![key_event(Key::W, egui::Modifiers::ALT)],
    );
    shell_frame(&ctx, &mut shell, Vec::new());
    shell_frame(
        &ctx,
        &mut shell,
        vec![key_event(Key::W, egui::Modifiers::ALT)],
    );
    shell_frame(
        &ctx,
        &mut shell,
        vec![key_event(Key::Tab, egui::Modifiers::NONE)],
    );
    shell_frame(
        &ctx,
        &mut shell,
        vec![egui::Event::Text("Season over".to_owned())],
    );
    shell_frame(
        &ctx,
        &mut shell,
        vec![key_event(Key::A, egui::Modifiers::COMMAND)],
    );
    // provenance: derived. 10 ordered less 4 delivered: the Nett Balance 6 is pre-closed, and
    // the shell's copy of the books shows it.
    shell_until(&ctx, &mut shell, |b| {
        b.vouchers.get(&id).unwrap().inventory_lines[0]
            .refs
            .preclose
            .as_ref()
            .is_some_and(|p| p.qty == q(6))
    });
}

#[test]
fn the_pre_close_button_pre_closes_as_ctrl_a_does() {
    let (api, books, id) = ordered("s27_pc_order_button.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut view = VoucherViewScreen::new(id);
    let egui_ctx = egui::Context::default();
    egui_ctx.enable_accesskit();
    let mut draw = |view: &mut VoucherViewScreen, events: Vec<egui::Event>| {
        let mut named = Vec::new();
        let out = egui_ctx.run_ui(
            RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 800.0),
                )),
                ..RawInput::default()
            },
            |ui| {
                let _stay = view.ui(ui, &mut app);
                named = ledgerly_app::ui::capture::collect_named(ui.ctx());
            },
        );
        out.drop_without_applying_deltas();
        named
    };
    draw(&mut view, vec![key_event(Key::W, egui::Modifiers::ALT)]);
    let form = view.preclose_form_mut().unwrap();
    "Customer closed the season".clone_into(&mut form.reason);
    "23-11-2026".clone_into(&mut form.closed_on);
    let named = draw(&mut view, Vec::new());
    let button = named
        .iter()
        .find(|n| n.name == "Pre-close")
        .unwrap_or_else(|| panic!("no Pre-close button among {named:?}"))
        .rect
        .center();
    let press = |pressed| egui::Event::PointerButton {
        pos: button,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    draw(
        &mut view,
        vec![egui::Event::PointerMoved(button), press(true)],
    );
    draw(&mut view, vec![press(false)]);
    for _ in 0..2000 {
        draw(&mut view, Vec::new());
        if view.preclose_note().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        matches!(view.preclose_note(), Some(Notice::Info(t)) if t.starts_with("Pre-closed 1:")),
        "{:?}",
        view.preclose_note()
    );
}

/// Round s34: a pre-closed order re-opened by removing the Pre-Close Quantity in an alteration of
/// the delivery note that pre-closed it (the delivery note alters on its own screen since round
/// s33, mock `stock-note.alter`). The pre-close is on the note's line, so with it gone the order's
/// rest is pending again.
#[test]
fn removing_the_pre_close_in_an_altered_delivery_note_re_opens_the_order() {
    let (api, books, _) = ordered("s34_pc_reopen.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut note = against_so1(&books, "4");
    "2".clone_into(&mut note.draft.rows[0].preclose_text);
    "Rest not needed".clone_into(&mut note.draft.rows[0].reason_text);
    note.save(&books.masters);
    run_until(&mut note, &mut app, |s| {
        s.notice().is_some_and(|n| {
            matches!(n, NoteNotice::Info(t) if t.starts_with("Saved"))
                || matches!(n, NoteNotice::Error(_))
        })
    });
    let books = books_of(&app);
    app.books = Some(books.clone());
    let id = books
        .vouchers
        .values()
        .find(|v| v.inventory_lines.iter().any(|l| l.refs.preclose.is_some()))
        .unwrap()
        .id;
    let Outcome::Value(mut altered) = StockNoteScreen::alter(&books, id, fy()).unwrap() else {
        panic!("the delivery note opens for alteration")
    };
    assert_eq!(altered.draft.rows[0].preclose_text, "2");
    altered.draft.rows[0].preclose_text.clear();
    altered.draft.rows[0].reason_text.clear();
    altered.save(&books.masters);
    let v = altered
        .take_save_request()
        .unwrap_or_else(|| panic!("{:?}", altered.notice()));
    let mut ticket = app
        .api
        .as_ref()
        .unwrap()
        .run(move |api| api.execute(Command::AlterVoucher(v)).unwrap());
    let out = loop {
        if let ledgerly_app::worker::Poll::Ready(out) = ticket.poll() {
            break out;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    let after = books_of(&app);
    assert!(
        after
            .vouchers
            .get(&id)
            .unwrap()
            .inventory_lines
            .iter()
            .all(|l| l.refs.preclose.is_none())
    );
    app.books = Some(after);
    let mut list = OrderOutstandingScreen::new(TrackingSide::Sales, date!(2026 - 11 - 23));
    run_until(&mut list, &mut app, |s| {
        !matches!(s.feed(), OrderFeed::Loading)
    });
    // provenance: derived. 10 ordered, 4 + 4 delivered, nothing pre-closed: 10 - 8 = 2 pending.
    let rows = rows_of(&list);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!((rows[0].2, rows[0].3), (q(0), q(2)));
}
