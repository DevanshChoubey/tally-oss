//! Round s111 review: a note and its invoice imported in two runs, in either order.
//!
//! provenance: derived. The note moves the goods and the invoice of its tracking number none
//! (<https://help.tallysolutions.com/delivery-note/>, read 2026-11-29), whichever file they come in. The
//! files are fictional, in the form of `s111_tracking_import`.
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
use ledgerly_model::{Address, Books, Company, EntityKind, Features, NegativeStockPolicy};
use ledgerly_stock::positions::positions;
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

fn notes(s: &FileImportSummary) -> String {
    let all: Vec<String> = s.warnings.iter().map(ToString::to_string).collect();
    all.join("; ")
}

fn run(dir: &Path, api: &mut Api, v: &str) -> FileImportSummary {
    let s = import(dir, api, XmlImport::default_transactions(), v);
    assert_eq!(s.errors, 0, "{:?}", s.exceptions);
    s
}

// derived: 100 at the start; 10 received on RN1 and billed under it: 110, whichever run is first. The
// invoice alone moves nothing and is named; a run that brings only the note names no invoice.
#[test]
fn a_note_and_its_invoice_from_two_files_move_the_goods_once() {
    let note = voucher("Receipt Note", "RN1", 1, &[(10, "RN1")]);
    let bill = voucher("Purchase", "P1", 2, &[(10, "RN1")]);

    let (dir, mut api) = setup();
    let _ = run(dir.path(), &mut api, &note);
    let s = run(dir.path(), &mut api, &bill);
    assert!(!notes(&s).contains("tracking number"), "{}", notes(&s));
    assert_eq!(closing(&ok(api.books())), Decimal::from(110));

    let (dir, mut api) = setup();
    let s = run(dir.path(), &mut api, &bill);
    assert!(notes(&s).contains("tracking number RN1"), "{}", notes(&s));
    assert_eq!(closing(&ok(api.books())), Decimal::from(100));
    let _ = run(dir.path(), &mut api, &note);
    assert_eq!(closing(&ok(api.books())), Decimal::from(110));
}
