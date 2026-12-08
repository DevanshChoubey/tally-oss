//! Round s48: saved bank rules on the bank screen (mock states `bank.rules` and
//! `bank.rule-voucher`, `bankRulesDialog()` and `bankVoucherDialog(l, rule)` in
//! `design/mock-v2/index.html`).
//!
//! Provenance (`derived`): TallyPrime help, "Auto-create Vouchers Using Bank Statements in
//! TallyPrime" (<https://help.tallysolutions.com/auto-create-vouchers/>, read 2026-12-07) makes
//! vouchers from statement lines with the ledger chosen and describes no saved rule, so the rules
//! are Ledgerly's own design: a rule fills the ledger of the voucher made from one line (Alt+C),
//! which the person saves. The words are the mock's.
//!
//! The company and statement are those of `s32_bank_line_voucher_screen.rs`: row 4 is the
//! receipt's line, row 5 a withdrawal of Rs 10.00 "BANK CHARGES" the books do not have.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Api, ApiError, Command, MatchRule};
use ledgerly_app::screens::bank::{BankScreen, LineStatus, RuleDirection};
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

fn with_rule(dir: &Path) -> Api {
    let mut api = company_file(dir);
    match api
        .add_bank_rule(&MatchRule::new("BANK*", CHARGES))
        .unwrap()
    {
        Outcome::Value(()) => {}
        other @ Outcome::Unsupported(_) => panic!("rule not saved: {other:?}"),
    }
    api
}

/// A settled screen with the focus on row 5, the bank charge.
fn on_the_charge(api: Api) -> (BankScreen, ApiWorker) {
    let worker = ApiWorker::spawn(api).unwrap();
    let mut screen = BankScreen::worker("Bank Current Account", BANK, date!(2026 - 04 - 30));
    settle(&mut screen, &worker);
    screen.focus_next();
    assert_eq!(screen.focused_line_no(), Some(5));
    (screen, worker)
}

#[test]
fn a_line_a_saved_rule_fits_shows_the_rule_and_alt_c_fills_its_ledger() {
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, worker) = on_the_charge(with_rule(dir.path()));
    let hint = screen.rule_hint(5).cloned().unwrap();
    assert_eq!(hint.rule, 1);
    assert_eq!(hint.pattern, "BANK*");
    assert_eq!(hint.ledger_name.as_deref(), Some("Bank charges"));
    assert!(screen.rule_hint(4).is_none());
    screen.open_voucher_dialog().unwrap();
    assert_eq!(screen.voucher_ledger(), Some("Bank charges"));
    let note = screen.voucher_rule_note().unwrap_or_default();
    assert!(
        note.starts_with("Filled from rule 1: \"BANK*\" on a withdrawal."),
        "{note}"
    );
    screen.save_voucher();
    settle(&mut screen, &worker);
    assert_eq!(screen.voucher_error(), None);
    assert_eq!(screen.status(5), Some(LineStatus::Matched));
    let said = screen.said().unwrap_or_default().to_owned();
    assert!(
        said.contains("saved from rule 1 and matched to statement line 5"),
        "{said}"
    );
    assert!(
        screen.rule_hint(5).is_none(),
        "a matched line has no rule hint"
    );
}

#[test]
fn another_ledger_typed_over_the_rules_saves_an_ordinary_voucher() {
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, worker) = on_the_charge(with_rule(dir.path()));
    screen.open_voucher_dialog().unwrap();
    screen.set_voucher_ledger("Customer A");
    screen.save_voucher();
    settle(&mut screen, &worker);
    let said = screen.said().unwrap_or_default().to_owned();
    assert!(
        said.contains("saved and matched to statement line 5"),
        "{said}"
    );
}

#[test]
fn the_rules_dialog_lists_adds_refuses_and_removes_rules() {
    let dir = tempfile::tempdir().unwrap();
    let (mut screen, worker) = on_the_charge(with_rule(dir.path()));
    screen.open_rules();
    settle(&mut screen, &worker);
    assert!(screen.rules_open());
    assert_eq!(
        screen.rules_listed(),
        vec!["1 \u{b7} BANK* \u{b7} Withdrawals and deposits \u{b7} Bank charges"]
    );
    screen.set_rule_pattern("ATM*");
    screen.set_rule_applies(RuleDirection::Withdrawals);
    screen.set_rule_ledger("Cash");
    screen.add_rule();
    settle(&mut screen, &worker);
    let error = screen.rules_error().unwrap_or_default().to_owned();
    assert!(error.contains("contra"), "{error}");
    assert_eq!(screen.rules_listed().len(), 1);
    screen.set_rule_ledger("bank charges");
    screen.add_rule();
    settle(&mut screen, &worker);
    assert_eq!(screen.rules_error(), None);
    assert_eq!(
        screen.rules_listed(),
        vec![
            "1 \u{b7} BANK* \u{b7} Withdrawals and deposits \u{b7} Bank charges",
            "2 \u{b7} ATM* \u{b7} Withdrawals \u{b7} Bank charges",
        ]
    );
    screen.select_rule(0);
    screen.remove_rule();
    settle(&mut screen, &worker);
    assert_eq!(
        screen.rules_listed(),
        vec!["1 \u{b7} ATM* \u{b7} Withdrawals \u{b7} Bank charges"]
    );
    // With rule 1 gone, no saved rule fits the charge line.
    assert!(screen.rule_hint(5).is_none());
}

#[test]
fn alt_r_opens_the_rules_its_keys_stay_in_it_and_esc_goes_back() {
    let dir = tempfile::tempdir().unwrap();
    let worker = ApiWorker::spawn(with_rule(dir.path())).unwrap();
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
    let en = ledgerly_app::i18n::Catalog::builtin().unwrap().tr("en");
    let bar: Vec<String> = screen.keys(&en).iter().map(|k| k.keys.clone()).collect();
    assert!(bar.contains(&"Alt+R".to_owned()), "{bar:?}");
    let _ = frame(
        &ctx,
        &mut screen,
        &mut app,
        vec![key(Key::R, Modifiers::ALT)],
    );
    assert!(screen.rules_open(), "Alt+R opens the rules");
    let bar: Vec<String> = screen.keys(&en).iter().map(|k| k.keys.clone()).collect();
    assert_eq!(bar, vec!["Tab", "Ctrl+A", "Alt+D", "Esc"]);
    // S behind the dialog does nothing.
    let _ = frame(
        &ctx,
        &mut screen,
        &mut app,
        vec![key(Key::S, Modifiers::NONE)],
    );
    assert_eq!(screen.status(4), Some(LineStatus::Pending));
    let (action, esc_left) = frame(
        &ctx,
        &mut screen,
        &mut app,
        vec![key(Key::Escape, Modifiers::NONE)],
    );
    assert!(!screen.rules_open(), "Esc closes the rules");
    assert!(!esc_left, "the dialog takes Esc");
    assert!(matches!(action, ScreenAction::Stay));
}
