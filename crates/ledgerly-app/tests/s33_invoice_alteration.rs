//! Round s33: a saved sales, purchase or note invoice opens on the invoice screen for alteration
//! (mock states `sales-invoice.alter` and `day-book.altered-invoice`).
//!
//! Provenance (`derived`):
//! - The product opens a voucher from the Day Book with Enter ("Press Enter to open the
//!   transaction", <https://help.tallysolutions.com/day-book-tally/>, read 2026-12-06) in
//!   alteration mode ("Open such master or voucher in alteration mode",
//!   <https://help.tallysolutions.com/edit-log-for-masters-transactions/>, read 2026-12-06), and
//!   Ctrl+A saves it. The mode of a saved invoice does not change in alteration ("the option to
//!   change the type from Item Invoice to Accounting Invoice is not provided in the voucher
//!   alteration mode", <https://help.tallysolutions.com/tally-prime/accounting/accounting-faq/>,
//!   read 2026-12-06).
//! - An untouched alteration is the stored voucher exactly: the engine then records nothing
//!   (`alter_voucher_with` returns no event when the voucher is unchanged). The fidelity check
//!   runs over every invoice of every sample company: each one either opens and saves back
//!   unchanged, or is refused with a reason (on opening, or before saving when the engine's
//!   lines for the same entries are not the stored ones).
//! - SI/0412 of the sample (assets/godavari.toml): Shree Ganesh Traders (state 27, as the
//!   company), 25 rolls of lateral (HSN 3917, 18%) at 3,850.00 and 67 nozzle sets (HSN 7419, 18%)
//!   at 505.00. Altered to 60 nozzle sets: taxable 25 x 3,850.00 + 60 x 505.00 = 96,250.00 +
//!   30,300.00 = 1,26,550.00; intra-State, so CGST 9% = 11,389.50 and SGST 9% = 11,389.50 (CGST
//!   Act s.9, IGST Act s.8); invoice value 1,26,550.00 + 22,779.00 = 1,49,329.00, no round-off.
//! - SI/0415 of the sample: a counter sale to "Cash sale (unregistered)" (state 27, as the company)
//!   received in Cash, 4 hand sprayers (5%) at 1,450.00 and 6 steel pickaxes (5%) at 640.00. The
//!   product takes Cash or a bank as the Party A/c name of a cash sale, with the buyer in Party
//!   Details ("Select Cash or Bank for cash sales and the party name for credit sales",
//!   <https://help.tallysolutions.com/tally-prime/sales-process/sales-of-goods-services/>, read
//!   2026-12-06). Altered to 2 sprayers: taxable 2 x 1,450.00 + 6 x 640.00 = 2,900.00 + 3,840.00
//!   = 6,740.00; intra-State, so CGST 2.5% = 168.50 and SGST 2.5% = 168.50; invoice value
//!   6,740.00 + 337.00 = 7,077.00, no round-off, all of it on Cash.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;
use std::time::{Duration, Instant};

use ledgerly_api::Api;
use ledgerly_app::screens::item_invoice::ItemInvoiceScreen;
use ledgerly_app::screens::report_view::VoucherViewScreen;
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, FinancialYear, Outcome, Paise, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, Voucher};
use ledgerly_sample::SampleError;
use time::OffsetDateTime;

type Make = fn(&Path, Clock) -> Result<Api, SampleError>;

