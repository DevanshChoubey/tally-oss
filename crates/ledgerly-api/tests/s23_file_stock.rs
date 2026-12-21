//! S23: importing inventory and cost masters, party details, and vouchers with stock and cost
//! centres from an XML file.
//!
//! Provenance. Every file here is a fictional, hand-built fixture in the import form of
//! <https://help.tallysolutions.com/sample-xml/> (read 2026-11-27). The item invoice copies the
//! help's "Sales Transaction – As Invoice" sample (party ABC Company Limited -21546.00 with a New
//! Ref bill, Packing Charges 900.00, VAT 2646.00, a Sony Television 14 inches at 15000.00/nos and a
//! Samsung DVD Player at 3000.00/nos, each with an `ACCOUNTINGALLOCATIONS.LIST` to Sales and a
//! `BATCHALLOCATIONS.LIST`), with its units written as `nos` as the sample does. The cost-centre
//! allocation follows the TDL reference appendix (`CATEGORYALLOCATIONS.LIST` with `CATEGORY` and
//! `COSTCENTREALLOCATIONS.LIST` with `NAME` and `AMOUNT`,
//! <https://help.tallysolutions.com/developer-reference/tally-definition-language/appendix/>). The
//! opening stock of Sony Television 14 inches is the help's own example (`OPENINGBALANCE` 25,
//! `OPENINGRATE` 490, `OPENINGVALUE` 12250, `GODOWN` Main Location); the batch opening of Samsung
//! DVD Player has the form of an exported item's `BATCHALLOCATIONS.LIST` (`<OPENINGBALANCE> 10
//! nos</OPENINGBALANCE>`, `<OPENINGVALUE>-30000.00</OPENINGVALUE>`,
//! `<OPENINGRATE>3000.00/nos</OPENINGRATE>`), observed by a third party in "Export Data from Tally
//! Prime Using XML" (<https://blog.ghanshyamdigital.com/how-to-use-xml-requests-for-exporting-data-from-tally-prime>,
//! read 2026-11-27). Expected values are `derived`, with the working in each test.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test code: rule B2 lets tests unwrap and panic; a test checks every imported master"
)]

use std::path::{Path, PathBuf};

use ledgerly_api::{Api, FileImportSummary, MasterBehaviour, XmlImport};
use ledgerly_core::{
    Clock, CompanyId, Decimal, Gstin, Outcome, Paise, Pan, Qty, Rate, SignedAmount, StateCode,
};
use ledgerly_model::seed_godowns::MAIN_LOCATION;
use ledgerly_model::{
    Address, Books, Company, CostAllocation, EntityKind, Features, NegativeStockPolicy,
    OpeningStock, RegistrationType, UnitKind, ValuationMethod, VoucherMode,
};
use time::OffsetDateTime;
use time::macros::date;

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ))
}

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
        fy_start: date!(2016 - 04 - 01),
        books_begin: date!(2016 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn setup() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let api = match Api::create_company(&dir.path().join("company.ledgerly"), &company(), clock())
        .unwrap()
    {
        Outcome::Value(api) => api,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    (dir, api)
}

fn write(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, body).unwrap();
    path
}

fn envelope(messages: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ENVELOPE><HEADER><TALLYREQUEST>Import Data\
         </TALLYREQUEST></HEADER><BODY><IMPORTDATA><REQUESTDESC><REPORTNAME>All Masters\
         </REPORTNAME></REQUESTDESC><REQUESTDATA><TALLYMESSAGE xmlns:UDF=\"TallyUDF\">{messages}\
         </TALLYMESSAGE></REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"
    )
}

fn books(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("books unsupported: {u:?}"),
    }
}

fn import(api: &mut Api, what: XmlImport, path: &Path) -> FileImportSummary {
    match api.import_tally_xml_file(what, path).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("import unsupported: {u:?}"),
    }
}

fn counts(s: &FileImportSummary) -> [usize; 5] {
    [s.created, s.altered, s.combined, s.ignored, s.errors]
}

fn rupees(r: i64) -> Paise {
    Paise::new(r * 100)
}

