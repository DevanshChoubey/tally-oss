//! Round s111: the import of XML files, in the shapes of the vendor's own published samples.
//!
//! Provenance: `derived`. Every file is invented; the shapes are those of
//! <https://help.tallysolutions.com/sample-xml/>, of the demo samples linked from
//! <https://help.tallysolutions.com/getting-started-with-tally-integrations/> and of the native
//! samples on <https://help.tallysolutions.com/tally-prime-integration-using-json-1/> (all read
//! 2026-12-25). The figures are added by hand in each test.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, FileImportSummary, MasterBehaviour, XmlImport};
use ledgerly_core::{Clock, CompanyId, Outcome, StateCode};
use ledgerly_model::{
    Address, Books, Company, EntityKind, Features, NegativeStockPolicy, ValuationMethod,
};
use time::OffsetDateTime;
use time::macros::date;

struct Desk {
    dir: tempfile::TempDir,
    api: Api,
}

const MASTERS: &str = "<LEDGER NAME=\"Buyer\"><PARENT>Sundry Debtors</PARENT></LEDGER>\
    <LEDGER NAME=\"Sales\"><PARENT>Sales Accounts</PARENT></LEDGER>\
    <LEDGER NAME=\"Round Off\"><PARENT>Indirect Expenses</PARENT></LEDGER>";

fn desk() -> Desk {
    let dir = tempfile::tempdir().unwrap();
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
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    };
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 12 - 25),
        time::Time::MIDNIGHT,
    ));
    let Outcome::Value(api) =
        Api::create_company(&dir.path().join("company.ledgerly"), &company, clock).unwrap()
    else {
        panic!("the company is created")
    };
    let mut desk = Desk { dir, api };
    let summary = desk.masters(MASTERS);
    assert_eq!(summary.created, 3, "{summary}");
    desk
}

impl Desk {
    fn import(&mut self, what: XmlImport, body: &str) -> FileImportSummary {
        let path = self.dir.path().join("file.xml");
        let xml = format!(
            "<ENVELOPE><BODY><IMPORTDATA><REQUESTDATA><TALLYMESSAGE>{body}</TALLYMESSAGE>\
             </REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"
        );
        std::fs::write(&path, xml).unwrap();
        match self.api.import_tally_xml_file(what, &path).unwrap() {
            Outcome::Value(s) => s,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        }
    }

    fn masters(&mut self, body: &str) -> FileImportSummary {
        self.import(XmlImport::Masters(MasterBehaviour::IgnoreDuplicates), body)
    }

    fn vouchers(&mut self, body: &str) -> FileImportSummary {
        self.import(XmlImport::default_transactions(), body)
    }

    fn books(&self) -> Books {
        match self.api.books().unwrap() {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        }
    }

    /// What the vouchers post to `ledger`, in paise, a debit positive.
    fn posted(&self, ledger: &str) -> i64 {
        let books = self.books();
        books
            .vouchers
            .values()
            .flat_map(|v| v.ledger_lines.iter())
            .filter(|l| books.masters.ledgers[&l.ledger].name == ledger)
            .map(|l| l.amount.to_signed().unwrap().get())
            .sum()
    }
}

fn line(name: &str, flag: &str, amount: &str, more: &str) -> String {
    format!(
        "<LEDGERENTRIES.LIST><LEDGERNAME>{name}</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>{flag}</ISDEEMEDPOSITIVE>{more}<AMOUNT>{amount}</AMOUNT>\
         </LEDGERENTRIES.LIST>"
    )
}

const PARTY: &str = "<ISPARTYLEDGER>Yes</ISPARTYLEDGER>";

fn voucher(attributes: &str, number: &str, body: &str) -> String {
    format!(
        "<VOUCHER VCHTYPE=\"Sales\" {attributes}><DATE>20260610</DATE>\
         <VOUCHERTYPENAME>Sales</VOUCHERTYPENAME><VOUCHERNUMBER>{number}</VOUCHERNUMBER>\
         {body}</VOUCHER>"
    )
}

