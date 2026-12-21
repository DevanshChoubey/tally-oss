//! Round s110: what an import says or refuses about customers' debit notes, repeated ledger
//! lines and units.
//!
//! Provenance: `derived`. Every export is fictional and hand-written, in the shape of the help's
//! sample vouchers (<https://help.tallysolutions.com/sample-xml/>, read 2026-12-21). The working is
//! in each test; amounts are the fixture's rupees times 100.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::Outcome;
use ledgerly_model::Voucher;
use ledgerly_store::Event;
use ledgerly_tally_bridge::import::{ImportedTally, import_export_file};
use time::macros::date;

fn ledger(name: &str, parent: &str, more: &str) -> String {
    format!(
        "<LEDGER NAME=\"{name}\"><GUID>l-{name}</GUID><ALTERID>1</ALTERID><NAME>{name}</NAME>\
         <PARENT>{parent}</PARENT><OPENINGBALANCE>0</OPENINGBALANCE>{more}</LEDGER>"
    )
}

fn voucher_type(name: &str) -> String {
    format!(
        "<VOUCHERTYPE NAME=\"{name}\"><GUID>vt-{name}</GUID><ALTERID>1</ALTERID>\
         <NAME>{name}</NAME></VOUCHERTYPE>"
    )
}

fn masters() -> String {
    [
        "<GROUP NAME=\"Export Sales\"><GUID>g-exp</GUID><ALTERID>1</ALTERID>\
         <NAME>Export Sales</NAME><PARENT>Sales Accounts</PARENT></GROUP>"
            .to_owned(),
        ledger("Buyer", "Sundry Debtors", ""),
        ledger("Supplier", "Sundry Creditors", ""),
        ledger("Sales", "Sales Accounts", ""),
        ledger("Sales Abroad", "Export Sales", ""),
        ledger("Purchase", "Purchase Accounts", ""),
        ledger("IGST", "Duties &amp; Taxes", ""),
        voucher_type("Debit Note"),
        voucher_type("Purchase"),
    ]
    .concat()
}

/// A line of `rupees`, a debit when negative (the sample's sign rule).
fn line(name: &str, rupees: i64) -> String {
    let deemed = if rupees < 0 { "Yes" } else { "No" };
    format!(
        "<LEDGERENTRIES.LIST><LEDGERNAME>{name}</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>{deemed}</ISDEEMEDPOSITIVE><AMOUNT>{rupees}.00</AMOUNT>\
         </LEDGERENTRIES.LIST>"
    )
}

fn voucher(kind: &str, number: &str, party: &str, body: &str) -> String {
    format!(
        "<VOUCHER VCHTYPE=\"{kind}\" ACTION=\"Create\"><GUID>v-{number}</GUID><ALTERID>1</ALTERID>\
         <DATE>20260510</DATE><VOUCHERTYPENAME>{kind}</VOUCHERTYPENAME>\
         <VOUCHERNUMBER>{number}</VOUCHERNUMBER><PARTYLEDGERNAME>{party}</PARTYLEDGERNAME>\
         <ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>\
         <ISINVOICE>Yes</ISINVOICE>{body}</VOUCHER>"
    )
}