const MAKERS: [(&str, Make); 16] = [
    ("sample", ledgerly_sample::create),
    (
        "negative_stock",
        ledgerly_sample::create_allowing_negative_stock,
    ),
    ("without_2b", ledgerly_sample::create_without_2b),
    (
        "cost_centres",
        ledgerly_sample::cost_centres::create_with_cost_centres,
    ),
    ("forex", ledgerly_sample::forex::create_with_forex),
    (
        "composition",
        ledgerly_sample::composition::create_composition,
    ),
    (
        "composition_without_category",
        ledgerly_sample::composition::create_composition_without_category,
    ),
    ("tds", ledgerly_sample::tds::create_tds),
    (
        "tds_not_enabled",
        ledgerly_sample::tds::create_tds_not_enabled,
    ),
    ("tds_abroad", ledgerly_sample::tds::create_tds_abroad),
    (
        "tds_abroad_return",
        ledgerly_sample::tds::create_tds_abroad_return,
    ),
    (
        "tds_abroad_27q",
        ledgerly_sample::tds::create_tds_abroad_27q,
    ),
    ("tds_with_tcs", ledgerly_sample::tds::create_tds_with_tcs),
    ("payroll", ledgerly_sample::payroll::create_payroll),
    (
        "payroll_masters",
        ledgerly_sample::payroll::create_payroll_masters,
    ),
    (
        "payroll_filed",
        ledgerly_sample::payroll::create_payroll_filed,
    ),
];

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn books_of(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

/// The app context over company `make`, with a worker on its API.
fn app_of(make: Make) -> (tempfile::TempDir, AppCtx) {
    let dir = tempfile::tempdir().unwrap();
    let api = make(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let books = books_of(&api);
    let app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (dir, app)
}

fn sample() -> (tempfile::TempDir, AppCtx) {
    app_of(ledgerly_sample::create)
}

fn id_of(books: &Books, number: &str) -> VoucherId {
    books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some(number))
        .unwrap()
        .id
}

fn frame(screen: &mut dyn Screen, app: &mut AppCtx) -> ScreenAction {
    let ctx = egui::Context::default();
    let mut action = ScreenAction::Stay;
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        action = screen.ui(ui, app);
    });
    out.drop_without_applying_deltas();
    action
}