/// [`plain`] with its party named, which the import took as a sale before round s111.
fn named() -> String {
    plain() + "<PARTYLEDGERNAME>Buyer</PARTYLEDGERNAME>"
}

fn plain() -> String {
    line("Buyer", "Yes", "-100.00", PARTY) + &line("Sales", "No", "100.00", "")
}

#[test]
fn a_sale_that_marks_its_party_on_the_line_only_is_imported() {
    // The page's sales samples have no PARTYLEDGERNAME; the party's line says ISPARTYLEDGER Yes.
    let mut d = desk();
    let s = d.vouchers(&voucher("", "1", &plain()));
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    let books = d.books();
    let v = books.vouchers.values().next().unwrap();
    assert_eq!(books.masters.ledgers[&v.party.unwrap()].name, "Buyer");
}

#[test]
fn two_party_lines_name_no_party() {
    let mut d = desk();
    let body = line("Buyer", "Yes", "-100.00", PARTY) + &line("Sales", "No", "100.00", PARTY);
    let s = d.vouchers(&voucher("", "1", &body));
    assert_eq!((s.created, s.errors), (0, 1), "{s}");
}

#[test]
fn a_sale_rounded_down_is_imported_on_the_sides_its_signs_give() {
    // 100.40 sold, rounded down by 0.40: Buyer 100.00 Dr, Round Off 0.40 Dr, Sales 100.40 Cr.
    let mut d = desk();
    let body = line("Buyer", "Yes", "-100.00", PARTY)
        + &line("Sales", "No", "100.40", "")
        + &line("Round Off", "No", "-0.40", "");
    let s = d.vouchers(&voucher("ACTION=\"Create\"", "1", &body));
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    assert_eq!(
        (d.posted("Buyer"), d.posted("Round Off"), d.posted("Sales")),
        (10_000, 40, -10_040)
    );
}

#[test]
fn a_request_to_delete_cancel_or_alter_a_voucher_posts_nothing() {
    // The page: Action "Alter" changes a voucher, "Cancel" cancels one; the samples delete one with
    // ACTION "Delete". Posted as new, each would count 100.00 of sales that are not there.
    let mut d = desk();
    for action in ["Delete", "Cancel", "Alter"] {
        for name in ["ACTION", "Action"] {
            let s = d.vouchers(&voucher(&format!("{name}=\"{action}\""), "1", &named()));
            assert_eq!((s.created, s.errors), (0, 1), "{action}: {s}");
            assert!(s.exceptions[0].reason.contains(action), "{s}");
        }
    }
    let deleted = named() + "<ISDELETED>Yes</ISDELETED>";
    let s = d.vouchers(&voucher("ACTION=\"Create\"", "1", &deleted));
    assert_eq!((s.created, s.errors), (0, 1), "{s}");
    assert_eq!(d.posted("Sales"), 0);
}

#[test]
fn a_master_the_file_deletes_is_not_created() {
    let mut d = desk();
    let s = d.masters(
        "<LEDGER NAME=\"Gone\" ACTION=\"Delete\"><PARENT>Indirect Expenses</PARENT></LEDGER>\
         <LEDGER NAME=\"Gone Too\"><PARENT>Indirect Expenses</PARENT><ISDELETED>Yes</ISDELETED>\
         </LEDGER>",
    );
    assert_eq!((s.created, s.errors), (0, 2), "{s}");
}

#[test]
fn one_voucher_that_cannot_be_read_does_not_stop_the_others() {
    // The amount form is that of the demo company's ledgers in a foreign currency.
    let mut d = desk();
    let forex = line(
        "Buyer",
        "Yes",
        "-$ 10.00 @ Rs. 83.00/$  = -Rs. 830.00",
        PARTY,
    ) + &line("Sales", "No", "830.00", "");
    let file = voucher("", "1", &plain()) + &voucher("", "2", &forex) + &voucher("", "3", &plain());
    let s = d.vouchers(&file);
    assert_eq!((s.created, s.errors), (2, 1), "{s}");
    assert_eq!(s.exceptions[0].object, "Sales voucher 2 dated 20260610");
    // 2 vouchers of 100.00.
    assert_eq!(d.posted("Sales"), -20_000);
}

