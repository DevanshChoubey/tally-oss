//! Round s32: a voucher from a statement line on the bank screen (mock state
//! `bank.create-voucher`, `bankVoucherDialog()` in `design/mock-v2/index.html`).
//!
//! Provenance (`derived`):
//! - TallyPrime help, "Create Vouchers during Bank Reconciliation"
//!   (<https://help.tallysolutions.com/article/te9rel61/Banking/new_voucher_bank_reconciliation.htm>,
//!   read 2026-12-06): the reconciliation screen creates a payment or receipt for a transaction not
//!   in the books, and after saving the line leaves "Amount Not Reflected in Company Books". The
//!   product's key is C; here it is Alt+C, the app's create key, because C changes account on
//!   this screen (`design/PARITY-GAPS.md`, Bank reconciliation).
//! - The dialog's fields, keys and words are the mock's (`bankVoucherDialog()`): the ledger to
//!   type, the narration filled with the line's words, Ctrl+A saves, Esc goes back.
//!
//! The company is written here. The bank ledger opens at Rs 1,000.00 (100,000 paise) debit; one
//! receipt of Rs 500.00 on 2026-04-05 into the bank. The MT940 statement: opening 1000,00; row 4,
//! a credit of 500,00 on 2026-04-05 (the receipt); row 5, a debit of 10,00 on 2026-04-20, "BANK
//! CHARGES" on its `:86:` (row 6), which the books do not have; closing 1490,00 on 2026-04-30.
//!
//! The reconciliation statement as of 30 Apr, worked by hand. After the receipt is matched:
//! books 100,000 + 50,000 = 150,000, nothing uncleared, so 150,000 as per bank; the statement
//! says 149,000; difference 149,000 - 150,000 = -1,000. After the charge is a payment cleared on
//! 20 Apr: books and bank 149,000, difference nil.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Api, ApiError, Command};
use ledgerly_app::screens::bank::{BankScreen, BankScreenError, LineStatus};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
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
const CHARGES: LedgerId = LedgerId(11);
const CUSTOMER: LedgerId = LedgerId(12);
const CASH: LedgerId = LedgerId(13);

const STATEMENT: &str = ":20:S1\r\n:25:0123456789\r\n:60F:C260401INR1000,00\r\n:61:260405C500,00NTRFNONREF//BK1\r\n:61:260420D10,00NTRFNONREF//CHG\r\n:86:BANK CHARGES\r\n:62F:C260430INR1490,00\r\n";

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
    }
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ineligible_itc: None,
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        bank: (ledger == BANK).then_some(Box::new(BankAllocation {
            instrument: InstrumentKind::Neft,
            instrument_number: None,
            instrument_date: None,
            bank_date: None,
            favouring: None,
        })),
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
        series: None,
        date: date!(2026 - 04 - 05),
        supply_date: None,
        payment_date: None,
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
        ],
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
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

fn difference(screen: &BankScreen) -> Option<Paise> {
    match screen.brs() {
        Outcome::Value(view) => view
            .rows
            .iter()
            .find(|r| r.label == "Difference")
            .map(|r| r.amount),
        Outcome::Unsupported(_) => None,
    }
}

/// A settled screen with the focus on row 5, the bank charge.
fn on_the_charge(dir: &Path) -> (BankScreen, ApiWorker) {
    let worker = ApiWorker::spawn(company_file(dir)).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
    settle(&mut screen, &worker);
    screen.focus_next();
    assert_eq!(screen.focused_line_no(), Some(5));
    (screen, worker)
}

