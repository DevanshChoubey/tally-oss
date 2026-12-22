//! Round s110: the migration check refuses only the party or figure our books cannot give, names
//! it, compares the rest, and says on screen and on the printout that it is not complete.
//!
//! Provenance. A fictional company served by a fake transport, in the request and answer forms
//! `s23_check_figures.rs` documents (<https://help.tallysolutions.com/sample-xml/>, read
//! 2026-11-27: a debit amount is negative; `CLOSINGBALANCE` on a ledger is the TDL reference
//! appendix's `$ClosingBalance`). Expected values are `derived`, with the working in each test.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, MigrationCheck};
use ledgerly_core::{CancelToken, Clock, CompanyId, Outcome, Paise, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use ledgerly_tally_bridge::reconcile::{LineStatus, ReconAmount, ReconLine, SectionReport};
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

/// One ledger of the other program: name, group, bill-wise or not, its opening and its closing
/// balance as written there, debit negative.
#[derive(Clone, Copy)]
struct L {
    name: &'static str,
    parent: &'static str,
    bill_wise: bool,
    opening: &'static str,
    closing: &'static str,
}

const fn l(
    name: &'static str,
    parent: &'static str,
    bill_wise: bool,
    opening: &'static str,
    closing: &'static str,
) -> L {
    L {
        name,
        parent,
        bill_wise,
        opening,
        closing,
    }
}

/// Two bill-wise debtors, one sale to each, and one rent payment:
///
/// * 1 May 2026, Sales 1: Asha Dr 10000 against a new bill A-1, Sales Cr 10000;
/// * 2 May 2026, Sales 2: Bina Dr 2000 against a new bill B-1, Sales Cr 2000;
/// * 4 May 2026, Payment 1: Rent Dr 3000, Petty Cash Cr 3000.
#[derive(Clone)]
struct Other {
    ledgers: Vec<L>,
    /// Its own trial balance rows: name, debit (negative), credit.
    trial_balance: Vec<(&'static str, &'static str, &'static str)>,
}

fn entry(ledger: &str, signed: &str, bill: &str) -> String {
    let deemed = if signed.starts_with('-') { "Yes" } else { "No" };
    let bills = if bill.is_empty() {
        String::new()
    } else {
        format!(
            "<BILLALLOCATIONS.LIST><NAME>{bill}</NAME><BILLTYPE>New Ref</BILLTYPE>\
             <AMOUNT>{signed}</AMOUNT></BILLALLOCATIONS.LIST>"
        )
    };
    format!(
        "<ALLLEDGERENTRIES.LIST><LEDGERNAME>{ledger}</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>{deemed}</ISDEEMEDPOSITIVE><AMOUNT>{signed}</AMOUNT>{bills}\
         </ALLLEDGERENTRIES.LIST>"
    )
}

fn voucher(guid: &str, kind: &str, day: &str, number: &str, entries: &str) -> String {
    format!(
        "<VOUCHER VCHTYPE=\"{kind}\"><GUID>{guid}</GUID><ALTERID>20</ALTERID><DATE>{day}</DATE>\
         <VOUCHERTYPENAME>{kind}</VOUCHERTYPENAME><VOUCHERNUMBER>{number}</VOUCHERNUMBER>\
         <ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>\
         <ISINVOICE>No</ISINVOICE>{entries}</VOUCHER>"
    )
}

fn vouchers() -> Vec<(&'static str, String)> {
    vec![
        (
            "20260501",
            voucher(
                "v-s1",
                "Sales",
                "20260501",
                "1",
                &[
                    entry("Asha", "-10000.00", "A-1"),
                    entry("Sales", "10000.00", ""),
                ]
                .concat(),
            ),
        ),
        (
            "20260502",
            voucher(
                "v-s2",
                "Sales",
                "20260502",
                "2",
                &[
                    entry("Bina", "-2000.00", "B-1"),
                    entry("Sales", "2000.00", ""),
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
                    entry("Rent", "-3000.00", ""),
                    entry("Petty Cash", "3000.00", ""),
                ]
                .concat(),
            ),
        ),
    ]
}

impl TallyTransport for Other {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        let id = between(xml_request, "ID").unwrap_or_default();
        match id {
            "Trial Balance" => {
                let rows = self
                    .trial_balance
                    .iter()
                    .map(|(name, debit, credit)| {
                        format!(
                            "<DSPACCNAME><DSPDISPNAME>{name}</DSPDISPNAME></DSPACCNAME><DSPACCINFO>\
                             <DSPCLDRAMT><DSPCLDRAMTA>{debit}</DSPCLDRAMTA></DSPCLDRAMT>\
                             <DSPCLCRAMT><DSPCLCRAMTA>{credit}</DSPCLCRAMTA></DSPCLCRAMT>\
                             </DSPACCINFO>"
                        )
                    })
                    .collect::<Vec<String>>()
                    .concat();
                return Ok(format!("<ENVELOPE>{rows}</ENVELOPE>"));
            }
            "LedgerlyLedgerClosing" => {
                let all = self
                    .ledgers
                    .iter()
                    .map(|l| {
                        format!(
                            "<LEDGER NAME=\"{0}\" RESERVEDNAME=\"\"><GUID>l-{0}</GUID>\
                             <ALTERID>1</ALTERID><NAME>{0}</NAME>\
                             <CLOSINGBALANCE>{1}</CLOSINGBALANCE></LEDGER>",
                            l.name, l.closing
                        )
                    })
                    .collect::<Vec<String>>()
                    .concat();
                return Ok(wrap(&all));
            }
            "LedgerlyStockItemClosing" => return Ok(wrap("")),
            _ => {}
        }
        if let (Some(from), Some(to)) = (
            between(xml_request, "SVFROMDATE"),
            between(xml_request, "SVTODATE"),
        ) {
            let body: String = vouchers()
                .into_iter()
                .filter(|(day, _)| *day >= from && *day <= to)
                .map(|(_, xml)| xml)
                .collect();
            return Ok(wrap(&body));
        }
        let body = match id {
            "LedgerlyLedgers" => self
                .ledgers
                .iter()
                .map(|l| {
                    format!(
                        "<LEDGER NAME=\"{0}\" RESERVEDNAME=\"\"><GUID>l-{0}</GUID>\
                         <ALTERID>11</ALTERID><NAME>{0}</NAME><PARENT>{1}</PARENT>\
                         <OPENINGBALANCE>{2}</OPENINGBALANCE>\
                         <ISBILLWISEON>{3}</ISBILLWISEON></LEDGER>",
                        l.name,
                        l.parent,
                        l.opening,
                        if l.bill_wise { "Yes" } else { "No" }
                    )
                })
                .collect::<Vec<String>>()
                .concat(),
            "LedgerlyVoucherTypes" => ["Sales", "Payment"]
                .iter()
                .map(|n| {
                    format!(
                        "<VOUCHERTYPE NAME=\"{n}\" RESERVEDNAME=\"{n}\"><GUID>vt-{n}</GUID>\
                         <ALTERID>12</ALTERID><NAME>{n}</NAME></VOUCHERTYPE>"
                    )
                })
                .collect::<Vec<String>>()
                .concat(),
            _ => String::new(),
        };
        Ok(wrap(&body))
    }
}

/// Imports `other` and checks the books against it; also what the check prints.
fn checked(other: &Other) -> (MigrationCheck, String) {
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    let mut api = Api::create(&dir.path().join("company.ledgerly"), &company(), clock).unwrap();
    let Outcome::Value(_) = api
        .import_tally_with(other, "Test Traders", &CancelToken::new())
        .unwrap()
    else {
        panic!("the import was refused");
    };
    let Outcome::Value(check) = api
        .check_tally_with(other, "Test Traders", &CancelToken::new())
        .unwrap()
    else {
        panic!("the check was refused");
    };
    let doc = api
        .print_migration_check(&check, &ledgerly_print::setup::PrintSetup::default())
        .unwrap()
        .value()
        .unwrap();
    let printed: Vec<String> = doc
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
    // The printout wraps long text, so its lines are joined with spaces.
    (check, printed.join(" "))
}

fn debit(r: i64) -> ReconAmount {
    ReconAmount {
        debit: Paise::new(r * 100),
        credit: Paise::ZERO,
    }
}

fn credit(r: i64) -> ReconAmount {
    ReconAmount {
        debit: Paise::ZERO,
        credit: Paise::new(r * 100),
    }
}

fn find<'a>(section: &'a SectionReport, label: &str) -> &'a ReconLine {
    section
        .lines
        .iter()
        .find(|l| l.label == label)
        .unwrap_or_else(|| panic!("no line {label} in {:?}", section.lines))
}

