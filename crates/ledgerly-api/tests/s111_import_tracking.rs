//! Round s111: goods delivered or received with a note and billed against its tracking number
//! move once, whichever way an export file comes in.
//!
//! Provenance: `derived`. The files are fictional, in the shape of the help's sample vouchers
//! (<https://help.tallysolutions.com/sample-xml/>, read 2026-12-25). An invoice with the tracking
//! number of a note is linked to it, and the stock is "updated when the Delivery Note is recorded"
//! (<https://help.tallysolutions.com/delivery-note/>, read 2026-11-29). The tag `TRACKINGNUMBER`
//! and its value Not Applicable are pending observation. 10 Widgets open at 100 each, on 1 April
//! 2026; the working is in each test.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Write as _;

use ledgerly_api::{Api, MasterBehaviour, VoucherBehaviour, XmlImport};
use ledgerly_core::{Clock, CompanyId, Decimal, Outcome, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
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

fn new_api(dir: &tempfile::TempDir) -> Api {
    api_on(dir, date!(2026 - 11 - 21))
}

fn api_on(dir: &tempfile::TempDir, today: time::Date) -> Api {
    let clock = Clock::Fixed(OffsetDateTime::new_utc(today, time::Time::MIDNIGHT));
    Api::create(&dir.path().join("company.ledgerly"), &company(), clock).unwrap()
}

fn masters() -> String {
    let ledger = |name: &str, parent: &str| {
        format!(
            "<LEDGER NAME=\"{name}\"><GUID>l-{name}</GUID><ALTERID>1</ALTERID><NAME>{name}</NAME>\
             <PARENT>{parent}</PARENT><OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>"
        )
    };
    let types = [
        "Delivery Note",
        "Receipt Note",
        "Rejection Out",
        "Sales",
        "Purchase",
        "Debit Note",
    ];
    let types = types.map(|name| {
        format!(
            "<VOUCHERTYPE NAME=\"{name}\"><GUID>vt-{name}</GUID><ALTERID>1</ALTERID>\
             <NAME>{name}</NAME></VOUCHERTYPE>"
        )
    });
    [
        "<UNIT NAME=\"nos\"><GUID>u-nos</GUID><ALTERID>1</ALTERID><NAME>nos</NAME>\
         <ISSIMPLEUNIT>Yes</ISSIMPLEUNIT><DECIMALPLACES>0</DECIMALPLACES></UNIT>\
         <STOCKITEM NAME=\"Widget\"><GUID>si-w</GUID><ALTERID>1</ALTERID><NAME>Widget</NAME>\
         <PARENT/><BASEUNITS>nos</BASEUNITS><OPENINGBALANCE> 10 nos</OPENINGBALANCE>\
         <OPENINGVALUE>-1000.00</OPENINGVALUE><OPENINGRATE>100.00/nos</OPENINGRATE></STOCKITEM>"
            .to_owned(),
        ledger("Buyer", "Sundry Debtors"),
        ledger("Trader", "Sundry Debtors"),
        ledger("Supplier", "Sundry Creditors"),
        ledger("Sales A/c", "Sales Accounts"),
        ledger("Purchase A/c", "Purchase Accounts"),
        types.concat(),
    ]
    .concat()
}

/// The element of tracking number `number`; `-` is none at all.
fn tag(number: &str) -> String {
    if number == "-" {
        String::new()
    } else {
        format!("<TRACKINGNUMBER>{number}</TRACKINGNUMBER>")
    }
}

/// One allocation of `qty` Widgets at 100 with its tracking number.
fn part(sign: &str, qty: u32, number: &str) -> String {
    format!(
        "<BATCHALLOCATIONS.LIST><GODOWNNAME>Main Location</GODOWNNAME>\
         <BATCHNAME>Primary Batch</BATCHNAME><AMOUNT>{sign}{0}.00</AMOUNT>\
         <ACTUALQTY> {qty} nos</ACTUALQTY><BILLEDQTY> {qty} nos</BILLEDQTY>{1}\
         </BATCHALLOCATIONS.LIST>",
        qty * 100,
        tag(number)
    )
}

/// A voucher of `kind` of 10 May 2026 with Widgets at 100, one allocation for each of `goods`. An
/// invoice posts them to its party and to the sales or purchase ledger; a note posts nothing.
fn voucher(kind: &str, number: &str, goods: &[(u32, &str)]) -> String {
    let coming_in = matches!(kind, "Receipt Note" | "Purchase");
    let (sign, flag, other_sign, other_flag) = if coming_in {
        ("-", "Yes", "", "No")
    } else {
        ("", "No", "-", "Yes")
    };
    let (party, account) = if matches!(kind, "Delivery Note" | "Sales") {
        ("Buyer", "Sales A/c")
    } else {
        ("Supplier", "Purchase A/c")
    };
    let qty: u32 = goods.iter().map(|(q, _)| q).sum();
    let value = qty * 100;
    let allocations: String = goods.iter().map(|(q, n)| part(sign, *q, n)).collect();
    let invoice = matches!(kind, "Sales" | "Purchase" | "Debit Note");
    let (entry, posted) = if invoice {
        (
            format!(
                "<LEDGERENTRIES.LIST><LEDGERNAME>{party}</LEDGERNAME>\
                 <ISDEEMEDPOSITIVE>{other_flag}</ISDEEMEDPOSITIVE>\
                 <AMOUNT>{other_sign}{value}.00</AMOUNT></LEDGERENTRIES.LIST>"
            ),
            format!(
                "<ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>{account}</LEDGERNAME>\
                 <ISDEEMEDPOSITIVE>{flag}</ISDEEMEDPOSITIVE><AMOUNT>{sign}{value}.00</AMOUNT>\
                 </ACCOUNTINGALLOCATIONS.LIST>"
            ),
        )
    } else {
        (String::new(), String::new())
    };
    let is_invoice = if invoice { "Yes" } else { "No" };
    format!(
        "<VOUCHER VCHTYPE=\"{kind}\"><GUID>v-{number}</GUID><ALTERID>1</ALTERID>\
         <DATE>20260510</DATE><VOUCHERTYPENAME>{kind}</VOUCHERTYPENAME>\
         <VOUCHERNUMBER>{number}</VOUCHERNUMBER><PARTYLEDGERNAME>{party}</PARTYLEDGERNAME>\
         <ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>\
         <ISINVOICE>{is_invoice}</ISINVOICE>{entry}\
         <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Widget</STOCKITEMNAME>\
         <ISDEEMEDPOSITIVE>{flag}</ISDEEMEDPOSITIVE><RATE>100.00/nos</RATE>\
         <AMOUNT>{sign}{value}.00</AMOUNT><ACTUALQTY> {qty} nos</ACTUALQTY>\
         <BILLEDQTY> {qty} nos</BILLEDQTY>{allocations}{posted}</ALLINVENTORYENTRIES.LIST>\
         </VOUCHER>"
    )
}

fn write(dir: &tempfile::TempDir, vouchers: &[String]) -> std::path::PathBuf {
    let path = dir.path().join("books.xml");
    let xml = format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION></HEADER><BODY><DATA><TALLYMESSAGE>{}\
         </TALLYMESSAGE><TALLYMESSAGE>{}</TALLYMESSAGE></DATA></BODY></ENVELOPE>",
        masters(),
        vouchers.concat()
    );
    std::fs::write(&path, xml).unwrap();
    path
}