#[test]
fn an_item_costed_at_avg_cost_is_valued_at_average_cost() {
    // The native stock item sample says "Avg. Cost"; the default method is Average Cost
    // (<https://help.tallysolutions.com/costing-methods/>, read 2026-12-25).
    let mut d = desk();
    let s = d.masters(
        "<UNIT NAME=\"nos\"><ISSIMPLEUNIT>Yes</ISSIMPLEUNIT></UNIT><STOCKITEM NAME=\"Pump\">\
         <PARENT>&#4; Primary</PARENT><COSTINGMETHOD>Avg. Cost</COSTINGMETHOD>\
         <BASEUNITS>nos</BASEUNITS></STOCKITEM>",
    );
    assert_eq!((s.created, s.errors), (2, 0), "{s}");
    let books = d.books();
    let item = books.masters.stock_items.values().next().unwrap();
    assert_eq!(item.valuation, ValuationMethod::AverageCost);
}

#[test]
fn an_opening_given_only_under_another_name_is_not_taken_as_nil() {
    // A collection's answer gives LEDOPENINGBALANCE and TBALOPENING, not OPENINGBALANCE.
    let mut d = desk();
    let s = d.masters(
        "<LEDGER NAME=\"Lender\"><PARENT>Unsecured Loans</PARENT>\
         <LEDOPENINGBALANCE>500.00</LEDOPENINGBALANCE></LEDGER>\
         <LEDGER NAME=\"Nil\"><PARENT>Unsecured Loans</PARENT>\
         <LEDOPENINGBALANCE>0.00</LEDOPENINGBALANCE><TBALOPENING/></LEDGER>",
    );
    assert_eq!((s.created, s.errors), (1, 1), "{s}");
    assert!(s.exceptions[0].reason.contains("LEDOPENINGBALANCE"), "{s}");
}

#[test]
fn what_the_other_import_reads_is_said_not_skipped() {
    let mut d = desk();
    let both = "<LEDGER NAME=\"Rent\"><PARENT>Indirect Expenses</PARENT></LEDGER>".to_owned()
        + &voucher("", "1", &plain());
    let s = d.masters(&both);
    assert_eq!(s.created, 1, "{s}");
    assert!(
        s.warnings.iter().any(|w| w.note.contains("1 voucher(s)")),
        "{:?}",
        s.warnings
    );
    let s = d.vouchers(&both);
    assert_eq!(s.created, 1, "{s}");
    assert!(
        s.warnings.iter().any(|w| w.note.contains("1 master(s)")),
        "{:?}",
        s.warnings
    );
}

#[test]
fn lists_with_nothing_in_them_change_nothing() {
    let empty = [
        "BILLALLOCATIONS",
        "CATEGORYALLOCATIONS",
        "INVENTORYALLOCATIONS",
        "BANKALLOCATIONS",
    ]
    .map(|l| format!("<{l}.LIST>      </{l}.LIST>"))
    .concat();
    let mut d = desk();
    let body = line("Buyer", "Yes", "-100.00", &(PARTY.to_owned() + &empty))
        + &line("Sales", "No", "100.00", &empty)
        + "<ALLINVENTORYENTRIES.LIST>      </ALLINVENTORYENTRIES.LIST>\
           <ALLLEDGERENTRIES.LIST>      </ALLLEDGERENTRIES.LIST>";
    let s = d.vouchers(&voucher("", "1", &body));
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    assert_eq!(d.posted("Buyer"), 10_000);
}