/// Asha opens Dr 500 with no opening bills, balanced by Capital Cr 500. Closings: Asha Dr 10500,
/// Bina Dr `bina`, Petty Cash Cr 3000. Current Assets is not netted: Dr `assets` is the two debtors
/// together, Dr 12500 when Bina is Dr 2000, beside Cr 3000 (the rule and its source are at
/// `GroupOut` in `trial_balance.rs` of `ledgerly-reports`).
fn with_opening_on_asha(bina: &'static str, assets: &'static str) -> Other {
    Other {
        ledgers: vec![
            l("Asha", "Sundry Debtors", true, "-500.00", "-10500.00"),
            l("Bina", "Sundry Debtors", true, "0", bina),
            l("Sales", "Sales Accounts", false, "0", "12000.00"),
            l("Rent", "Indirect Expenses", false, "0", "-3000.00"),
            l("Petty Cash", "Cash-in-Hand", false, "0", "3000.00"),
            l("Capital", "Capital Account", false, "500.00", "500.00"),
        ],
        trial_balance: vec![
            ("Capital Account", "", "500.00"),
            ("Current Assets", assets, "3000.00"),
            ("Sales Accounts", "", "12000.00"),
            ("Indirect Expenses", "-3000.00", ""),
        ],
    }
}

#[test]
fn only_the_party_with_an_unbroken_opening_balance_is_refused_and_the_rest_is_compared() {
    // derived: every figure of the other program is the books' own, so nothing differs. Asha's
    // Dr 500 opening has no bills, so her bills would come to Dr 10000 against a balance of
    // Dr 10500: she is refused, by name. Bina's bill B-1 is Dr 2000, her balance Dr 2000.
    let (check, printed) = checked(&with_opening_on_asha("-2000.00", "-12500.00"));
    let year = &check.periods[0];
    let bills = year.bill_wise.as_ref().unwrap();
    assert_eq!(bills.lines.len(), 2, "{:?}", bills.lines);
    let bina = find(bills, "Bina");
    assert_eq!(
        (bina.ours, bina.theirs, &bina.status),
        (Some(debit(2_000)), Some(debit(2_000)), &LineStatus::Match)
    );
    let asha = find(bills, "Asha");
    assert_eq!((asha.ours, asha.theirs), (None, Some(debit(10_500))));
    let LineStatus::NotCompared { reason } = &asha.status else {
        panic!("{asha:?}");
    };
    assert!(
        reason.contains("'Asha'") && reason.contains("opening balance"),
        "{reason}"
    );
    // Not a difference, but never all in order either.
    assert_eq!(year.differences(), 0, "{check}");
    assert_eq!(year.left_out(), 1, "{check}");
    assert!(!check.is_green(), "{check}");
    let screen = check.to_string();
    for text in [
        "01-04-2026 to 31-03-2027: 0 difference(s) in what was compared; not complete, 1 not compared",
        "Bill-wise outstanding against party balances: not complete: 1 of 2 not compared",
        "Asha: ours -, theirs Dr 10,500.00: not compared: ledger 'Asha' has an opening balance",
    ] {
        assert!(screen.contains(text), "{text}\n{screen}");
    }
    assert!(printed.contains("not complete"), "{printed}");
    assert!(printed.contains("1 of 2"), "{printed}");
    assert!(printed.contains("Bina"), "{printed}");
}

