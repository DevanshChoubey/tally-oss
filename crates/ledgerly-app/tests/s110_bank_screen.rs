//! Round s110 on the bank screen: a line the books have through another statement, the two balances
//! of the tiles, and the bank details that are missing.
//!
//! Provenance (`derived`), worked by hand. The bank opens at Rs 1,000.00 debit and has one receipt of
//! Rs 500.00 on 5 April: books 1,500.00.
//!
//! - April's statement: opening 1000,00; row 4 credit 500,00 on 5 April; row 5 debit 10,00 on
//!   20 April; closing 1490,00 on 30 April. Before the charge is booked the books on 30 April are
//!   1,500.00, after it 1,500.00 - 10.00 = 1,490.00.
//! - The next one: opening 1500,00; row 4 the same debit of 10,00 on 20 April (1500 - 10 = 1490);
//!   row 5 another of 10,00 on 2 May (1490 - 10 = 1480); closing 1480,00 on 31 May.
//!
//! "Balance as per Bank Statement: Balance, as per the imported bank statement", beside the books'
//! (<https://help.tallysolutions.com/bank-recon-reports/>, read 2026-12-21).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;
use std::time::Duration;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Api, ApiError, BankLineVoucher, Command};
use ledgerly_app::screens::bank::{BankScreen, BankScreenError, ClosingBalances, LineStatus};
use ledgerly_app::shell::navigate::{bank_chooser_screen, bank_entry_screen, bank_screen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{
    BankStatementId, Clock, CompanyId, GroupId, LedgerId, Outcome, Paise, SignedAmount, StateCode,
    VoucherId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BankAllocation, BankDetails, BaseVoucherKind, Company, EntityKind, Features,
    InstrumentKind, Ledger, LedgerLine, NegativeStockPolicy, ReservedGroup, Voucher, VoucherMode,
    VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

const BANK: LedgerId = LedgerId(10);
const CHARGES: LedgerId = LedgerId(11);
const CUSTOMER: LedgerId = LedgerId(12);
const CASH: LedgerId = LedgerId(13);

const STATEMENT: &str = ":20:S1\r\n:25:0123456789\r\n:60F:C260401INR1000,00\r\n:61:260405C500,00NTRFNONREF//BK1\r\n:61:260420D10,00NTRFNONREF//CHG\r\n:86:BANK CHARGES\r\n:62F:C260430INR1490,00\r\n";
const NEXT: &str = ":20:S2\r\n:25:0123456789\r\n:60F:C260420INR1500,00\r\n:61:260420D10,00NTRFNONREF//CHG\r\n:61:260502D10,00NTRFNONREF//CHG2\r\n:62F:C260531INR1480,00\r\n";

fn group(kind: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Fictional Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(29).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn ledger(id: LedgerId, name: &str, kind: ReservedGroup, bank: Option<BankDetails>) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group(kind)),
        opening: SignedAmount::dr(Paise::new(if bank.is_some() { 100_000 } else { 0 })),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRareFields {
            bank: (ledger == BANK).then_some(BankAllocation {
                instrument: InstrumentKind::Neft,
                instrument_number: None,
                instrument_date: None,
                bank_date: None,
                favouring: None,
            }),
            ..ledgerly_model::LineRareFields::EMPTY
        }
        .into(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

fn receipt() -> Voucher {
    Voucher {
        id: VoucherId(1),
        type_id: default_voucher_types()
            .into_iter()
            .find(|t| t.base == BaseVoucherKind::Receipt)
            .unwrap()
            .id,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 04 - 05),
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(BANK, SignedAmount::dr(Paise::new(50_000))),
            line(CUSTOMER, SignedAmount::cr(Paise::new(50_000))),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

fn ok(out: Result<Outcome<ledgerly_api::CommandResult>, ApiError>) {
    match out {
        Ok(Outcome::Value(_)) => {}
        other => panic!("expected a committed value, got {other:?}"),
    }
}

fn company_file(dir: &Path) -> Api {
    let path = dir.join("company.ledgerly");
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let details = BankDetails {
        account_number: "0123456789".to_owned(),
        ifsc: "TEST0000001".to_owned(),
        bank_name: "Test Bank".to_owned(),
        branch: "Main".to_owned(),
    };
    for l in [
        ledger(
            BANK,
            "Bank Current Account",
            ReservedGroup::BankAccounts,
            Some(details),
        ),
        ledger(
            CHARGES,
            "Bank charges",
            ReservedGroup::IndirectExpenses,
            None,
        ),
        ledger(CUSTOMER, "Customer A", ReservedGroup::SundryDebtors, None),
        ledger(CASH, "Cash", ReservedGroup::CashInHand, None),
    ] {
        ok(api.execute(Command::CreateLedger(l)));
    }
    ok(api.execute(Command::PostVoucher(receipt())));
    match api
        .import_bank_statement(STATEMENT.as_bytes(), "generic-mt940", BANK)
        .unwrap()
    {
        Outcome::Value(_) => {}
        other @ Outcome::Unsupported(_) => panic!("statement not imported: {other:?}"),
    }
    api
}

fn settle(screen: &mut BankScreen, worker: &ApiWorker) {
    for _ in 0..2000 {
        screen.tick(Some(worker));
        if !screen.is_loading() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the bank screen did not settle within the bound");
}

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Runs one frame of the screen with `events`.
fn frame(ctx: &egui::Context, screen: &mut BankScreen, app: &mut AppCtx, events: Vec<Event>) {
    let out = ctx.run_ui(
        RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1400.0, 1000.0),
            )),
            ..RawInput::default()
        },
        |ui| {
            let _: ScreenAction = screen.ui(ui, app);
        },
    );
    out.drop_without_applying_deltas();
}

/// The company with the charge booked from April's statement, and the next statement imported.
fn overlapping(dir: &Path) -> Api {
    let mut api = company_file(dir);
    ok(api.voucher_from_bank_line(
        BankStatementId(1),
        &BankLineVoucher {
            row: 5,
            ledger: CHARGES,
            narration: "Bank charges".to_owned(),
        },
    ));
    match api
        .import_bank_statement(NEXT.as_bytes(), "generic-mt940", BANK)
        .unwrap()
    {
        Outcome::Value(_) => {}
        other @ Outcome::Unsupported(_) => panic!("statement not imported: {other:?}"),
    }
    api
}

fn focus(screen: &mut BankScreen, row: u32) {
    for _ in 0..4 {
        if screen.focused_line_no() == Some(row) {
            return;
        }
        screen.focus_next();
    }
    panic!("the focus does not reach row {row}");
}

#[test]
fn a_repeated_line_shows_as_in_the_books_and_needs_an_answer() {
    let dir = tempfile::tempdir().unwrap();
    let worker = ApiWorker::spawn(overlapping(dir.path())).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 05 - 31));
    settle(&mut screen, &worker);
    assert_eq!(screen.status(4), Some(LineStatus::InBooks));
    assert_eq!(screen.status(5), Some(LineStatus::Pending));
    let found = screen.in_books(4).unwrap().clone();
    assert!(found.certain);
    assert!(found.voucher.starts_with("Payment"), "{}", found.voucher);
    assert!(found.voucher.contains("20 Apr 2026"), "{}", found.voucher);
    focus(&mut screen, 4);
    assert!(matches!(
        screen.toggle_mark(),
        Err(BankScreenError::MaybeInBooks { line_no: 4, .. })
    ));
    screen.open_voucher_dialog().unwrap();
    screen.set_voucher_ledger("Bank charges");
    screen.save_voucher();
    settle(&mut screen, &worker);
    assert!(screen.voucher_dialog_open(), "nothing is saved unanswered");
    assert!(screen.voucher_error().is_some());
    assert_eq!(screen.status(4), Some(LineStatus::InBooks));
    screen.set_voucher_another(true);
    screen.save_voucher();
    settle(&mut screen, &worker);
    assert_eq!(screen.voucher_error(), None);
    assert_eq!(screen.status(4), Some(LineStatus::Matched));
}

