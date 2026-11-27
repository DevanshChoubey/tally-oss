//! S23: the live pull imports inventory and cost masters, party details, and vouchers with stock
//! and cost centres.
//!
//! Provenance. The export is a fictional, hand-built fixture served by a fake transport. Masters
//! have the export form observed by a third party in "Export Data from Tally Prime Using XML"
//! (<https://blog.ghanshyamdigital.com/how-to-use-xml-requests-for-exporting-data-from-tally-prime>,
//! read 2026-11-27): the name as an attribute with `RESERVEDNAME`, and a stock item's opening as
//! `<OPENINGBALANCE> 100 pcs</OPENINGBALANCE>`, `<OPENINGVALUE>-1200000.00</OPENINGVALUE>` and a
//! `BATCHALLOCATIONS.LIST` with `GODOWNNAME` Main Location, `BATCHNAME` Primary Batch and
//! `OPENINGRATE` "12000.00/pcs". Vouchers copy the help's "Sales Transaction – As Invoice"
//! (<https://help.tallysolutions.com/sample-xml/>, read 2026-11-27) with the four status flags the
//! pull requests; the cost-centre allocation follows the TDL reference appendix
//! (<https://help.tallysolutions.com/developer-reference/tally-definition-language/appendix/>,
//! read 2026-11-27). An inward line has `ISDEEMEDPOSITIVE` Yes and a negative amount: the help
//! says the flag "is set to NO for outward transactions". Expected values are `derived`, with the
//! working in each test.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, ApiError, Command, ImportSummary};
use ledgerly_core::{
    CancelToken, Clock, CompanyId, Decimal, Gstin, Outcome, Paise, Qty, Rate, SignedAmount,
    StateCode,
};
use ledgerly_model::seed_godowns::MAIN_LOCATION;
use ledgerly_model::{
    Address, Books, Company, CostAllocation, EntityKind, Features, NegativeStockPolicy,
    OpeningStock, RegistrationType, UnitKind, VoucherMode,
};
use ledgerly_tally_bridge::{TallyTransport, TransportError};
use time::OffsetDateTime;
use time::macros::date;

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ))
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
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
    };
    let dir = tempfile::tempdir().unwrap();
    let api = Api::create(&dir.path().join("company.ledgerly"), &company, clock()).unwrap();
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

const UNITS: &str = "\
<UNIT NAME=\"nos\" RESERVEDNAME=\"\"><GUID>u-nos</GUID><ALTERID>1</ALTERID><NAME>nos</NAME>\
<ISSIMPLEUNIT>Yes</ISSIMPLEUNIT><ORIGINALNAME>Numbers</ORIGINALNAME>\
<DECIMALPLACES>0</DECIMALPLACES></UNIT>\
<UNIT NAME=\"Doz of 12 nos\" RESERVEDNAME=\"\"><GUID>u-dz12</GUID><ALTERID>3</ALTERID>\
<NAME>Doz of 12 nos</NAME><ISSIMPLEUNIT>No</ISSIMPLEUNIT><BASEUNITS>Doz</BASEUNITS>\
<ADDITIONALUNITS>nos</ADDITIONALUNITS><CONVERSION>12</CONVERSION></UNIT>\
<UNIT NAME=\"Doz\" RESERVEDNAME=\"\"><GUID>u-doz</GUID><ALTERID>2</ALTERID><NAME>Doz</NAME>\
<ISSIMPLEUNIT>Yes</ISSIMPLEUNIT><ORIGINALNAME>Dozen</ORIGINALNAME>\
<DECIMALPLACES>0</DECIMALPLACES></UNIT>";

const STOCK_GROUPS: &str = "\
<STOCKGROUP NAME=\"Electronics\" RESERVEDNAME=\"\"><GUID>sg-el</GUID><ALTERID>4</ALTERID>\
<NAME>Electronics</NAME><PARENT/></STOCKGROUP>";