#[test]
fn a_difference_on_another_party_is_found_beside_the_refused_one() {
    // derived: the other program says Bina Dr 1500 (and so Current Assets Dr 12000); her bill is
    // Dr 2000, 500 more. Before, Asha's opening balance hid this from the bill-wise section.
    let (check, _) = checked(&with_opening_on_asha("-1500.00", "-12000.00"));
    let year = &check.periods[0];
    assert_eq!(
        find(year.bill_wise.as_ref().unwrap(), "Bina").status,
        LineStatus::Differs {
            debit_difference: Paise::new(50_000),
            credit_difference: Paise::ZERO,
        }
    );
    // derived: Bina differs as a balance sheet ledger, as a party and by her bills, and Current
    // Assets in the trial balance: 4. Asha is not one of them.
    assert_eq!(year.differences(), 4, "{check}");
}

#[test]
fn an_opening_balance_on_an_expense_ledger_leaves_out_that_ledger_only() {
    // derived: Rent opens Dr 500 (Capital Cr 500) and closes Dr 3500. The net profit is not
    // worked out; without Rent both sides have only Sales, Cr 12000. Current Assets is not netted:
    // Asha Dr 10000 and Bina Dr 2000 are Dr 12000, beside Petty Cash Cr 3000.
    let other = Other {
        ledgers: vec![
            l("Asha", "Sundry Debtors", true, "0", "-10000.00"),
            l("Bina", "Sundry Debtors", true, "0", "-2000.00"),
            l("Sales", "Sales Accounts", false, "0", "12000.00"),
            l("Rent", "Indirect Expenses", false, "-500.00", "-3500.00"),
            l("Petty Cash", "Cash-in-Hand", false, "0", "3000.00"),
            l("Capital", "Capital Account", false, "500.00", "500.00"),
        ],
        trial_balance: vec![
            ("Capital Account", "", "500.00"),
            ("Current Assets", "-12000.00", "3000.00"),
            ("Sales Accounts", "", "12000.00"),
            ("Indirect Expenses", "-3500.00", ""),
        ],
    };
    let (check, printed) = checked(&other);
    let year = &check.periods[0];
    assert_eq!(year.net_profit, None);
    let rest = &year.rest_profit.as_ref().unwrap().lines;
    assert_eq!(rest.len(), 1, "{rest:?}");
    assert!(rest[0].label.contains("without Rent"), "{rest:?}");
    assert_eq!(
        (rest[0].ours, rest[0].theirs, &rest[0].status),
        (
            Some(credit(12_000)),
            Some(credit(12_000)),
            &LineStatus::Match
        )
    );
    let why = year
        .not_compared
        .iter()
        .find(|u| u.what.starts_with("Net profit"))
        .unwrap();
    assert!(why.reason.contains("Rent"), "{why:?}");
    assert_eq!((year.differences(), year.left_out()), (0, 1), "{check}");
    assert!(!check.is_green(), "{check}");
    assert!(check.to_string().contains("not complete"), "{check}");
    assert!(printed.contains("not complete"), "{printed}");
    assert!(printed.contains("without Rent"), "{printed}");
}

