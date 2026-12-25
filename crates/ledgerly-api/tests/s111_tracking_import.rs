//! Round s111: a delivery or receipt note and its invoice, imported with one tracking number, move
//! the goods once.
//!
//! Provenance: derived. The note moves the stock and the invoice of the same tracking number does not
//! (<https://help.tallysolutions.com/delivery-note/>, read 2026-11-29). The files are fictional and
//! hand-written in the import form of <https://help.tallysolutions.com/sample-xml/> (read
//! 2026-12-25), with `TRACKINGNUMBER` on the batch allocation.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;
use std::path::Path;

use ledgerly_api::{Api, ApiError, FileImportSummary, MasterBehaviour, XmlImport};
use ledgerly_core::{Clock, CompanyId, Decimal, Outcome, StateCode};
use ledgerly_model::{Address, Books, Company, EntityKind, Features, NegativeStockPolicy, Voucher};
use ledgerly_stock::positions::positions;
use ledgerly_store::Event;
use ledgerly_tally_bridge::import::import_export_file;
use time::OffsetDateTime;
use time::macros::date;

fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn setup() -> (tempfile::TempDir, Api) {
    let company = Company {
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
        features: Features {
            inventory: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Allow,
        keyboard_preset: None,
    };
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    let mut api = ok(Api::create_company(
        &dir.path().join("t.ledgerly"),
        &company,
        clock,
    ));
    let s = import(
        dir.path(),
        &mut api,
        XmlImport::Masters(MasterBehaviour::ModifyWithNewData),
        &masters(),
    );
    assert_eq!(s.errors, 0, "{:?}", s.exceptions);
    (dir, api)
}

fn envelope(body: &str) -> String {
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION></HEADER><BODY><DATA><TALLYMESSAGE>{body}\
         </TALLYMESSAGE></DATA></BODY></ENVELOPE>"
    )
}

fn import(dir: &Path, api: &mut Api, what: XmlImport, body: &str) -> FileImportSummary {
    let path = dir.join("import.xml");
    std::fs::write(&path, envelope(body)).unwrap();
    ok(api.import_tally_xml_file(what, &path))
}

fn master(tag: &str, name: &str, more: &str) -> String {
    format!(
        "<{tag} NAME=\"{name}\"><GUID>{tag}-{name}</GUID><ALTERID>1</ALTERID><NAME>{name}</NAME>\
         {more}</{tag}>"
    )
}

/// 100 Pens at 50.00 when the books begin, two buyers, a supplier and the ledgers.
fn masters() -> String {
    let ledger = |name: &str, parent: &str| {
        let more = format!(
            "<PARENT>{parent}</PARENT><OPENINGBALANCE>0</OPENINGBALANCE>\
             <ISBILLWISEON>No</ISBILLWISEON>"
        );
        master("LEDGER", name, &more)
    };
    [
        master(
            "UNIT",
            "Nos",
            "<ISSIMPLEUNIT>Yes</ISSIMPLEUNIT><DECIMALPLACES>0</DECIMALPLACES>",
        ),
        master(
            "STOCKITEM",
            "Pen",
            "<BASEUNITS>Nos</BASEUNITS><OPENINGBALANCE> 100 Nos</OPENINGBALANCE>\
             <OPENINGRATE>50.00/Nos</OPENINGRATE>",
        ),
        ledger("Buyer", "Sundry Debtors"),
        ledger("Supplier", "Sundry Creditors"),
        ledger("Sales", "Sales Accounts"),
        ledger("Purchase", "Purchase Accounts"),
    ]
    .concat()
}

/// One batch allocation of `qty` Pens at 60.00 under `tracking`; `sign` is `-` for goods in.
fn place(sign: &str, qty: u32, tracking: &str) -> String {
    let amount = qty * 60;
    format!(
        "<BATCHALLOCATIONS.LIST><GODOWNNAME>Main Location</GODOWNNAME>\
         <BATCHNAME>Primary Batch</BATCHNAME><TRACKINGNUMBER>{tracking}</TRACKINGNUMBER>\
         <AMOUNT>{sign}{amount}.00</AMOUNT><ACTUALQTY> {qty} Nos</ACTUALQTY>\
         <BILLEDQTY> {qty} Nos</BILLEDQTY></BATCHALLOCATIONS.LIST>"
    )
}

