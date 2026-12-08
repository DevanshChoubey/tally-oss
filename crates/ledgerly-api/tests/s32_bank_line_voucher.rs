//! Round s32: a voucher made from a statement line the books do not have (mock state
//! `bank.create-voucher`, `bankVoucherDialog()` in `design/mock-v2/index.html`).
//!
//! Provenance (`derived`):
//! - TallyPrime help, "Create Vouchers during Bank Reconciliation"
//!   (<https://help.tallysolutions.com/article/te9rel61/Banking/new_voucher_bank_reconciliation.htm>,
//!   read 2026-12-06): the reconciliation screen's "C: Create Voucher" records a payment, receipt
//!   or journal for a transaction under "Amount Not Reflected in Company Books", and after saving
//!   the details are removed from that section. The page names no fields, so what is filled in is
//!   Ledgerly's own design: a withdrawal makes a payment (debit the chosen ledger, credit the
//!   bank), a deposit makes a receipt (debit the bank, credit the chosen ledger), dated the line's
//!   date, matched to the line with the line's date as the bank date, in one commit.
//! - A payment's or receipt's other line takes no cash or bank ledger in voucher entry
//!   (`is_cash_or_bank`, `crates/ledgerly-app/src/screens/voucher_entry/search.rs`, sourced
//!   there); a transfer between accounts is a contra, so it is refused here too.
//! - A bill-wise ledger with no bill typed takes the whole amount On Account, as voucher entry
//!   does with the bill details accepted and none typed (`bill_allocations`, same crate).
//!
//! The statement below is written here (MT940, rows are the file's line numbers):
//!
//! - row 6: 2026-04-12 debit 300,00 (voucher 2, a payment of Rs 300.00 that day)
//! - row 7: 2026-04-12 credit 500,00 (voucher 1, a receipt of Rs 500.00 that day)
//! - row 8: 2026-04-28 debit 10,00, "BANK CHARGES" (row 9 is its `:86:`); the books have nothing
//! - row 10: 2026-04-28 credit 25,00, "INTEREST" (row 11 is its `:86:`); the books have nothing
//!
//! Opening 1000,00 - 300 + 500 - 10 + 25 = 1215,00, the stated `:62F:`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use ledgerly_api::{Api, ApiError, BankLineVoucher, Command, CommandResult};
use ledgerly_core::{
    BankStatementId, Clock, CompanyId, Date, GroupId, LedgerId, Outcome, Paise, SignedAmount,
    StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BankAllocation, BankDetails, BaseVoucherKind, BillRefKind, BillWiseConfig, Company,
    EntityKind, Features, InstrumentKind, Ledger, LedgerLine, MatchKind, NegativeStockPolicy,
    ReservedGroup, Voucher, VoucherMode, VoucherStatus,
};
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

/// Confirms the exact matcher's pairs (rows 6 and 7 with vouchers 2 and 1).
fn confirm_exact(api: &mut Api, statement: BankStatementId) {
    let Outcome::Value(candidates) = api.bank_suggestions(statement, &[]).unwrap() else {
        panic!("suggestions")
    };
    let exact: Vec<_> = candidates
        .into_iter()
        .filter(|c| c.kind == MatchKind::Exact)
        .collect();
    assert_eq!(exact.len(), 2, "{exact:?}");
    for c in &exact {
        committed(api.confirm_bank_match(statement, c));
    }
}

fn voucher_count(api: &Api) -> usize {
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    books.vouchers.len()
}