/// The masters, listed in an order that needs sorting: the stock items come before their units,
/// the compound unit before its parts, the centres before their categories.
const MASTERS: &str = "\
<STOCKITEM Action=\"Create\"><NAME>Sony Television 14 inches</NAME><PARENT>Electronics</PARENT>\
<BASEUNITS>nos</BASEUNITS><OPENINGBALANCE>25</OPENINGBALANCE><OPENINGRATE>490</OPENINGRATE>\
<OPENINGVALUE>12250</OPENINGVALUE><GODOWN>Main Location</GODOWN></STOCKITEM>\
<STOCKITEM Action=\"Create\"><NAME>Samsung DVD Player</NAME><PARENT>Electronics</PARENT>\
<BASEUNITS>nos</BASEUNITS><BATCHALLOCATIONS.LIST><GODOWNNAME>Factory</GODOWNNAME>\
<BATCHNAME>Apr2016</BATCHNAME><OPENINGBALANCE> 10 nos</OPENINGBALANCE>\
<OPENINGVALUE>-30000.00</OPENINGVALUE><OPENINGRATE>3000.00/nos</OPENINGRATE>\
</BATCHALLOCATIONS.LIST></STOCKITEM>\
<UNIT Action=\"Create\"><NAME>Doz of 12 nos</NAME><ISSIMPLEUNIT>No</ISSIMPLEUNIT>\
<BASEUNITS>Doz</BASEUNITS><ADDITIONALUNITS>nos</ADDITIONALUNITS><CONVERSION>12</CONVERSION></UNIT>\
<UNIT Action=\"Create\"><NAME>nos</NAME><ISSIMPLEUNIT>Yes</ISSIMPLEUNIT>\
<ORIGINALNAME>Numbers</ORIGINALNAME><DECIMALPLACES>0</DECIMALPLACES></UNIT>\
<UNIT Action=\"Create\"><NAME>Doz</NAME><ISSIMPLEUNIT>Yes</ISSIMPLEUNIT>\
<ORIGINALNAME>Dozen</ORIGINALNAME><DECIMALPLACES>0</DECIMALPLACES></UNIT>\
<STOCKGROUP Action=\"Create\"><NAME>Electronics</NAME><PARENT/></STOCKGROUP>\
<GODOWN Action=\"Create\"><NAME>Factory</NAME></GODOWN>\
<COSTCENTRE Action=\"Create\"><NAME>Mumbai Branch</NAME></COSTCENTRE>\
<COSTCATEGORY Action=\"Create\"><NAME>Primary Cost Category</NAME></COSTCATEGORY>\
<LEDGER Action=\"Create\"><NAME>ABC Company Limited</NAME><PARENT>Sundry Debtors</PARENT>\
<ADDRESS.LIST TYPE=\"String\"><ADDRESS>12 MG Road</ADDRESS><ADDRESS>Bengaluru</ADDRESS>\
</ADDRESS.LIST><LEDSTATENAME>Karnataka</LEDSTATENAME><PINCODE>560001</PINCODE>\
<COUNTRYNAME>India</COUNTRYNAME><GSTREGISTRATIONTYPE>Regular</GSTREGISTRATIONTYPE>\
<PARTYGSTIN>29ABCDE1234F1ZW</PARTYGSTIN><INCOMETAXNUMBER>ABCDE1234F</INCOMETAXNUMBER></LEDGER>\
<LEDGER Action=\"Create\"><NAME>Sales</NAME><PARENT>Sales Accounts</PARENT>\
<ISCOSTCENTRESON>Yes</ISCOSTCENTRESON></LEDGER>\
<LEDGER Action=\"Create\"><NAME>Purchase</NAME><PARENT>Purchase Accounts</PARENT></LEDGER>\
<LEDGER Action=\"Create\"><NAME>Packing Charges</NAME><PARENT>Indirect Incomes</PARENT></LEDGER>\
<LEDGER Action=\"Create\"><NAME>VAT</NAME><PARENT>Duties &amp; Taxes</PARENT></LEDGER>";

fn import_masters(dir: &Path, api: &mut Api) -> FileImportSummary {
    let path = write(dir, "masters.xml", &envelope(MASTERS));
    import(
        api,
        XmlImport::Masters(MasterBehaviour::IgnoreDuplicates),
        &path,
    )
}