#[test]
fn the_new_line_of_an_overlapping_statement_is_booked_without_a_question() {
    let dir = tempfile::tempdir().unwrap();
    let worker = ApiWorker::spawn(overlapping(dir.path())).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 05 - 31));
    settle(&mut screen, &worker);
    focus(&mut screen, 5);
    screen.open_voucher_dialog().unwrap();
    screen.set_voucher_ledger("Bank charges");
    screen.save_voucher();
    settle(&mut screen, &worker);
    assert_eq!(screen.voucher_error(), None);
    assert_eq!(screen.status(5), Some(LineStatus::Matched));
}

#[test]
fn the_tiles_have_the_statements_own_closing_and_follow_a_posted_voucher() {
    let dir = tempfile::tempdir().unwrap();
    let api = company_file(dir.path());
    let books = api.books().unwrap().value().unwrap();
    let worker = ApiWorker::spawn(api).unwrap();
    let mut screen = bank_screen(&books, BANK).unwrap();
    settle(&mut screen, &worker);
    let on = Some(date!(2026 - 04 - 30));
    // The last voucher is of 5 April; the balances are on 30 April and differ by the charge.
    assert_eq!(
        screen.closing_balances(),
        Some(ClosingBalances {
            on,
            statement: Paise::new(149_000),
            books: Some(Paise::new(150_000)),
        })
    );
    focus(&mut screen, 5);
    screen.open_voucher_dialog().unwrap();
    screen.set_voucher_ledger("Bank charges");
    screen.save_voucher();
    settle(&mut screen, &worker);
    assert_eq!(
        screen.closing_balances(),
        Some(ClosingBalances {
            on,
            statement: Paise::new(149_000),
            books: Some(Paise::new(149_000)),
        })
    );
    // The reconciliation statement moves on to the day of the voucher just posted.
    match screen.brs() {
        Outcome::Value(view) => assert_eq!(view.as_of, date!(2026 - 04 - 20)),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn the_screen_draws_with_the_question_open() {
    let dir = tempfile::tempdir().unwrap();
    let worker = ApiWorker::spawn(overlapping(dir.path())).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 05 - 31));
    settle(&mut screen, &worker);
    focus(&mut screen, 4);
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    frame(&ctx, &mut screen, &mut app, Vec::new());
    frame(
        &ctx,
        &mut screen,
        &mut app,
        vec![key(Key::C, Modifiers::ALT)],
    );
    assert!(screen.voucher_dialog_open(), "Alt+C opens the question");
    frame(&ctx, &mut screen, &mut app, Vec::new());
    assert!(screen.voucher_dialog_open());
}

#[test]
fn a_bank_with_no_details_is_named_with_what_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company_file(dir.path());
    ok(api.execute(Command::CreateLedger(ledger(
        LedgerId(14),
        "Imported Bank",
        ReservedGroup::BankAccounts,
        None,
    ))));
    let mut books = api.books().unwrap().value().unwrap();
    let chooser = bank_chooser_screen(&books, None).unwrap();
    let words = "Imported Bank has bank details missing: account number, IFSC, bank name. \
                 Alter the ledger and enter them under Bank details.";
    assert_eq!(chooser.details_notes(), [words.to_owned()]);
    // With no other bank there is nothing to open, and the reason says the same.
    books.masters.ledgers.remove(&BANK);
    let Err(why) = bank_entry_screen(&books) else {
        panic!("no bank has details")
    };
    assert!(why.to_string().contains(words), "{why}");
}
