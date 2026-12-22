//! Card C3 tests: the bank screen in worker mode against a real `Api` on a company file.
//!
//! Provenance `derived`: every figure is worked out by hand from the company below.
//
// Company: bank ledger (debit opening Rs 1,000.00 = 100_000 paise), one customer, one receipt
// of Rs 500.00 (50_000) on 2026-04-05 into the bank, no bank date. MT940 statement: opening
// 1000,00, one credit of 500,00 on 2026-04-05, closing 1500,00 dated 2026-04-30.
//
// BRS as of 2026-04-30, before matching: books 100_000 + 50_000 = 150_000; the receipt is not
// reflected in the bank, so deposits 50_000, payments 0; balance per bank 150_000 - 50_000 +
// 0 = 100_000; the statement balance on 30 Apr (its stated end date) is 100_000 + 50_000 =
// 150_000; difference 150_000 - 100_000 = 50_000.
//
// After the receipt is matched (bank date 2026-04-05): deposits 0, balance per bank 150_000,
// difference 0.
//
//! Tally (accessed 2026-11-21): the Bank Reconciliation page
//! <https://help.tallysolutions.com/docs/te9rel65/Reports/Display_Registers_Ledgers/Bank_Reconciliation.htm>
//! lists "Balance as per company books", the amounts not reflected in bank, "Balance as per bank",
//! "Balance as per Imported Bank Statement" and a Difference; the screen's rows use those labels.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::Duration;

use ledgerly_api::{Api, ApiError, Command};
use ledgerly_app::screens::bank::{BankScreen, BrsRowKind, LineStatus};
use ledgerly_app::worker::ApiWorker;
use ledgerly_core::{
    Clock, CompanyId, GroupId, LedgerId, Outcome, Paise, SignedAmount, StateCode, VoucherId,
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
const CUSTOMER: LedgerId = LedgerId(12);

const STATEMENT: &str = ":20:S1\r\n:25:0123456789\r\n:60F:C260401INR1000,00\r\n:61:260405C500,00NTRFNONREF//BK1\r\n:62F:C260430INR1500,00\r\n";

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

fn ledger(
    id: LedgerId,
    name: &str,
    kind: ReservedGroup,
    bank: Option<BankDetails>,
    opening: i64,
) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group(kind)),
        opening: SignedAmount::dr(Paise::new(opening)),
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

fn receipt() -> Voucher {
    let type_id = default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::Receipt)
        .unwrap()
        .id;
    let bank_line = LedgerLine {
        rare: ledgerly_model::LineRareFields {
            bank: Some(BankAllocation {
                instrument: InstrumentKind::Neft,
                instrument_number: None,
                instrument_date: None,
                bank_date: None,
                favouring: None,
            }),
            ..ledgerly_model::LineRareFields::EMPTY
        }
        .into(),
        ledger: BANK,
        amount: SignedAmount::dr(Paise::new(50_000)),
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    };
    let party_line = LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger: CUSTOMER,
        amount: SignedAmount::cr(Paise::new(50_000)),
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    };
    Voucher {
        id: VoucherId(1),
        type_id,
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
        ledger_lines: vec![bank_line, party_line].into(),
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

/// A company file with a bank ledger, a customer, the receipt and the imported statement. The
/// file name is unique per test.
fn setup(name: &str) -> Api {
    setup_with(name, None)
}

/// [`setup`] with the receipt numbered `number`.
fn setup_with(name: &str, number: Option<&str>) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = Api::create(&path, &company(), clock).unwrap();
    let details = BankDetails {
        account_number: "0123456789".to_owned(),
        ifsc: "TEST0000001".to_owned(),
        bank_name: "Test Bank".to_owned(),
        branch: "Main".to_owned(),
    };
    ok(api.execute(Command::CreateLedger(ledger(
        BANK,
        "Bank Current Account",
        ReservedGroup::BankAccounts,
        Some(details),
        100_000,
    ))));
    ok(api.execute(Command::CreateLedger(ledger(
        CUSTOMER,
        "Customer A",
        ReservedGroup::SundryDebtors,
        None,
        0,
    ))));
    let mut receipt = receipt();
    receipt.number = number.map(str::to_owned).map(Into::into);
    ok(api.execute(Command::PostVoucher(receipt)));
    match api
        .import_bank_statement(STATEMENT.as_bytes(), "generic-mt940", BANK)
        .unwrap()
    {
        Outcome::Value(_) => {}
        other @ Outcome::Unsupported(_) => panic!("statement not imported: {other:?}"),
    }
    api
}

/// Polls the screen until it has nothing pending. Bounded, with a short sleep between polls.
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