const GODOWNS: &str = "\
<GODOWN NAME=\"Main Location\" RESERVEDNAME=\"\"><GUID>gd-main</GUID><ALTERID>5</ALTERID>\
<NAME>Main Location</NAME><PARENT/></GODOWN>\
<GODOWN NAME=\"Factory\" RESERVEDNAME=\"\"><GUID>gd-fac</GUID><ALTERID>6</ALTERID>\
<NAME>Factory</NAME><PARENT/></GODOWN>";

const COST_CATEGORIES: &str = "\
<COSTCATEGORY NAME=\"Primary Cost Category\" RESERVEDNAME=\"\"><GUID>cc-pri</GUID>\
<ALTERID>7</ALTERID><NAME>Primary Cost Category</NAME></COSTCATEGORY>";

const COST_CENTRES: &str = "\
<COSTCENTRE NAME=\"Mumbai Branch\" RESERVEDNAME=\"\"><GUID>ce-mum</GUID><ALTERID>8</ALTERID>\
<NAME>Mumbai Branch</NAME><PARENT/><CATEGORY>Primary Cost Category</CATEGORY></COSTCENTRE>";

const STOCK_ITEMS: &str = "\
<STOCKITEM NAME=\"Sony Television 14 inches\" RESERVEDNAME=\"\"><GUID>si-sony</GUID>\
<ALTERID>9</ALTERID><NAME>Sony Television 14 inches</NAME><PARENT>Electronics</PARENT>\
<BASEUNITS>nos</BASEUNITS><OPENINGBALANCE> 25 nos</OPENINGBALANCE>\
<OPENINGVALUE>-12250.00</OPENINGVALUE><BATCHALLOCATIONS.LIST>\
<GODOWNNAME>Main Location</GODOWNNAME><BATCHNAME>Primary Batch</BATCHNAME>\
<OPENINGBALANCE> 25 nos</OPENINGBALANCE><OPENINGVALUE>-12250.00</OPENINGVALUE>\
<OPENINGRATE>490.00/nos</OPENINGRATE></BATCHALLOCATIONS.LIST></STOCKITEM>\
<STOCKITEM NAME=\"Samsung DVD Player\" RESERVEDNAME=\"\"><GUID>si-sams</GUID>\
<ALTERID>10</ALTERID><NAME>Samsung DVD Player</NAME><PARENT>Electronics</PARENT>\
<BASEUNITS>nos</BASEUNITS><OPENINGBALANCE> 10 nos</OPENINGBALANCE>\
<OPENINGVALUE>-30000.00</OPENINGVALUE><BATCHALLOCATIONS.LIST>\
<GODOWNNAME>Factory</GODOWNNAME><BATCHNAME>Apr2016</BATCHNAME>\
<OPENINGBALANCE> 10 nos</OPENINGBALANCE><OPENINGVALUE>-30000.00</OPENINGVALUE>\
<OPENINGRATE>3000.00/nos</OPENINGRATE></BATCHALLOCATIONS.LIST></STOCKITEM>";

fn ledger(name: &str, parent: &str, more: &str) -> String {
    format!(
        "<LEDGER NAME=\"{name}\" RESERVEDNAME=\"\"><GUID>l-{name}</GUID><ALTERID>11</ALTERID>\
         <NAME>{name}</NAME><PARENT>{parent}</PARENT><OPENINGBALANCE>0</OPENINGBALANCE>{more}\
         </LEDGER>"
    )
}

