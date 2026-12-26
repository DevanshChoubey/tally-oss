//! Round s111: item lines whose billed quantity is not the actual one, through the pull.
//!
//! Provenance: derived, with the working in each test. The export is fictional and hand-written in the
//! import form of <https://help.tallysolutions.com/sample-xml/> (read 2026-12-25): `RATE` is the "rate
//! for billed quantity", `ACTUALQTY` the quantity that "would affect all inventory reports".
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{CompanyId, Decimal, Outcome, Paise, Period, StateCode};
use ledgerly_model::{
    Address, Books, Company, EntityKind, Features, InventoryLine, Masters, NegativeStockPolicy,
};
use ledgerly_tally_bridge::import::{ImportedTally, import_export_file};
use ledgerly_tally_bridge::repull::books_after;
use time::macros::date;

fn master(tag: &str, name: &str, more: &str) -> String {
    format!(
        "<{tag} NAME=\"{name}\"><GUID>{tag}-{name}</GUID><ALTERID>1</ALTERID><NAME>{name}</NAME>\
         {more}</{tag}>"
    )
}

/// A sale of Pens at 60.00: the quantities and the amount as written, and what is put in the line's one
/// godown allocation.
fn sale(
    number: &str,
    (actual, billed): (&str, &str),
    rate: &str,
    amount: &str,
    more: &str,
) -> String {
    format!(
        "<VOUCHER VCHTYPE=\"Sales\"><GUID>v-{number}</GUID><ALTERID>1</ALTERID>\
         <DATE>20260502</DATE><VOUCHERTYPENAME>Sales</VOUCHERTYPENAME>\
         <VOUCHERNUMBER>{number}</VOUCHERNUMBER><ISCANCELLED>No</ISCANCELLED>\
         <ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED><ISINVOICE>Yes</ISINVOICE>\
         <PARTYLEDGERNAME>Buyer</PARTYLEDGERNAME>\
         <LEDGERENTRIES.LIST><LEDGERNAME>Buyer</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE>\
         <AMOUNT>-{amount}</AMOUNT></LEDGERENTRIES.LIST>\
         <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Pen</STOCKITEMNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>{rate}<AMOUNT>{amount}</AMOUNT>\
         <ACTUALQTY> {actual}</ACTUALQTY><BILLEDQTY> {billed}</BILLEDQTY>\
         <BATCHALLOCATIONS.LIST><GODOWNNAME>Main Location</GODOWNNAME>\
         <BATCHNAME>Primary Batch</BATCHNAME>{more}<AMOUNT>{amount}</AMOUNT>\
         <ACTUALQTY> {actual}</ACTUALQTY><BILLEDQTY> {billed}</BILLEDQTY></BATCHALLOCATIONS.LIST>\
         <ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>Sales</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>{amount}</AMOUNT>\
         </ACCOUNTINGALLOCATIONS.LIST></ALLINVENTORYENTRIES.LIST></VOUCHER>"
    )
}

const RATE: &str = "<RATE>60.00/Nos</RATE>";

fn pulled(vouchers: &[String]) -> (ImportedTally, Books) {
    let ledger = |name: &str, parent: &str| {
        let more = format!("<PARENT>{parent}</PARENT><OPENINGBALANCE>0</OPENINGBALANCE>");
        master("LEDGER", name, &more)
    };
    let masters = [
        master(
            "UNIT",
            "Nos",
            "<ISSIMPLEUNIT>Yes</ISSIMPLEUNIT><DECIMALPLACES>0</DECIMALPLACES>",
        ),
        master("STOCKITEM", "Pen", "<BASEUNITS>Nos</BASEUNITS>"),
        ledger("Buyer", "Sundry Debtors"),
        ledger("Sales", "Sales Accounts"),
        master("VOUCHERTYPE", "Sales", ""),
    ];
    let xml = format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION></HEADER><BODY><DATA><TALLYMESSAGE>{}{}\
         </TALLYMESSAGE></DATA></BODY></ENVELOPE>",
        masters.concat(),
        vouchers.concat()
    );
    let empty = Books {
        company: Company {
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
            features: Features {
                inventory: true,
                ..Features::default()
            },
            negative_stock: NegativeStockPolicy::Allow,
            ineligible_itc_default: None,
            keyboard_preset: None,
        },
        masters: Masters {
            groups: ledgerly_model::seed_groups::reserved_groups()
                .into_iter()
                .map(|g| (g.id, g))
                .collect(),
            voucher_types: ledgerly_model::seed_voucher_types::default_voucher_types()
                .into_iter()
                .map(|t| (t.id, t))
                .collect(),
            godowns: ledgerly_model::seed_godowns::default_godowns()
                .into_iter()
                .map(|g| (g.id, g))
                .collect(),
            ..Masters::default()
        },
        vouchers: ledgerly_model::shared_rows::SharedMap::new(),
        postings: Vec::new().into(),
        stock_moves: Vec::new().into(),
    };
    let year = Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    match import_export_file(xml.as_bytes(), "books.xml", year).unwrap() {
        Outcome::Value(got) => {
            let books = books_after(&empty, &got.events);
            (got, books)
        }
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn line<'b>(books: &'b Books, number: &str) -> &'b InventoryLine {
    let of = |v: &&ledgerly_model::Voucher| v.number.as_deref() == Some(number);
    &books.vouchers.values().find(of).unwrap().inventory_lines[0]
}