#[test]
fn a_file_check_that_leaves_ledgers_out_says_it_is_not_complete() {
    // derived: books with no vouchers and a file with one income ledger at nil and Cash at nil:
    // nothing differs, and Sales is left out, so one ledger is not compared. The command line
    // prints this same text.
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    let mut api = Api::create(&dir.path().join("company.ledgerly"), &company(), clock).unwrap();
    let none = Other {
        ledgers: vec![
            l("Sales", "Sales Accounts", false, "0", "0"),
            l("Petty Cash", "Cash-in-Hand", false, "0", "0"),
        ],
        trial_balance: Vec::new(),
    };
    let path = dir.path().join("Master.xml");
    let ledgers = none
        .ledgers
        .iter()
        .map(|l| {
            format!(
                "<TALLYMESSAGE><LEDGER NAME=\"{0}\"><NAME>{0}</NAME><PARENT>{1}</PARENT>\
                 <OPENINGBALANCE>0</OPENINGBALANCE></LEDGER></TALLYMESSAGE>",
                l.name, l.parent
            )
        })
        .collect::<Vec<String>>()
        .concat();
    std::fs::write(
        &path,
        format!(
            "<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY><IMPORTDATA>\
             <REQUESTDESC><REPORTNAME>All Masters</REPORTNAME></REQUESTDESC>\
             <REQUESTDATA>{ledgers}</REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"
        ),
    )
    .unwrap();
    let Outcome::Value(_) = api
        .import_tally_xml_file(
            ledgerly_api::XmlImport::Masters(ledgerly_api::MasterBehaviour::IgnoreDuplicates),
            &path,
        )
        .unwrap()
    else {
        panic!("the masters were refused");
    };
    let Outcome::Value(check) = api
        .check_masters_file(&path, date!(2027 - 03 - 31))
        .unwrap()
    else {
        panic!("the check was refused");
    };
    assert_eq!(check.not_compared, vec!["Sales".to_owned()]);
    assert!(!check.is_complete());
    let text = check.to_string();
    assert!(
        text.contains(
            "0 difference(s) in what was compared; not complete, 1 ledger(s) not compared"
        ),
        "{text}"
    );
}