/// Runs frames until the engine has answered for the invoice on screen, then asks to save: the
/// voucher the screen queues, or why it would not save.
fn save_now(screen: &mut ItemInvoiceScreen, app: &mut AppCtx) -> Result<Voucher, String> {
    let start = Instant::now();
    loop {
        frame(screen, app);
        let masters = app.books.as_ref().unwrap().masters.clone();
        if let Some(why) = screen.alteration_refused() {
            return Err(format!("refused: {why}"));
        }
        if screen.save_enabled(&masters) {
            screen.save(&masters);
            if let Some(v) = screen.take_save_request() {
                return Ok(v);
            }
        }
        if start.elapsed() > Duration::from_secs(20) {
            return Err(format!(
                "never saveable: status {:?}, error {:?}",
                screen.gst_status(&masters),
                screen.error_text()
            ));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Opens invoice `id` for alteration: the screen, or why it did not open.
fn open(app: &AppCtx, id: VoucherId) -> Result<ItemInvoiceScreen, String> {
    let books = app.books.as_ref().unwrap();
    match ItemInvoiceScreen::alter(books, id, fy()) {
        Ok(Outcome::Value(screen)) => Ok(screen),
        Ok(Outcome::Unsupported(u)) => Err(format!("refused: {}", u.reason)),
        Err(e) => Err(format!("error: {e}")),
    }
}

fn is_invoice_kind(books: &Books, v: &Voucher) -> bool {
    let base = books.masters.voucher_types.get(&v.type_id).unwrap().base;
    matches!(
        base,
        BaseVoucherKind::Sales
            | BaseVoucherKind::Purchase
            | BaseVoucherKind::CreditNote
            | BaseVoucherKind::DebitNote
    )
}

/// The books as the worker has them now.
fn worker_books(app: &AppCtx) -> Books {
    let mut ticket = app.api.as_ref().unwrap().run(|api: &mut Api| books_of(api));
    let start = Instant::now();
    loop {
        if let Poll::Ready(b) = ticket.poll() {
            return b;
        }
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn the_sample_s_item_invoices_open_for_alteration_and_save_back_unchanged() {
    let (_dir, mut app) = sample();
    let books = app.books.clone().unwrap();
    for number in ["SI/0412", "SI/0417", "PB/0144"] {
        let id = id_of(&books, number);
        let mut screen = open(&app, id).unwrap_or_else(|e| panic!("{number}: {e}"));
        assert_eq!(screen.altering().unwrap().id, id, "{number}");
        let sent = save_now(&mut screen, &mut app).unwrap_or_else(|e| panic!("{number}: {e}"));
        assert_eq!(&sent, books.vouchers.get(&id).unwrap(), "{number}");
    }
}

#[test]
fn every_sample_invoice_saves_back_unchanged_or_is_refused_with_a_reason() {
    let mut changed = Vec::new();
    let mut opened = 0usize;
    for (name, make) in MAKERS {
        let (_dir, mut app) = app_of(make);
        let books = app.books.clone().unwrap();
        for (id, stored) in &books.vouchers {
            if !is_invoice_kind(&books, stored) {
                continue;
            }
            let result = open(&app, *id).and_then(|mut s| save_now(&mut s, &mut app));
            match result {
                Ok(sent) => {
                    opened += 1;
                    if &sent != stored {
                        changed.push(format!(
                            "{name} {:?}: sent {sent:?}\nstored {stored:?}",
                            stored.number
                        ));
                    }
                }
                Err(why) => assert!(
                    why.starts_with("refused: ") && why.len() > "refused: ".len(),
                    "{name} {:?}: {why}",
                    stored.number
                ),
            }
        }
    }
    assert_eq!(changed, Vec::<String>::new());
    assert_ne!(opened, 0);
}

#[test]
fn an_invoice_whose_stored_lines_are_not_the_engine_s_is_refused_before_saving() {
    // PB/0118 is an opening bill carried into the sample with no GST on it (assets/godavari.toml,
    // section "history"): the engine would tax its purchase line, so saving it through the invoice
    // screen would change figures the user did not touch. (Until round s111 SI/0372 was such a
    // bill too; it now states its tax.)
    let (_dir, mut app) = sample();
    let books = app.books.clone().unwrap();
    let id = id_of(&books, "PB/0118");
    let result = open(&app, id).and_then(|mut s| save_now(&mut s, &mut app));
    let why = result.unwrap_err();
    assert!(why.starts_with("refused: "), "{why}");
}

#[test]
fn an_altered_quantity_is_saved_on_the_same_invoice_with_the_tax_worked_out_again() {
    let (_dir, mut app) = sample();
    let books = app.books.clone().unwrap();
    let id = id_of(&books, "SI/0412");
    let stored = books.vouchers.get(&id).unwrap().clone();
    let mut screen = open(&app, id).unwrap();
    // Line 2 is the nozzle sets.
    "60".clone_into(&mut screen.draft_mut().rows[1].qty_text);
    let start = Instant::now();
    let party = stored.party.unwrap();
    loop {
        frame(&mut screen, &mut app);
        let altered = worker_books(&app);
        let now = altered.vouchers.get(&id).unwrap();
        if now != &stored {
            assert_eq!(now.id, stored.id);
            assert_eq!(now.number.as_deref(), Some("SI/0412"));
            assert_eq!(now.inventory_lines[1].amount, Paise::new(3_030_000));
            let party_line = now.ledger_lines.iter().find(|l| l.ledger == party).unwrap();
            assert_eq!(party_line.amount.amount, Paise::new(14_932_900));
            // No new voucher was made.
            assert_eq!(altered.vouchers.len(), books.vouchers.len());
            break;
        }
        let masters = app.books.as_ref().unwrap().masters.clone();
        if screen.save_enabled(&masters) {
            screen.save(&masters);
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "not altered: {:?} {:?}",
            screen.error_text(),
            screen.gst_status(&masters)
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn enter_hands_an_invoice_to_the_invoice_screen_s_alteration() {
    let (_dir, mut app) = sample();
    let books = app.books.clone().unwrap();
    let id = id_of(&books, "SI/0412");
    let mut view = VoucherViewScreen::new(id).for_alteration();
    match frame(&mut view, &mut app) {
        ScreenAction::Replace(screen) => {
            assert_eq!(
                screen.title(&ledgerly_app::i18n::Tr::default()),
                "Sales alteration SI/0412"
            );
        }
        ScreenAction::Stay | ScreenAction::Push(_) | ScreenAction::Pop => {
            panic!(
                "the view hands over to the invoice screen: {:?}",
                view.display_only()
            )
        }
    }
}

#[test]
fn the_mode_of_an_invoice_does_not_change_in_alteration() {
    let (_dir, app) = sample();
    let books = app.books.clone().unwrap();
    let mut screen = open(&app, id_of(&books, "SI/0412")).unwrap();
    assert_eq!(screen.mode_choices().len(), 1);
    screen.open_mode_list();
    assert_eq!(screen.mode_list(), None);
}

#[test]
fn an_alteration_keeps_the_order_number_its_lines_carry() {
    // SI/0412 with both lines marked as billed against an order SO/0007 (the sample has no order
    // invoice; the books are changed here only to carry the reference). The engine's pending list
    // for an alteration still counts this invoice, so the screen keeps the stored Order No. and
    // its items instead of picking them again from that list.
    let (_dir, app) = sample();
    let mut books = app.books.clone().unwrap();
    let id = id_of(&books, "SI/0412");
    let mut v = books.vouchers.get(&id).unwrap().clone();
    let mut lines = v.inventory_lines.to_vec();
    for l in &mut lines {
        l.refs.order = Some("SO/0007".to_owned());
    }
    let items: Vec<_> = lines.iter().map(|l| l.item).collect();
    v.inventory_lines = lines.into();
    books.vouchers.insert(id, v);
    let mut screen = match ItemInvoiceScreen::alter(&books, id, fy()).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let pick = screen.draft().order.clone().unwrap();
    assert_eq!(pick.number, "SO/0007");
    assert_eq!(pick.items, items);
    screen.set_order(None);
    assert_eq!(screen.draft().order, Some(pick));
    let built = screen.draft().build_voucher(&books.masters, fy()).unwrap();
    assert!(
        built
            .inventory_lines
            .iter()
            .all(|l| l.refs.order.as_deref() == Some("SO/0007"))
    );
}

#[test]
fn a_cash_sale_opens_for_alteration_and_saves_back_unchanged() {
    let (_dir, mut app) = sample();
    let books = app.books.clone().unwrap();
    let id = id_of(&books, "SI/0415");
    let mut screen = open(&app, id).unwrap();
    let masters = books.masters.clone();
    let cash = masters
        .ledgers
        .values()
        .find(|l| l.name == "Cash")
        .unwrap()
        .id;
    assert_eq!(screen.draft().received_in, Some(cash));
    // Cash keeps no bills: the bill-wise panel takes none.
    assert!(!screen.draft().takes_bills(&masters));
    let sent = save_now(&mut screen, &mut app).unwrap();
    assert_eq!(&sent, books.vouchers.get(&id).unwrap());
}

#[test]
fn an_altered_cash_sale_keeps_its_value_on_cash_with_the_tax_worked_out_again() {
    let (_dir, mut app) = sample();
    let books = app.books.clone().unwrap();
    let id = id_of(&books, "SI/0415");
    let stored = books.vouchers.get(&id).unwrap().clone();
    let cash = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Cash")
        .unwrap()
        .id;
    let mut screen = open(&app, id).unwrap();
    // Line 1 is the hand sprayers.
    "2".clone_into(&mut screen.draft_mut().rows[0].qty_text);
    let sent = save_now(&mut screen, &mut app).unwrap();
    assert_eq!(sent.id, id);
    assert_eq!(sent.party, stored.party);
    assert!(
        !sent
            .ledger_lines
            .iter()
            .any(|l| Some(l.ledger) == stored.party)
    );
    let cash_line = sent.ledger_lines.iter().find(|l| l.ledger == cash).unwrap();
    assert_eq!(cash_line.amount.amount, Paise::new(707_700));
    assert!(cash_line.bills.is_empty());
}

#[test]
fn an_invoice_is_not_received_in_a_ledger_that_is_not_cash_or_a_bank() {
    let (_dir, app) = sample();
    let books = app.books.clone().unwrap();
    let id = id_of(&books, "SI/0415");
    let mut v = books.vouchers.get(&id).unwrap().clone();
    v.ledger_lines = Vec::new().into();
    v.gst = None;
    let sales = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Sales")
        .unwrap()
        .id;
    let mut ticket = app
        .api
        .as_ref()
        .unwrap()
        .run(move |api: &mut Api| api.invoice_gst_received_in(&v, sales).unwrap());
    let start = Instant::now();
    let answer = loop {
        if let Poll::Ready(a) = ticket.poll() {
            break a;
        }
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(2));
    };
    match answer {
        Outcome::Unsupported(u) => assert!(u.reason.contains("cash or bank"), "{}", u.reason),
        Outcome::Value(_) => panic!("a sales ledger took the value of a cash sale"),
    }
}