/// Brings the file in whole, through the mapping the live pull uses; what it said, or why not.
fn whole(api: &mut Api, path: &std::path::Path) -> Result<(usize, String), String> {
    let prepared = match api.prepare_tally_export_file(path).unwrap() {
        Outcome::Value(p) => p,
        Outcome::Unsupported(u) => return Err(format!("{}: {}", u.what, u.reason)),
    };
    match api.commit_prepared_import(prepared).unwrap() {
        Outcome::Value(s) => Ok((s.events, s.warnings.join("\n"))),
        Outcome::Unsupported(u) => Err(format!("{}: {}", u.what, u.reason)),
    }
}

/// Brings the file in voucher by voucher (Import, Masters then Transactions); what it said.
fn one_by_one(api: &mut Api, path: &std::path::Path) -> String {
    let steps = [
        XmlImport::Masters(MasterBehaviour::IgnoreDuplicates),
        XmlImport::Transactions(VoucherBehaviour::default()),
    ];
    let mut said = String::new();
    for step in steps {
        match api.import_tally_xml_file(step, path).unwrap() {
            Outcome::Value(s) => {
                let refused = s.exceptions.iter().map(|e| (&e.object, &e.reason));
                for (object, note) in refused.chain(s.warnings.iter().map(|w| (&w.object, &w.note)))
                {
                    writeln!(said, "{object}: {note}").unwrap();
                }
            }
            Outcome::Unsupported(u) => panic!("{u:?}"),
        }
    }
    said
}