#[test]
fn a_withdrawal_posts_a_payment_on_the_line_date_and_matches_it_in_the_same_commit() {
    let (_dir, _path, mut api, statement) = setup();
    let result =
        committed(api.voucher_from_bank_line(statement, &entry(8, CHARGES, "BANK CHARGES")));
    let posted = result.posted.clone().unwrap();
    assert_eq!(posted.type_id, voucher_type(BaseVoucherKind::Payment));
    assert_eq!(posted.date, date!(2026 - 04 - 28));
    assert_eq!(&*posted.narration, "BANK CHARGES");
    assert_eq!(posted.status, VoucherStatus::Regular);
    let sides: Vec<(LedgerId, SignedAmount)> = posted
        .ledger_lines
        .iter()
        .map(|l| (l.ledger, l.amount))
        .collect();
    assert_eq!(
        sides,
        vec![
            (CHARGES, SignedAmount::dr(Paise::new(1_000))),
            (BANK, SignedAmount::cr(Paise::new(1_000))),
        ]
    );
    // One commit holds the post and the match: two records, one receipt.
    assert_eq!(result.receipt.unwrap().seqs.len(), 2);
    let matches = api.bank_matches(statement).unwrap();
    let ours: Vec<_> = matches
        .iter()
        .filter(|m| m.vouchers == vec![posted.id])
        .collect();
    assert_eq!(ours.len(), 1, "{matches:?}");
    assert_eq!(ours[0].statement_lines, vec![8]);
    assert_eq!(ours[0].kind, MatchKind::Manual);
    assert_eq!(ours[0].bank_date, date!(2026 - 04 - 28));
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    let stored = books.vouchers.get(&posted.id).unwrap();
    let bank = stored
        .ledger_lines
        .iter()
        .find(|l| l.ledger == BANK)
        .and_then(|l| l.bank.as_ref())
        .unwrap();
    assert_eq!(bank.bank_date, Some(date!(2026 - 04 - 28)), "cleared");
}

#[test]
fn a_deposit_posts_a_receipt_into_the_bank() {
    let (_dir, _path, mut api, statement) = setup();
    let result = committed(
        api.voucher_from_bank_line(statement, &entry(10, INTEREST, "Interest for April")),
    );
    let posted = result.posted.unwrap();
    assert_eq!(posted.type_id, voucher_type(BaseVoucherKind::Receipt));
    assert_eq!(posted.date, date!(2026 - 04 - 28));
    assert_eq!(&*posted.narration, "Interest for April");
    let sides: Vec<(LedgerId, SignedAmount)> = posted
        .ledger_lines
        .iter()
        .map(|l| (l.ledger, l.amount))
        .collect();
    assert_eq!(
        sides,
        vec![
            (BANK, SignedAmount::dr(Paise::new(2_500))),
            (INTEREST, SignedAmount::cr(Paise::new(2_500))),
        ]
    );
}

#[test]
fn the_voucher_and_its_match_are_there_after_the_file_is_opened_again() {
    let (_dir, path, mut api, statement) = setup();
    let posted =
        committed(api.voucher_from_bank_line(statement, &entry(8, CHARGES, "BANK CHARGES")))
            .posted
            .unwrap();
    drop(api);
    let again = Api::open(&path).unwrap();
    let matches = again.bank_matches(statement).unwrap();
    assert!(
        matches
            .iter()
            .any(|m| m.vouchers == vec![posted.id] && m.statement_lines == vec![8]),
        "{matches:?}"
    );
    assert_eq!(voucher_count(&again), 3);
}

#[test]
fn the_reconciliation_difference_closes_by_the_line_amount() {
    // Derived by hand. As of 28 Apr, after the exact pairs (rows 6 and 7) are confirmed: books
    // 1000.00 + 500.00 - 300.00 = 1200.00, nothing uncleared, so the balance as per bank is
    // 1200.00; the statement says 1215.00, a difference of 15.00 (the 25.00 interest less the
    // 10.00 charge). The charge as a voucher cleared on 28 Apr: books 1190.00, as per bank
    // 1190.00, difference 25.00. The interest as well: books and bank 1215.00, difference nil.
    let (_dir, _path, mut api, statement) = setup();
    confirm_exact(&mut api, statement);
    let as_of = date!(2026 - 04 - 28);
    let difference = |api: &Api| api.brs(BANK, as_of).unwrap().value().unwrap().difference;
    assert_eq!(difference(&api), Outcome::Value(Paise::new(1_500)));
    committed(api.voucher_from_bank_line(statement, &entry(8, CHARGES, "BANK CHARGES")));
    assert_eq!(difference(&api), Outcome::Value(Paise::new(2_500)));
    committed(api.voucher_from_bank_line(statement, &entry(10, INTEREST, "INTEREST")));
    assert_eq!(difference(&api), Outcome::Value(Paise::ZERO));
}