/// A voucher of `kind` on `day` May 2026 for one line of Pens at 60.00, in the given
/// (quantity, tracking number) allocations. An invoice posts to its party and ledger.
fn voucher(kind: &str, number: &str, day: u32, places: &[(u32, &str)]) -> String {
    let inward = matches!(kind, "Purchase" | "Receipt Note" | "Credit Note");
    let sales = matches!(kind, "Sales" | "Delivery Note" | "Credit Note");
    let (party, ledger) = if sales {
        ("Buyer", "Sales")
    } else {
        ("Supplier", "Purchase")
    };
    let qty: u32 = places.iter().map(|p| p.0).sum();
    let amount = qty * 60;
    let (sign, other, flag, party_flag) = if inward {
        ("-", "", "Yes", "No")
    } else {
        ("", "-", "No", "Yes")
    };
    let posts = matches!(kind, "Sales" | "Purchase" | "Credit Note");
    let (theirs, ours) = if posts {
        (
            format!(
                "<LEDGERENTRIES.LIST><LEDGERNAME>{party}</LEDGERNAME>\
                 <ISDEEMEDPOSITIVE>{party_flag}</ISDEEMEDPOSITIVE>\
                 <AMOUNT>{other}{amount}.00</AMOUNT></LEDGERENTRIES.LIST>"
            ),
            format!(
                "<ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>{ledger}</LEDGERNAME>\
                 <ISDEEMEDPOSITIVE>{flag}</ISDEEMEDPOSITIVE><AMOUNT>{sign}{amount}.00</AMOUNT>\
                 </ACCOUNTINGALLOCATIONS.LIST>"
            ),
        )
    } else {
        (String::new(), String::new())
    };
    let allocations: String = places.iter().map(|(q, n)| place(sign, *q, n)).collect();
    format!(
        "<VOUCHER VCHTYPE=\"{kind}\"><GUID>v-{number}</GUID><ALTERID>1</ALTERID>\
         <DATE>202605{day:02}</DATE><VOUCHERTYPENAME>{kind}</VOUCHERTYPENAME>\
         <VOUCHERNUMBER>{number}</VOUCHERNUMBER><ISCANCELLED>No</ISCANCELLED>\
         <ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED><ISINVOICE>Yes</ISINVOICE>\
         <PARTYLEDGERNAME>{party}</PARTYLEDGERNAME>{theirs}\
         <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Pen</STOCKITEMNAME>\
         <ISDEEMEDPOSITIVE>{flag}</ISDEEMEDPOSITIVE><RATE>60.00/Nos</RATE>\
         <AMOUNT>{sign}{amount}.00</AMOUNT><ACTUALQTY> {qty} Nos</ACTUALQTY>\
         <BILLEDQTY> {qty} Nos</BILLEDQTY>{allocations}{ours}</ALLINVENTORYENTRIES.LIST></VOUCHER>"
    )
}

/// The Pens held at the end of the year.
fn closing(b: &Books) -> Decimal {
    let all = positions(b, date!(2027 - 03 - 31)).unwrap();
    all.iter().map(|p| p.qty.0).sum()
}

fn bring(vouchers: &[String]) -> (FileImportSummary, Books) {
    let (dir, mut api) = setup();
    let what = XmlImport::default_transactions();
    let s = import(dir.path(), &mut api, what, &vouchers.concat());
    let b = ok(api.books());
    (s, b)
}

fn notes(s: &FileImportSummary) -> String {
    let all: Vec<String> = s.warnings.iter().map(ToString::to_string).collect();
    all.join("; ")
}

// derived: 100 - 10 on the note = 90; the invoice of the same 10 moves nothing (80 before the
// fix). A receipt note of 10 and its bill bring in 10, not 20: 100 + 10 = 110.
#[test]
fn a_note_and_its_invoice_move_the_goods_once() {
    let (s, b) = bring(&[
        voucher("Delivery Note", "DN1", 1, &[(10, "DN1")]),
        voucher("Sales", "S1", 2, &[(10, "DN1")]),
    ]);
    assert_eq!(s.errors, 0, "{:?}", s.exceptions);
    assert_eq!(closing(&b), Decimal::from(90));
    assert!(!notes(&s).contains("tracking number"), "{}", notes(&s));

    let (s, b) = bring(&[
        voucher("Receipt Note", "RN1", 1, &[(10, "RN1")]),
        voucher("Purchase", "P1", 2, &[(10, "RN1")]),
    ]);
    assert_eq!(s.errors, 0, "{:?}", s.exceptions);
    assert_eq!(closing(&b), Decimal::from(110));
}