/// The Widgets held at the end of the year.
fn held(api: &Api) -> Decimal {
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books");
    };
    ledgerly_stock::positions::positions(&books, date!(2027 - 03 - 31))
        .unwrap()
        .iter()
        .map(|p| p.qty.0)
        .sum()
}

/// What is held after each way of bringing `vouchers` in.
fn closing(vouchers: &[String]) -> [Decimal; 2] {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_api(&dir);
    whole(&mut api, &write(&dir, vouchers)).unwrap();
    let dir_two = tempfile::tempdir().unwrap();
    let mut other = new_api(&dir_two);
    one_by_one(&mut other, &write(&dir_two, vouchers));
    [held(&api), held(&other)]
}

fn both(n: i64) -> [Decimal; 2] {
    [Decimal::from(n), Decimal::from(n)]
}

#[test]
fn a_delivery_note_and_its_invoice_take_the_goods_out_once() {
    // derived: 10 - 3 delivered = 7; the invoice bills those same 3.
    let got = closing(&[
        voucher("Delivery Note", "DN/1", &[(3, "DN/1")]),
        voucher("Sales", "S/1", &[(3, "DN/1")]),
    ]);
    assert_eq!(got, both(7));
}

#[test]
fn a_receipt_note_and_its_purchase_bring_the_goods_in_once() {
    // derived: 10 + 4 received = 14; the bill is for those same 4. 1 of them sent back is 13.
    let note = voucher("Receipt Note", "RN/1", &[(4, "RN/1")]);
    let bill = voucher("Purchase", "P/1", &[(4, "RN/1")]);
    assert_eq!(closing(&[note.clone(), bill.clone()]), both(14));
    let back = voucher("Rejection Out", "RO/1", &[(1, "RN/1")]);
    assert_eq!(closing(&[note, bill, back]), both(13));
}

#[test]
fn an_invoice_that_is_not_tracked_moves_its_goods() {
    // derived: 10 - 3 = 7 for the sale alone. With a delivery note that is not tracked either,
    // the two are apart: 10 - 3 - 3 = 4.
    let untracked = "&#4; Not Applicable";
    let sale = voucher("Sales", "S/1", &[(3, untracked)]);
    assert_eq!(closing(std::slice::from_ref(&sale)), both(7));
    assert_eq!(closing(&[voucher("Sales", "S/1", &[(3, "-")])]), both(7));
    let note = voucher("Delivery Note", "DN/1", &[(3, untracked)]);
    assert_eq!(closing(&[note, sale]), both(4));
}

/// The vouchers the whole import leaves out, each with why. (One that cannot be taken stops nothing
/// else: the coordinator's rule of round s111. It refused the whole file before.)
fn left_out(api: &mut Api, path: &std::path::Path) -> String {
    let Outcome::Value(prepared) = api.prepare_tally_export_file(path).unwrap() else {
        panic!("refused whole");
    };
    let Outcome::Value(s) = api.commit_prepared_import(prepared).unwrap() else {
        panic!("refused whole");
    };
    assert!(!s.left_out.is_empty(), "{s}");
    let named: Vec<String> = s.left_out.iter().map(ToString::to_string).collect();
    named.join("\n")
}

/// What each way of bringing `vouchers` in says when it does not take all of them.
fn refusals(vouchers: &[String]) -> [String; 2] {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, vouchers);
    let first = left_out(&mut new_api(&dir), &path);
    let dir_two = tempfile::tempdir().unwrap();
    [first, one_by_one(&mut new_api(&dir_two), &path)]
}

#[test]
fn a_line_with_two_tracking_numbers_or_only_some_tracked_is_a_line_for_each() {
    // derived: the part under a note's number moves nothing and the part without one its own goods.
    // 2 and 1 under two numbers: 10 less the 2 and the 1 the notes deliver = 7. 2 under DN/1 and 1
    // with none: 10 - 2 - 1 = 7, the 1 moved by the invoice; without the note 10 - 1 = 9. (Refused
    // on the branch this test came from; one rule since the branches were merged.)
    let sale = |second| voucher("Sales", "S/1", &[(2, "DN/1"), (1, second)]);
    let note = |n: &str, qty| voucher("Delivery Note", n, &[(qty, n)]);
    let two = [note("DN/1", 2), note("DN/2", 1), sale("DN/2")];
    assert_eq!(closing(&two), both(7));
    let untracked = "&#4; Not Applicable";
    assert_eq!(closing(&[note("DN/1", 2), sale(untracked)]), both(7));
    assert_eq!(closing(&[sale(untracked)]), both(9));
}