fn import(masters: &str, vouchers: &str) -> ImportedTally {
    let xml = format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION></HEADER><BODY><DATA><TALLYMESSAGE>{masters}\
         </TALLYMESSAGE><TALLYMESSAGE>{vouchers}</TALLYMESSAGE></DATA></BODY></ENVELOPE>"
    );
    let period = ledgerly_core::Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    match import_export_file(xml.as_bytes(), "books.xml", period).unwrap() {
        Outcome::Value(imported) => imported,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn posted(imported: &ImportedTally) -> Vec<Voucher> {
    imported
        .events
        .iter()
        .filter_map(|e| {
            if let Event::VoucherPosted(v) = e {
                Some(v.clone())
            } else {
                None
            }
        })
        .collect()
}

/// The warnings that name voucher `number`.
fn said_of(imported: &ImportedTally, number: &str) -> Vec<String> {
    imported
        .warnings
        .iter()
        .filter(|w| w.place.contains(&format!("voucher {number} ")))
        .map(|w| w.message.clone())
        .collect()
}

// derived: Dr customer 1,180 = Cr sales 1,000 + Cr IGST 180 (18 per cent of 1,000). The help's
// post-sale price rise debits the buyer and names the sales ledger, so the note is the
// customer's; a sales ledger in a group of the user's own under Sales Accounts is one too.
#[test]
fn a_debit_note_that_debits_a_customer_and_credits_sales_is_a_customers_note() {
    for sales in ["Sales", "Sales Abroad"] {
        let body = [line("Buyer", -1180), line(sales, 1000), line("IGST", 180)].concat();
        let got = import(&masters(), &voucher("Debit Note", "D1", "Buyer", &body));
        assert!(posted(&got)[0].rare.customer_debit_note, "{sales}");
        assert_eq!(said_of(&got, "D1"), Vec::<String>::new());
    }
}

// derived: the same amounts with the supplier debited and the purchase ledger credited are a
// purchase return: no fact, and nothing to say.
#[test]
fn a_purchase_return_stays_one() {
    let body = [
        line("Supplier", -1180),
        line("Purchase", 1000),
        line("IGST", 180),
    ]
    .concat();
    let got = import(&masters(), &voucher("Debit Note", "D2", "Supplier", &body));
    assert!(!posted(&got)[0].rare.customer_debit_note);
    assert_eq!(said_of(&got, "D2"), Vec::<String>::new());
}

// derived: a customer debited against purchases, and a supplier debited against sales, are each
// half of a customer's note: not marked, and the warning names the voucher.
#[test]
fn a_debit_note_that_may_be_a_customers_is_named() {
    for (party, value) in [("Buyer", "Purchase"), ("Supplier", "Sales")] {
        let body = [line(party, -1180), line(value, 1000), line("IGST", 180)].concat();
        let got = import(&masters(), &voucher("Debit Note", "D3", party, &body));
        assert!(!posted(&got)[0].rare.customer_debit_note, "{party}");
        let said = said_of(&got, "D3");
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("GSTR-1 leaves out"), "{said:?}");
    }
}

fn stock_masters() -> String {
    let item = |name: &str| {
        format!(
            "<STOCKITEM NAME=\"{name}\"><GUID>si-{name}</GUID><ALTERID>1</ALTERID>\
             <NAME>{name}</NAME><PARENT/><BASEUNITS>nos</BASEUNITS>\
             </STOCKITEM>"
        )
    };
    let centre = |name: &str| {
        format!(
            "<COSTCENTRE NAME=\"{name}\"><GUID>cc-{name}</GUID><ALTERID>1</ALTERID>\
             <NAME>{name}</NAME><PARENT/><CATEGORY>Primary Cost Category</CATEGORY></COSTCENTRE>"
        )
    };
    [
        "<UNIT NAME=\"nos\"><GUID>u-nos</GUID><ALTERID>1</ALTERID><NAME>nos</NAME>\
         <ISSIMPLEUNIT>Yes</ISSIMPLEUNIT></UNIT>\
         <COSTCATEGORY NAME=\"Primary Cost Category\"><GUID>cat</GUID><ALTERID>1</ALTERID>\
         <NAME>Primary Cost Category</NAME></COSTCATEGORY>"
            .to_owned(),
        centre("North"),
        centre("South"),
        item("Pen"),
        item("Ink"),
        item("Pad"),
        masters(),
    ]
    .concat()
}