#[test]
fn a_voucher_from_the_charge_line_is_saved_matched_and_closes_the_difference() {
    let dir = tempfile::tempdir().unwrap();
    let worker = ApiWorker::spawn(company_file(dir.path())).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
    settle(&mut screen, &worker);
    screen.accept_focused().unwrap();
    settle(&mut screen, &worker);
    assert_eq!(difference(&screen), Some(Paise::new(-1_000)));
    let charge = (0..4).find_map(|_| {
        if screen.focused_line_no() == Some(5) {
            Some(())
        } else {
            screen.focus_next();
            None
        }
    });
    assert_eq!(charge, Some(()), "the focus reaches row 5");
    screen.open_voucher_dialog().unwrap();
    assert!(screen.voucher_dialog_open());
    assert_eq!(screen.voucher_narration(), Some("BANK CHARGES"));
    // The ledger is found by its name in any case.
    screen.set_voucher_ledger("bank CHARGES");
    screen.save_voucher();
    settle(&mut screen, &worker);
    assert_eq!(screen.voucher_error(), None);
    assert!(!screen.voucher_dialog_open());
    assert_eq!(screen.status(5), Some(LineStatus::Matched));
    let said = screen.said().unwrap_or_default().to_owned();
    assert!(
        said.contains("saved and matched to statement line 5"),
        "{said}"
    );
    assert!(said.starts_with("Payment"), "{said}");
    assert_eq!(difference(&screen), Some(Paise::ZERO));
}

#[test]
fn a_line_with_a_suggestion_is_not_made_into_a_voucher() {
    // Row 4 has the matcher's suggestion (the receipt): it is accepted or set aside first.
    let dir = tempfile::tempdir().unwrap();
    let worker = ApiWorker::spawn(company_file(dir.path())).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
    settle(&mut screen, &worker);
    assert_eq!(screen.focused_line_no(), Some(4));
    assert_eq!(
        screen.open_voucher_dialog(),
        Err(BankScreenError::HasSuggestion { line_no: 4 })
    );
    assert!(!screen.voucher_dialog_open());
}

#[test]
fn an_empty_or_unknown_ledger_keeps_the_dialog_open_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, worker) = on_the_charge(dir.path());
    screen.open_voucher_dialog().unwrap();
    screen.save_voucher();
    assert_eq!(
        screen.voucher_error(),
        Some("Type the ledger the money went to or came from.")
    );
    screen.set_voucher_ledger("Postage");
    screen.save_voucher();
    settle(&mut screen, &worker);
    assert!(screen.voucher_dialog_open());
    let error = screen.voucher_error().unwrap_or_default().to_owned();
    assert!(error.contains("no ledger is named 'Postage'"), "{error}");
    assert_eq!(screen.status(5), Some(LineStatus::Pending));
}

#[test]
fn a_cash_ledger_is_refused_as_a_contra_and_nothing_is_matched() {
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, worker) = on_the_charge(dir.path());
    screen.open_voucher_dialog().unwrap();
    screen.set_voucher_ledger("Cash");
    screen.save_voucher();
    settle(&mut screen, &worker);
    let error = screen.voucher_error().unwrap_or_default().to_owned();
    assert!(error.contains("contra"), "{error}");
    assert_eq!(screen.status(5), Some(LineStatus::Pending));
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

/// Runs one frame of the screen with `events`; returns what it asked of the shell, and whether
/// Esc was left for the shell.
fn frame(
    ctx: &egui::Context,
    screen: &mut BankScreen,
    app: &mut AppCtx,
    events: Vec<Event>,
) -> (ScreenAction, bool) {
    let mut action = ScreenAction::Stay;
    let mut esc_left = false;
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
            action = screen.ui(ui, app);
            esc_left = ui.input(|i| i.key_pressed(Key::Escape));
        },
    );
    out.drop_without_applying_deltas();
    (action, esc_left)
}