fn ledgers() -> String {
    [
        ledger(
            "ABC Company Limited",
            "Sundry Debtors",
            "<ISBILLWISEON>Yes</ISBILLWISEON><ADDRESS.LIST TYPE=\"String\">\
             <ADDRESS>12 MG Road</ADDRESS><ADDRESS>Bengaluru</ADDRESS></ADDRESS.LIST>\
             <LEDSTATENAME>Karnataka</LEDSTATENAME><PINCODE>560001</PINCODE>\
             <COUNTRYNAME>India</COUNTRYNAME><GSTREGISTRATIONTYPE>Regular</GSTREGISTRATIONTYPE>\
             <PARTYGSTIN>29ABCDE1234F1ZW</PARTYGSTIN>",
        ),
        ledger(
            "Sales",
            "Sales Accounts",
            "<ISCOSTCENTRESON>Yes</ISCOSTCENTRESON>",
        ),
        ledger("Purchase", "Purchase Accounts", ""),
        ledger("Packing Charges", "Indirect Incomes", ""),
        ledger("VAT", "Duties &amp; Taxes", ""),
    ]
    .concat()
}

const VOUCHER_TYPES: &str = "\
<VOUCHERTYPE NAME=\"Sales\" RESERVEDNAME=\"Sales\"><GUID>vt-s</GUID><ALTERID>12</ALTERID>\
<NAME>Sales</NAME></VOUCHERTYPE>\
<VOUCHERTYPE NAME=\"Purchase\" RESERVEDNAME=\"Purchase\"><GUID>vt-p</GUID><ALTERID>13</ALTERID>\
<NAME>Purchase</NAME></VOUCHERTYPE>";

const FLAGS: &str = "<ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL>\
<ISPOSTDATED>No</ISPOSTDATED><ISINVOICE>Yes</ISINVOICE>";

/// The help's item invoice, on 1 May 2026, the second item sold from `batch` in Factory with a
/// cost centre on its sales allocation.
fn invoice(batch: &str) -> String {
    format!(
        "<VOUCHER VCHTYPE=\"Sales\"><GUID>v-inv</GUID><ALTERID>20</ALTERID><DATE>20260501</DATE>\
         <VOUCHERTYPENAME>Sales</VOUCHERTYPENAME><VOUCHERNUMBER>1</VOUCHERNUMBER>{FLAGS}\
         <PARTYLEDGERNAME>ABC Company Limited</PARTYLEDGERNAME>\
         <LEDGERENTRIES.LIST><LEDGERNAME>ABC Company Limited</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-21546.00</AMOUNT>\
         <BILLALLOCATIONS.LIST><NAME>1</NAME><BILLTYPE>New Ref</BILLTYPE>\
         <AMOUNT>-21546.00</AMOUNT></BILLALLOCATIONS.LIST></LEDGERENTRIES.LIST>\
         <LEDGERENTRIES.LIST><LEDGERNAME>Packing Charges</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>900.00</AMOUNT></LEDGERENTRIES.LIST>\
         <LEDGERENTRIES.LIST><LEDGERNAME>VAT</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>\
         <AMOUNT>2646.00</AMOUNT></LEDGERENTRIES.LIST>\
         <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Sony Television 14 inches</STOCKITEMNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><RATE>15000.00/nos</RATE><AMOUNT>15000.00</AMOUNT>\
         <ACTUALQTY> 1 nos</ACTUALQTY><BILLEDQTY> 1 nos</BILLEDQTY>\
         <BATCHALLOCATIONS.LIST><GODOWNNAME>Main Location</GODOWNNAME>\
         <BATCHNAME>Primary Batch</BATCHNAME><AMOUNT>15000.00</AMOUNT>\
         <ACTUALQTY> 1 nos</ACTUALQTY><BILLEDQTY> 1 nos</BILLEDQTY></BATCHALLOCATIONS.LIST>\
         <ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>Sales</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>15000.00</AMOUNT>\
         </ACCOUNTINGALLOCATIONS.LIST></ALLINVENTORYENTRIES.LIST>\
         <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Samsung DVD Player</STOCKITEMNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><RATE>3000.00/nos</RATE><AMOUNT>3000.00</AMOUNT>\
         <ACTUALQTY> 1 nos</ACTUALQTY><BILLEDQTY> 1 nos</BILLEDQTY>\
         <BATCHALLOCATIONS.LIST><GODOWNNAME>Factory</GODOWNNAME><BATCHNAME>{batch}</BATCHNAME>\
         <AMOUNT>3000.00</AMOUNT><ACTUALQTY> 1 nos</ACTUALQTY><BILLEDQTY> 1 nos</BILLEDQTY>\
         </BATCHALLOCATIONS.LIST>\
         <ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>Sales</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>3000.00</AMOUNT>\
         <CATEGORYALLOCATIONS.LIST><CATEGORY>Primary Cost Category</CATEGORY>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><COSTCENTREALLOCATIONS.LIST>\
         <NAME>Mumbai Branch</NAME><AMOUNT>3000.00</AMOUNT></COSTCENTREALLOCATIONS.LIST>\
         </CATEGORYALLOCATIONS.LIST></ACCOUNTINGALLOCATIONS.LIST></ALLINVENTORYENTRIES.LIST>\
         </VOUCHER>"
    )
}

