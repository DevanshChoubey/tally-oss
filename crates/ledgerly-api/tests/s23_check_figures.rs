//! S23: the migration check's figures built from the books' own reports: the net profit, and each
//! bill-wise party's outstanding bills against its closing balance in the other program.
//!
//! Provenance. The export is a fictional, hand-built fixture of an accounting-only company served
//! by a fake transport, in the master form of `s23_live_stock.rs` (the name as an attribute with
//! `RESERVEDNAME`; "Export Data from Tally Prime Using XML",
//! <https://blog.ghanshyamdigital.com/how-to-use-xml-requests-for-exporting-data-from-tally-prime>,
//! read 2026-11-27). Vouchers follow the help's voucher samples
//! (<https://help.tallysolutions.com/sample-xml/>, read 2026-11-27): a debit line has
//! `ISDEEMEDPOSITIVE` Yes and a negative amount, and a bill allocation's `BILLTYPE` is "New Ref"
//! or "Agst Ref". The other program's answers use the layouts the check requests (the help's
//! Trial Balance rows `DSPACCNAME` / `DSPACCINFO`, and `CLOSINGBALANCE` on a ledger, debit
//! negative). The masters file follows the help's import envelope (`ENVELOPE`, `IMPORTDATA`,
//! `TALLYMESSAGE`; <https://help.tallysolutions.com/sample-xml/>, read 2026-11-27) with each
//! ledger's closing balance written as its `OPENINGBALANCE`, which is what the export option
//! "Export closing balance as opening balance" does
//! (<https://help.tallysolutions.com/export-data-in-tally/>, read 2026-11-28). Expected values are
//! `derived`, with the working in each test.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, ApiError, ImportSummary};
use ledgerly_core::{CancelToken, Clock, CompanyId, Outcome, Paise, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use ledgerly_tally_bridge::migration_check::{MigrationCheck, PeriodCheck};
use ledgerly_tally_bridge::reconcile::{LineStatus, ReconAmount, ReconLine};
use ledgerly_tally_bridge::{TallyTransport, TransportError};
use time::OffsetDateTime;
use time::macros::date;

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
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

fn setup() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    let api = Api::create(&dir.path().join("company.ledgerly"), &company(), clock).unwrap();
    (dir, api)
}

fn wrap(inner: &str) -> String {
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>1</STATUS></HEADER><BODY><DATA>\
         <COLLECTION>{inner}</COLLECTION></DATA></BODY></ENVELOPE>"
    )
}

fn between<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(format!("<{tag}>").as_str())?;
    let (value, _) = rest.split_once(format!("</{tag}>").as_str())?;
    Some(value)
}

fn ledger(name: &str, parent: &str, opening: &str, more: &str) -> String {
    format!(
        "<LEDGER NAME=\"{name}\" RESERVEDNAME=\"\"><GUID>l-{name}</GUID><ALTERID>11</ALTERID>\
         <NAME>{name}</NAME><PARENT>{parent}</PARENT><OPENINGBALANCE>{opening}</OPENINGBALANCE>\
         {more}</LEDGER>"
    )
}

const VOUCHER_TYPES: &str = "\
<VOUCHERTYPE NAME=\"Sales\" RESERVEDNAME=\"Sales\"><GUID>vt-s</GUID><ALTERID>12</ALTERID>\
<NAME>Sales</NAME></VOUCHERTYPE>\
<VOUCHERTYPE NAME=\"Receipt\" RESERVEDNAME=\"Receipt\"><GUID>vt-r</GUID><ALTERID>13</ALTERID>\
<NAME>Receipt</NAME></VOUCHERTYPE>\
<VOUCHERTYPE NAME=\"Payment\" RESERVEDNAME=\"Payment\"><GUID>vt-p</GUID><ALTERID>14</ALTERID>\
<NAME>Payment</NAME></VOUCHERTYPE>";

const FLAGS: &str = "<ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL>\
<ISPOSTDATED>No</ISPOSTDATED><ISINVOICE>No</ISINVOICE>";

fn entry(ledger: &str, debit: bool, amount: &str, bills: &str) -> String {
    let (deemed, signed) = if debit {
        ("Yes", format!("-{amount}"))
    } else {
        ("No", amount.to_owned())
    };
    format!(
        "<ALLLEDGERENTRIES.LIST><LEDGERNAME>{ledger}</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>{deemed}</ISDEEMEDPOSITIVE><AMOUNT>{signed}</AMOUNT>{bills}\
         </ALLLEDGERENTRIES.LIST>"
    )
}