/// An item bought for `rupees`, one of it, its value on `ledger` and, when given, all of it on
/// cost centre `centre`.
fn bought(item: &str, rupees: i64, ledger: &str, centre: Option<&str>) -> String {
    let cost = centre.map_or_else(String::new, |c| {
        format!(
            "<CATEGORYALLOCATIONS.LIST><CATEGORY>Primary Cost Category</CATEGORY>\
             <COSTCENTREALLOCATIONS.LIST><NAME>{c}</NAME><AMOUNT>-{rupees}.00</AMOUNT>\
             </COSTCENTREALLOCATIONS.LIST></CATEGORYALLOCATIONS.LIST>"
        )
    });
    format!(
        "<ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>{item}</STOCKITEMNAME>\
         <ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><RATE>{rupees}.00/nos</RATE>\
         <AMOUNT>-{rupees}.00</AMOUNT><ACTUALQTY> 1 nos</ACTUALQTY><BILLEDQTY> 1 nos</BILLEDQTY>\
         <ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>{ledger}</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-{rupees}.00</AMOUNT>{cost}\
         </ACCOUNTINGALLOCATIONS.LIST></ALLINVENTORYENTRIES.LIST>"
    )
}

/// The ledger lines of `v` as signed paise, debits positive.
fn amounts(v: &Voucher) -> Vec<i64> {
    v.ledger_lines
        .iter()
        .map(|l| l.amount.to_signed().unwrap().get())
        .collect()
}

// derived: 1,000 + 500 + 250 = 1,750 on Purchase; IGST at 18 per cent 315; Cr supplier 2,065. The
// purchase ledger is posted once and each item keeps its own value.
#[test]
fn items_on_one_purchase_ledger_post_one_line() {
    let body = [
        line("Supplier", 2065),
        line("IGST", -315),
        bought("Pen", 1000, "Purchase", None),
        bought("Ink", 500, "Purchase", None),
        bought("Pad", 250, "Purchase", None),
    ]
    .concat();
    let got = import(
        &stock_masters(),
        &voucher("Purchase", "P1", "Supplier", &body),
    );
    let v = &posted(&got)[0];
    assert_eq!(amounts(v), vec![-206_500, 31_500, 175_000]);
    let items: Vec<i64> = v.inventory_lines.iter().map(|l| l.amount.get()).collect();
    assert_eq!(items, vec![100_000, 50_000, 25_000]);
}

// derived: North 1,000 + 250 = 1,250 and South 500 add up to the line of 1,750; each item keeps
// its own centre.
#[test]
fn cost_centres_are_added_up_on_the_line_and_kept_on_the_items() {
    let body = [
        line("Supplier", 1750),
        bought("Pen", 1000, "Purchase", Some("North")),
        bought("Ink", 500, "Purchase", Some("South")),
        bought("Pad", 250, "Purchase", Some("North")),
    ]
    .concat();
    let got = import(
        &stock_masters(),
        &voucher("Purchase", "P2", "Supplier", &body),
    );
    let v = &posted(&got)[0];
    assert_eq!(amounts(v), vec![-175_000, 175_000]);
    let parts: Vec<i64> = v.ledger_lines[1]
        .cost
        .iter()
        .map(|c| c.amount.get())
        .collect();
    assert_eq!(parts, vec![125_000, 50_000]);
    let own: Vec<i64> = v
        .inventory_lines
        .iter()
        .map(|l| l.refs.cost[0].amount.get())
        .collect();
    assert_eq!(own, vec![100_000, 50_000, 25_000]);
}

// derived: a line of 1,500 with only 1,000 allocated is not one the books take, so the item with
// no cost centre keeps its own line; another ledger is another line.
#[test]
fn lines_that_would_lose_something_stay_apart() {
    let body = [
        line("Supplier", 1750),
        bought("Pen", 1000, "Purchase", Some("North")),
        bought("Ink", 500, "Purchase", None),
        bought("Pad", 250, "Sales", None),
    ]
    .concat();
    let got = import(
        &stock_masters(),
        &voucher("Purchase", "P3", "Supplier", &body),
    );
    assert_eq!(
        amounts(&posted(&got)[0]),
        vec![-175_000, 100_000, 50_000, 25_000]
    );
}