#[test]
fn a_line_already_matched_is_refused_and_nothing_is_posted() {
    let (_dir, _path, mut api, statement) = setup();
    committed(api.voucher_from_bank_line(statement, &entry(8, CHARGES, "BANK CHARGES")));
    let reason = refused(api.voucher_from_bank_line(statement, &entry(8, CHARGES, "again")));
    assert!(reason.contains("already matched"), "{reason}");
    assert_eq!(voucher_count(&api), 3, "one voucher from the line, not two");
    confirm_exact(&mut api, statement);
    let reason = refused(api.voucher_from_bank_line(statement, &entry(6, CHARGES, "x")));
    assert!(reason.contains("already matched"), "{reason}");
    assert_eq!(voucher_count(&api), 3);
}

#[test]
fn a_cash_or_bank_ledger_is_refused_as_a_contra() {
    let (_dir, _path, mut api, statement) = setup();
    for ledger in [CASH, BANK] {
        let reason = refused(api.voucher_from_bank_line(statement, &entry(8, ledger, "x")));
        assert!(reason.contains("contra"), "{reason}");
    }
    assert_eq!(voucher_count(&api), 2);
    assert_eq!(api.bank_matches(statement).unwrap(), Vec::new());
}

#[test]
fn a_bill_wise_ledger_takes_the_amount_on_account() {
    let (_dir, _path, mut api, statement) = setup();
    let posted =
        committed(api.voucher_from_bank_line(statement, &entry(10, PARTY, "Part payment")))
            .posted
            .unwrap();
    let party = posted
        .ledger_lines
        .iter()
        .find(|l| l.ledger == PARTY)
        .unwrap();
    assert_eq!(party.bills.len(), 1);
    assert_eq!(party.bills[0].kind, BillRefKind::OnAccount);
    assert_eq!(party.bills[0].amount, SignedAmount::cr(Paise::new(2_500)));
}

#[test]
fn an_unknown_line_ledger_or_statement_is_refused() {
    let (_dir, _path, mut api, statement) = setup();
    let reason = refused(api.voucher_from_bank_line(statement, &entry(99, CHARGES, "x")));
    assert!(reason.contains("no line"), "{reason}");
    let reason = refused(api.voucher_from_bank_line(statement, &entry(8, LedgerId(999), "x")));
    assert!(reason.contains("ledger"), "{reason}");
    let err = api
        .voucher_from_bank_line(BankStatementId(999), &entry(8, CHARGES, "x"))
        .unwrap_err();
    assert!(
        matches!(err, ApiError::UnknownBankStatement { .. }),
        "{err:?}"
    );
    assert_eq!(voucher_count(&api), 2);
}

/// The stored voucher `id`.
fn stored(api: &Api, id: VoucherId) -> Voucher {
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    books.vouchers.get(&id).unwrap().clone()
}

// Round s32, voucher alteration. A confirmed match sets the bank date of the voucher's bank lines
// (spec 6.5); the statement line stays at its own amount. An alteration that changed a matched
// bank line's ledger, amount or bank date would leave the BRS counting a cleared amount the bank
// never showed, so it is refused with the statement line named. Ledgerly's own rule: the product
// keeps the bank date as a plain voucher field and its pages say nothing of this case.

