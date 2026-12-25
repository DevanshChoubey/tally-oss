//! Round s111: a payment made from a bank statement line that TDS was taken off.
//!
//! Provenance (`derived`): 2025 Act s.393(1) Table Sl. 6(i), 2% on a sum above 30,000.00 to a
//! contractor that is a firm, at credit or payment, whichever is earlier (as in
//! `s110_made_vouchers_tax.rs`). An advance of 50,000.00: 2% = 1,000.00, so the bank pays
//! 49,000.00. An advance of 20,000.00 is within the limit: no tax, the bank pays 20,000.00.
//!
//! The statement (MT940; rows are the file's line numbers), opening 100000,00:
//!
//! - row 6: 2026-04-12 debit 49000,00
//! - row 7: 2026-04-20 debit 20000,00
//! - row 8: 2026-04-21 credit 5000,00
//!
//! Closing 100000 - 49000 - 20000 + 5000 = 36000,00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::rules::TdsNature;
use ledgerly_api::tds::voucher::{AdvanceTds, stored_tds_working};
use ledgerly_api::{Api, BankLineTds, BankLineVoucher, Command};
use ledgerly_core::{BankStatementId, LedgerId, Outcome, SignedAmount, VoucherId};
use ledgerly_model::{BankDetails, BillRefKind, BillWiseConfig, Voucher};
use s25_tds_fixture::*;
use time::macros::date;

const STATEMENT: &str = "{1:F01TESTINBBAXXX0000000000}{2:O9400000000000TESTINBBXXXX00000000000000000000N}{4:\r\n\
:20:STMT0001\r\n\
:25:0123456789\r\n\
:28C:00001/001\r\n\
:60F:C260401INR100000,00\r\n\
:61:260412D49000,00NTRFNONREF//A\r\n\
:61:260420D20000,00NTRFNONREF//B\r\n\
:61:260421C5000,00NTRFNONREF//C\r\n\
:62F:C260421INR36000,00\r\n\
-}\r\n";

fn with_statement() -> (tempfile::TempDir, Api, BankStatementId) {
    let (dir, mut api) = tds_file();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    let mut bank = books.masters.ledgers.get(&BANK).unwrap().clone();
    bank.bank = Some(BankDetails {
        account_number: "0123456789".to_owned(),
        ifsc: "TEST0000001".to_owned(),
        bank_name: "Test Bank".to_owned(),
        branch: "Main".to_owned(),
    });
    let mut party = books.masters.ledgers.get(&BUILDER).unwrap().clone();
    party.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    for ledger in [bank, party] {
        let r = api.execute(Command::AlterLedger(ledger));
        assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
    }
    let Outcome::Value(statement) = api
        .import_bank_statement(STATEMENT.as_bytes(), "generic-mt940", BANK)
        .unwrap()
    else {
        panic!("the statement imports")
    };
    (dir, api, statement)
}

fn entry(row: u32, ledger: LedgerId) -> BankLineVoucher {
    BankLineVoucher {
        row,
        ledger,
        narration: "Advance for the shed".to_owned(),
    }
}

fn advance(rupees: i64) -> BankLineTds {
    BankLineTds {
        answers: AdvanceTds {
            nature: TdsNature::Contractor,
            includes_gst: false,
        },
        gst: None,
        gross: rs(rupees),
        reference: "ADV-1".to_owned(),
    }
}

fn saved(api: &Api, id: VoucherId) -> Voucher {
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    books.vouchers.get(&id).unwrap().clone()
}

#[test]
fn the_payment_debits_the_party_with_the_sum_before_tds() {
    let (_dir, mut api, statement) = with_statement();
    let made = api
        .voucher_from_bank_line_with_tds(statement, &entry(6, BUILDER), &advance(50_000), false)
        .unwrap();
    let Outcome::Value(made) = made else {
        panic!("{made:?}")
    };
    let v = saved(&api, made.posted.unwrap().id);
    assert_eq!(v.date, date!(2026 - 04 - 12));
    assert_eq!(amount_on(&v, BUILDER), Some(SignedAmount::dr(rs(50_000))));
    assert_eq!(amount_on(&v, BANK), Some(SignedAmount::cr(rs(49_000))));
    assert_eq!(
        amount_on(&v, TDS_CONTRACT),
        Some(SignedAmount::cr(rs(1_000)))
    );
    let party = v.ledger_lines.iter().find(|l| l.ledger == BUILDER).unwrap();
    let bill = party.bills.first().unwrap();
    assert_eq!(
        (bill.kind, bill.name.as_str(), bill.amount.amount),
        (BillRefKind::Advance, "ADV-1", rs(50_000))
    );
    let w = stored_tds_working(&v).unwrap().unwrap();
    assert_eq!((w.base, w.total_tax), (rs(50_000), rs(1_000)));
    // Its bank line is the statement's, and is cleared by the match.
    assert_eq!(api.bank_matches(statement).unwrap().len(), 1);
}

#[test]
fn a_sum_that_does_not_leave_what_the_bank_paid_is_refused_with_both() {
    let (_dir, mut api, statement) = with_statement();
    // 2% of 60,000.00 is 1,200.00, which leaves 58,800.00.
    match api
        .voucher_from_bank_line_with_tds(statement, &entry(6, BUILDER), &advance(60_000), false)
        .unwrap()
    {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("58800"), "{}", u.reason);
            assert!(u.reason.contains("49000"), "{}", u.reason);
        }
        Outcome::Value(_) => panic!("saved with an amount the bank never paid"),
    }
    assert_eq!(api.bank_matches(statement).unwrap(), []);
}

#[test]
fn an_advance_within_the_limit_has_no_tax_and_a_deposit_has_none_to_take() {
    let (_dir, mut api, statement) = with_statement();
    let made = api
        .voucher_from_bank_line_with_tds(statement, &entry(7, BUILDER), &advance(20_000), false)
        .unwrap();
    let Outcome::Value(made) = made else {
        panic!("{made:?}")
    };
    let v = saved(&api, made.posted.unwrap().id);
    assert_eq!(amount_on(&v, BANK), Some(SignedAmount::cr(rs(20_000))));
    assert_eq!(amount_on(&v, TDS_CONTRACT), None);
    for (row, ledger, tds) in [
        // Money received.
        (8, BUILDER, advance(5_000)),
        // Not a deductee.
        (6, CONTRACT, advance(50_000)),
        // Less than the bank paid.
        (6, BUILDER, advance(48_000)),
        // No reference.
        (
            6,
            BUILDER,
            BankLineTds {
                reference: " ".to_owned(),
                ..advance(50_000)
            },
        ),
    ] {
        let r = api
            .voucher_from_bank_line_with_tds(statement, &entry(row, ledger), &tds, false)
            .unwrap();
        assert!(r.is_unsupported(), "row {row}: {r:?}");
    }
}