#[test]
fn alt_c_opens_the_dialog_its_keys_stay_in_it_and_esc_goes_back_to_the_lines() {
    let dir = tempfile::tempdir().unwrap();
    let worker = ApiWorker::spawn(company_file(dir.path())).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
    let mut app = AppCtx {
        api: Some(worker),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    for _ in 0..2000 {
        let _ = frame(&ctx, &mut screen, &mut app, Vec::new());
        if !screen.is_loading() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = frame(
        &ctx,
        &mut screen,
        &mut app,
        vec![key(Key::J, Modifiers::NONE)],
    );
    assert_eq!(screen.focused_line_no(), Some(5));
    let en = ledgerly_app::i18n::Catalog::builtin().unwrap().tr("en");
    let bar: Vec<String> = screen.keys(&en).iter().map(|k| k.keys.clone()).collect();
    assert!(bar.contains(&"Alt+C".to_owned()), "{bar:?}");
    let _ = frame(
        &ctx,
        &mut screen,
        &mut app,
        vec![key(Key::C, Modifiers::ALT)],
    );
    assert!(screen.voucher_dialog_open(), "Alt+C opens the dialog");
    let bar: Vec<String> = screen.keys(&en).iter().map(|k| k.keys.clone()).collect();
    assert_eq!(bar, vec!["Tab", "Ctrl+A", "Esc"]);
    // S and K behind the dialog do nothing: the line is not set aside, the focus stays.
    let _ = frame(
        &ctx,
        &mut screen,
        &mut app,
        vec![key(Key::S, Modifiers::NONE), key(Key::K, Modifiers::NONE)],
    );
    assert_eq!(screen.status(5), Some(LineStatus::Pending));
    assert_eq!(screen.focused_line_no(), Some(5));
    let (action, esc_left) = frame(
        &ctx,
        &mut screen,
        &mut app,
        vec![key(Key::Escape, Modifiers::NONE)],
    );
    assert!(!screen.voucher_dialog_open(), "Esc closes the dialog");
    assert!(
        !esc_left,
        "the dialog takes Esc, so the shell does not go back"
    );
    assert!(matches!(action, ScreenAction::Stay));
}

#[test]
fn alt_c_does_not_also_change_account() {
    // C alone opens the account chooser when there is a second bank ledger; Alt+C makes a
    // voucher and must not do that as well.
    let dir = tempfile::tempdir().unwrap();
    let mut api = company_file(dir.path());
    ok(api.execute(Command::CreateLedger(ledger(
        LedgerId(14),
        "Second Bank",
        ReservedGroup::BankAccounts,
        Some(BankDetails {
            account_number: "9876543210".to_owned(),
            ifsc: "TEST0000002".to_owned(),
            bank_name: "Test Bank".to_owned(),
            branch: "East".to_owned(),
        }),
    ))));
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    let worker = ApiWorker::spawn(api).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
    let mut app = AppCtx {
        api: Some(worker),
        books: Some(books),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    for _ in 0..2000 {
        let _ = frame(&ctx, &mut screen, &mut app, Vec::new());
        if !screen.is_loading() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = frame(
        &ctx,
        &mut screen,
        &mut app,
        vec![key(Key::J, Modifiers::NONE)],
    );
    let (action, _) = frame(
        &ctx,
        &mut screen,
        &mut app,
        vec![key(Key::C, Modifiers::ALT)],
    );
    assert!(screen.voucher_dialog_open());
    assert!(
        matches!(action, ScreenAction::Stay),
        "Alt+C stays on the screen, not the chooser"
    );
    // And C alone still changes account, once the dialog is closed.
    let _ = frame(
        &ctx,
        &mut screen,
        &mut app,
        vec![key(Key::Escape, Modifiers::NONE)],
    );
    let (action, _) = frame(
        &ctx,
        &mut screen,
        &mut app,
        vec![key(Key::C, Modifiers::NONE)],
    );
    assert!(
        matches!(action, ScreenAction::Replace(_)),
        "C opens the chooser"
    );
}

/// A match confirmed earlier, in another session, is shown as matched when the screen opens
/// again: the books keep it (`MatchConfirmed`), so a fresh screen reads it back instead of
/// offering the line as pending (round s32).
#[test]
fn a_match_from_an_earlier_session_shows_as_matched_on_a_fresh_screen() {
    let dir = tempfile::tempdir().unwrap();
    {
        let worker = ApiWorker::spawn(company_file(dir.path())).unwrap();
        let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
        settle(&mut screen, &worker);
        screen.accept_focused().unwrap();
        settle(&mut screen, &worker);
        assert_eq!(screen.status(4), Some(LineStatus::Matched));
    }
    let api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    let worker = ApiWorker::spawn(api).unwrap();
    let mut fresh = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
    settle(&mut fresh, &worker);
    assert_eq!(fresh.status(4), Some(LineStatus::Matched));
    assert_eq!(fresh.status(5), Some(LineStatus::Pending));
}