fn bill(name: &str, kind: &str, amount: &str) -> String {
    format!(
        "<BILLALLOCATIONS.LIST><NAME>{name}</NAME><BILLTYPE>{kind}</BILLTYPE>\
         <AMOUNT>{amount}</AMOUNT></BILLALLOCATIONS.LIST>"
    )
}

fn voucher(guid: &str, kind: &str, day: &str, number: &str, entries: &str) -> String {
    format!(
        "<VOUCHER VCHTYPE=\"{kind}\"><GUID>{guid}</GUID><ALTERID>20</ALTERID><DATE>{day}</DATE>\
         <VOUCHERTYPENAME>{kind}</VOUCHERTYPENAME><VOUCHERNUMBER>{number}</VOUCHERNUMBER>\
         {FLAGS}{entries}</VOUCHER>"
    )
}

/// The other program's company: ABC Company Limited is a bill-wise debtor.
///
/// * 1 May 2026, Sales 1: ABC Dr 10000 against a new bill S-1, Sales Cr 10000;
/// * 3 May 2026, Receipt 1: Petty Cash Dr 4000, ABC Cr 4000 against S-1 (with `bills_on_receipt`;
///   without it the receipt names no bill);
/// * 4 May 2026, Payment 1: Rent Dr 3000, Petty Cash Cr 3000.
///
/// So for 2026-27: ABC Dr 6000, Petty Cash Dr 1000, Sales Cr 10000, Rent Dr 3000.
struct Company2 {
    bills_on_receipt: bool,
    abc_opening: &'static str,
    /// Rent's opening balance, debit negative, balanced by Capital's.
    rent_opening: (&'static str, &'static str),
}

impl Company2 {
    fn vouchers(&self) -> Vec<(&'static str, String)> {
        let receipt_bills = if self.bills_on_receipt {
            bill("S-1", "Agst Ref", "4000.00")
        } else {
            String::new()
        };
        vec![
            (
                "20260501",
                voucher(
                    "v-s1",
                    "Sales",
                    "20260501",
                    "1",
                    &[
                        entry(
                            "ABC Company Limited",
                            true,
                            "10000.00",
                            &bill("S-1", "New Ref", "-10000.00"),
                        ),
                        entry("Sales", false, "10000.00", ""),
                    ]
                    .concat(),
                ),
            ),
            (
                "20260503",
                voucher(
                    "v-r1",
                    "Receipt",
                    "20260503",
                    "1",
                    &[
                        entry("Petty Cash", true, "4000.00", ""),
                        entry("ABC Company Limited", false, "4000.00", &receipt_bills),
                    ]
                    .concat(),
                ),
            ),
            (
                "20260504",
                voucher(
                    "v-p1",
                    "Payment",
                    "20260504",
                    "1",
                    &[
                        entry("Rent", true, "3000.00", ""),
                        entry("Petty Cash", false, "3000.00", ""),
                    ]
                    .concat(),
                ),
            ),
        ]
    }

    fn ledgers(&self) -> String {
        [
            ledger(
                "ABC Company Limited",
                "Sundry Debtors",
                self.abc_opening,
                "<ISBILLWISEON>Yes</ISBILLWISEON>",
            ),
            ledger("Sales", "Sales Accounts", "0", ""),
            ledger("Rent", "Indirect Expenses", self.rent_opening.0, ""),
            ledger("Capital", "Capital Account", self.rent_opening.1, ""),
            ledger("Petty Cash", "Cash-in-Hand", "0", ""),
        ]
        .concat()
    }
}

impl TallyTransport for Company2 {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        if let (Some(from), Some(to)) = (
            between(xml_request, "SVFROMDATE"),
            between(xml_request, "SVTODATE"),
        ) {
            let body: String = self
                .vouchers()
                .into_iter()
                .filter(|(day, _)| *day >= from && *day <= to)
                .map(|(_, xml)| xml)
                .collect();
            return Ok(wrap(&body));
        }
        let body = match between(xml_request, "ID").unwrap_or_default() {
            "LedgerlyLedgers" => self.ledgers(),
            "LedgerlyVoucherTypes" => VOUCHER_TYPES.to_owned(),
            _ => String::new(),
        };
        Ok(wrap(&body))
    }
}