#[test]
fn inventory_and_cost_masters_are_imported_with_their_references() {
    let (dir, mut api) = setup();
    let s = import_masters(dir.path(), &mut api);
    // derived: 3 units, 1 stock group, 1 godown, 1 category, 1 centre, 2 items and 5 ledgers are
    // created (14), plus the batch Apr2016 of the opening (15) and the item altered to carry it
    // (1 altered); nothing ignored, no exception.
    assert_eq!(counts(&s), [15, 1, 0, 0, 0], "{s}");
    let b = books(&api);
    let m = &b.masters;
    let unit = |sym: &str| m.units.values().find(|u| u.symbol == sym).unwrap();
    let nos = unit("nos");
    assert_eq!((nos.formal_name.as_str(), nos.decimals), ("Numbers", 0));
    // derived: "Doz of 12 Nos" is 1 Doz = 12 Nos (sample-xml), so first Doz, factor 12, second nos.
    assert_eq!(
        unit("Doz of 12 nos").kind,
        UnitKind::Compound {
            first: unit("Doz").id,
            factor: Decimal::from(12),
            second: nos.id,
        }
    );
    let electronics = m.stock_groups.values().next().unwrap();
    assert_eq!(
        (electronics.name.as_str(), electronics.parent),
        ("Electronics", None)
    );
    let factory = m.godowns.values().find(|g| g.name == "Factory").unwrap().id;
    let category = m.cost_categories.values().next().unwrap();
    let centre = m.cost_centres.values().next().unwrap();
    assert_eq!(
        (centre.name.as_str(), centre.category, centre.parent),
        ("Mumbai Branch", category.id, None)
    );
    let item = |name: &str| m.stock_items.values().find(|i| i.name == name).unwrap();
    let sony = item("Sony Television 14 inches");
    assert_eq!(
        (sony.group, sony.unit, sony.valuation, sony.batches_enabled),
        (
            Some(electronics.id),
            nos.id,
            ValuationMethod::AverageCost,
            false
        )
    );
    // derived: 25 at 490 in Main Location (12250 / 25 = 490, the rate given).
    assert_eq!(
        sony.opening,
        vec![OpeningStock {
            godown: MAIN_LOCATION,
            batch: None,
            qty: Qty(Decimal::from(25)),
            rate: Rate(Decimal::from(490)),
        }]
    );
    let samsung = item("Samsung DVD Player");
    let batch = m.batches.values().next().unwrap();
    assert_eq!((batch.item, batch.name.as_str()), (samsung.id, "Apr2016"));
    // derived: 10 nos valued 30000.00 (written negative in an export) is a rate of 3000.
    assert!(samsung.batches_enabled);
    assert_eq!(
        samsung.opening,
        vec![OpeningStock {
            godown: factory,
            batch: Some(batch.id),
            qty: Qty(Decimal::from(10)),
            rate: Rate(Decimal::from(3000)),
        }]
    );
    let party = m
        .ledgers
        .values()
        .find(|l| l.name == "ABC Company Limited")
        .unwrap()
        .party
        .clone()
        .unwrap();
    assert_eq!(party.registration, RegistrationType::Regular);
    assert_eq!(party.gstin, Some(Gstin::parse("29ABCDE1234F1ZW").unwrap()));
    assert_eq!(party.pan, Some(Pan::parse("ABCDE1234F").unwrap()));
    assert_eq!(party.state, StateCode::new(29).ok());
    assert_eq!(
        party.address,
        Address {
            lines: vec!["12 MG Road".to_owned(), "Bengaluru".to_owned()],
            pincode: Some("560001".to_owned()),
            state: StateCode::new(29).ok(),
            country: "India".to_owned(),
        }
    );
}

