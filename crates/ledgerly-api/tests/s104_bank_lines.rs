//! Round s104: several vouchers from statement lines in one commit (`Api::vouchers_from_bank_lines`).
//!
//! Sources, read 2026-12-20: help.tallysolutions.com/auto-create-vouchers/ (Multiple Voucher
//! Creation: the person gives a ledger for each transaction, or one Common Ledger for all, and
//! saves them together; the vouchers are reconciled with the bank entries once they are regular).
//! The page saves them as optional vouchers and reconciles on regularising; Ledgerly saves regular
//! vouchers matched in the same commit, as for one line (round s32), so the reconciliation closes
//! at once. The pages say nothing about the voucher type, the date or a refusal, so what is
//! checked is Ledgerly's own rule from round s32: a withdrawal is a payment and a deposit a
//! receipt, dated the line's date, a cash or bank ledger refused, a bill-wise ledger On Account.
//!
//! The statement written here (MT940, rows are the file's line numbers), opening 1000,00:
//!
//! - row 6: 2026-04-12 credit 10,00
//! - row 7: 2026-04-20 credit 20,00
//! - row 8: 2026-04-28 debit 5,00
//!
//! Closing 1000,00 + 10 + 20 - 5 = 1025,00, the stated `:62F:`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use ledgerly_api::{Api, ApiError, BankLineVoucher, BankVouchersMade, Command, CommandResult};
use ledgerly_core::{
    BankStatementId, Clock, CompanyId, GroupId, LedgerId, Outcome, Paise, SignedAmount, StateCode,
    VoucherTypeId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BankDetails, BaseVoucherKind, BillRefKind, BillWiseConfig, Company, EntityKind,
    Features, Ledger, MatchKind, NegativeStockPolicy, ReservedGroup, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

const BANK: LedgerId = LedgerId(10);
const CHARGES: LedgerId = LedgerId(11);
const CASH: LedgerId = LedgerId(13);
const INTEREST: LedgerId = LedgerId(14);
const PARTY: LedgerId = LedgerId(15);
const MT940: &str = "generic-mt940";

const STATEMENT: &str = "{1:F01TESTINBBAXXX0000000000}{2:O9400000000000TESTINBBXXXX00000000000000000000N}{4:\r\n\
:20:STMT0001\r\n\
:25:0123456789\r\n\
:28C:00001/001\r\n\
:60F:C260401INR1000,00\r\n\
:61:260412C10,00NTRFNONREF//A\r\n\
:61:260420C20,00NTRFNONREF//B\r\n\
:61:260428D5,00NTRFNONREF//C\r\n\
:62F:C260428INR1025,00\r\n\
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
        closing_values: Vec::new(),
    }
}