/// Two sold, delivered first: `kind` voucher `number` with `tracking` on the goods' allocation.
fn tracked(kind: &str, number: &str, tracking: &str, billed: bool) -> String {
    let ledger = if billed {
        "<ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>Sales</LEDGERNAME><AMOUNT>200.00</AMOUNT>\
         </ACCOUNTINGALLOCATIONS.LIST>"
    } else {
        ""
    };
    let party = if billed {
        line("Buyer", "Yes", "-200.00", PARTY)
    } else {
        String::new()
    };
    voucher(
        "",
        number,
        &format!(
            "<PARTYLEDGERNAME>Buyer</PARTYLEDGERNAME>{party}<ALLINVENTORYENTRIES.LIST>\
             <STOCKITEMNAME>Pump</STOCKITEMNAME><RATE>100.00/nos</RATE><AMOUNT>200.00</AMOUNT>\
             <ACTUALQTY> 2 nos</ACTUALQTY><BILLEDQTY> 2 nos</BILLEDQTY><BATCHALLOCATIONS.LIST>\
             <GODOWNNAME>Main Location</GODOWNNAME><BATCHNAME>Primary Batch</BATCHNAME>\
             <INDENTNO>&#4; Not Applicable</INDENTNO><ORDERNO>&#4; Not Applicable</ORDERNO>\
             <TRACKINGNUMBER>{tracking}</TRACKINGNUMBER><AMOUNT>200.00</AMOUNT>\
             <ACTUALQTY> 2 nos</ACTUALQTY><BILLEDQTY> 2 nos</BILLEDQTY></BATCHALLOCATIONS.LIST>\
             {ledger}</ALLINVENTORYENTRIES.LIST>"
        ),
    )
    .replace("Sales\" ", &format!("{kind}\" "))
    .replace(
        "<VOUCHERTYPENAME>Sales",
        &format!("<VOUCHERTYPENAME>{kind}"),
    )
}

#[test]
fn an_invoice_against_a_delivery_note_moves_the_goods_once() {
    // 10 in stock, 2 delivered on a note with tracking number DN-7 and billed against it: the note
    // moves them and the invoice does not (<https://help.tallysolutions.com/delivery-note/>), so
    // 8 are left. The tag is that of the native voucher sample, where "Not Applicable" is none.
    let mut d = desk();
    let s = d.masters(
        "<UNIT NAME=\"nos\"><ISSIMPLEUNIT>Yes</ISSIMPLEUNIT></UNIT><STOCKITEM NAME=\"Pump\">\
         <BASEUNITS>nos</BASEUNITS><OPENINGBALANCE> 10 nos</OPENINGBALANCE>\
         <OPENINGRATE>50.00/nos</OPENINGRATE><OPENINGVALUE>-500.00</OPENINGVALUE></STOCKITEM>",
    );
    assert_eq!(s.errors, 0, "{s}");
    let file = tracked("Delivery Note", "1", "DN-7", false) + &tracked("Sales", "1", "DN-7", true);
    let s = d.vouchers(&file);
    assert_eq!((s.created, s.errors), (2, 0), "{s}");
    let left = |d: &Desk| {
        let books = d.books();
        let out: ledgerly_core::Decimal = books
            .vouchers
            .values()
            .flat_map(|v| {
                let base = books.masters.voucher_types[&v.type_id].base;
                v.inventory_lines
                    .iter()
                    .filter(move |l| l.moves_stock(base))
                    .map(|l| l.qty.0)
            })
            .sum();
        ledgerly_core::Decimal::TEN - out
    };
    assert_eq!(left(&d), 8.into());
    // A sale of 2 with no note moves them: 6 are left.
    let s = d.vouchers(&tracked("Sales", "2", "&#4; Not Applicable", true));
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    assert_eq!(left(&d), 6.into());
    let noise = |w: &&ledgerly_api::ImportNote| w.note.contains("TRACKINGNUMBER");
    assert_eq!(s.warnings.iter().find(noise), None);
}