fn why(got: &ImportedTally, number: &str) -> String {
    let left = got
        .left_out
        .iter()
        .find(|l| l.number.as_deref() == Some(number));
    left.unwrap().reason.clone()
}

/// The Pens the vouchers move, out negative.
fn moved(books: &Books) -> Decimal {
    ledgerly_store::stock_load::moves_from_vouchers(&books.masters, &books.vouchers)
        .unwrap()
        .iter()
        .map(|m| m.qty_in.0 - m.qty_out.0)
        .sum()
}

// derived: S1 sends 10 and bills 8 at 60.00 = 480.00; S2 sends 2 and bills none, with no rate written;
// S3 bills the 3 it sends, so it has one quantity. 10 + 2 + 3 = 15 go out.
#[test]
fn both_quantities_come_in_and_the_actual_one_moves() {
    let (got, books) = pulled(&[
        sale("S1", ("10 Nos", "8 Nos"), RATE, "480.00", ""),
        sale("S2", ("2 Nos", "0 Nos"), "", "0.00", ""),
        sale("S3", ("3 Nos", "3 Nos"), RATE, "180.00", ""),
    ]);
    assert!(got.left_out.is_empty(), "{:?}", got.left_out);
    let s1 = line(&books, "S1");
    assert_eq!(s1.qty.0, Decimal::from(10));
    assert_eq!(s1.godowns[0].qty.0, Decimal::from(10));
    assert_eq!(s1.refs.billed.unwrap().0, Decimal::from(8));
    assert_eq!(s1.amount, Paise::new(48_000));
    let s2 = line(&books, "S2");
    assert_eq!(s2.billed_qty().0, Decimal::ZERO);
    assert_eq!(s2.amount, Paise::ZERO);
    assert_eq!(line(&books, "S3").refs.billed, None);
    assert_eq!(moved(&books), Decimal::from(-15));
}

// derived: no page read says which quantity a tracking number or an order counts, and a line that bills
// nothing has no amount: each voucher is left out by name, and the sale of 3 comes in.
#[test]
fn what_cannot_be_held_is_left_out_by_name() {
    let (got, books) = pulled(&[
        sale(
            "S1",
            ("10 Nos", "8 Nos"),
            RATE,
            "480.00",
            "<TRACKINGNUMBER>DN1</TRACKINGNUMBER>",
        ),
        sale(
            "S2",
            ("10 Nos", "8 Nos"),
            RATE,
            "480.00",
            "<ORDERNO>SO1</ORDERNO>",
        ),
        sale("S3", ("10 Nos", "0 Nos"), RATE, "480.00", ""),
        sale("S4", ("3 Nos", "3 Nos"), RATE, "180.00", ""),
    ]);
    assert_eq!(books.vouchers.len(), 1);
    assert_eq!(moved(&books), Decimal::from(-3));
    assert!(why(&got, "S1").contains("billed quantity 8 and actual quantity 10"));
    assert!(why(&got, "S1").contains("tracking number"));
    assert!(why(&got, "S2").contains("against order SO1"));
    assert!(why(&got, "S3").contains("amount must be zero"));
}
