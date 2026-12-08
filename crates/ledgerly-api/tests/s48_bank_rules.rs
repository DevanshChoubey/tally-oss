//! Round s48: saved bank rules (mock states `bank.rules` and `bank.rule-voucher`,
//! `bankRulesDialog()` and `bankVoucherDialog(l, rule)` in `design/mock-v2/index.html`).
//!
//! Provenance (`derived`):
//! - TallyPrime help, "Auto-create Vouchers Using Bank Statements in TallyPrime"
//!   (<https://help.tallysolutions.com/auto-create-vouchers/>, read 2026-12-07): vouchers are made
//!   from statement lines one at a time (F7, the ledger chosen, reconciled on saving), several at
//!   once with a ledger each or a Common Ledger (saved as optional), or one for several lines
//!   (Alt+F7). The page describes no saved rule, so the rules are Ledgerly's own design: a rule
//!   only fills the ledger of the voucher the person saves from one line
//!   (`Api::voucher_from_bank_line`, round s32), and the voucher's match is then a Rule match.
//! - The pattern semantics are the matcher's (`ledgerly_bank::matcher::MatchRule`): the whole
//!   description, case ignored, `*` for any run of characters; the first saved rule that fits a
//!   line is the one suggested.
//!
//! The statement is the one of `s32_bank_line_voucher.rs`: row 8 is a withdrawal of Rs 10.00
//! "BANK CHARGES" and row 10 a deposit of Rs 25.00 "INTEREST", both with nothing in the books;
//! rows 6 and 7 match vouchers 2 and 1 exactly.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use ledgerly_api::{
    Api, ApiError, BankLineVoucher, Command, CommandResult, EntryOrigin, LineDirection, MatchRule,
};
use ledgerly_core::{
    BankStatementId, Clock, CompanyId, Date, GroupId, LedgerId, Outcome, Paise, SignedAmount,
    StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BankAllocation, BankDetails, BaseVoucherKind, BillWiseConfig, Company, EntityKind,
    Features, InstrumentKind, Ledger, LedgerLine, MatchKind, NegativeStockPolicy, ReservedGroup,
    Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_reports::{Cell, DrillKey, ReportKind};
use time::OffsetDateTime;
use time::macros::date;

const BANK: LedgerId = LedgerId(10);
const CHARGES: LedgerId = LedgerId(11);
const CUSTOMER: LedgerId = LedgerId(12);
const CASH: LedgerId = LedgerId(13);
const INTEREST: LedgerId = LedgerId(14);
const PARTY: LedgerId = LedgerId(15);
const MT940: &str = "generic-mt940";

const STATEMENT: &str = "{1:F01TESTINBBAXXX0000000000}{2:O9400000000000TESTINBBXXXX00000000000000000000N}{4:\r\n\
:20:STMT0001\r\n\
:25:0123456789\r\n\
:28C:00001/001\r\n\
:60F:C260401INR1000,00\r\n\
:61:260412D300,00NTRFCHQ000123\r\n\
:61:260412C500,00NTRFNONREF//BK1\r\n\
:61:260428D10,00NTRFNONREF//BANKCHG\r\n\
:86:BANK CHARGES\r\n\
:61:260428C25,00NTRFNONREF//INT\r\n\
:86:INTEREST\r\n\
:62F:C260428INR1215,00\r\n\
-}\r\n";

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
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

fn reserved(group: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
        .unwrap()
        .id
}

fn voucher_type(kind: BaseVoucherKind) -> VoucherTypeId {
    default_voucher_types()
        .into_iter()
        .find(|t| t.base == kind)
        .unwrap()
        .id
}

fn master(id: LedgerId, name: &str, group: GroupId, bank: Option<BankDetails>) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group),
        opening: SignedAmount::dr(if bank.is_some() {
            Paise::new(100_000)
        } else {
            Paise::ZERO
        }),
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

fn voucher(id: u64, kind: BaseVoucherKind, on: Date, lines: Vec<LedgerLine>) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: voucher_type(kind),
        number: None,
        series: None,
        date: on,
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
        ledger_lines: lines,
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    }
}