// derived: `Not Applicable` is no number, so the sale moves its own 10: 100 - 10 = 90.
#[test]
fn an_invoice_with_no_tracking_number_moves_its_goods() {
    let (s, b) = bring(&[voucher("Sales", "S1", 2, &[(10, "&#4; Not Applicable")])]);
    assert_eq!(s.errors, 0, "{:?}", s.exceptions);
    assert_eq!(closing(&b), Decimal::from(90));
    assert_eq!(
        b.vouchers.values().next().unwrap().inventory_lines[0]
            .refs
            .tracking,
        None
    );
}

// derived: one invoice line of 15 is 6 of DN1, 4 of DN2 and 5 with no note. The notes take out
// 6 + 4 and the invoice its own 5: 100 - 15 = 85. Its amounts are 360 + 240 + 300 = 900.
#[test]
fn a_line_against_several_notes_becomes_a_line_for_each() {
    let (s, b) = bring(&[
        voucher("Delivery Note", "DN1", 1, &[(6, "DN1")]),
        voucher("Delivery Note", "DN2", 1, &[(4, "DN2")]),
        voucher("Sales", "S1", 2, &[(6, "DN1"), (4, "DN2"), (5, "")]),
    ]);
    assert_eq!(s.errors, 0, "{:?}", s.exceptions);
    assert_eq!(closing(&b), Decimal::from(85));
    let sale = b
        .vouchers
        .values()
        .find(|v| v.inventory_lines.len() == 3)
        .unwrap();
    let lines: Vec<_> = sale
        .inventory_lines
        .iter()
        .map(|l| (l.refs.tracking.as_deref(), l.qty.0, l.amount.get()))
        .collect();
    assert_eq!(
        lines,
        [
            (Some("DN1"), Decimal::from(6), 36_000),
            (Some("DN2"), Decimal::from(4), 24_000),
            (None, Decimal::from(5), 30_000),
        ]
    );
}

// derived: the note is not in the file, so the invoice moves nothing (100 stay) and is named. A
// credit note takes no tracking number here: it is refused, and the sale beside it, with none,
// still comes in and moves 3: 100 - 3 = 97.
#[test]
fn what_cannot_be_matched_is_named_and_stops_nothing_else() {
    let (s, b) = bring(&[voucher("Sales", "S1", 2, &[(10, "DN9")])]);
    assert_eq!(s.errors, 0, "{:?}", s.exceptions);
    assert_eq!(closing(&b), Decimal::from(100));
    let said = notes(&s);
    assert!(
        said.contains("tracking number DN9, and no delivery note"),
        "{said}"
    );

    let (s, b) = bring(&[
        voucher("Credit Note", "C1", 3, &[(2, "RI1")]),
        voucher("Sales", "S2", 4, &[(3, "")]),
    ]);
    assert_eq!(s.errors, 1, "{:?}", s.exceptions);
    assert!(s.exceptions[0].reason.contains("second time"));
    assert_eq!(closing(&b), Decimal::from(97));
}

// derived: the live pull reads the same: the note's line moves stock and the invoice's does not; an
// invoice whose note is not in the export is named.
#[test]
fn a_pull_carries_the_tracking_number() {
    let types: String = ["Sales", "Delivery Note"]
        .map(|t| master("VOUCHERTYPE", t, ""))
        .concat();
    let vouchers = [
        voucher("Delivery Note", "DN1", 1, &[(10, "DN1")]),
        voucher("Sales", "S1", 2, &[(10, "DN1")]),
        voucher("Sales", "S2", 3, &[(1, "DN9")]),
    ]
    .concat();
    let xml = envelope(&[masters(), types, vouchers].concat());
    let year = ledgerly_core::Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    let got = match import_export_file(xml.as_bytes(), "books.xml", year).unwrap() {
        Outcome::Value(got) => got,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let posted: Vec<&Voucher> = got
        .events
        .iter()
        .filter_map(|e| {
            if let Event::VoucherPosted(v) = e {
                Some(v)
            } else {
                None
            }
        })
        .collect();
    let numbers: Vec<_> = posted
        .iter()
        .map(|v| v.inventory_lines[0].refs.tracking.as_deref())
        .collect();
    assert_eq!(numbers, [Some("DN1"), Some("DN1"), Some("DN9")]);
    let named: Vec<&str> = got
        .warnings
        .iter()
        .filter(|w| w.message.contains("moves no stock"))
        .map(|w| w.place.as_str())
        .collect();
    assert_eq!(named, ["Sales voucher S2 dated 2026-05-03"]);
}
