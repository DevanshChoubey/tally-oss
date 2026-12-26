//! Round s110: a voucher the program makes (from a bank statement line or an AI draft) is not saved
//! without the tax at source a typed one would have.
//!
//! Provenance (`derived`): 2025 Act s.393(1) deducts from a contractor at credit or payment,
//! whichever is earlier, so a payment beyond what the party is owed carries the tax, and a bill to
//! a firm above 30,000.00 is taxed at 2 per cent. The bill of 5 April is 20,000.00: no tax, and
//! 20,000.00 is owed.
//!
//! The statement (MT940; rows are the file's line numbers), opening 100000,00:
//!
//! - row 6: 2026-04-12 debit 20000,00 (all that is owed)
//! - row 7: 2026-04-20 debit 15000,00 (within the 20,000.00 alone; with row 6 it is 35,000.00)
//!
//! Closing 100000 - 20000 - 15000 = 65000,00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::voucher::stored_tds_working;
use ledgerly_api::{
    AiTier, Api, BankLineVoucher, BillRead, Command, DraftCheck, DraftEdits, FixedAnswers, OcrLine,
    OcrOutput,
};
use ledgerly_core::{BankStatementId, CancelToken, Clock, Outcome};
use ledgerly_model::BankDetails;
use s25_tds_fixture::*;
use sha2::{Digest, Sha256};
use time::macros::{date, datetime};

const STATEMENT: &str = "{1:F01TESTINBBAXXX0000000000}{2:O9400000000000TESTINBBXXXX00000000000000000000N}{4:\r\n\
:20:STMT0001\r\n\
:25:0123456789\r\n\
:28C:00001/001\r\n\
:60F:C260401INR100000,00\r\n\
:61:260412D20000,00NTRFNONREF//A\r\n\
:61:260420D15000,00NTRFNONREF//B\r\n\
:62F:C260420INR65000,00\r\n\
-}\r\n";

/// The books with the bill of 20,000.00 saved and the statement read.
fn with_statement() -> (tempfile::TempDir, Api, BankStatementId) {
    let (dir, mut api) = tds_file();
    let mut bank = match api.books().unwrap() {
        Outcome::Value(b) => b.masters.ledgers.get(&BANK).unwrap().clone(),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    bank.bank = Some(BankDetails {
        account_number: "0123456789".to_owned(),
        ifsc: "TEST0000001".to_owned(),
        bank_name: "Test Bank".to_owned(),
        branch: "Main".to_owned(),
    });
    let r = api.execute(Command::AlterLedger(bank));
    assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
    let bill = applied(
        &api,
        journal(1, date!(2026 - 04 - 05), CONTRACT, BUILDER, 20_000),
    );
    assert_eq!(amount_on(&bill, TDS_CONTRACT), None);
    post(&mut api, bill);
    let Outcome::Value(statement) = api
        .import_bank_statement(STATEMENT.as_bytes(), "generic-mt940", BANK)
        .unwrap()
    else {
        panic!("the statement imports")
    };
    (dir, api, statement)
}

fn paid(row: u32) -> BankLineVoucher {
    BankLineVoucher {
        row,
        ledger: BUILDER,
        narration: String::new(),
    }
}

#[test]
fn a_bank_line_that_pays_more_than_is_owed_is_refused_as_on_a_payment() {
    let (_dir, mut api, statement) = with_statement();
    // What is owed is paid: its tax, none, was settled at the bill.
    let first = api.voucher_from_bank_line(statement, &paid(6)).unwrap();
    assert!(matches!(first, Outcome::Value(_)), "{first:?}");
    // Nothing is owed now, so 15,000.00 is an advance.
    let second = api.voucher_from_bank_line(statement, &paid(7)).unwrap();
    let Outcome::Unsupported(u) = second else {
        panic!("saved without its tax: {second:?}")
    };
    assert_eq!(u.what, "TDS on an advance payment");
}

#[test]
fn bank_lines_that_together_pay_more_than_is_owed_are_refused_together() {
    let (_dir, mut api, statement) = with_statement();
    let both = api
        .vouchers_from_bank_lines(statement, &[paid(6), paid(7)])
        .unwrap();
    let Outcome::Unsupported(u) = both else {
        panic!("saved without its tax: {both:?}")
    };
    assert_eq!(u.what, "TDS on an advance payment");
    assert!(u.reason.starts_with("statement line 7:"), "{u:?}");
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    assert_eq!(books.vouchers.len(), 1, "only the bill");
}

const IMAGE: &[u8] = b"fictional bill image bytes";

/// A bill of Shah Builders for `amount`, read and drafted, with its line on Contract Charges.
fn drafted(api: &mut Api, amount: &str) -> Outcome<DraftCheck> {
    use std::fmt::Write as _;
    let hash = Sha256::digest(IMAGE)
        .iter()
        .fold(String::new(), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        });
    let line = |text: String, top: u32| OcrLine {
        page: 1,
        text,
        bbox: [40, top, 400, 18],
        confidence_permille: 940,
        tilt_permille: None,
    };
    let bill = OcrOutput {
        doc_hash: hash,
        lines: vec![
            line("Supplier: Shah Builders".to_owned(), 20),
            line("Invoice No: SB/12".to_owned(), 60),
            line("Date: 17/11/2026".to_owned(), 80),
            line(format!("Taxable Value {amount}"), 300),
            line(format!("Total {amount}"), 360),
        ],
    };
    api.set_clock(Clock::Fixed(datetime!(2026-11-21 10:00 UTC)));
    api.set_ai_tier(AiTier::Local).unwrap();
    api.attach_assistant(Box::new(FixedAnswers::new().with_document(bill)));
    let BillRead::Drafted { id, .. } = api
        .read_bill_photo(IMAGE, "IMG_2041.jpg", &CancelToken::new())
        .unwrap()
    else {
        panic!("expected a draft")
    };
    let edits = DraftEdits {
        line_ledgers: vec![(0, CONTRACT)],
        ..DraftEdits::default()
    };
    api.check_ai_draft(id, &edits).unwrap()
}

/// 68,000.00 to a firm is above 30,000.00: 1,360.00 is deducted, so the bill as read, which
/// credits the party with 68,000.00, is not what is owed.
#[test]
fn a_drafted_bill_that_takes_tax_is_refused_before_it_is_accepted() {
    let (_dir, mut api) = tds_file();
    let check = drafted(&mut api, "68,000.00");
    let Outcome::Unsupported(u) = check else {
        panic!("offered without its tax: {check:?}")
    };
    assert!(u.reason.contains("voucher screen"), "{u:?}");
}

/// 20,000.00 is within the limits: the draft is as read and keeps the working that says so.
#[test]
fn a_drafted_bill_within_the_limits_keeps_its_working() {
    let (_dir, mut api) = tds_file();
    let check = drafted(&mut api, "20,000.00");
    let Outcome::Value(DraftCheck::Ok(v)) = check else {
        panic!("{check:?}")
    };
    assert_eq!(v.ledger_lines.len(), 2);
    let working = stored_tds_working(&v).unwrap().unwrap();
    assert!(working.total_tax.is_zero());
}