#[test]
fn a_tracked_debit_note_is_refused() {
    for said in refusals(&[
        voucher("Rejection Out", "RO/1", &[(1, "RO/1")]),
        voucher("Debit Note", "D/1", &[(1, "RO/1")]),
    ]) {
        assert!(
            said.contains("D/1") && said.contains("tracked with a Rejections Out"),
            "{said}"
        );
    }
}

#[test]
fn a_note_and_an_invoice_with_no_tracking_tag_at_all_are_not_counted_twice() {
    for said in refusals(&[
        voucher("Delivery Note", "DN/1", &[(3, "-")]),
        voucher("Sales", "S/1", &[(3, "-")]),
    ]) {
        assert!(said.contains("S/1") && said.contains("DN/1"), "{said}");
        assert!(said.contains("once or twice"), "{said}");
    }
}

#[test]
fn an_invoice_whose_note_is_not_there_is_named_and_moves_nothing() {
    // derived: the goods move with a note still to come, so 10 stay.
    let vouchers = [voucher("Sales", "S/1", &[(3, "DN/9")])];
    assert_eq!(closing(&vouchers), both(10));
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, &vouchers);
    let dir_two = tempfile::tempdir().unwrap();
    for said in [
        whole(&mut new_api(&dir), &path).unwrap().1,
        one_by_one(&mut new_api(&dir_two), &path),
    ] {
        assert!(said.contains("S/1") && said.contains("DN/9"), "{said}");
    }
}

#[test]
fn a_number_of_another_party_is_refused_as_when_it_is_typed() {
    // derived: receipt note RN/1 is the supplier's; a delivery note's invoice cannot name it.
    for said in refusals(&[
        voucher("Receipt Note", "RN/1", &[(4, "RN/1")]),
        voucher("Sales", "S/1", &[(3, "RN/1")]),
    ]) {
        assert!(
            said.contains("S/1") && said.contains("purchase side"),
            "{said}"
        );
    }
}

#[test]
fn bringing_the_export_in_again_settles_an_invoice_that_moved_its_goods_before() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_api(&dir);
    let note = voucher("Delivery Note", "DN/1", &[(3, "DN/1")]);
    let untracked = "&#4; Not Applicable";
    let before = [note.clone(), voucher("Sales", "S/1", &[(3, untracked)])];
    whole(&mut api, &write(&dir, &before)).unwrap();
    // derived: 10 - 3 - 3 = 4 while the invoice is not tied to the note, then 10 - 3 = 7.
    assert_eq!(held(&api), Decimal::from(4));
    let after = [note, voucher("Sales", "S/1", &[(3, "DN/1")])];
    whole(&mut api, &write(&dir, &after)).unwrap();
    assert_eq!(held(&api), Decimal::from(7));
    // The same export once more changes nothing.
    assert_eq!(whole(&mut api, &write(&dir, &after)).unwrap().0, 0);
}

#[test]
fn a_number_used_again_for_another_party_is_another_number() {
    // derived: 10 - 3 to Buyer in 2026-27 - 2 to Trader in 2027-28 = 5, each billed under its own
    // note's number. Within one year too: two series of delivery notes both have a number 1, and an
    // invoice finds its note by party, number and item, so the two are never mixed up. (The note of
    // the same year was refused until the import's rules were joined.)
    let of_trader = |v: String, day: &str| {
        v.replace("Buyer", "Trader")
            .replace("<GUID>v-", "<GUID>w-")
            .replace("20260510", day)
    };
    let books = |day: &str| {
        [
            voucher("Delivery Note", "DN/1", &[(3, "1")]),
            voucher("Sales", "S/1", &[(3, "1")]),
            of_trader(voucher("Delivery Note", "DN/1", &[(2, "1")]), day),
            of_trader(voucher("Sales", "S/1", &[(2, "1")]), day),
        ]
    };
    let today = date!(2027 - 11 - 21);
    for day in ["20270510", "20260511"] {
        let dir = tempfile::tempdir().unwrap();
        let mut api = api_on(&dir, today);
        let said = whole(&mut api, &write(&dir, &books(day))).unwrap().1;
        assert!(!said.contains("another party's"), "{said}");
        let Outcome::Value(held) = api.books().unwrap() else {
            panic!("no books");
        };
        assert_eq!(held.vouchers.len(), 4);
        let left: Decimal = ledgerly_stock::positions::positions(&held, date!(2028 - 03 - 31))
            .unwrap()
            .iter()
            .map(|p| p.qty.0)
            .sum();
        assert_eq!(left, Decimal::from(5));
    }
}
