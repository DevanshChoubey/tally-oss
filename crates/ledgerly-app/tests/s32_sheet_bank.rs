//! Round s32: a sheet line on a bank account carries its bank details, as a line typed on the
//! voucher entry screen does (mock state `ca.sheet-bank-no-type`).
//!
//! Provenance (`derived`): the product's Bank Allocations ask, for a line on a bank ledger, the
//! transaction type with the Inst No. and Inst date
//! (<https://help.tallysolutions.com/record-payment-transactions/>, read 2026-12-06). The import
//! pages read (<https://help.tallysolutions.com/import-data-using-any-excel-file/>,
//! <https://help.tallysolutions.com/how-to-manage-mapping-templates-for-importing-data/>, read
//! 2026-12-06) do not list the transaction fields a template maps, so the Transaction type, Inst
//! No. and Inst date columns are our own. No page names a default transaction type, so a bank
//! line with none is an exception for its voucher, never given one; a blank Inst No. or Inst
//! date stays blank. Ledgers are the sample's (assets/godavari.toml).
//!
//! Seen failing: the template had no bank columns (compile error), and a bank line came in with
//! no bank details.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use ledgerly_api::{Api, MappingTemplate, SheetColumn, SheetMapping, VoucherColumns};
use ledgerly_core::{Clock, Outcome};
use ledgerly_model::InstrumentKind;
use time::OffsetDateTime;
use time::macros::date;

const BANK: &str = "Saptagiri Commercial Bank A/c";

fn header(text: &str) -> SheetColumn {
    SheetColumn::Header(text.to_owned())
}

fn template() -> MappingTemplate {
    MappingTemplate {
        name: "Bank payments".to_owned(),
        sheet: None,
        header_row: 1,
        mapping: SheetMapping::Transactions(VoucherColumns {
            date: header("Date"),
            voucher_type: header("Type"),
            number: None,
            party: None,
            ledger: header("Ledger"),
            amount: header("Amount"),
            side: header("Dr/Cr"),
            narration: None,
            bill_type: None,
            bill_name: None,
            transaction_type: Some(header("Transaction type")),
            inst_no: Some(header("Inst No")),
            inst_date: Some(header("Inst date")),
        }),
    }
}

/// Row 2-3: a payment whose bank line has no transaction type. Rows 4-5: a cheque payment with
/// its number and date. Rows 6-7: a transaction type on a line that is not on a bank. Rows 8-9:
/// an NEFT payment with no Inst No. or Inst date.
const CSV: &str = "Date,Type,Ledger,Amount,Dr/Cr,Transaction type,Inst No,Inst date\n\
21-11-2026,Payment,Rent,25000,Dr,,,\n\
,,Saptagiri Commercial Bank A/c,25000,Cr,,,\n\
21-11-2026,Payment,Electricity,4105,Dr,,,\n\
,,Saptagiri Commercial Bank A/c,4105,Cr,Cheque,004514,21-11-2026\n\
21-11-2026,Payment,Rent,100,Dr,NEFT,,\n\
,,Cash,100,Cr,,,\n\
21-11-2026,Payment,Rent,200,Dr,,,\n\
,,Saptagiri Commercial Bank A/c,200,Cr,neft,,\n";

fn sample() -> (tempfile::TempDir, Api, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let csv = dir.path().join("payments.csv");
    std::fs::write(&csv, CSV).unwrap();
    (dir, api, csv)
}

#[test]
fn a_sheet_bank_line_needs_its_transaction_type_and_keeps_its_inst_no_and_date() {
    let (_dir, api, csv) = sample();
    let Outcome::Value(plan) = api.preview_sheet_import(&template(), &csv).unwrap() else {
        panic!("the sheet reads")
    };
    let reasons: Vec<(u32, &str)> = plan
        .exceptions
        .iter()
        .map(|e| (e.row, e.reason.as_str()))
        .collect();
    assert_eq!(
        reasons,
        vec![
            (
                2,
                "row 3: Saptagiri Commercial Bank A/c is a bank account: the row needs its transaction type (Cheque, NEFT, RTGS, IMPS, UPI, Card or Other)"
            ),
            (
                6,
                "Rent is not a bank account, so the row's transaction type cannot go on it"
            ),
        ]
    );
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let bank = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == BANK)
        .unwrap()
        .id;
    let details: Vec<(u32, ledgerly_model::BankAllocation)> = plan
        .vouchers
        .iter()
        .map(|(row, v)| {
            let line = v.ledger_lines.iter().find(|l| l.ledger == bank).unwrap();
            (*row, line.bank.as_deref().cloned().unwrap())
        })
        .collect();
    assert_eq!(details.len(), 2);
    assert_eq!(details[0].0, 4);
    assert_eq!(details[0].1.instrument, InstrumentKind::Cheque);
    assert_eq!(details[0].1.instrument_number.as_deref(), Some("004514"));
    assert_eq!(details[0].1.instrument_date, Some(date!(2026 - 11 - 21)));
    assert_eq!(details[0].1.bank_date, None);
    assert_eq!(details[1].0, 8);
    assert_eq!(details[1].1.instrument, InstrumentKind::Neft);
    assert_eq!(details[1].1.instrument_number, None);
    assert_eq!(details[1].1.instrument_date, None);
}

/// A transaction type that names none of the seven is an exception, never read as one of them.
#[test]
fn a_transaction_type_that_is_none_of_the_seven_is_an_exception() {
    let (dir, api, _csv) = sample();
    let csv = dir.path().join("odd.csv");
    std::fs::write(
        &csv,
        "Date,Type,Ledger,Amount,Dr/Cr,Transaction type,Inst No,Inst date\n\
21-11-2026,Payment,Rent,300,Dr,,,\n\
,,Saptagiri Commercial Bank A/c,300,Cr,DD,,\n",
    )
    .unwrap();
    let Outcome::Value(plan) = api.preview_sheet_import(&template(), &csv).unwrap() else {
        panic!("the sheet reads")
    };
    assert_eq!(plan.vouchers.len(), 0);
    assert_eq!(
        plan.exceptions[0].reason,
        "row 3: 'DD' is none of the transaction types Cheque, NEFT, RTGS, IMPS, UPI, Card or Other"
    );
}