fn tb_row(name: &str, debit: &str, credit: &str) -> String {
    format!(
        "<DSPACCNAME><DSPDISPNAME>{name}</DSPDISPNAME></DSPACCNAME><DSPACCINFO>\
         <DSPCLDRAMT><DSPCLDRAMTA>{debit}</DSPCLDRAMTA></DSPCLDRAMT>\
         <DSPCLCRAMT><DSPCLCRAMTA>{credit}</DSPCLCRAMTA></DSPCLCRAMT></DSPACCINFO>"
    )
}

fn closing(name: &str, value: &str) -> String {
    format!(
        "<LEDGER NAME=\"{name}\" RESERVEDNAME=\"\"><GUID>l-{name}</GUID><ALTERID>1</ALTERID>\
         <NAME>{name}</NAME><CLOSINGBALANCE>{value}</CLOSINGBALANCE></LEDGER>"
    )
}

/// The other program's figures for 2026-27, as worked out on [`Company2`], with Rent's closing
/// (and so its own Indirect Expenses row) given as `rent`, debit negative. Its ledger closings
/// add up to its own trial balance rows, as one program's figures do.
struct Figures {
    books: Company2,
    rent: &'static str,
    abc: &'static str,
    /// Its Current Assets row: ABC and Petty Cash.
    assets: &'static str,
}

impl TallyTransport for Figures {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        match between(xml_request, "ID") {
            Some("Trial Balance") => Ok(format!(
                "<ENVELOPE>{}</ENVELOPE>",
                [
                    tb_row("Current Assets", self.assets, ""),
                    tb_row("Sales Accounts", "", "10000.00"),
                    tb_row("Indirect Expenses", self.rent, ""),
                ]
                .concat()
            )),
            Some("LedgerlyLedgerClosing") => Ok(wrap(
                &[
                    closing("ABC Company Limited", self.abc),
                    closing("Sales", "10000.00"),
                    closing("Rent", self.rent),
                    closing("Petty Cash", "-1000.00"),
                ]
                .concat(),
            )),
            Some("LedgerlyStockItemClosing") => Ok(wrap("")),
            _ => self.books.post(xml_request),
        }
    }
}

fn committed(out: Result<Outcome<ImportSummary>, ApiError>) -> ImportSummary {
    match out {
        Ok(Outcome::Value(summary)) => summary,
        other => panic!("expected a committed import, got {other:?}"),
    }
}