/// The GST unit code a unit with `details` comes in with, and the warnings on it.
fn unit_of(details: &str) -> (Option<String>, Vec<String>) {
    let unit = format!(
        "<UNIT NAME=\"pcs\"><GUID>u-pcs</GUID><ALTERID>1</ALTERID><NAME>pcs</NAME>\
         <ISSIMPLEUNIT>Yes</ISSIMPLEUNIT>{details}</UNIT>"
    );
    let got = import(&unit, "");
    let code = got.events.iter().find_map(|e| {
        if let Event::MasterCreated(ledgerly_model::MasterSnapshot::Unit(u)) = e {
            Some(u.uqc.clone())
        } else {
            None
        }
    });
    let said = got
        .warnings
        .iter()
        .filter(|w| w.place == "unit 'pcs'")
        .map(|w| w.message.clone())
        .collect();
    (code.unwrap(), said)
}

fn code_from(day: &str, name: &str) -> String {
    format!(
        "<REPORTINGUQCDETAILS.LIST><APPLICABLEFROM>{day}</APPLICABLEFROM>\
         <REPORTINGUQCNAME>{name}</REPORTINGUQCNAME></REPORTINGUQCDETAILS.LIST>"
    )
}

// derived: the source's own code is taken and nothing is said; a unit called `pcs` with none is
// not given PCS from its name, and the import says a code is needed.
#[test]
fn a_units_gst_code_comes_from_the_source_or_is_asked_for() {
    assert_eq!(
        unit_of(&code_from("20260401", "PCS-PIECES")),
        (Some("PCS".to_owned()), Vec::new())
    );
    let (code, said) = unit_of("");
    assert_eq!(code, None);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("no GST unit code"), "{said:?}");
}

// derived: two dated codes that differ, and a value that is no code, set nothing; each is said,
// and so is that the unit has none.
#[test]
fn a_gst_code_that_is_not_one_code_is_not_chosen() {
    let changed = [code_from("20260401", "PCS"), code_from("20261001", "NOS")].concat();
    for details in [changed, code_from("20260401", "Pieces")] {
        let (code, said) = unit_of(&details);
        assert_eq!((code, said.len()), (None, 2), "{said:?}");
    }
}

// derived: a sale of 1,000 with IGST 180 (18 per cent) taken in Cash. The voucher's own party GSTIN
// names a registered buyer, so the import says that the return would show an unregistered one,
// naming the voucher and the GSTIN. Without the tag, with a customer as the party, or on a
// purchase there is nothing to say.
#[test]
fn a_cash_sale_that_names_a_registered_buyer_is_named() {
    let masters = [
        masters(),
        ledger("Cash", "Cash-in-Hand", ""),
        voucher_type("Sales"),
    ]
    .concat();
    let gstin = "<PARTYGSTIN TYPE=\"String\">27RSTUV3456W1Z1</PARTYGSTIN>";
    let said = |kind: &str, party: &str, tag: &str| {
        let sign = if kind == "Sales" { -1 } else { 1 };
        let other = if kind == "Sales" { "Sales" } else { "Purchase" };
        let body = [
            tag.to_owned(),
            line(party, 1180 * sign),
            line(other, -1000 * sign),
            line("IGST", -180 * sign),
        ]
        .concat();
        said_of(&import(&masters, &voucher(kind, "S1", party, &body)), "S1")
    };
    let named = said("Sales", "Cash", gstin);
    assert_eq!(named.len(), 1, "{named:?}");
    assert!(named[0].contains("27RSTUV3456W1Z1"), "{named:?}");
    assert!(named[0].contains("'Cash'"), "{named:?}");
    for (kind, party, tag) in [
        ("Sales", "Cash", ""),
        ("Sales", "Buyer", gstin),
        ("Purchase", "Cash", gstin),
    ] {
        assert_eq!(said(kind, party, tag), Vec::<String>::new(), "{kind}");
    }
}
