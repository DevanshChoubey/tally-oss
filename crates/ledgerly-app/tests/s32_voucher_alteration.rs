//! Round s32: a saved accounting voucher opens on the entry screen for alteration (mock state
//! `journal.alter`).
//!
//! Provenance (`derived`):
//! - The product opens a voucher from the Day Book with Enter ("Press Enter to open the
//!   transaction", <https://help.tallysolutions.com/day-book-tally/>, read 2026-12-06) in
//!   alteration mode ("Open such master or voucher in alteration mode",
//!   <https://help.tallysolutions.com/edit-log-for-masters-transactions/>, read 2026-12-06), and
//!   Ctrl+A saves it.
//! - An untouched alteration is the stored voucher exactly: the engine then records nothing
//!   (`alter_voucher_with` returns no event when the voucher is unchanged). The fidelity check
//!   below runs over every voucher of every sample company: each one either opens and saves back
//!   unchanged, or is refused with a reason.
//! - JV/0032 of the sample (assets/godavari.toml): Depreciation Dr 15,333.00, Plant and
//!   machinery Cr 15,333.00. Altered to 15,500.00, both lines move by 15,500.00 - 15,333.00 =
//!   167.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;

use ledgerly_api::{Api, Cell, Command, Detail, ReportKind, default_report_params};
use ledgerly_app::screens::report_view::VoucherViewScreen;
use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
use ledgerly_core::{Clock, DrCr, FinancialYear, Outcome, Paise, SignedAmount, VoucherId};
use ledgerly_model::Books;
use ledgerly_sample::SampleError;
use time::OffsetDateTime;

type Make = fn(&Path, Clock) -> Result<Api, SampleError>;

const MAKERS: [(&str, Make); 17] = [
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
    ("sample_again", ledgerly_sample::create),
];

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn books(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn sample() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    (dir, api)
}

fn id_of(books: &Books, number: &str) -> VoucherId {
    books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some(number))
        .unwrap()
        .id
}

/// Opens voucher `id` for alteration and saves it untouched: the voucher the screen sends, or why
/// it did not open.
fn untouched(books: &Books, id: VoucherId) -> Result<ledgerly_model::Voucher, String> {
    match VoucherEntryScreen::alter(books, id, fy()) {
        Ok(Outcome::Value(mut screen)) => {
            screen.save(&books.masters);
            screen.take_save_request().ok_or_else(|| {
                format!(
                    "saving untouched did not give a voucher: {:?}",
                    screen.error_text()
                )
            })
        }
        Ok(Outcome::Unsupported(u)) => Err(format!("refused: {}", u.reason)),
        Err(e) => Err(format!("error: {e}")),
    }
}