fn amount_of(screen: &BankScreen, label: &str) -> Option<Paise> {
    match screen.brs() {
        Outcome::Value(view) => view
            .rows
            .iter()
            .find(|r| r.label == label)
            .map(|r| r.amount),
        Outcome::Unsupported(_) => None,
    }
}

#[test]
fn the_screen_shows_a_brs_and_the_statement_lines_from_the_worker() {
    let worker = ApiWorker::spawn(setup("c3_screen_brs.ledgerly")).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
    // Nothing is known before the first tick: the screen says it is waiting.
    assert!(screen.is_loading());
    assert!(screen.brs().is_unsupported());
    settle(&mut screen, &worker);
    assert_eq!(screen.notice(), None);
    assert_eq!(
        amount_of(&screen, "Balance as per company books"),
        Some(Paise::new(150_000))
    );
    assert_eq!(
        amount_of(&screen, "Amounts not reflected in bank: deposits"),
        Some(Paise::new(50_000))
    );
    assert_eq!(
        amount_of(&screen, "Balance as per bank"),
        Some(Paise::new(100_000))
    );
    assert_eq!(
        amount_of(&screen, "Balance as per imported bank statement"),
        Some(Paise::new(150_000))
    );
    assert_eq!(amount_of(&screen, "Difference"), Some(Paise::new(50_000)));
    // derived: the statement's only line is on row 4 of the MT940 text; the matcher pairs it
    // with voucher 1 (same amount, same date).
    assert_eq!(screen.status(4), Some(LineStatus::Pending));
    let s = screen.suggestion_for(4).unwrap();
    assert_eq!(s.vouchers, vec![VoucherId(1)]);
    assert_eq!(s.bank_date, date!(2026 - 04 - 05));
}

#[test]
fn each_statement_row_says_which_line_of_the_mock_it_is() {
    // provenance: design/mock-v2/index.html:1741-1745: the books balance is a `tr.sub`, the
    // amounts not yet in the bank are indented lines, the expected bank balance is the
    // `tr.total`, the statement's closing balance a plain line and the difference bold. Our rows
    // in order (the labels asserted above): books, deposits, payments, bank, imported statement,
    // difference. Round s16: each entry the bank has not cleared is listed under its total (the
    // mock's `brs` lists them, index.html `st==='brs'`); here the one deposit, voucher 1 for
    // 50,000, sits under the deposits total.
    let worker = ApiWorker::spawn(setup("c3_screen_kinds.ledgerly")).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
    settle(&mut screen, &worker);
    let Outcome::Value(view) = screen.brs() else {
        panic!("expected a BRS");
    };
    let kinds: Vec<BrsRowKind> = view.rows.iter().map(|r| r.kind).collect();
    assert_eq!(
        kinds,
        [
            BrsRowKind::Books,
            BrsRowKind::Uncleared,
            BrsRowKind::Item,
            BrsRowKind::Uncleared,
            BrsRowKind::Expected,
            BrsRowKind::Statement,
            BrsRowKind::Difference,
        ]
    );
}

#[test]
fn a_suggestion_names_the_voucher_by_its_number() {
    // provenance: derived, the mock's `bank.default`: "Matches RC/0215", not the book's own id.
    let api = setup_with("c3_screen_number.ledgerly", Some("RC/0215"));
    let worker = ApiWorker::spawn(api).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
    settle(&mut screen, &worker);
    assert_eq!(screen.suggestion_for(4).unwrap().voucher_label, "RC/0215");
}

#[test]
fn accepting_a_suggestion_confirms_it_through_the_api_and_the_brs_reconciles() {
    let worker = ApiWorker::spawn(setup("c3_screen_confirm.ledgerly")).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
    settle(&mut screen, &worker);
    screen.accept_focused().unwrap();
    settle(&mut screen, &worker);
    assert_eq!(screen.notice(), None);
    assert_eq!(screen.status(4), Some(LineStatus::Matched));
    // derived: bank date set, so deposits not reflected 0, balance per bank 150_000 = statement.
    assert_eq!(
        amount_of(&screen, "Amounts not reflected in bank: deposits"),
        Some(Paise::new(0))
    );
    assert_eq!(
        amount_of(&screen, "Balance as per bank"),
        Some(Paise::new(150_000))
    );
    assert_eq!(amount_of(&screen, "Difference"), Some(Paise::new(0)));
}