/// A purchase of 2 nos into a new batch May2026, in Main Location, on 2 May 2026.
fn purchase() -> String {
    format!(
        "<VOUCHER VCHTYPE=\"Purchase\"><GUID>v-pur</GUID><ALTERID>21</ALTERID>\
         <DATE>20260502</DATE><VOUCHERTYPENAME>Purchase</VOUCHERTYPENAME>\
         <VOUCHERNUMBER>P-1</VOUCHERNUMBER>{FLAGS}\
         <PARTYLEDGERNAME>ABC Company Limited</PARTYLEDGERNAME>\
         <LEDGERENTRIES.LIST><LEDGERNAME>ABC Company Limited</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>6000.00</AMOUNT>\
         <BILLALLOCATIONS.LIST><NAME>P-1</NAME><BILLTYPE>New Ref</BILLTYPE>\
         <AMOUNT>6000.00</AMOUNT></BILLALLOCATIONS.LIST></LEDGERENTRIES.LIST>\
         <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Samsung DVD Player</STOCKITEMNAME>\
         <ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><RATE>3000.00/nos</RATE>\
         <AMOUNT>-6000.00</AMOUNT><ACTUALQTY> 2 nos</ACTUALQTY><BILLEDQTY> 2 nos</BILLEDQTY>\
         <BATCHALLOCATIONS.LIST><GODOWNNAME>Main Location</GODOWNNAME>\
         <BATCHNAME>May2026</BATCHNAME><AMOUNT>-6000.00</AMOUNT><ACTUALQTY> 2 nos</ACTUALQTY>\
         <BILLEDQTY> 2 nos</BILLEDQTY></BATCHALLOCATIONS.LIST>\
         <ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>Purchase</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-6000.00</AMOUNT>\
         </ACCOUNTINGALLOCATIONS.LIST></ALLINVENTORYENTRIES.LIST></VOUCHER>"
    )
}

struct Fake {
    vouchers: Vec<(&'static str, String)>,
}

impl TallyTransport for Fake {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        if let (Some(from), Some(to)) = (
            between(xml_request, "SVFROMDATE"),
            between(xml_request, "SVTODATE"),
        ) {
            let body: String = self
                .vouchers
                .iter()
                .filter(|(day, _)| *day >= from && *day <= to)
                .map(|(_, xml)| xml.as_str())
                .collect();
            return Ok(wrap(&body));
        }
        let id = between(xml_request, "ID").unwrap_or_default();
        let body = match id {
            "LedgerlyLedgers" => ledgers(),
            "LedgerlyUnits" => UNITS.to_owned(),
            "LedgerlyStockGroups" => STOCK_GROUPS.to_owned(),
            "LedgerlyGodowns" => GODOWNS.to_owned(),
            "LedgerlyCostCategories" => COST_CATEGORIES.to_owned(),
            "LedgerlyCostCentres" => COST_CENTRES.to_owned(),
            "LedgerlyStockItems" => STOCK_ITEMS.to_owned(),
            "LedgerlyVoucherTypes" => VOUCHER_TYPES.to_owned(),
            _ => String::new(),
        };
        Ok(wrap(&body))
    }
}