/// The help's item invoice, with a cost centre on the second item's sales allocation and the
/// second item sold from the batch of its opening.
const INVOICE: &str = "\
<VOUCHER><DATE>20160401</DATE><VOUCHERTYPENAME>Sales</VOUCHERTYPENAME>\
<VOUCHERNUMBER>1</VOUCHERNUMBER><PERSISTEDVIEW>Invoice Voucher View</PERSISTEDVIEW>\
<ISINVOICE>Yes</ISINVOICE><OBJVIEW>Invoice Voucher View</OBJVIEW>\
<PARTYLEDGERNAME>ABC Company Limited</PARTYLEDGERNAME>\
<LEDGERENTRIES.LIST><LEDGERNAME>ABC Company Limited</LEDGERNAME>\
<ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><ISPARTYLEDGER>Yes</ISPARTYLEDGER>\
<AMOUNT>-21546.00</AMOUNT><BILLALLOCATIONS.LIST><NAME>1</NAME><BILLTYPE>New Ref</BILLTYPE>\
<AMOUNT>-21546.00</AMOUNT></BILLALLOCATIONS.LIST></LEDGERENTRIES.LIST>\
<LEDGERENTRIES.LIST><LEDGERNAME>Packing Charges</LEDGERNAME>\
<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>900.00</AMOUNT></LEDGERENTRIES.LIST>\
<LEDGERENTRIES.LIST><LEDGERNAME>VAT</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>\
<AMOUNT>2646.00</AMOUNT></LEDGERENTRIES.LIST>\
<ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Sony Television 14 inches</STOCKITEMNAME>\
<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><RATE>15000.00/nos</RATE><AMOUNT>15000.00</AMOUNT>\
<ACTUALQTY> 1 nos</ACTUALQTY><BILLEDQTY> 1 nos</BILLEDQTY>\
<BATCHALLOCATIONS.LIST><GODOWNNAME>Main Location</GODOWNNAME><BATCHNAME>Primary Batch</BATCHNAME>\
<DESTINATIONGODOWNNAME>Main Location</DESTINATIONGODOWNNAME><AMOUNT>15000.00</AMOUNT>\
<ACTUALQTY> 1 nos</ACTUALQTY><BILLEDQTY> 1 nos</BILLEDQTY></BATCHALLOCATIONS.LIST>\
<ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>Sales</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>\
<AMOUNT>15000.00</AMOUNT></ACCOUNTINGALLOCATIONS.LIST></ALLINVENTORYENTRIES.LIST>\
<ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Samsung DVD Player</STOCKITEMNAME>\
<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><RATE>3000.00/nos</RATE><AMOUNT>3000.00</AMOUNT>\
<ACTUALQTY> 1 nos</ACTUALQTY><BILLEDQTY> 1 nos</BILLEDQTY>\
<BATCHALLOCATIONS.LIST><GODOWNNAME>Factory</GODOWNNAME><BATCHNAME>Apr2016</BATCHNAME>\
<AMOUNT>3000.00</AMOUNT><ACTUALQTY> 1 nos</ACTUALQTY><BILLEDQTY> 1 nos</BILLEDQTY>\
</BATCHALLOCATIONS.LIST>\
<ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>Sales</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>\
<AMOUNT>3000.00</AMOUNT><CATEGORYALLOCATIONS.LIST><CATEGORY>Primary Cost Category</CATEGORY>\
<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><COSTCENTREALLOCATIONS.LIST><NAME>Mumbai Branch</NAME>\
<AMOUNT>3000.00</AMOUNT></COSTCENTREALLOCATIONS.LIST></CATEGORYALLOCATIONS.LIST>\
</ACCOUNTINGALLOCATIONS.LIST></ALLINVENTORYENTRIES.LIST></VOUCHER>";