#[test]
fn a_cancelled_file_check_stops_with_a_reason_and_no_result() {
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    let mut api = Api::create(&dir.path().join("company.ledgerly"), &company(), clock).unwrap();
    let path = dir.path().join("Master.xml");
    std::fs::write(&path, "<ENVELOPE></ENVELOPE>").unwrap();
    let cancel = CancelToken::new();
    cancel.cancel();
    let err = api
        .check_masters_file_with(&path, date!(2027 - 03 - 31), &cancel)
        .unwrap_err();
    assert!(err.to_string().contains("cancelled"), "{err}");
}

/// [`Other`] asked for 2026-27, and another for 2027-28.
struct TwoYears(Other, Other);

impl TallyTransport for TwoYears {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        match between(xml_request, "SVFROMDATE") {
            Some("20270401") => self.1.post(xml_request),
            _ => self.0.post(xml_request),
        }
    }
}

#[test]
fn a_ledger_with_a_debit_and_a_credit_is_named_and_the_other_rows_are_compared() {
    // derived: a ledger has one balance, so "Bina" Dr 2500 and Cr 500 is not read as Dr 2000, her
    // balance in the books, though the difference is just that. "Someone" is neither a group nor
    // a ledger of ours, so whether it may have both sides is not known. Current Assets, a group,
    // has both and is compared column by column.
    let mut other = with_opening_on_asha("-2000.00", "-12500.00");
    other.trial_balance.push(("Bina", "-2500.00", "500.00"));
    other.trial_balance.push(("Someone", "-20.00", "10.00"));
    let (check, printed) = checked(&other);
    let year = &check.periods[0];
    let both = |debit: i64, credit: i64| ReconAmount {
        debit: Paise::new(debit * 100),
        credit: Paise::new(credit * 100),
    };
    let bina = find(&year.trial_balance, "Bina");
    assert_eq!(
        (bina.ours, bina.theirs),
        (Some(debit(2_000)), Some(both(2_500, 500)))
    );
    let someone = find(&year.trial_balance, "Someone");
    assert_eq!((someone.ours, someone.theirs), (None, Some(both(20, 10))));
    for line in [bina, someone] {
        let LineStatus::NotCompared { reason } = &line.status else {
            panic!("{line:?}");
        };
        assert!(
            reason.contains(&line.label) && reason.contains("both a debit and a credit"),
            "{reason}"
        );
        assert!(printed.contains(&line.label), "{printed}");
    }
    let assets = find(&year.trial_balance, "Current Assets");
    assert_eq!(
        (assets.theirs, &assets.status),
        (Some(both(12_500, 3_000)), &LineStatus::Match)
    );
    assert_eq!(
        find(&year.trial_balance, "Sales Accounts").status,
        LineStatus::Match
    );
    // The two rows, and Asha's bills as in the test above.
    assert_eq!((year.differences(), year.left_out()), (0, 3), "{check}");
    assert!(!check.is_green(), "{check}");
}