fn committed(out: Result<Outcome<CommandResult>, ApiError>) -> CommandResult {
    match out {
        Ok(Outcome::Value(result)) => result,
        other => panic!("expected a committed value, got {other:?}"),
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

fn made(out: Result<Outcome<BankVouchersMade>, ApiError>) -> BankVouchersMade {
    match out {
        Ok(Outcome::Value(made)) => made,
        other => panic!("expected the vouchers to be saved, got {other:?}"),
    }
}

fn refused(out: Result<Outcome<BankVouchersMade>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn voucher_count(api: &Api) -> usize {
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    books.vouchers.len()
}

/// The reconciliation difference as of 28 April.
fn difference(api: &Api) -> Outcome<Paise> {
    api.brs(BANK, date!(2026 - 04 - 28))
        .unwrap()
        .value()
        .unwrap()
        .difference
}

/// The three lines to one ledger, in the order of the statement.
fn all_to(ledger: LedgerId) -> Vec<BankLineVoucher> {
    vec![
        entry(6, ledger, "line six"),
        entry(7, ledger, "line seven"),
        entry(8, ledger, "line eight"),
    ]
}

fn sides(v: &ledgerly_model::Voucher) -> Vec<(LedgerId, SignedAmount)> {
    v.ledger_lines
        .iter()
        .map(|l| (l.ledger, l.amount))
        .collect()
}

#[test]
fn three_lines_to_one_ledger_make_a_receipt_a_receipt_and_a_payment_in_one_commit() {
    // derived: rows 6 and 7 are deposits (a receipt of 10.00 on 12 Apr and one of 20.00 on 20 Apr:
    // debit the bank, credit the ledger) and row 8 is a withdrawal (a payment of 5.00 on 28 Apr:
    // debit the ledger, credit the bank), each dated its own line. One commit holds three
    // postings and three matches: six records.
    let (_dir, _path, mut api, statement) = setup();
    let done = made(api.vouchers_from_bank_lines(statement, &all_to(INTEREST)));
    let types: Vec<VoucherTypeId> = done.vouchers.iter().map(|v| v.type_id).collect();
    assert_eq!(
        types,
        vec![
            voucher_type(BaseVoucherKind::Receipt),
            voucher_type(BaseVoucherKind::Receipt),
            voucher_type(BaseVoucherKind::Payment)
        ]
    );
    let dates: Vec<_> = done.vouchers.iter().map(|v| v.date).collect();
    assert_eq!(
        dates,
        vec![
            date!(2026 - 04 - 12),
            date!(2026 - 04 - 20),
            date!(2026 - 04 - 28)
        ]
    );
    assert_eq!(
        sides(&done.vouchers[0]),
        vec![
            (BANK, SignedAmount::dr(Paise::new(1_000))),
            (INTEREST, SignedAmount::cr(Paise::new(1_000)))
        ]
    );
    assert_eq!(
        sides(&done.vouchers[2]),
        vec![
            (INTEREST, SignedAmount::dr(Paise::new(500))),
            (BANK, SignedAmount::cr(Paise::new(500)))
        ]
    );
    assert_eq!(done.receipt.seqs.len(), 6);
    assert_eq!(voucher_count(&api), 3);
    let matches = api.bank_matches(statement).unwrap();
    for (i, row) in [6_u32, 7, 8].into_iter().enumerate() {
        let found: Vec<_> = matches
            .iter()
            .filter(|m| m.statement_lines == vec![row])
            .collect();
        assert_eq!(found.len(), 1, "{matches:?}");
        assert_eq!(found[0].vouchers, vec![done.vouchers[i].id]);
        assert_eq!(found[0].kind, MatchKind::Manual);
        assert_eq!(found[0].bank_date, done.vouchers[i].date);
    }
}

#[test]
fn the_numbers_are_those_of_three_vouchers_saved_one_at_a_time() {
    // derived: saving the three together must give what saving them one after another gives, so
    // the second receipt follows the first. The same company is built twice; the second saves the
    // lines singly in the same order.
    let (_dir, _path, mut together, statement) = setup();
    let done = made(together.vouchers_from_bank_lines(statement, &all_to(INTEREST)));
    let (_dir2, _path2, mut single, statement2) = setup();
    let mut one_by_one = Vec::new();
    for e in all_to(INTEREST) {
        let posted = committed(single.voucher_from_bank_line(statement2, &e))
            .posted
            .unwrap();
        one_by_one.push(posted.number);
    }
    let batch: Vec<_> = done.vouchers.iter().map(|v| v.number.clone()).collect();
    assert_eq!(batch, one_by_one);
    assert_ne!(batch[0], batch[1], "two receipts, two numbers");
}

#[test]
fn a_ledger_per_line_and_a_bill_wise_ledger_goes_on_account() {
    // derived: row 6 to the interest ledger, row 7 to Party B (bill-wise, so its 20.00 is taken
    // On Account as the one-line dialog does), row 8 to the charges ledger.
    let (_dir, _path, mut api, statement) = setup();
    let entries = vec![
        entry(6, INTEREST, "interest"),
        entry(7, PARTY, "from Party B"),
        entry(8, CHARGES, "charge"),
    ];
    let done = made(api.vouchers_from_bank_lines(statement, &entries));
    let ledgers: Vec<LedgerId> = done
        .vouchers
        .iter()
        .map(|v| {
            v.ledger_lines
                .iter()
                .find(|l| l.ledger != BANK)
                .unwrap()
                .ledger
        })
        .collect();
    assert_eq!(ledgers, vec![INTEREST, PARTY, CHARGES]);
    let party_line = done.vouchers[1]
        .ledger_lines
        .iter()
        .find(|l| l.ledger == PARTY)
        .unwrap();
    assert_eq!(party_line.bills.len(), 1);
    assert_eq!(party_line.bills[0].kind, BillRefKind::OnAccount);
    assert_eq!(
        party_line.bills[0].amount,
        SignedAmount::cr(Paise::new(2_000))
    );
    assert_eq!(&*done.vouchers[1].narration, "from Party B");
    assert_eq!(done.vouchers[0].status, VoucherStatus::Regular);
}

#[test]
fn one_refused_line_writes_nothing_and_is_named() {
    // derived: row 7 is given the cash ledger, which is refused as a contra; rows 6 and 8 are fine
    // but nothing is written: no voucher and no match, and the reason says statement line 7.
    let (_dir, _path, mut api, statement) = setup();
    let entries = vec![
        entry(6, INTEREST, "a"),
        entry(7, CASH, "b"),
        entry(8, CHARGES, "c"),
    ];
    let why = refused(api.vouchers_from_bank_lines(statement, &entries));
    assert!(why.contains("statement line 7"), "{why}");
    assert!(why.contains("contra"), "{why}");
    assert_eq!(voucher_count(&api), 0);
    assert_eq!(api.bank_matches(statement).unwrap(), Vec::new());
}

#[test]
fn a_locked_date_on_a_later_line_writes_nothing_and_is_named() {
    // derived: the books are locked to 15 April. Row 8 (28 April) is fine and row 6 (12 April) is
    // in the locked period: the second voucher is refused naming line 6, and the first, which
    // would have been fine, is not written either.
    let (_dir, _path, mut api, statement) = setup();
    committed(api.execute(Command::LockPeriod(date!(2026 - 04 - 15))));
    let entries = vec![entry(8, CHARGES, "c"), entry(6, INTEREST, "a")];
    let why = refused(api.vouchers_from_bank_lines(statement, &entries));
    assert!(why.contains("statement line 6"), "{why}");
    assert!(why.contains("books are locked up to"), "{why}");
    assert_eq!(voucher_count(&api), 0);
    assert_eq!(api.bank_matches(statement).unwrap(), Vec::new());
}

#[test]
fn a_line_chosen_twice_or_already_matched_is_refused() {
    // derived: the same row twice would make two vouchers for one bank line; a row that a voucher
    // is already matched to is refused as the one-line path refuses it, naming the line.
    let (_dir, _path, mut api, statement) = setup();
    let twice = vec![entry(6, INTEREST, "a"), entry(6, INTEREST, "b")];
    let why = refused(api.vouchers_from_bank_lines(statement, &twice));
    assert!(why.contains("statement line 6 is chosen twice"), "{why}");
    committed(api.voucher_from_bank_line(statement, &entry(6, INTEREST, "a")));
    let why = refused(api.vouchers_from_bank_lines(statement, &all_to(INTEREST)));
    assert!(why.contains("statement line 6"), "{why}");
    assert!(why.contains("already matched"), "{why}");
    assert_eq!(voucher_count(&api), 1, "only the one made on its own");
    let none = refused(api.vouchers_from_bank_lines(statement, &[]));
    assert!(none.contains("no statement line"), "{none}");
}

#[test]
fn the_reconciliation_difference_closes_by_exactly_the_sum_of_the_lines() {
    // derived by hand, as of 28 April: the books hold only the opening 1000.00, nothing is
    // uncleared, so the balance as per bank is 1000.00 and the statement says 1025.00: a
    // difference of 25.00. The three lines are +10.00, +20.00 and -5.00, a net 25.00. Saved
    // together they are cleared on their line dates: books and bank 1025.00, difference nil.
    let (_dir, _path, mut api, statement) = setup();
    assert_eq!(difference(&api), Outcome::Value(Paise::new(2_500)));
    made(api.vouchers_from_bank_lines(statement, &all_to(INTEREST)));
    assert_eq!(difference(&api), Outcome::Value(Paise::ZERO));
}

#[test]
fn the_vouchers_and_their_matches_are_there_after_the_file_is_opened_again() {
    let (_dir, path, mut api, statement) = setup();
    let done = made(api.vouchers_from_bank_lines(statement, &all_to(INTEREST)));
    drop(api);
    let again = Api::open(&path).unwrap();
    assert_eq!(voucher_count(&again), 3);
    let matches = again.bank_matches(statement).unwrap();
    for (i, row) in [6_u32, 7, 8].into_iter().enumerate() {
        assert!(
            matches
                .iter()
                .any(|m| m.statement_lines == vec![row] && m.vouchers == vec![done.vouchers[i].id]),
            "{matches:?}"
        );
    }
}

#[test]
fn the_vouchers_made_are_the_ones_the_books_hold() {
    // derived: each line's voucher is cleared on the line's date by the match saved with it, 12
    // April for row 6, so the voucher given back has that bank date, as the stored one has. One
    // without it, saved again, would take the match back.
    let (_dir, _path, mut api, statement) = setup();
    let done = made(api.vouchers_from_bank_lines(statement, &all_to(INTEREST)));
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    assert_eq!(done.vouchers.len(), 3);
    for v in &done.vouchers {
        assert_eq!(books.vouchers.get(&v.id), Some(v));
        let cleared: Vec<_> = v
            .ledger_lines
            .iter()
            .filter_map(|l| l.rare.bank.as_ref().and_then(|b| b.bank_date))
            .collect();
        assert_eq!(cleared, vec![v.date]);
    }
    assert_eq!(done.vouchers[0].date, date!(2026 - 04 - 12));
}

#[test]
fn a_reconciled_voucher_cannot_be_made_optional() {
    // derived (round s110): an optional voucher does not affect the books
    // (help.tallysolutions.com/create-optional-voucher/, read 2026-12-21), so the 10.00 cleared on
    // 12 April would be cleared for a voucher the books do not hold. Post-dated stays in the books
    // from its date, so it is taken, and the difference stays nil.
    let (_dir, _path, mut api, statement) = setup();
    let done = made(api.vouchers_from_bank_lines(statement, &all_to(INTEREST)));
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    let stored = books.vouchers.get(&done.vouchers[0].id).unwrap().clone();
    let mut optional = stored.clone();
    optional.status = VoucherStatus::Optional;
    match api.execute(Command::AlterVoucher(optional)) {
        Ok(Outcome::Unsupported(u)) => {
            assert_eq!(u.what, "making a reconciled voucher optional");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    let mut later = stored;
    later.status = VoucherStatus::PostDated;
    committed(api.execute(Command::AlterVoucher(later)));
    assert_eq!(difference(&api), Outcome::Value(Paise::ZERO));
}