fn committed(out: Result<Outcome<ImportSummary>, ApiError>) -> ImportSummary {
    match out {
        Ok(Outcome::Value(summary)) => summary,
        other => panic!("expected a committed import, got {other:?}"),
    }
}

fn books(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("books unsupported: {u:?}"),
    }
}

fn rupees(r: i64) -> Paise {
    Paise::new(r * 100)
}

#[test]
fn the_pull_imports_inventory_and_cost_masters_and_party_details() {
    let (_dir, mut api) = setup();
    let fake = Fake {
        vouchers: Vec::new(),
    };
    let summary = committed(api.import_tally_with(&fake, "Test Traders", &CancelToken::new()));
    assert!(
        !summary
            .warnings
            .iter()
            .any(|w| w.contains("not supported yet")),
        "{:?}",
        summary.warnings
    );
    let b = books(&api);
    let m = &b.masters;
    let unit = |s: &str| m.units.values().find(|u| u.symbol == s).unwrap();
    let (nos, doz) = (unit("nos"), unit("Doz"));
    // derived: 1 Doz = 12 nos (BASEUNITS = CONVERSION x ADDITIONALUNITS).
    assert_eq!(
        unit("Doz of 12 nos").kind,
        UnitKind::Compound {
            first: doz.id,
            factor: Decimal::from(12),
            second: nos.id,
        }
    );
    // The export's Main Location is the company's own: one godown of that name, with the
    // export's identity.
    let main: Vec<_> = m
        .godowns
        .values()
        .filter(|g| g.name == "Main Location")
        .collect();
    assert_eq!(main.len(), 1);
    assert_eq!(main[0].id, MAIN_LOCATION);
    assert_eq!(main[0].tally.as_ref().unwrap().guid, "gd-main");
    let factory = m.godowns.values().find(|g| g.name == "Factory").unwrap().id;
    let category = m.cost_categories.values().next().unwrap();
    let centre = m.cost_centres.values().next().unwrap();
    assert_eq!(
        (centre.name.as_str(), centre.category),
        ("Mumbai Branch", category.id)
    );
    let item = |name: &str| m.stock_items.values().find(|i| i.name == name).unwrap();
    // derived: Primary Batch is no batch; 12250.00 / 25 = 490, the rate given.
    assert_eq!(
        item("Sony Television 14 inches").opening,
        vec![OpeningStock {
            godown: MAIN_LOCATION,
            batch: None,
            qty: Qty(Decimal::from(25)),
            rate: Rate(Decimal::from(490)),
        }]
    );
    let samsung = item("Samsung DVD Player");
    let apr = m.batches.values().find(|x| x.name == "Apr2016").unwrap();
    assert_eq!(apr.item, samsung.id);
    assert!(samsung.batches_enabled);
    assert_eq!(
        samsung.opening,
        vec![OpeningStock {
            godown: factory,
            batch: Some(apr.id),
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
    assert_eq!(party.state, StateCode::new(29).ok());
}

#[test]
fn the_pull_imports_an_item_invoice_and_a_purchase_into_a_new_batch() {
    let (_dir, mut api) = setup();
    let fake = Fake {
        vouchers: vec![("20260501", invoice("Apr2016")), ("20260502", purchase())],
    };
    committed(api.import_tally_with(&fake, "Test Traders", &CancelToken::new()));
    let b = books(&api);
    let m = &b.masters;
    let ledger = |name: &str| m.ledgers.values().find(|l| l.name == name).unwrap().id;
    let sale = b
        .vouchers
        .values()
        .find(|v| v.tally.as_ref().unwrap().guid == "v-inv")
        .unwrap();
    assert_eq!(sale.mode, VoucherMode::ItemInvoice);
    // derived: Dr 21546 = Cr 900 + 2646 + 15000 + 3000; one Sales line per item.
    let lines: Vec<_> = sale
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
        sale.ledger_lines[4].cost,
        vec![CostAllocation {
            category: m.cost_categories.values().next().unwrap().id,
            centre: m.cost_centres.values().next().unwrap().id,
            amount: rupees(3_000),
        }]
    );
    let may = m.batches.values().find(|x| x.name == "May2026").unwrap();
    let bought = b
        .vouchers
        .values()
        .find(|v| v.tally.as_ref().unwrap().guid == "v-pur")
        .unwrap();
    assert_eq!(bought.inventory_lines[0].godowns[0].batch, Some(may.id));
    assert_eq!(bought.inventory_lines[0].godowns[0].godown, MAIN_LOCATION);
    // derived: two lines out of the sale, one in from the purchase.
    assert_eq!(b.stock_moves.len(), 3);
}

#[test]
fn a_sale_from_a_batch_never_received_refuses_the_pull_and_commits_nothing() {
    let (_dir, mut api) = setup();
    let fake = Fake {
        vouchers: vec![("20260501", invoice("Jun2026"))],
    };
    match api.import_tally_with(&fake, "Test Traders", &CancelToken::new()) {
        Ok(Outcome::Unsupported(u)) => assert!(u.what.contains("Jun2026"), "{u:?}"),
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert!(books(&api).masters.stock_items.is_empty());
}

/// A cancelled item invoice: the books do not carry the stock effect of a cancelled voucher (it
/// is not documented), so the pull is refused before anything is committed rather than leaving a
/// company that cannot be opened.
#[test]
fn a_voucher_whose_stock_the_books_refuse_refuses_the_pull() {
    let (_dir, mut api) = setup();
    let cancelled = invoice("Apr2016").replace(
        "<ISCANCELLED>No</ISCANCELLED>",
        "<ISCANCELLED>Yes</ISCANCELLED>",
    );
    let fake = Fake {
        vouchers: vec![("20260501", cancelled)],
    };
    match api.import_tally_with(&fake, "Test Traders", &CancelToken::new()) {
        Ok(Outcome::Unsupported(u)) => {
            assert!(u.what.contains("Sales voucher 1 dated 2026-05-01"), "{u:?}");
            assert!(u.reason.contains("cancelled"), "{u:?}");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert!(books(&api).vouchers.is_empty());
}

/// The engine accepts what the pull wrote: the imported item invoice and stock item can be altered
/// through the ordinary commands, which run every voucher and master check.
#[test]
fn the_engine_accepts_the_pulled_invoice_and_item_when_they_are_altered() {
    let (_dir, mut api) = setup();
    let fake = Fake {
        vouchers: vec![("20260501", invoice("Apr2016")), ("20260502", purchase())],
    };
    committed(api.import_tally_with(&fake, "Test Traders", &CancelToken::new()));
    let b = books(&api);
    let mut sale = b
        .vouchers
        .values()
        .find(|v| v.tally.as_ref().unwrap().guid == "v-inv")
        .unwrap()
        .clone();
    "Altered after the pull".clone_into(&mut sale.narration);
    match api.execute(Command::AlterVoucher(sale)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("the engine refused the pulled invoice: {u:?}"),
    }
    let mut item = b
        .masters
        .stock_items
        .values()
        .find(|i| i.name == "Samsung DVD Player")
        .unwrap()
        .clone();
    item.aliases.push("DVD".to_owned());
    match api.execute(Command::AlterStockItem(item)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("the engine refused the pulled item: {u:?}"),
    }
    assert_eq!(
        books(&api)
            .vouchers
            .values()
            .find(|v| v.tally.as_ref().unwrap().guid == "v-inv")
            .unwrap()
            .narration,
        "Altered after the pull"
    );
}