#[test]
fn a_group_that_differs_on_one_side_only_shows_that_side() {
    // derived: Dr 12600 and Cr 3100 net to the same Dr 9500 as our Dr 12500 and Cr 3000, but each
    // column is 100 off.
    let mut other = with_opening_on_asha("-2000.00", "-12500.00");
    other.trial_balance[1] = ("Current Assets", "-12600.00", "3100.00");
    let (check, _) = checked(&other);
    assert_eq!(
        find(&check.periods[0].trial_balance, "Current Assets").status,
        LineStatus::Differs {
            debit_difference: Paise::new(-10_000),
            credit_difference: Paise::new(-10_000),
        }
    );
}

#[test]
fn without_stock_a_later_year_is_compared_whole_with_the_profit_brought_forward() {
    // The books have no Profit & Loss A/c ledger: the other program did not list it with its
    // masters.
    later_year(false);
}

#[test]
fn a_later_year_is_compared_whole_when_the_books_have_the_profit_and_loss_ledger() {
    later_year(true);
}

/// Checks a second year with nothing posted; `listed`: the other program lists Profit & Loss A/c
/// with its masters, so the pull brings it into the books.
fn later_year(listed: bool) {
    // derived: 2026-27 has Sales Cr 12000 and Rent Dr 3000, a profit of 9000. In 2027-28 nothing
    // is posted, so both start and end the year at nil and the Profit & Loss A/c stands at
    // Cr 9000, "carried forward as the opening balance of the ledger"
    // (help.tallysolutions.com, Ledgers and Groups in TallyPrime, read 2026-12-21). Current Assets
    // holds Asha Dr 10000 and Bina Dr 2000 beside Petty Cash Cr 3000.
    let ledgers = |sales, rent| {
        vec![
            l("Asha", "Sundry Debtors", true, "0", "-10000.00"),
            l("Bina", "Sundry Debtors", true, "0", "-2000.00"),
            l("Sales", "Sales Accounts", false, "0", sales),
            l("Rent", "Indirect Expenses", false, "0", rent),
            l("Petty Cash", "Cash-in-Hand", false, "0", "3000.00"),
        ]
    };
    let assets = ("Current Assets", "-12000.00", "3000.00");
    let mut first = Other {
        ledgers: ledgers("12000.00", "-3000.00"),
        trial_balance: vec![
            assets,
            ("Sales Accounts", "", "12000.00"),
            ("Indirect Expenses", "-3000.00", ""),
        ],
    };
    let mut second = Other {
        ledgers: ledgers("0", "0"),
        trial_balance: vec![assets, ("Profit &amp; Loss A/c", "", "9000.00")],
    };
    let brought = l("Profit &amp; Loss A/c", "", false, "0", "9000.00");
    second.ledgers.push(brought);
    if listed {
        let nil = l("Profit &amp; Loss A/c", "", false, "0", "0");
        first.ledgers.push(nil);
    }
    let other = TwoYears(first, second);

    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2027 - 05 - 10),
        time::Time::MIDNIGHT,
    ));
    let mut api = Api::create(&dir.path().join("company.ledgerly"), &company(), clock).unwrap();
    let Outcome::Value(_) = api
        .import_tally_with(&other, "Test Traders", &CancelToken::new())
        .unwrap()
    else {
        panic!("the import was refused");
    };
    let Outcome::Value(check) = api
        .check_tally_with(&other, "Test Traders", &CancelToken::new())
        .unwrap()
    else {
        panic!("the check was refused");
    };
    let year = &check.periods[1];
    let line = find(&year.unplaced, "Profit & Loss A/c");
    assert_eq!(
        (line.ours, line.theirs, &line.status),
        (Some(credit(9_000)), Some(credit(9_000)), &LineStatus::Match)
    );
    let line = find(&year.trial_balance, "Profit & Loss A/c");
    assert_eq!(line.status, LineStatus::Match);
    assert_eq!(
        find(&year.profit_loss, "Sales").ours,
        Some(ReconAmount::ZERO)
    );
    let profit = &year.net_profit.as_ref().unwrap().lines[0];
    assert_eq!(profit.ours, Some(ReconAmount::ZERO));
    assert_eq!((year.differences(), year.left_out()), (0, 0), "{check}");
}