#[test]
fn an_item_invoice_with_batches_and_a_cost_centre_is_imported() {
    let (dir, mut api) = setup();
    import_masters(dir.path(), &mut api);
    let path = write(dir.path(), "invoice.xml", &envelope(INVOICE));
    let s = import(&mut api, XmlImport::default_transactions(), &path);
    assert_eq!(counts(&s), [1, 0, 0, 0, 0], "{s}");
    let b = books(&api);
    let m = &b.masters;
    let v = b.vouchers.values().next().unwrap();
    let ledger = |name: &str| m.ledgers.values().find(|l| l.name == name).unwrap().id;
    assert_eq!(v.mode, VoucherMode::ItemInvoice);
    // derived: the party, Packing Charges and VAT lines, then one Sales line per item from its
    // accounting allocation; Dr 21546 = Cr 900 + 2646 + 15000 + 3000.
    let lines: Vec<_> = v
        .ledger_lines
        .iter()
        .map(|l| (l.ledger, l.amount))
        .collect();
    assert_eq!(
        lines,
        vec![
            (
                ledger("ABC Company Limited"),
                SignedAmount::dr(rupees(21_546))
            ),
            (ledger("Packing Charges"), SignedAmount::cr(rupees(900))),
            (ledger("VAT"), SignedAmount::cr(rupees(2_646))),
            (ledger("Sales"), SignedAmount::cr(rupees(15_000))),
            (ledger("Sales"), SignedAmount::cr(rupees(3_000))),
        ]
    );
    assert_eq!(
        v.ledger_lines[4].cost,
        vec![CostAllocation {
            category: m.cost_categories.values().next().unwrap().id,
            centre: m.cost_centres.values().next().unwrap().id,
            amount: rupees(3_000),
        }]
    );
    assert_eq!(v.inventory_lines.len(), 2);
    let samsung = &v.inventory_lines[1];
    let factory = m.godowns.values().find(|g| g.name == "Factory").unwrap().id;
    let batch = m.batches.values().next().unwrap().id;
    assert_eq!(
        (samsung.ledger, samsung.amount, samsung.rate, samsung.qty),
        (
            Some(ledger("Sales")),
            rupees(3_000),
            Rate(Decimal::from(3000)),
            Qty(Decimal::from(1))
        )
    );
    assert_eq!(
        (samsung.godowns[0].godown, samsung.godowns[0].batch),
        (factory, Some(batch))
    );
    // derived: the stock moves load: one out of each item.
    assert_eq!(b.stock_moves.len(), 2);
}

/// A purchase into a new batch: `ISDEEMEDPOSITIVE` Yes and negative amounts for an inward line
/// (the help: the flag "is set to NO for outward transactions").
const PURCHASE: &str = "\
<VOUCHER><DATE>20160405</DATE><VOUCHERTYPENAME>Purchase</VOUCHERTYPENAME>\
<VOUCHERNUMBER>P-1</VOUCHERNUMBER><ISINVOICE>Yes</ISINVOICE>\
<PARTYLEDGERNAME>ABC Company Limited</PARTYLEDGERNAME>\
<LEDGERENTRIES.LIST><LEDGERNAME>ABC Company Limited</LEDGERNAME>\
<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>6000.00</AMOUNT>\
<BILLALLOCATIONS.LIST><NAME>P-1</NAME><BILLTYPE>New Ref</BILLTYPE><AMOUNT>6000.00</AMOUNT>\
</BILLALLOCATIONS.LIST></LEDGERENTRIES.LIST>\
<ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Samsung DVD Player</STOCKITEMNAME>\
<ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><RATE>3000.00/nos</RATE><AMOUNT>-6000.00</AMOUNT>\
<ACTUALQTY> 2 nos</ACTUALQTY><BILLEDQTY> 2 nos</BILLEDQTY>\
<BATCHALLOCATIONS.LIST><GODOWNNAME>Main Location</GODOWNNAME><BATCHNAME>May2016</BATCHNAME>\
<AMOUNT>-6000.00</AMOUNT><ACTUALQTY> 2 nos</ACTUALQTY><BILLEDQTY> 2 nos</BILLEDQTY>\
</BATCHALLOCATIONS.LIST>\
<ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>Purchase</LEDGERNAME>\
<ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-6000.00</AMOUNT></ACCOUNTINGALLOCATIONS.LIST>\
</ALLINVENTORYENTRIES.LIST></VOUCHER>";

#[test]
fn a_purchase_into_a_new_batch_creates_the_batch() {
    let (dir, mut api) = setup();
    import_masters(dir.path(), &mut api);
    let path = write(dir.path(), "purchase.xml", &envelope(PURCHASE));
    let s = import(&mut api, XmlImport::default_transactions(), &path);
    // derived: the batch May2016 is created (1) and the voucher posted (1).
    assert_eq!(counts(&s), [2, 0, 0, 0, 0], "{s}");
    let b = books(&api);
    let may = b
        .masters
        .batches
        .values()
        .find(|x| x.name == "May2016")
        .unwrap();
    let v = b.vouchers.values().next().unwrap();
    assert_eq!(v.inventory_lines[0].godowns[0].batch, Some(may.id));
    assert_eq!(v.inventory_lines[0].godowns[0].godown, MAIN_LOCATION);
    assert_eq!(b.stock_moves.len(), 1);
}