#[test]
fn altering_the_amount_of_a_matched_voucher_is_refused() {
    let (_dir, _path, mut api, statement) = setup();
    confirm_exact(&mut api, statement);
    let mut v = stored(&api, VoucherId(1));
    for l in &mut v.ledger_lines {
        l.amount.amount = Paise::new(60_000);
    }
    let reason = refused(api.execute(Command::AlterVoucher(v)));
    assert!(
        reason.contains("matched to statement line 7"),
        "the refusal names the line: {reason}"
    );
    assert_eq!(
        stored(&api, VoucherId(1)).ledger_lines[0].amount,
        SignedAmount::dr(Paise::new(50_000))
    );
}

#[test]
fn altering_the_narration_of_a_matched_voucher_is_taken() {
    let (_dir, _path, mut api, statement) = setup();
    confirm_exact(&mut api, statement);
    let mut v = stored(&api, VoucherId(1));
    v.narration = "Received from Customer A".to_owned().into();
    committed(api.execute(Command::AlterVoucher(v)));
    assert_eq!(
        stored(&api, VoucherId(1)).narration.as_ref(),
        "Received from Customer A"
    );
}

#[test]
fn cancelling_or_deleting_a_matched_voucher_is_refused() {
    let (_dir, _path, mut api, statement) = setup();
    confirm_exact(&mut api, statement);
    for cmd in [
        Command::CancelVoucher(VoucherId(2)),
        Command::DeleteVoucher(VoucherId(2)),
    ] {
        let reason = refused(api.execute(cmd));
        assert!(
            reason.contains("matched to statement line 6"),
            "the refusal names the line: {reason}"
        );
    }
    assert_eq!(voucher_count(&api), 2);
}

#[test]
fn an_unmatched_voucher_alters_as_before() {
    let (_dir, _path, mut api, _statement) = setup();
    let mut v = stored(&api, VoucherId(1));
    for l in &mut v.ledger_lines {
        l.amount.amount = Paise::new(60_000);
    }
    committed(api.execute(Command::AlterVoucher(v)));
    assert_eq!(
        stored(&api, VoucherId(1)).ledger_lines[0].amount,
        SignedAmount::dr(Paise::new(60_000))
    );
}

// The product, on altering the amount or instrument number of a reconciled voucher, asks to
// retain or remove the Bank Date/Recon Link; removing it on a voucher reconciled by linking
// "the reconciliation link with the bank transaction gets removed from the voucher"
// (<https://help.tallysolutions.com/bank-status-during-voucher-entry/>, read 2026-12-06). Here an
// alteration that clears the bank date of a matched voucher's bank lines removes its match in the
// same commit, so the line is unreconciled again.

#[test]
fn clearing_the_bank_date_in_an_alteration_removes_the_match_in_the_same_commit() {
    let (_dir, path, mut api, statement) = setup();
    confirm_exact(&mut api, statement);
    let mut v = stored(&api, VoucherId(1));
    for l in &mut v.ledger_lines {
        l.amount.amount = Paise::new(60_000);
        if let Some(bank) = l.bank.as_mut() {
            bank.bank_date = None;
        }
    }
    let result = committed(api.execute(Command::AlterVoucher(v)));
    // One commit: the alteration and the removed match.
    assert_eq!(result.receipt.unwrap().seqs.len(), 2);
    let left: Vec<Vec<u32>> = api
        .bank_matches(statement)
        .unwrap()
        .into_iter()
        .map(|m| m.statement_lines)
        .collect();
    assert_eq!(left, vec![vec![6]]);
    let after = stored(&api, VoucherId(1));
    assert_eq!(
        after.ledger_lines[0].amount,
        SignedAmount::dr(Paise::new(60_000))
    );
    assert!(
        after
            .ledger_lines
            .iter()
            .all(|l| l.bank.as_ref().is_none_or(|b| b.bank_date.is_none()))
    );
    // The removed match stays removed when the file is opened again.
    drop(api);
    let again = Api::open(&path).unwrap();
    let left: Vec<Vec<u32>> = again
        .bank_matches(statement)
        .unwrap()
        .into_iter()
        .map(|m| m.statement_lines)
        .collect();
    assert_eq!(left, vec![vec![6]]);
}