fn committed(out: Result<Outcome<CommandResult>, ApiError>) -> CommandResult {
    match out {
        Ok(Outcome::Value(result)) => result,
        other => panic!("expected a committed value, got {other:?}"),
    }
}

fn refused(out: Result<Outcome<CommandResult>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn setup() -> (tempfile::TempDir, PathBuf, Api, BankStatementId) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let details = BankDetails {
        account_number: "0123456789".to_owned(),
        ifsc: "TEST0000001".to_owned(),
        bank_name: "Test Bank".to_owned(),
        branch: "Main".to_owned(),
    };
    let mut party = master(
        PARTY,
        "Party B",
        reserved(ReservedGroup::SundryDebtors),
        None,
    );
    party.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    for l in [
        master(
            BANK,
            "Bank Current Account",
            reserved(ReservedGroup::BankAccounts),
            Some(details),
        ),
        master(
            CHARGES,
            "Bank charges",
            reserved(ReservedGroup::IndirectExpenses),
            None,
        ),
        master(
            CUSTOMER,
            "Customer A",
            reserved(ReservedGroup::SundryDebtors),
            None,
        ),
        master(CASH, "Cash", reserved(ReservedGroup::CashInHand), None),
        master(
            INTEREST,
            "Interest received",
            reserved(ReservedGroup::IndirectIncomes),
            None,
        ),
        party,
        master(
            SUNDRY,
            "Sundry expenses",
            reserved(ReservedGroup::IndirectExpenses),
            None,
        ),
    ] {
        committed(api.execute(Command::CreateLedger(l)));
    }
    let on = date!(2026 - 04 - 12);
    committed(api.execute(Command::PostVoucher(voucher(
        1,
        BaseVoucherKind::Receipt,
        on,
        vec![
            line(BANK, SignedAmount::dr(Paise::new(50_000))),
            line(CUSTOMER, SignedAmount::cr(Paise::new(50_000))),
        ],
    ))));
    committed(api.execute(Command::PostVoucher(voucher(
        2,
        BaseVoucherKind::Payment,
        on,
        vec![
            line(CHARGES, SignedAmount::dr(Paise::new(30_000))),
            line(BANK, SignedAmount::cr(Paise::new(30_000))),
        ],
    ))));
    let Outcome::Value(statement) = api
        .import_bank_statement(STATEMENT.as_bytes(), MT940, BANK)
        .unwrap()
    else {
        panic!("the statement imports")
    };
    (dir, path, api, statement)
}

fn entry(row: u32, ledger: LedgerId, narration: &str) -> BankLineVoucher {
    BankLineVoucher {
        row,
        ledger,
        narration: narration.to_owned(),
    }
}

const SUNDRY: LedgerId = LedgerId(16);

fn rule(pattern: &str, ledger: LedgerId, direction: Option<LineDirection>) -> MatchRule {
    MatchRule {
        pattern: pattern.to_owned(),
        ledger,
        direction,
    }
}

fn added(api: &mut Api, r: &MatchRule) {
    match api.add_bank_rule(r) {
        Ok(Outcome::Value(())) => {}
        other => panic!("expected the rule to be saved, got {other:?}"),
    }
}