#[test]
fn a_sale_from_a_batch_never_received_is_an_exception() {
    let (dir, mut api) = setup();
    import_masters(dir.path(), &mut api);
    let body = INVOICE.replace("Apr2016", "Jun2016");
    let path = write(dir.path(), "bad.xml", &envelope(&body));
    let s = import(&mut api, XmlImport::default_transactions(), &path);
    assert_eq!(counts(&s), [0, 0, 0, 0, 1], "{s}");
    assert!(s.exceptions[0].reason.contains("Jun2016"), "{s}");
}

#[test]
fn cost_centres_that_do_not_total_the_line_are_an_exception() {
    let (dir, mut api) = setup();
    import_masters(dir.path(), &mut api);
    let body = INVOICE.replace(
        "<NAME>Mumbai Branch</NAME><AMOUNT>3000.00</AMOUNT>",
        "<NAME>Mumbai Branch</NAME><AMOUNT>2000.00</AMOUNT>",
    );
    assert_ne!(body, INVOICE);
    let path = write(dir.path(), "bad.xml", &envelope(&body));
    let s = import(&mut api, XmlImport::default_transactions(), &path);
    // derived: the centres total 2000.00 on a 3000.00 line: the voucher is not imported.
    assert_eq!(counts(&s), [0, 0, 0, 0, 1], "{s}");
    assert!(s.exceptions[0].reason.contains("cost centres"), "{s}");
}

/// Round s25: the file carries no price list, standard selling price, bill of materials or price
/// level (PARITY-GAPS), so Modify with New Data keeps the ones entered here. Seen failing before the import kept them.
#[test]
fn modify_with_new_data_keeps_the_price_lists_and_price_level_entered_here() {
    let (dir, mut api) = setup();
    import_masters(dir.path(), &mut api);
    let b = books(&api);
    let mut sony = b
        .masters
        .stock_items
        .values()
        .find(|i| i.name == "Sony Television 14 inches")
        .unwrap()
        .clone();
    let lists = vec![ledgerly_model::PriceList {
        level: "Wholesale".to_owned(),
        applicable_from: date!(2016 - 04 - 01),
        slabs: vec![ledgerly_model::PriceSlab {
            from: None,
            less_than: None,
            rate: Rate(Decimal::from(520)),
            discount_percent: None,
        }],
    }];
    sony.prices.clone_from(&lists);
    let standard = vec![ledgerly_model::StandardCost {
        from: date!(2016 - 04 - 01),
        rate: Rate(Decimal::from(510)),
    }];
    sony.standard_prices.clone_from(&standard);
    let dvd = b
        .masters
        .stock_items
        .values()
        .find(|i| i.name == "Samsung DVD Player")
        .unwrap()
        .id;
    let boms = vec![ledgerly_model::Bom {
        name: "Standard".to_owned(),
        unit_of_manufacture: Qty(Decimal::ONE),
        lines: vec![ledgerly_model::BomLine {
            item: dvd,
            godown: MAIN_LOCATION,
            qty: Qty(Decimal::from(2)),
            kind: ledgerly_model::BomLineKind::Component,
        }],
    }];
    sony.boms.clone_from(&boms);
    let mut abc = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "ABC Company Limited")
        .unwrap()
        .clone();
    abc.party.as_mut().unwrap().price_level = Some("Wholesale".to_owned());
    for cmd in [
        ledgerly_api::Command::AlterStockItem(sony),
        ledgerly_api::Command::AlterLedger(abc),
    ] {
        match api.execute(cmd).unwrap() {
            Outcome::Value(_) => {}
            Outcome::Unsupported(u) => panic!("{u:?}"),
        }
    }
    // The item with a new opening rate and the party with a new PIN code, so the file changes
    // something in each.
    let change = "\
<STOCKITEM Action=\"Create\"><NAME>Sony Television 14 inches</NAME><PARENT>Electronics</PARENT>\
<BASEUNITS>nos</BASEUNITS><OPENINGBALANCE>25</OPENINGBALANCE><OPENINGRATE>500</OPENINGRATE>\
<OPENINGVALUE>12500</OPENINGVALUE><GODOWN>Main Location</GODOWN></STOCKITEM>\
<LEDGER Action=\"Create\"><NAME>ABC Company Limited</NAME><PARENT>Sundry Debtors</PARENT>\
<ADDRESS.LIST TYPE=\"String\"><ADDRESS>12 MG Road</ADDRESS><ADDRESS>Bengaluru</ADDRESS>\
</ADDRESS.LIST><LEDSTATENAME>Karnataka</LEDSTATENAME><PINCODE>560002</PINCODE>\
<COUNTRYNAME>India</COUNTRYNAME><GSTREGISTRATIONTYPE>Regular</GSTREGISTRATIONTYPE>\
<PARTYGSTIN>29ABCDE1234F1ZW</PARTYGSTIN><INCOMETAXNUMBER>ABCDE1234F</INCOMETAXNUMBER></LEDGER>";
    let path = write(dir.path(), "change.xml", &envelope(change));
    let s = import(
        &mut api,
        XmlImport::Masters(MasterBehaviour::ModifyWithNewData),
        &path,
    );
    // derived: both masters exist and the file changes each, so both are altered.
    assert_eq!(counts(&s), [0, 2, 0, 0, 0], "{s}");
    let after = books(&api);
    let sony = after
        .masters
        .stock_items
        .values()
        .find(|i| i.name == "Sony Television 14 inches")
        .unwrap();
    assert_eq!(sony.prices, lists);
    assert_eq!(sony.standard_prices, standard);
    assert_eq!(sony.boms, boms);
    let abc = after
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "ABC Company Limited")
        .unwrap();
    let party = abc.party.as_ref().unwrap();
    assert_eq!(party.address.pincode.as_deref(), Some("560002"));
    assert_eq!(party.price_level.as_deref(), Some("Wholesale"));
}