fn checked(bills_on_receipt: bool, rent: &'static str) -> MigrationCheck {
    let (_dir, mut api) = setup();
    let books = || Company2 {
        bills_on_receipt,
        abc_opening: "0",
        rent_opening: ("0", "0"),
    };
    committed(api.import_tally_with(&books(), "Test Traders", &CancelToken::new()));
    let figures = Figures {
        books: books(),
        rent,
        abc: "-6000.00",
        assets: "-7000.00",
    };
    match api
        .check_tally_with(&figures, "Test Traders", &CancelToken::new())
        .unwrap()
    {
        Outcome::Value(check) => check,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn rupees(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn credit(r: i64) -> ReconAmount {
    ReconAmount {
        debit: Paise::ZERO,
        credit: rupees(r),
    }
}

fn debit(r: i64) -> ReconAmount {
    ReconAmount {
        debit: rupees(r),
        credit: Paise::ZERO,
    }
}

fn only_line(section: Option<&ledgerly_tally_bridge::reconcile::SectionReport>) -> ReconLine {
    let section = section.unwrap_or_else(|| panic!("the section was not compared"));
    assert_eq!(section.lines.len(), 1, "{:?}", section.lines);
    section.lines[0].clone()
}

fn year(check: &MigrationCheck) -> &PeriodCheck {
    assert_eq!(check.periods.len(), 1);
    &check.periods[0]
}

#[test]
fn the_net_profit_of_the_books_matches_the_other_programs_income_less_expenses() {
    let check = checked(true, "-3000.00");
    let year = year(&check);
    // derived: ours, Sales Cr 10000 less Rent Dr 3000, a profit of 7000; theirs, its income and
    // expense ledger closings, Sales Cr 10000 and Rent Dr 3000, also 7000.
    let line = only_line(year.net_profit.as_ref());
    assert_eq!(
        (line.ours, line.theirs, line.status),
        (Some(credit(7_000)), Some(credit(7_000)), LineStatus::Match)
    );
    assert!(check.is_green(), "{check}");
}

#[test]
fn a_net_profit_that_differs_is_listed_with_both_figures() {
    let check = checked(true, "-3500.00");
    let year = year(&check);
    // derived: ours 7000 as before; theirs Sales Cr 10000 less Rent Dr 3500, 6500; the credit
    // (profit) side differs by 7000 - 6500 = 500.
    let line = only_line(year.net_profit.as_ref());
    assert_eq!(
        (line.ours, line.theirs, line.status),
        (
            Some(credit(7_000)),
            Some(credit(6_500)),
            LineStatus::Differs {
                debit_difference: Paise::ZERO,
                credit_difference: rupees(500),
            }
        )
    );
    assert!(!check.is_green());
    assert!(check.to_string().contains("Net profit"), "{check}");
}

#[test]
fn each_bill_wise_partys_open_bills_add_up_to_its_closing_balance_in_the_other_program() {
    let check = checked(true, "-3000.00");
    let year = year(&check);
    // derived: S-1 Dr 10000 less the receipt's 4000 against it leaves Dr 6000 open; the other
    // program's ABC closing is Dr 6000.
    let line = only_line(year.bill_wise.as_ref());
    assert_eq!(
        (line.label.as_str(), line.ours, line.theirs, line.status),
        (
            "ABC Company Limited",
            Some(debit(6_000)),
            Some(debit(6_000)),
            LineStatus::Match
        )
    );
}

#[test]
fn a_receipt_that_names_no_bill_is_on_account_and_the_party_agrees() {
    let check = checked(false, "-3000.00");
    let year = year(&check);
    // derived: S-1 stays Dr 10000 open and the receipt of 4000 against no bill is on account, so
    // ABC's net outstanding is 10000 - 4000 = Dr 6000, which is its balance in both programs. Until
    // round s111 the receipt was left out of the outstandings, and this line differed by 4000.
    let line = only_line(year.bill_wise.as_ref());
    assert_eq!(
        (line.ours, line.theirs, line.status),
        (Some(debit(6_000)), Some(debit(6_000)), LineStatus::Match)
    );
    let party = year
        .outstanding
        .lines
        .iter()
        .find(|l| l.label == "ABC Company Limited")
        .unwrap();
    assert_eq!(party.status, LineStatus::Match);
    assert!(check.is_green(), "{check}");
}

/// The check of the same books when the other program has ABC at Dr 2000, as it would with a
/// second receipt of 4000 that did not come across.
fn checked_with_abc_less(api: &mut Api) -> MigrationCheck {
    let books = || Company2 {
        bills_on_receipt: false,
        abc_opening: "0",
        rent_opening: ("0", "0"),
    };
    committed(api.import_tally_with(&books(), "Test Traders", &CancelToken::new()));
    let figures = Figures {
        books: books(),
        rent: "-3000.00",
        abc: "-2000.00",
        assets: "-3000.00",
    };
    match api
        .check_tally_with(&figures, "Test Traders", &CancelToken::new())
        .unwrap()
    {
        Outcome::Value(check) => check,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn a_party_whose_outstanding_is_not_its_balance_there_is_a_bill_wise_difference() {
    let (_dir, mut api) = setup();
    let check = checked_with_abc_less(&mut api);
    // derived: ours is 10000 - 4000 on account = Dr 6000; theirs is Dr 2000; 6000 - 2000 = 4000.
    let line = only_line(year(&check).bill_wise.as_ref());
    assert_eq!(
        (line.ours, line.theirs, line.status),
        (
            Some(debit(6_000)),
            Some(debit(2_000)),
            LineStatus::Differs {
                debit_difference: rupees(4_000),
                credit_difference: Paise::ZERO,
            }
        )
    );
    assert!(!check.is_green());
}

#[test]
fn the_new_figures_are_printed_with_the_rest_of_the_check() {
    let (_dir, mut api) = setup();
    let check = checked_with_abc_less(&mut api);
    let printed = api
        .print_migration_check(&check, &ledgerly_print::setup::PrintSetup::default())
        .unwrap()
        .value()
        .unwrap();
    let drawn: Vec<String> = printed
        .pages
        .iter()
        .flat_map(|p| p.items.iter())
        .filter_map(|i| {
            if let ledgerly_print::pdf::PageItem::Text { text, .. } = i {
                Some(text.clone())
            } else {
                None
            }
        })
        .collect();
    let drawn = drawn.join("\n");
    for part in [
        "Net profit",
        "Bill-wise",
        "Dr 6,000.00",
        "Dr 2,000.00",
        "debit differs by 4,000.00",
    ] {
        assert!(drawn.contains(part), "{part} not printed in {drawn}");
    }
}

#[test]
fn a_bill_wise_party_with_an_opening_balance_is_not_compared_and_says_why() {
    let (_dir, mut api) = setup();
    let books = || Company2 {
        bills_on_receipt: true,
        abc_opening: "-500.00",
        rent_opening: ("0", "0"),
    };
    committed(api.import_tally_with(&books(), "Test Traders", &CancelToken::new()));
    let figures = Figures {
        books: books(),
        rent: "-3000.00",
        abc: "-6500.00",
        // derived: ABC Dr 500 opening plus Dr 6000, and Petty Cash Dr 1000.
        assets: "-7500.00",
    };
    let check = match api
        .check_tally_with(&figures, "Test Traders", &CancelToken::new())
        .unwrap()
    {
        Outcome::Value(check) => check,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let year = year(&check);
    assert_eq!(year.bill_wise, None);
    assert!(
        year.not_compared
            .iter()
            .any(|u| u.what.contains("Bill-wise") && u.reason.contains("opening balance")),
        "{:?}",
        year.not_compared
    );
}

// ---------------------------------------------------------------------------------------------
// The check against a masters file exported with "Export closing balance as opening balance"
// ---------------------------------------------------------------------------------------------

fn masters_file(ledgers: &[(&str, &str, Option<&str>)]) -> String {
    let mut parts = Vec::new();
    for (name, parent, opening) in ledgers {
        let opening = opening.map_or_else(String::new, |o| {
            format!("<OPENINGBALANCE>{o}</OPENINGBALANCE>")
        });
        parts.push(format!(
            "<TALLYMESSAGE xmlns:UDF=\"TallyUDF\"><LEDGER NAME=\"{name}\" RESERVEDNAME=\"\">\
             <GUID>l-{name}</GUID><NAME>{name}</NAME><PARENT>{parent}</PARENT>{opening}\
             </LEDGER></TALLYMESSAGE>"
        ));
    }
    let messages = parts.concat();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ENVELOPE><HEADER><TALLYREQUEST>Import Data\
         </TALLYREQUEST></HEADER><BODY><IMPORTDATA><REQUESTDESC><REPORTNAME>All Masters\
         </REPORTNAME></REQUESTDESC><REQUESTDATA>{messages}</REQUESTDATA></IMPORTDATA></BODY>\
         </ENVELOPE>"
    )
}

/// [`Company2`] pulled, then checked as of 31 March 2027 against a masters file of `ledgers`.
fn file_checked(
    ledgers: &[(&str, &str, Option<&str>)],
) -> ledgerly_tally_bridge::migration_check::FileCheck {
    let (dir, mut api) = setup();
    let books = Company2 {
        bills_on_receipt: true,
        abc_opening: "0",
        rent_opening: ("0", "0"),
    };
    committed(api.import_tally_with(&books, "Test Traders", &CancelToken::new()));
    let path = dir.path().join("Master.xml");
    std::fs::write(&path, masters_file(ledgers)).unwrap();
    match api
        .check_masters_file(&path, date!(2027 - 03 - 31))
        .unwrap()
    {
        Outcome::Value(check) => check,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn find<'a>(
    section: &'a ledgerly_tally_bridge::reconcile::SectionReport,
    label: &str,
) -> &'a ReconLine {
    section
        .lines
        .iter()
        .find(|l| l.label == label)
        .unwrap_or_else(|| panic!("no line {label} in {:?}", section.lines))
}

const CLOSINGS: [(&str, &str, Option<&str>); 4] = [
    ("ABC Company Limited", "Sundry Debtors", Some("-6000.00")),
    ("Petty Cash", "Cash-in-Hand", Some("-1000.00")),
    ("Sales", "Sales Accounts", Some("10000.00")),
    ("Rent", "Indirect Expenses", Some("-3000.00")),
];

#[test]
fn a_masters_file_of_closing_balances_matches_the_books_and_leaves_income_and_expenses_out() {
    let check = file_checked(&CLOSINGS);
    // derived: on 31 March 2027 the books hold ABC Dr 6000 and Petty Cash Dr 1000 (worked out
    // on Company2), and the file writes each closing as its opening, debit negative.
    assert_eq!(
        find(&check.balance_sheet, "ABC Company Limited").status,
        LineStatus::Match
    );
    assert_eq!(
        find(&check.balance_sheet, "Petty Cash").status,
        LineStatus::Match
    );
    assert_eq!(
        find(&check.outstanding, "ABC Company Limited").status,
        LineStatus::Match
    );
    assert_eq!(
        check.not_compared,
        vec!["Sales".to_owned(), "Rent".to_owned()]
    );
    assert!(check.is_green(), "{check}");
    let text = check.to_string();
    assert!(
        text.contains("31-03-2027") && text.contains("the file does not state it"),
        "{text}"
    );
    assert!(text.contains("Ledgers: Sales, Rent"), "{text}");
}

#[test]
fn a_closing_balance_in_the_file_that_differs_is_listed_with_both_figures() {
    let mut closings = CLOSINGS;
    closings[1] = ("Petty Cash", "Cash-in-Hand", Some("-1500.00"));
    let check = file_checked(&closings);
    // derived: ours Dr 1000, the file's Dr 1500; ours minus theirs is -500 on the debit side.
    let cash = find(&check.balance_sheet, "Petty Cash");
    assert_eq!(
        (cash.ours, cash.theirs, cash.status.clone()),
        (
            Some(debit(1_000)),
            Some(debit(1_500)),
            LineStatus::Differs {
                debit_difference: Paise::new(-50_000),
                credit_difference: Paise::ZERO,
            }
        )
    );
    assert!(!check.is_green());
    assert!(check.to_string().contains("Petty Cash"), "{check}");
}

#[test]
fn a_ledger_of_the_file_without_an_opening_balance_is_unreadable_not_zero() {
    let mut closings = CLOSINGS;
    closings[1] = ("Petty Cash", "Cash-in-Hand", None);
    let check = file_checked(&closings);
    let cash = find(&check.balance_sheet, "Petty Cash");
    assert!(
        matches!(cash.status, LineStatus::Unreadable { .. }),
        "{cash:?}"
    );
    assert_eq!(cash.theirs, None);
    assert!(!check.is_green());
}

#[test]
fn a_date_before_the_books_begin_is_refused() {
    let (dir, mut api) = setup();
    let path = dir.path().join("Master.xml");
    std::fs::write(&path, masters_file(&CLOSINGS)).unwrap();
    let err = api
        .check_masters_file(&path, date!(2026 - 03 - 31))
        .unwrap_err();
    assert!(matches!(err, ApiError::Check(_)), "{err}");
}

#[test]
fn an_opening_balance_on_an_expense_ledger_leaves_the_net_profit_not_compared_and_says_why() {
    // derived: Rent opens Dr 500 (Capital Cr 500 balances it). Our profit and loss account does
    // not compute a profit over an income or expense ledger's opening balance, so no figure of
    // ours exists to compare and the year says why; it does not count as a difference.
    let (_dir, mut api) = setup();
    let books = || Company2 {
        bills_on_receipt: true,
        abc_opening: "0",
        rent_opening: ("-500.00", "500.00"),
    };
    committed(api.import_tally_with(&books(), "Test Traders", &CancelToken::new()));
    let figures = Figures {
        books: books(),
        rent: "-3500.00",
        abc: "-6000.00",
        assets: "-7000.00",
    };
    let check = match api
        .check_tally_with(&figures, "Test Traders", &CancelToken::new())
        .unwrap()
    {
        Outcome::Value(check) => check,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let year = year(&check);
    assert_eq!(year.net_profit, None, "{check}");
    assert!(
        year.not_compared
            .iter()
            .any(|u| u.what.starts_with("Net profit") && u.reason.contains("opening balance")),
        "{:?}",
        year.not_compared
    );
    // derived: Capital Cr 500 is in our books and the other program's figures leave it out, in
    // the trial balance and the balance sheet ledgers: 2 differences, and no more.
    assert_eq!(year.differences(), 2, "{check}");
}