fn add_refused(api: &mut Api, r: &MatchRule) -> String {
    match api.add_bank_rule(r) {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// The Rule suggestions of the saved rules: (row, ledger).
fn rule_suggestions(api: &Api, statement: BankStatementId) -> Vec<(u32, LedgerId)> {
    let Outcome::Value(candidates) = api.bank_suggestions_with_saved_rules(statement).unwrap()
    else {
        panic!("suggestions")
    };
    candidates
        .into_iter()
        .filter(|c| c.kind == MatchKind::Rule)
        .map(|c| (c.statement_lines[0], c.suggested_ledger.unwrap()))
        .collect()
}

fn day_book_origin(api: &Api, id: VoucherId) -> Cell {
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    let params = ledgerly_api::default_report_params(ReportKind::DayBook, &books).unwrap();
    let Outcome::Value(report) = api.report(&params).unwrap() else {
        panic!("the day book runs")
    };
    let origin = report
        .columns
        .iter()
        .position(|c| c.label == "Origin")
        .unwrap();
    let row = report
        .rows
        .iter()
        .find(|r| r.key == Some(DrillKey::Voucher(id)))
        .unwrap();
    row.cells[origin].clone()
}

#[test]
fn saved_rules_keep_their_order_and_are_there_after_the_file_is_opened_again() {
    let (_dir, path, mut api, _statement) = setup();
    assert_eq!(api.bank_rules().unwrap(), Vec::new());
    let first = rule("BANK*", CHARGES, Some(LineDirection::Withdrawal));
    let second = rule("*interest*", INTEREST, None);
    added(&mut api, &first);
    added(&mut api, &second);
    assert_eq!(
        api.bank_rules().unwrap(),
        vec![first.clone(), second.clone()]
    );
    drop(api);
    let api = Api::open(&path).unwrap();
    assert_eq!(api.bank_rules().unwrap(), vec![first, second]);
}

#[test]
fn a_saved_rule_suggests_its_ledger_for_a_line_no_voucher_explains() {
    let (_dir, _path, mut api, statement) = setup();
    added(&mut api, &rule("bank*", CHARGES, None));
    assert_eq!(rule_suggestions(&api, statement), vec![(8, CHARGES)]);
    // The caller's own list is still what `bank_suggestions` uses.
    let Outcome::Value(plain) = api.bank_suggestions(statement, &[]).unwrap() else {
        panic!("suggestions")
    };
    assert!(plain.iter().all(|c| c.kind != MatchKind::Rule), "{plain:?}");
}

#[test]
fn a_rule_for_withdrawals_does_not_fit_a_deposit_and_the_first_rule_that_fits_wins() {
    let (_dir, _path, mut api, statement) = setup();
    added(
        &mut api,
        &rule("INTEREST", INTEREST, Some(LineDirection::Withdrawal)),
    );
    assert_eq!(rule_suggestions(&api, statement), Vec::new());
    added(
        &mut api,
        &rule("INTEREST", SUNDRY, Some(LineDirection::Deposit)),
    );
    added(&mut api, &rule("INT*", INTEREST, None));
    assert_eq!(rule_suggestions(&api, statement), vec![(10, SUNDRY)]);
}

#[test]
fn a_voucher_saved_with_the_rules_ledger_is_a_rule_match_and_the_day_book_says_bank_rule() {
    let (_dir, path, mut api, statement) = setup();
    added(&mut api, &rule("BANK CHARGES", CHARGES, None));
    let result =
        committed(api.voucher_from_bank_line(statement, &entry(8, CHARGES, "BANK CHARGES")));
    let posted = result.posted.unwrap();
    let matches = api.bank_matches(statement).unwrap();
    let ours: Vec<_> = matches
        .iter()
        .filter(|m| m.vouchers == vec![posted.id])
        .collect();
    assert_eq!(ours.len(), 1, "{matches:?}");
    assert_eq!(ours[0].kind, MatchKind::Rule);
    assert_eq!(ours[0].statement_lines, vec![8]);
    assert_eq!(
        day_book_origin(&api, posted.id),
        Cell::Text("Bank rule".to_owned())
    );
    let Outcome::Value(detail) = api.voucher_detail(posted.id).unwrap() else {
        panic!("detail")
    };
    assert_eq!(detail.audit.unwrap().origin, EntryOrigin::BankRule);
    // The line is matched now, so the rule suggests nothing more.
    assert_eq!(rule_suggestions(&api, statement), Vec::new());
    drop(api);
    let api = Api::open(&path).unwrap();
    assert_eq!(
        day_book_origin(&api, posted.id),
        Cell::Text("Bank rule".to_owned())
    );
}

#[test]
fn another_ledger_than_the_rules_makes_an_ordinary_manual_match() {
    let (_dir, _path, mut api, statement) = setup();
    added(&mut api, &rule("BANK CHARGES", CHARGES, None));
    let result =
        committed(api.voucher_from_bank_line(statement, &entry(8, SUNDRY, "BANK CHARGES")));
    let posted = result.posted.unwrap();
    let matches = api.bank_matches(statement).unwrap();
    let ours: Vec<_> = matches
        .iter()
        .filter(|m| m.vouchers == vec![posted.id])
        .collect();
    assert_eq!(ours[0].kind, MatchKind::Manual);
    assert_eq!(
        day_book_origin(&api, posted.id),
        Cell::Text("Typed".to_owned())
    );
}

#[test]
fn a_rule_that_cannot_be_kept_is_refused_and_nothing_is_written() {
    let (_dir, _path, mut api, _statement) = setup();
    added(&mut api, &rule("BANK*", CHARGES, None));
    let before = api.bank_rules().unwrap();
    let reason = add_refused(&mut api, &rule("  ", CHARGES, None));
    assert!(reason.contains("pattern"), "{reason}");
    let reason = add_refused(&mut api, &rule("A\tB", CHARGES, None));
    assert!(reason.contains("tab or line break"), "{reason}");
    let reason = add_refused(&mut api, &rule("X*", LedgerId(99), None));
    assert!(reason.contains("ledger 99 does not exist"), "{reason}");
    let reason = add_refused(&mut api, &rule("ATM*", CASH, None));
    assert!(reason.contains("contra"), "{reason}");
    let reason = add_refused(&mut api, &rule("bank*", SUNDRY, None));
    assert!(reason.contains("rule 1"), "{reason}");
    assert_eq!(api.bank_rules().unwrap(), before);
}

#[test]
fn a_removed_rule_suggests_nothing_more() {
    let (_dir, _path, mut api, statement) = setup();
    added(&mut api, &rule("BANK*", CHARGES, None));
    added(&mut api, &rule("INTEREST", INTEREST, None));
    match api.remove_bank_rule(0) {
        Ok(Outcome::Value(())) => {}
        other => panic!("expected removal, got {other:?}"),
    }
    assert_eq!(
        api.bank_rules().unwrap(),
        vec![rule("INTEREST", INTEREST, None)]
    );
    assert_eq!(rule_suggestions(&api, statement), vec![(10, INTEREST)]);
    match api.remove_bank_rule(5) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("no rule 6"), "{}", u.reason),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_rule_whose_ledger_was_deleted_is_listed_and_its_voucher_is_refused() {
    let (_dir, _path, mut api, statement) = setup();
    added(&mut api, &rule("BANK*", SUNDRY, None));
    committed(api.execute(Command::DeleteLedger(SUNDRY)));
    assert_eq!(api.bank_rules().unwrap(), vec![rule("BANK*", SUNDRY, None)]);
    let reason = refused(api.voucher_from_bank_line(statement, &entry(8, SUNDRY, "BANK")));
    assert!(reason.contains("does not exist"), "{reason}");
    assert_eq!(api.bank_matches(statement).unwrap(), Vec::new());
}

#[test]
fn the_period_lock_refuses_the_voucher_from_a_rule_and_nothing_is_matched() {
    let (_dir, _path, mut api, statement) = setup();
    added(&mut api, &rule("BANK*", CHARGES, None));
    committed(api.execute(Command::LockPeriod(date!(2026 - 04 - 30))));
    let out = api.voucher_from_bank_line(statement, &entry(8, CHARGES, "BANK CHARGES"));
    assert!(matches!(out, Err(ApiError::Engine(_))), "{out:?}");
    assert_eq!(api.bank_matches(statement).unwrap(), Vec::new());
}

#[test]
fn a_rule_suggestion_names_the_rule_that_fits_and_its_ledger() {
    let (_dir, _path, mut api, statement) = setup();
    added(
        &mut api,
        &rule("INTEREST", INTEREST, Some(LineDirection::Withdrawal)),
    );
    added(&mut api, &rule("bank*", CHARGES, None));
    let Outcome::Value(found) = api.bank_rule_suggestions(statement).unwrap() else {
        panic!("suggestions")
    };
    assert_eq!(
        found,
        vec![ledgerly_api::BankRuleSuggestion {
            row: 8,
            rule: 1,
            pattern: "bank*".to_owned(),
            direction: None,
            ledger: CHARGES,
            ledger_name: Some("Bank charges".to_owned()),
        }]
    );
}