#[test]
fn every_sample_voucher_saves_back_unchanged_or_is_refused_with_a_reason() {
    let mut changed = Vec::new();
    let mut opened = 0usize;
    for (name, make) in MAKERS {
        let dir = tempfile::tempdir().unwrap();
        let api = make(
            &dir.path().join("s.ledgerly"),
            Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
        )
        .unwrap();
        let books = books(&api);
        for (id, stored) in &books.vouchers {
            match untouched(&books, *id) {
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
fn the_sample_s_accounting_vouchers_open_for_alteration() {
    let (_dir, api) = sample();
    let books = books(&api);
    for number in [
        "JV/0032", "PY/0315", "PY/0316", "PY/0318", "RC/0215", "RC/0219", "CT/0021",
    ] {
        let id = id_of(&books, number);
        let screen = match VoucherEntryScreen::alter(&books, id, fy()) {
            Ok(Outcome::Value(s)) => s,
            other => panic!(
                "{number}: {:?}",
                other.map(|o| matches!(o, Outcome::Value(_)))
            ),
        };
        assert_eq!(screen.altering().unwrap().id, id, "{number}");
    }
}

#[test]
fn an_invoice_or_a_stock_voucher_does_not_open_on_the_entry_screen() {
    let (_dir, api) = sample();
    let books = books(&api);
    for number in ["SI/0412", "PB/0144"] {
        let id = id_of(&books, number);
        match VoucherEntryScreen::alter(&books, id, fy()) {
            Ok(Outcome::Unsupported(u)) => assert_ne!(u.reason, ""),
            other => panic!(
                "{number}: {:?}",
                other.map(|o| matches!(o, Outcome::Value(_)))
            ),
        }
    }
}

#[test]
fn an_altered_amount_is_sent_for_the_same_voucher_and_the_ledgers_move_by_the_difference() {
    let (_dir, mut api) = sample();
    let before = books(&api);
    let id = id_of(&before, "JV/0032");
    let Ok(Outcome::Value(mut screen)) = VoucherEntryScreen::alter(&before, id, fy()) else {
        panic!("JV/0032 opens")
    };
    screen.set_amount_text(0, "15500");
    screen.set_amount_text(1, "15500");
    screen.save(&before.masters);
    let sent = screen.take_save_request().unwrap();
    let stored = &before.vouchers.get(&id).unwrap();
    assert_eq!(sent.id, id);
    assert_eq!(sent.number, stored.number);
    assert_eq!(sent.date, stored.date);
    let amount = |v: &ledgerly_model::Voucher, side: DrCr| {
        v.ledger_lines
            .iter()
            .find(|l| l.amount.side == side)
            .map(|l| (l.ledger, l.amount))
            .unwrap()
    };
    let dep = amount(stored, DrCr::Dr).0;
    let plant = amount(stored, DrCr::Cr).0;
    assert_eq!(
        amount(&sent, DrCr::Dr),
        (dep, SignedAmount::dr(Paise::new(1_550_000)))
    );
    assert_eq!(
        amount(&sent, DrCr::Cr),
        (plant, SignedAmount::cr(Paise::new(1_550_000)))
    );
    assert_eq!(tb_closing(&api, "Depreciation"), dr(12_266_400));
    assert_eq!(tb_closing(&api, "Plant and machinery"), dr(182_466_700));
    match api.execute(Command::AlterVoucher(sent)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let after = books(&api);
    assert_eq!(after.vouchers.len(), before.vouchers.len());
    assert_eq!(after.vouchers.get(&id).unwrap().number, stored.number);
    assert_eq!(tb_closing(&api, "Depreciation"), dr(12_283_100));
    assert_eq!(tb_closing(&api, "Plant and machinery"), dr(182_450_000));
}

fn dr(paise: i64) -> Cell {
    Cell::Amount(SignedAmount::dr(Paise::new(paise)))
}

/// The trial balance's closing cell for ledger `name`, up to the sample's today. Hand check from
/// assets/godavari.toml: Depreciation has no opening and two journals, 1,07,331.00 and JV/0032;
/// Plant and machinery opens Dr 19,47,331.00 and is credited the same two amounts.
fn tb_closing(api: &Api, name: &str) -> Cell {
    let b = books(api);
    let mut params = default_report_params(ReportKind::TrialBalance, &b).unwrap();
    let today = ledgerly_sample::today().unwrap();
    params.period = ledgerly_core::Period::new(b.company.fy_start, today).unwrap();
    params.as_of = today;
    params.detail = Detail::Detailed;
    let Outcome::Value(report) = api.report(&params).unwrap() else {
        panic!("trial balance")
    };
    let row = report.rows.iter().find(|r| r.label == name).unwrap();
    // The trial balance shows a ledger's closing in its Debit or its Credit column.
    let shown: Vec<&Cell> = row.cells.iter().filter(|c| **c != Cell::Empty).collect();
    assert_eq!(shown.len(), 1, "{name}: {:?}", row.cells);
    shown[0].clone()
}

/// One frame of `screen` with `books` and no worker.
fn frame(screen: &mut dyn ledgerly_app::Screen, books: &Books) -> ledgerly_app::ScreenAction {
    frame_locked(screen, books, None)
}

fn frame_locked(
    screen: &mut dyn ledgerly_app::Screen,
    books: &Books,
    lock_date: Option<time::Date>,
) -> ledgerly_app::ScreenAction {
    let mut app = ledgerly_app::AppCtx {
        books: Some(books.clone()),
        lock_date,
        ..ledgerly_app::AppCtx::default()
    };
    let ctx = egui::Context::default();
    let mut action = ledgerly_app::ScreenAction::Stay;
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        action = screen.ui(ui, &mut app);
    });
    out.drop_without_applying_deltas();
    action
}

#[test]
fn enter_hands_an_accounting_voucher_to_the_entry_screen_s_alteration() {
    let (_dir, api) = sample();
    let books = books(&api);
    let id = id_of(&books, "JV/0032");
    let mut view = VoucherViewScreen::new(id).for_alteration();
    match frame(&mut view, &books) {
        ledgerly_app::ScreenAction::Replace(screen) => {
            assert_eq!(
                screen.title(&ledgerly_app::i18n::Tr::default()),
                "Journal alteration JV/0032"
            );
        }
        ledgerly_app::ScreenAction::Stay
        | ledgerly_app::ScreenAction::Push(_)
        | ledgerly_app::ScreenAction::Pop => panic!("the view hands over to the entry screen"),
    }
}

#[test]
fn enter_on_a_payment_with_two_credit_lines_hands_it_to_the_entry_screen_in_double_entry_mode() {
    let (_dir, api) = sample();
    let books = books(&api);
    // Round s33 left PY/0305, a payment with two credit lines, the one voucher of the sample
    // shown for display on Enter. Round s34: it opens on the entry screen in double entry mode
    // (help.tallysolutions.com/record-payment-transactions/, read 2026-12-06), so every voucher
    // of the sample now hands over on Enter.
    let id = id_of(&books, "PY/0305");
    let mut view = VoucherViewScreen::new(id).for_alteration();
    match frame(&mut view, &books) {
        ledgerly_app::ScreenAction::Replace(screen) => assert_eq!(
            screen.title(&ledgerly_app::i18n::Tr::default()),
            "Payment alteration PY/0305"
        ),
        ledgerly_app::ScreenAction::Stay
        | ledgerly_app::ScreenAction::Push(_)
        | ledgerly_app::ScreenAction::Pop => {
            panic!("the view hands over: {:?}", view.display_only())
        }
    }
}

#[test]
fn a_payment_with_two_credit_lines_saves_back_unchanged_and_altered_in_double_entry_mode() {
    let (_dir, mut api) = sample();
    let before = books(&api);
    let id = id_of(&before, "PY/0305");
    let stored = before.vouchers.get(&id).unwrap().clone();
    assert_eq!(untouched(&before, id).as_ref(), Ok(&stored));
    let Ok(Outcome::Value(mut screen)) = VoucherEntryScreen::alter(&before, id, fy()) else {
        panic!("PY/0305 opens")
    };
    assert!(screen.draft().double_entry);
    assert_eq!(screen.draft().rows.len(), stored.ledger_lines.len());
    // Rent typed from 1,75,000.00 to 1,70,000.00 and Discount received from 18,400.00 to
    // 13,400.00, so debit and credit agree (provenance: derived, 47,62,548.00 - 5,000.00 =
    // 47,57,548.00 on each side); the reconciled bank line is not touched.
    screen.set_amount_text(3, "170000");
    screen.set_amount_text(9, "13400");
    screen.save(&before.masters);
    let sent = screen
        .take_save_request()
        .unwrap_or_else(|| panic!("{:?}", screen.error_text()));
    assert_eq!(sent.id, id);
    assert_eq!(sent.number, stored.number);
    let amounts: Vec<SignedAmount> = sent.ledger_lines.iter().map(|l| l.amount).collect();
    assert_eq!(amounts[3], SignedAmount::dr(Paise::new(17_000_000)));
    assert_eq!(amounts[8], SignedAmount::cr(Paise::new(474_414_800)));
    assert_eq!(amounts[9], SignedAmount::cr(Paise::new(1_340_000)));
    // The sample's books are locked to 31-10-2026, PY/0305's date: the lock is moved back first,
    // as the locked-period test of this file does, so the engine takes the alteration.
    api.execute(Command::LockPeriod(time::macros::date!(2026 - 04 - 01)))
        .unwrap();
    match api.execute(Command::AlterVoucher(sent)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn a_view_opened_for_display_stays_a_view() {
    let (_dir, api) = sample();
    let books = books(&api);
    let id = id_of(&books, "JV/0032");
    let mut view = VoucherViewScreen::new(id);
    assert!(matches!(
        frame(&mut view, &books),
        ledgerly_app::ScreenAction::Stay
    ));
    assert_eq!(view.display_only(), None);
}

#[test]
fn esc_on_an_untouched_alteration_leaves_without_asking_and_a_change_asks() {
    let (_dir, api) = sample();
    let books = books(&api);
    let id = id_of(&books, "JV/0032");
    let Ok(Outcome::Value(mut screen)) = VoucherEntryScreen::alter(&books, id, fy()) else {
        panic!("JV/0032 opens")
    };
    assert!(screen.request_leave());
    screen.set_amount_text(0, "15500");
    assert!(!screen.request_leave());
    assert!(screen.is_confirming_discard());
}

/// A sample payment or receipt whose account line carries a bank date and which opens for
/// alteration: its id and that line's ledger and bank date.
fn reconciled(books: &Books) -> (VoucherId, ledgerly_core::LedgerId, time::Date) {
    books
        .vouchers
        .values()
        .find_map(|v| {
            let line = v
                .ledger_lines
                .iter()
                .find(|l| l.rare.bank.as_ref().is_some_and(|b| b.bank_date.is_some()))?;
            let opens = matches!(
                VoucherEntryScreen::alter(books, v.id, fy()),
                Ok(Outcome::Value(_))
            );
            let date = line.rare.bank.as_ref()?.bank_date?;
            opens.then_some((v.id, line.ledger, date))
        })
        .unwrap_or_else(|| {
            panic!("the sample has a reconciled payment or receipt that opens for alteration")
        })
}

/// The product, on saving an altered reconciled voucher, asks whether to retain or remove the
/// bank date (help.tallysolutions.com/bank-status-during-voucher-entry/, read 2026-12-06). The
/// entry screen does not ask yet, so it never drops the bank date on its own: a changed mode on
/// the same bank keeps it (the product's Retain), and a changed bank ledger is refused here
/// instead of being saved unreconciled. Seen failing: the changed mode saved with no bank date,
/// which the API would have taken as removing the match; with the drop check off, the new bank
/// ledger was sent.
#[test]
fn a_reconciled_voucher_s_bank_date_is_never_dropped_by_the_entry_screen() {
    let (_dir, api) = sample();
    let b = books(&api);
    let (id, bank, date) = reconciled(&b);
    let stored = b.vouchers.get(&id).unwrap();
    let then = stored
        .ledger_lines
        .iter()
        .find(|l| l.ledger == bank)
        .and_then(|l| l.rare.bank.as_ref())
        .unwrap();
    let other = if then.instrument == ledgerly_model::InstrumentKind::Rtgs {
        ledgerly_model::InstrumentKind::Imps
    } else {
        ledgerly_model::InstrumentKind::Rtgs
    };
    let Ok(Outcome::Value(mut screen)) = VoucherEntryScreen::alter(&b, id, fy()) else {
        panic!("opens")
    };
    screen.choose_mode(other);
    screen.save(&b.masters);
    let sent = screen.take_save_request().unwrap();
    let now = sent
        .ledger_lines
        .iter()
        .find(|l| l.ledger == bank)
        .and_then(|l| l.rare.bank.as_ref())
        .unwrap();
    assert_eq!(now.instrument, other);
    assert_eq!(now.bank_date, Some(date));

    // Another bank ledger on the account line.
    let other_bank = b
        .masters
        .ledgers
        .values()
        .find(|l| l.bank.is_some() && l.id != bank)
        .unwrap();
    let Ok(Outcome::Value(mut screen)) = VoucherEntryScreen::alter(&b, id, fy()) else {
        panic!("opens")
    };
    for _ in 0..4 {
        if screen.focus() == ledgerly_app::screens::voucher_entry::Field::Ledger(0) {
            break;
        }
        screen.submit(&b.masters);
    }
    screen.set_ledger_text(0, &other_bank.name);
    screen.submit(&b.masters);
    screen.save(&b.masters);
    assert_eq!(screen.take_save_request(), None);
    // The save asks first (help.tallysolutions.com/bank-status-during-voucher-entry/, read
    // 2026-12-06); a bank date retained for another bank ledger is refused with the reason.
    assert_eq!(screen.asking_reconciled(), Some(date));
    screen.answer_reconciled(
        &b.masters,
        ledgerly_app::screens::voucher_entry::BankDateChoice::Retain,
    );
    assert_eq!(screen.take_save_request(), None);
    let why = screen.error_text().unwrap_or_default().to_owned();
    assert!(why.contains("reconciled"), "{why}");
}

/// Opening a payment or receipt with bills and pressing Enter through every field (accepting what
/// each holds) changes nothing: the save is the stored voucher. Covers the bill panel the fidelity
/// check above skips by saving at once. Written after the code; it passed first.
#[test]
fn enter_through_every_field_of_a_payment_and_a_receipt_saves_them_unchanged() {
    let (_dir, api) = sample();
    let b = books(&api);
    for number in ["RC/0215", "PY/0318"] {
        let id = id_of(&b, number);
        let Ok(Outcome::Value(mut screen)) = VoucherEntryScreen::alter(&b, id, fy()) else {
            panic!("{number} opens")
        };
        let mut seen = Vec::new();
        for _ in 0..80 {
            let at = screen.focus();
            seen.push(at);
            screen.submit(&b.masters);
            if screen.focus() == at {
                break;
            }
        }
        // derived: the walk went through the bill-wise panel (the stored bill on the party).
        assert!(
            seen.contains(&ledgerly_app::screens::voucher_entry::Field::Bill(0)),
            "{number}: {seen:?}"
        );
        screen.save(&b.masters);
        let sent = screen.take_save_request().unwrap_or_else(|| {
            panic!(
                "{number}: no save after {seen:?}: {:?}",
                screen.error_text()
            )
        });
        assert_eq!(
            &sent,
            b.vouchers.get(&id).unwrap(),
            "{number} after {seen:?}"
        );
    }
}

/// Mock `receipt.alter-reconciled`: RC/0208 of the sample is reconciled with the bank on 2 May
/// 2026. Altered to 10,02,000.00, the save asks first (help.tallysolutions.com/
/// bank-status-during-voucher-entry/, read 2026-12-06: R removes the bank date, A retains it, B
/// goes back). R sends the voucher with no bank date, which the bank reconciliation then lists as
/// unreconciled; A sends it with the bank date kept; Esc goes back with nothing sent. Seen
/// failing: the screen had no question to answer (compile error).
#[test]
fn saving_an_altered_reconciled_voucher_asks_to_remove_or_retain_the_bank_date() {
    use ledgerly_app::screens::voucher_entry::BankDateChoice;
    let (_dir, api) = sample();
    let b = books(&api);
    let id = id_of(&b, "RC/0208");
    let cleared = Some(time::macros::date!(2026 - 05 - 02));
    let bank_dates = |v: &ledgerly_model::Voucher| -> Vec<Option<time::Date>> {
        v.ledger_lines
            .iter()
            .filter_map(|l| l.rare.bank.as_ref().map(|b| b.bank_date))
            .collect()
    };
    assert_eq!(bank_dates(b.vouchers.get(&id).unwrap()), vec![cleared]);
    let open = || {
        let Ok(Outcome::Value(mut screen)) = VoucherEntryScreen::alter(&b, id, fy()) else {
            panic!("RC/0208 opens")
        };
        screen.set_amount_text(1, "1002000");
        screen
    };

    // Asked; Esc goes back with nothing sent.
    let mut screen = open();
    screen.save(&b.masters);
    assert_eq!(screen.take_save_request(), None);
    assert_eq!(screen.asking_reconciled(), cleared);
    // The key bar is named by the question, as the mock's is.
    assert_eq!(
        ledgerly_app::Screen::key_bar_name(&screen, &ledgerly_app::i18n::Tr::default()),
        "Reconciled voucher"
    );
    screen.answer_reconciled(&b.masters, BankDateChoice::Back);
    assert_eq!(screen.asking_reconciled(), None);
    assert_eq!(screen.take_save_request(), None);

    // R: no bank date.
    let mut screen = open();
    screen.save(&b.masters);
    screen.answer_reconciled(&b.masters, BankDateChoice::Remove);
    let sent = screen.take_save_request().unwrap();
    assert_eq!(bank_dates(&sent), vec![None]);
    assert!(
        sent.ledger_lines
            .iter()
            .all(|l| l.amount.amount == Paise::new(100_200_000))
    );

    // A: the bank date kept.
    let mut screen = open();
    screen.save(&b.masters);
    screen.answer_reconciled(&b.masters, BankDateChoice::Retain);
    let sent = screen.take_save_request().unwrap();
    assert_eq!(bank_dates(&sent), vec![cleared]);
}

/// The bill-wise panel of an alteration lists the bills as they stand without this voucher, so a
/// bill it settled shows what it settled open again. Provenance: derived from the sample
/// (assets/godavari.toml): PY/0318 pays Kaveri Packaging 50,000.00 against KP/2198, so KP/2198
/// is open 50,000.00 more without it than with it (a bill's open amount is the signed sum of its
/// allocations).
#[test]
fn the_bill_panel_of_an_alteration_counts_the_bills_without_this_voucher() {
    let (_dir, api) = sample();
    let b = books(&api);
    let id = id_of(&b, "PY/0318");
    let Ok(Outcome::Value(mut screen)) = VoucherEntryScreen::alter(&b, id, fy()) else {
        panic!("PY/0318 opens")
    };
    for _ in 0..8 {
        if matches!(
            screen.focus(),
            ledgerly_app::screens::voucher_entry::Field::Bill(_)
        ) {
            break;
        }
        screen.submit(&b.masters);
    }
    let open = |bills: &[ledgerly_api::OpenBill]| {
        bills
            .iter()
            .find(|bill| bill.name == "KP/2198")
            .map_or(Paise::ZERO, |bill| bill.open.amount)
    };
    let Some(Ok(Outcome::Value(listed))) = screen.read_open_bills(&api) else {
        panic!("the panel asks for the open bills")
    };
    let kaveri = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name.starts_with("Kaveri Packaging"))
        .unwrap()
        .id;
    let Ok(Outcome::Value(now)) = api.open_bills(kaveri, time::macros::date!(2026 - 11 - 20))
    else {
        panic!("open bills")
    };
    assert_eq!(
        open(&listed).get() - open(&now).get(),
        5_000_000,
        "KP/2198 with PY/0318's 50,000.00 open again"
    );
}

/// A new mode on a reconciled line keeps its instrument number and bank date and saves without
/// asking: the product asks only when the amount or instrument number changes
/// (help.tallysolutions.com/bank-status-during-voucher-entry/, read 2026-12-06). Provenance:
/// derived.
#[test]
fn a_new_mode_keeps_a_reconciled_line_s_instrument_number_without_asking() {
    let (_dir, api) = sample();
    let mut b = books(&api);
    // RC/0208 (reconciled on 2 May 2026) given an instrument number in memory: no reconciled line
    // of the sample carries one.
    let id = id_of(&b, "RC/0208");
    let voucher = b.vouchers.get_mut(&id).unwrap();
    let line = voucher
        .ledger_lines
        .iter_mut()
        .find(|l| l.rare.bank.is_some())
        .unwrap();
    let bank = line.ledger;
    line.rare.bank_mut().unwrap().instrument_number = Some("UTR 0208".to_owned());
    let then = line.rare.bank.clone();
    let then = then.unwrap();
    let other = if then.instrument == ledgerly_model::InstrumentKind::Rtgs {
        ledgerly_model::InstrumentKind::Imps
    } else {
        ledgerly_model::InstrumentKind::Rtgs
    };
    let Ok(Outcome::Value(mut screen)) = VoucherEntryScreen::alter(&b, id, fy()) else {
        panic!("opens")
    };
    screen.choose_mode(other);
    screen.save(&b.masters);
    assert_eq!(screen.asking_reconciled(), None);
    let sent = screen.take_save_request().unwrap();
    let now = sent
        .ledger_lines
        .iter()
        .find(|l| l.ledger == bank)
        .and_then(|l| l.rare.bank.as_ref())
        .unwrap();
    assert_eq!(now.instrument, other);
    assert_eq!(now.instrument_number, then.instrument_number);
    assert_eq!(now.bank_date, then.bank_date);
}

/// A voucher inside the locked period opens for display only, saying so in the Audit card, so
/// nobody types into a voucher the engine will not save. The product's pages on back-dated
/// vouchers say only that the user "will not be allowed to alter" a voucher in the restricted
/// period (help.tallysolutions.com/tally-prime/access-control-data-security/data-security-faq/,
/// read 2026-12-06), not whether it opens; display only is our choice (PARITY-GAPS). A voucher
/// after the lock date still opens for alteration.
#[test]
fn a_voucher_in_the_locked_period_opens_for_display_and_says_why() {
    let (_dir, api) = sample();
    let books = books(&api);
    let lock = Some(time::macros::date!(2026 - 10 - 31));
    let mut view = VoucherViewScreen::new(id_of(&books, "RC/0208")).for_alteration();
    assert!(matches!(
        frame_locked(&mut view, &books, lock),
        ledgerly_app::ScreenAction::Stay
    ));
    assert_eq!(
        view.display_only(),
        Some(
            "the books are locked to 31 Oct 2026, and a voucher dated on or before it cannot be altered"
        )
    );
    let mut view = VoucherViewScreen::new(id_of(&books, "JV/0032")).for_alteration();
    assert!(matches!(
        frame_locked(&mut view, &books, lock),
        ledgerly_app::ScreenAction::Replace(_)
    ));
}

/// With the lock moved back to the day the books begin, the reconciled RC/0208 altered to
/// 10,02,000.00 and answered R saves: the engine takes the voucher with no bank date
/// (help.tallysolutions.com/bank-status-during-voucher-entry/, read 2026-12-06). Provenance:
/// derived; the figures are the sample's (assets/godavari.toml) and the typed amount.
#[test]
fn an_altered_reconciled_voucher_answered_remove_saves_unreconciled() {
    let (_dir, mut api) = sample();
    match api
        .execute(Command::LockPeriod(time::macros::date!(2026 - 04 - 01)))
        .unwrap()
    {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let b = books(&api);
    let id = id_of(&b, "RC/0208");
    let Ok(Outcome::Value(mut screen)) = VoucherEntryScreen::alter(&b, id, fy()) else {
        panic!("RC/0208 opens")
    };
    screen.set_amount_text(1, "1002000");
    screen.save(&b.masters);
    screen.answer_reconciled(
        &b.masters,
        ledgerly_app::screens::voucher_entry::BankDateChoice::Remove,
    );
    let sent = screen.take_save_request().unwrap();
    match api.execute(Command::AlterVoucher(sent)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let after = books(&api);
    let saved = after.vouchers.get(&id).unwrap();
    let bank = saved
        .ledger_lines
        .iter()
        .find_map(|l| l.rare.bank.as_ref().map(|k| (l.amount, k.bank_date)))
        .unwrap();
    assert_eq!(bank, (SignedAmount::dr(Paise::new(100_200_000)), None));
}

/// The answer to the reconciled-voucher question is for one save of one draft: a refused Retain
/// asks again on the next save, and an R answered for a save the books refused does not strip
/// the bank date from a later save of a changed draft. Provenance: derived from the product's
/// page (help.tallysolutions.com/bank-status-during-voucher-entry/, read 2026-12-06): the question
/// is asked on saving an altered reconciled voucher.
#[test]
fn the_answer_to_the_reconciled_question_holds_for_one_save_only() {
    use ledgerly_app::screens::voucher_entry::BankDateChoice;
    let (_dir, api) = sample();
    let b = books(&api);
    let (id, bank, date) = reconciled(&b);
    let other_bank = b
        .masters
        .ledgers
        .values()
        .find(|l| l.bank.is_some() && l.id != bank)
        .unwrap();
    let Ok(Outcome::Value(mut screen)) = VoucherEntryScreen::alter(&b, id, fy()) else {
        panic!("opens")
    };
    for _ in 0..4 {
        if screen.focus() == ledgerly_app::screens::voucher_entry::Field::Ledger(0) {
            break;
        }
        screen.submit(&b.masters);
    }
    screen.set_ledger_text(0, &other_bank.name);
    screen.submit(&b.masters);
    screen.save(&b.masters);
    screen.answer_reconciled(&b.masters, BankDateChoice::Retain);
    assert_eq!(screen.take_save_request(), None);
    screen.save(&b.masters);
    assert_eq!(screen.asking_reconciled(), Some(date), "asked again");

    // RC/0208: R for a changed amount, the books refuse the save, the amount is put back.
    let id = id_of(&b, "RC/0208");
    let Ok(Outcome::Value(mut screen)) = VoucherEntryScreen::alter(&b, id, fy()) else {
        panic!("RC/0208 opens")
    };
    screen.set_amount_text(1, "1002000");
    screen.save(&b.masters);
    screen.answer_reconciled(&b.masters, BankDateChoice::Remove);
    assert!(screen.take_save_request().is_some());
    screen.save_failed("refused");
    screen.set_amount_text(1, "1020000");
    screen.save(&b.masters);
    let sent = screen.take_save_request().unwrap();
    let kept: Vec<_> = sent
        .ledger_lines
        .iter()
        .filter_map(|l| l.rare.bank.as_ref().map(|k| k.bank_date))
        .collect();
    assert_eq!(kept, vec![Some(time::macros::date!(2026 - 05 - 02))]);
}

/// PY/0316 (City Power, 14,860.00 from Saptagiri Commercial Bank A/c) matched to its statement
/// line with a confirmed match, then altered on the entry screen to 14,900.00. The save asks
/// Retain or Remove (help.tallysolutions.com/bank-status-during-voucher-entry/, read 2026-12-06).
/// Retain sends the bank date with the changed amount, which the books refuse with the statement
/// line named (a match must agree with its line); Remove sends no bank date, and the books take
/// the confirmed match back in the same commit ("the reconciliation link with the bank
/// transaction gets removed", same page): the statement line is pending again. Seen failing:
/// with Remove made to keep the bank date (a mutation of `with_bank_choice`), the books refused
/// the save.
#[test]
fn a_confirmed_match_is_taken_back_when_its_altered_voucher_is_saved_with_remove() {
    let (_dir, mut api) = sample();
    let b = books(&api);
    let id = id_of(&b, "PY/0316");
    let bank = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Saptagiri Commercial Bank A/c")
        .unwrap()
        .id;
    let statement = api.bank_statements(bank).first().unwrap().0;
    let Outcome::Value(candidates) = api.bank_suggestions(statement, &[]).unwrap() else {
        panic!("suggestions")
    };
    let pick = candidates
        .into_iter()
        .find(|c| c.vouchers == vec![id])
        .expect("the matcher offers PY/0316");
    match api.confirm_bank_match(statement, &pick).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let matched = |api: &Api| {
        api.bank_matches(statement)
            .unwrap()
            .into_iter()
            .any(|m| m.vouchers.contains(&id))
    };
    assert!(matched(&api));
    let b = books(&api);
    let alter = |choice| {
        let Ok(Outcome::Value(mut screen)) = VoucherEntryScreen::alter(&b, id, fy()) else {
            panic!("PY/0316 opens")
        };
        screen.set_amount_text(1, "14900");
        screen.save(&b.masters);
        assert!(screen.asking_reconciled().is_some(), "the save asks first");
        assert_eq!(screen.take_save_request(), None);
        screen.answer_reconciled(&b.masters, choice);
        screen.take_save_request().unwrap()
    };
    let retained = alter(ledgerly_app::screens::voucher_entry::BankDateChoice::Retain);
    match api.execute(Command::AlterVoucher(retained)).unwrap() {
        Outcome::Unsupported(u) => assert!(
            u.reason.contains(&format!(
                "matched to statement line {}",
                pick.statement_lines[0]
            )),
            "{}",
            u.reason
        ),
        Outcome::Value(_) => panic!("a retained bank date with a new amount is refused"),
    }
    assert!(matched(&api));
    let removed = alter(ledgerly_app::screens::voucher_entry::BankDateChoice::Remove);
    match api.execute(Command::AlterVoucher(removed)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    assert!(!matched(&api), "the match is taken back");
    let saved = books(&api).vouchers.get(&id).cloned().unwrap();
    assert!(
        saved.ledger_lines.iter().all(|l| l
            .rare
            .bank
            .as_ref()
            .is_none_or(|k| k.bank_date.is_none()))
    );
}

#[test]
fn a_payment_in_double_entry_mode_says_so_under_its_title() {
    let (_dir, api) = sample();
    let books = books(&api);
    let id = id_of(&books, "PY/0305");
    let Ok(Outcome::Value(screen)) = VoucherEntryScreen::alter(&books, id, fy()) else {
        panic!("PY/0305 opens")
    };
    assert_eq!(
        ledgerly_app::Screen::subtitle(&screen, &ledgerly_app::i18n::Tr::default()).as_deref(),
        Some(
            "Altering the saved voucher of 31-10-2026 \u{b7} double entry mode: each ledger its own \
             Dr or Cr line \u{b7} Ctrl+A saves the change; the number stays"
        )
    );
}