#[test]
fn an_answer_for_an_older_as_of_date_is_dropped() {
    let worker = ApiWorker::spawn(setup("c3_screen_stale.ledgerly")).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 10));
    screen.tick(Some(&worker));
    // The first request is on its way for 10 Apr; the user moves the date to 30 Apr.
    screen.set_as_of(date!(2026 - 04 - 30));
    settle(&mut screen, &worker);
    match screen.brs() {
        Outcome::Value(view) => assert_eq!(view.as_of, date!(2026 - 04 - 30)),
        Outcome::Unsupported(u) => panic!("expected a BRS, got {u:?}"),
    }
}

/// Waits until everything queued on `worker` before this call has run. It runs one job at a time,
/// in order, so the answers of those jobs are then waiting to be read.
fn finish_queued(worker: &ApiWorker) {
    let mut ticket = worker.run(|_api| ());
    for _ in 0..2000 {
        if matches!(ticket.poll(), ledgerly_app::worker::Poll::Ready(())) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the worker did not finish within the bound");
}

/// The date of the statement on screen, when there is one.
fn shown_as_of(screen: &BankScreen) -> Option<time::Date> {
    match screen.brs() {
        Outcome::Value(view) => Some(view.as_of),
        Outcome::Unsupported(_) => None,
    }
}

#[test]
fn a_date_set_while_an_older_answer_waits_is_the_one_loaded() {
    // provenance: derived. On 4 Apr the receipt of 5 Apr is not in the books: 100_000. On 30 Apr
    // it is: 100_000 + 50_000 = 150_000, and the difference is 50_000 (the file's header).
    let worker = ApiWorker::spawn(setup("c3_screen_left_date.ledgerly")).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 04));
    screen.tick(Some(&worker));
    // The answer for 4 Apr is made and waits to be read when the user moves the date.
    finish_queued(&worker);
    screen.set_as_of(date!(2026 - 04 - 30));
    let held = worker.hold();
    screen.tick(Some(&worker));
    assert_eq!(
        shown_as_of(&screen),
        None,
        "4 Apr was left, so it is not shown"
    );
    assert!(screen.is_loading(), "the statement of 30 Apr is still out");
    drop(held);
    settle(&mut screen, &worker);
    assert_eq!(shown_as_of(&screen), Some(date!(2026 - 04 - 30)));
    assert_eq!(
        amount_of(&screen, "Balance as per company books"),
        Some(Paise::new(150_000))
    );
    assert_eq!(amount_of(&screen, "Difference"), Some(Paise::new(50_000)));
}

#[test]
fn a_statement_on_screen_goes_when_its_date_is_left() {
    // provenance: derived, the books on the two dates as in the test above.
    let worker = ApiWorker::spawn(setup("c3_screen_left_shown.ledgerly")).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 04));
    settle(&mut screen, &worker);
    assert_eq!(shown_as_of(&screen), Some(date!(2026 - 04 - 04)));
    assert_eq!(
        amount_of(&screen, "Balance as per company books"),
        Some(Paise::new(100_000))
    );
    screen.set_as_of(date!(2026 - 04 - 30));
    assert_eq!(shown_as_of(&screen), None);
    settle(&mut screen, &worker);
    assert_eq!(shown_as_of(&screen), Some(date!(2026 - 04 - 30)));
    assert_eq!(
        amount_of(&screen, "Balance as per company books"),
        Some(Paise::new(150_000))
    );
}

#[test]
fn a_screen_that_follows_the_books_takes_the_answers_date_until_a_date_is_set() {
    // provenance: derived. The books' report period closes on the day the engine names, not on
    // the 4 Apr the screen was opened with; the receipt of 5 Apr is in the books by then.
    let api = setup("c3_screen_follows.ledgerly");
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("the books are read");
    };
    let closes = ledgerly_api::default_report_period(&books).unwrap().to();
    assert!(closes > date!(2026 - 04 - 04));
    let worker = ApiWorker::spawn(api).unwrap();
    let mut screen =
        BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 04)).following_books();
    settle(&mut screen, &worker);
    assert_eq!(shown_as_of(&screen), Some(closes));
    assert_eq!(
        amount_of(&screen, "Balance as per company books"),
        Some(Paise::new(150_000))
    );
    screen.set_as_of(date!(2026 - 04 - 04));
    settle(&mut screen, &worker);
    assert_eq!(shown_as_of(&screen), Some(date!(2026 - 04 - 04)));
}

#[test]
fn a_request_without_a_company_says_so_and_runs_nothing() {
    let mut screen = BankScreen::worker("Bank", BANK, date!(2026 - 04 - 30));
    screen.tick(None);
    assert!(!screen.is_loading());
    assert!(screen.notice().unwrap().contains("No company is open"));
    assert!(screen.brs().is_unsupported());
}