// Round s110, derived: 25 televisions at 490 when the books began, valued by FIFO, at 18 per cent
// from 1 April 2016, under Electronics. A file that names the item and a new HSN says nothing of
// the rest, so all of it stays and the kept stock is said; a stock group and a unit that the file
// only names are not changed at all.
#[test]
fn modify_with_new_data_leaves_what_the_file_does_not_say() {
    let (dir, mut api) = setup();
    let s = import_masters(dir.path(), &mut api);
    assert_eq!(s.errors, 0, "{s}");
    let named = |b: &Books| {
        b.masters
            .stock_items
            .values()
            .find(|i| i.name == "Sony Television 14 inches")
            .unwrap()
            .clone()
    };
    let mut sony = named(&books(&api));
    sony.valuation = ValuationMethod::Fifo;
    sony.gst_history = vec![ledgerly_model::GstHistory {
        effective_from: date!(2016 - 04 - 01),
        taxability: ledgerly_model::Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::new(18, 0))),
    }];
    match api
        .execute(ledgerly_api::Command::AlterStockItem(sony.clone()))
        .unwrap()
    {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let change = "\
<STOCKITEM><NAME>Sony Television 14 inches</NAME><BASEUNITS>nos</BASEUNITS>\
<HSNDETAILS.LIST><HSNCODE>8528</HSNCODE></HSNDETAILS.LIST></STOCKITEM>\
<STOCKGROUP><NAME>Electronics</NAME></STOCKGROUP>\
<UNIT><NAME>nos</NAME><ISSIMPLEUNIT>Yes</ISSIMPLEUNIT></UNIT>";
    let path = write(dir.path(), "bare.xml", &envelope(change));
    let s = import(
        &mut api,
        XmlImport::Masters(MasterBehaviour::ModifyWithNewData),
        &path,
    );
    assert_eq!(counts(&s), [0, 1, 0, 2, 0], "{s}");
    sony.hsn = Some(ledgerly_core::Hsn::parse("8528").unwrap());
    assert_eq!(named(&books(&api)), sony);
    let said = |n: &&ledgerly_api::ImportNote| n.note.contains("gives no opening stock");
    assert_eq!(s.warnings.iter().filter(said).count(), 1, "{s}");
}