#[test]
fn clearing_the_bank_date_alone_also_removes_the_match() {
    let (_dir, _path, mut api, statement) = setup();
    confirm_exact(&mut api, statement);
    let mut v = stored(&api, VoucherId(2));
    for l in &mut v.ledger_lines {
        if let Some(bank) = l.bank.as_mut() {
            bank.bank_date = None;
        }
    }
    committed(api.execute(Command::AlterVoucher(v)));
    let left: Vec<Vec<u32>> = api
        .bank_matches(statement)
        .unwrap()
        .into_iter()
        .map(|m| m.statement_lines)
        .collect();
    assert_eq!(left, vec![vec![7]]);
}

/// Once an alteration took a match back, the statement line is open again: the matcher offers
/// it with the voucher, and confirming it sets the bank date again. Seen failing: with removed
/// matches still counted as live, the matcher offered nothing.
#[test]
fn a_line_freed_by_an_alteration_can_be_matched_again() {
    let (_dir, _path, mut api, statement) = setup();
    confirm_exact(&mut api, statement);
    let mut v = stored(&api, VoucherId(2));
    for l in &mut v.ledger_lines {
        if let Some(bank) = l.bank.as_mut() {
            bank.bank_date = None;
        }
    }
    committed(api.execute(Command::AlterVoucher(v)));
    let Outcome::Value(candidates) = api.bank_suggestions(statement, &[]).unwrap() else {
        panic!("suggestions")
    };
    let again: Vec<_> = candidates
        .into_iter()
        .filter(|c| c.kind == MatchKind::Exact)
        .collect();
    assert_eq!(again.len(), 1, "{again:?}");
    assert_eq!(again[0].vouchers, vec![VoucherId(2)]);
    committed(api.confirm_bank_match(statement, &again[0]));
    let mut lines: Vec<Vec<u32>> = api
        .bank_matches(statement)
        .unwrap()
        .into_iter()
        .map(|m| m.statement_lines)
        .collect();
    lines.sort();
    assert_eq!(lines, vec![vec![6], vec![7]]);
    assert!(
        stored(&api, VoucherId(2))
            .ledger_lines
            .iter()
            .filter_map(|l| l.bank.as_ref())
            .all(|b| b.bank_date.is_some())
    );
}

/// The removed match is an audit record of its own: the edit log lists "Removed bank match" for
/// the statement after the alteration (records are stamped on 1 January 1970 by the test clock).
/// Seen failing: with the label changed to "Confirmed bank match", no row read "Removed".
#[test]
fn the_edit_log_lists_the_removed_match() {
    let (_dir, _path, mut api, statement) = setup();
    confirm_exact(&mut api, statement);
    let mut v = stored(&api, VoucherId(2));
    for l in &mut v.ledger_lines {
        if let Some(bank) = l.bank.as_mut() {
            bank.bank_date = None;
        }
    }
    committed(api.execute(Command::AlterVoucher(v)));
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    let mut p = ledgerly_api::default_report_params(
        ledgerly_api::ReportKind::Audit(ledgerly_api::AuditReportKind::EditLog),
        &books,
    )
    .unwrap();
    p.period = ledgerly_core::Period::new(date!(1970 - 01 - 01), date!(1970 - 01 - 01)).unwrap();
    let Outcome::Value(log) = api.report(&p).unwrap() else {
        panic!("edit log")
    };
    let removed = log
        .rows
        .iter()
        .filter(|r| {
            r.cells
                .iter()
                .any(|c| *c == ledgerly_api::Cell::Text("Removed bank match".to_owned()))
        })
        .count();
    assert_eq!(removed, 1);
}
