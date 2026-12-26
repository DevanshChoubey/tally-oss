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
    let dir = tempfile::tempdir().unwrap();
    let api = Api::create(&dir.path().join("company.ledgerly"), &company(), clock()).unwrap();
    (dir, api)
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
    ledgers: String,
    stock_items: String,
}

fn fake(vouchers: Vec<(&'static str, String)>) -> Fake {
    Fake {
        vouchers,
        ledgers: ledgers(),
        stock_items: STOCK_ITEMS.to_owned(),
    }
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
            "LedgerlyLedgers" => self.ledgers.clone(),
            "LedgerlyUnits" => UNITS.to_owned(),
            "LedgerlyStockGroups" => STOCK_GROUPS.to_owned(),
            "LedgerlyGodowns" => GODOWNS.to_owned(),
            "LedgerlyCostCategories" => COST_CATEGORIES.to_owned(),
            "LedgerlyCostCentres" => COST_CENTRES.to_owned(),
            "LedgerlyStockItems" => self.stock_items.clone(),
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
    let fake = fake(Vec::new());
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
    let fake = fake(vec![
        ("20260501", invoice("Apr2016")),
        ("20260502", purchase()),
    ]);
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
fn a_sale_from_a_batch_never_received_is_left_out_by_name() {
    let (_dir, mut api) = setup();
    let fake = fake(vec![("20260501", invoice("Jun2026"))]);
    // derived (round s111; the whole pull was refused before): the masters come in, the sale does not.
    let summary = committed(api.import_tally_with(&fake, "Test Traders", &CancelToken::new()));
    assert_eq!(summary.left_out.len(), 1, "{summary}");
    assert!(summary.left_out[0].reason.contains("Jun2026"), "{summary}");
    let b = books(&api);
    assert!(!b.masters.stock_items.is_empty());
    assert!(b.vouchers.is_empty());
}

/// A cancelled item invoice: the books give a cancelled voucher no quantity and no value (round
/// s96, the Day Book page <https://help.tallysolutions.com/tally/day-book-tally/>, read 2026-12-20:
/// the entry is kept with its number intact; it is silent on stock). Before that round the books
/// refused the pull; now it is committed as a cancelled voucher and moves no stock.
#[test]
fn a_cancelled_item_invoice_is_pulled_and_moves_no_stock() {
    let (_dir, mut api) = setup();
    let cancelled = invoice("Apr2016").replace(
        "<ISCANCELLED>No</ISCANCELLED>",
        "<ISCANCELLED>Yes</ISCANCELLED>",
    );
    let fake = fake(vec![("20260501", cancelled)]);
    committed(api.import_tally_with(&fake, "Test Traders", &CancelToken::new()));
    let held = books(&api);
    assert_eq!(held.vouchers.len(), 1);
    assert!(
        held.vouchers
            .values()
            .all(|v| v.status == ledgerly_model::VoucherStatus::Cancelled)
    );
    assert_eq!(held.stock_moves.len(), 0);
}

/// The engine accepts what the pull wrote: the imported item invoice and stock item can be altered
/// through the ordinary commands, which run every voucher and master check.
#[test]
fn the_engine_accepts_the_pulled_invoice_and_item_when_they_are_altered() {
    let (_dir, mut api) = setup();
    let fake = fake(vec![
        ("20260501", invoice("Apr2016")),
        ("20260502", purchase()),
    ]);
    committed(api.import_tally_with(&fake, "Test Traders", &CancelToken::new()));
    let b = books(&api);
    let mut sale = b
        .vouchers
        .values()
        .find(|v| v.tally.as_ref().unwrap().guid == "v-inv")
        .unwrap()
        .clone();
    sale.narration = "Altered after the pull".into();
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
            .narration
            .as_ref(),
        "Altered after the pull"
    );
}

// ---------------------------------------------------------------------------------------------
// Pulling again into a company that was pulled before
//
// The other program's own import matches a voucher by its GUID: with "Overwrite voucher when a
// voucher with same GUID exists" set, "the existing voucher gets overwritten"
// (<https://help.tallysolutions.com/import-data-faq/>, read 2026-11-27), and a master already in
// the company is replaced under "Modify with new data"
// (<https://help.tallysolutions.com/import-data-from-xml-json/>, read 2026-11-28). A pull again
// does both by GUID, which every exported object carries: an object that has not changed gives no
// event, a changed one is altered in place (its id kept), a new one is created. Expected values
// are `derived`.
// ---------------------------------------------------------------------------------------------

fn both() -> Vec<(&'static str, String)> {
    vec![("20260501", invoice("Apr2016")), ("20260502", purchase())]
}

fn pulled_again(api: &mut Api, fake: &Fake) -> ImportSummary {
    committed(api.repull_tally_with(fake, "Test Traders", &CancelToken::new()))
}

fn refused_again(api: &mut Api, fake: &Fake) -> ledgerly_core::Unsupported {
    match api.repull_tally_with(fake, "Test Traders", &CancelToken::new()) {
        Ok(Outcome::Unsupported(u)) => u,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn pulling_the_same_export_again_commits_nothing_and_leaves_the_books_as_they_were() {
    let (_dir, mut api) = setup();
    let mut first = fake(both());
    // An opening balance, which the pull sets on the ledger after mapping it.
    first.ledgers = first.ledgers.replace(
        "<NAME>Purchase</NAME><PARENT>Purchase Accounts</PARENT>\
         <OPENINGBALANCE>0</OPENINGBALANCE>",
        "<NAME>Purchase</NAME><PARENT>Purchase Accounts</PARENT>\
         <OPENINGBALANCE>-500.00</OPENINGBALANCE>",
    );
    committed(api.import_tally_with(&first, "Test Traders", &CancelToken::new()));
    let before = books(&api);
    let again = pulled_again(&mut api, &first);
    // derived: every object in the export has the GUID and the content it had.
    assert_eq!(again.events, 0, "{again:?}");
    assert_eq!(books(&api), before);
    let purchase = before
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Purchase")
        .unwrap();
    // derived: -500.00 is a debit of 500 (the pull's sign rule).
    assert_eq!(purchase.opening, SignedAmount::dr(rupees(500)));
}

#[test]
fn a_pull_again_alters_what_changed_and_creates_what_is_new_and_keeps_every_id() {
    let (dir, mut api) = setup();
    committed(api.import_tally_with(&fake(both()), "Test Traders", &CancelToken::new()));
    let before = books(&api);
    let renamed = |xml: &str| {
        xml.replace("NAME=\"Packing Charges\"", "NAME=\"Packing Forwarding\"")
            .replace(
                "<NAME>Packing Charges</NAME>",
                "<NAME>Packing Forwarding</NAME>",
            )
            .replace(
                "<LEDGERNAME>Packing Charges</LEDGERNAME>",
                "<LEDGERNAME>Packing Forwarding</LEDGERNAME>",
            )
    };
    let changed_invoice = renamed(&invoice("Apr2016")).replace(
        "<VOUCHERNUMBER>1</VOUCHERNUMBER>",
        "<VOUCHERNUMBER>1</VOUCHERNUMBER><NARRATION>Corrected in the other program</NARRATION>",
    );
    let mut second = fake(vec![
        ("20260501", changed_invoice),
        ("20260502", purchase()),
    ]);
    second.ledgers = renamed(&second.ledgers);
    second.stock_items.push_str(
        "<STOCKITEM NAME=\"LG Monitor\" RESERVEDNAME=\"\"><GUID>si-lg</GUID>\
         <ALTERID>30</ALTERID><NAME>LG Monitor</NAME><PARENT>Electronics</PARENT>\
         <BASEUNITS>nos</BASEUNITS></STOCKITEM>",
    );
    let again = pulled_again(&mut api, &second);
    // derived: one ledger renamed, one voucher with a new narration, one new item.
    assert_eq!(again.events, 3, "{again:?}");
    let after = books(&api);
    let id_of = |b: &Books, guid: &str| {
        b.masters
            .ledgers
            .values()
            .find(|l| l.tally.as_ref().is_some_and(|t| t.guid == guid))
            .map(|l| (l.id, l.name.clone()))
            .unwrap()
    };
    let (old_id, old_name) = id_of(&before, "l-Packing Charges");
    let (new_id, new_name) = id_of(&after, "l-Packing Charges");
    assert_eq!((old_id, old_name.as_str()), (new_id, "Packing Charges"));
    assert_eq!(new_name, "Packing Forwarding");
    for ledger in before.masters.ledgers.values() {
        assert!(after.masters.ledgers.contains_key(&ledger.id));
    }
    let sale = |b: &Books| {
        b.vouchers
            .values()
            .find(|v| v.tally.as_ref().unwrap().guid == "v-inv")
            .unwrap()
            .clone()
    };
    assert_eq!(sale(&after).id, sale(&before).id);
    assert_eq!(&*sale(&after).narration, "Corrected in the other program");
    assert_eq!(after.vouchers.len(), 2);
    let lg = after
        .masters
        .stock_items
        .values()
        .find(|i| i.name == "LG Monitor")
        .unwrap();
    assert!(!before.masters.stock_items.contains_key(&lg.id));
    // The file reopens to the same books.
    let path = dir.path().join("company.ledgerly");
    drop(api);
    let reopened = Api::open(&path).unwrap();
    assert_eq!(books(&reopened), after);
}

#[test]
fn a_ledger_named_like_one_in_the_books_but_with_another_guid_is_refused() {
    let (_dir, mut api) = setup();
    committed(api.import_tally_with(&fake(both()), "Test Traders", &CancelToken::new()));
    let before = books(&api);
    let mut second = fake(both());
    second.ledgers = second
        .ledgers
        .replace("<GUID>l-VAT</GUID>", "<GUID>l-VAT-2</GUID>");
    let refusal = refused_again(&mut api, &second);
    assert!(refusal.what.contains("VAT"), "{refusal:?}");
    assert_eq!(books(&api), before);
}

#[test]
fn what_the_export_no_longer_holds_is_kept_with_a_warning_and_local_masters_stay() {
    let (_dir, mut api) = setup();
    committed(api.import_tally_with(&fake(both()), "Test Traders", &CancelToken::new()));
    let b = books(&api);
    let group = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Sales")
        .unwrap()
        .group;
    let local = ledgerly_model::Ledger {
        ineligible_itc: None,
        id: ledgerly_core::LedgerId(100),
        name: "Made here".to_owned(),
        aliases: Vec::new(),
        group,
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    };
    match api.execute(Command::CreateLedger(local)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let before = books(&api);
    let again = pulled_again(&mut api, &fake(vec![("20260501", invoice("Apr2016"))]));
    assert_eq!(again.events, 0, "{again:?}");
    assert!(
        again
            .warnings
            .iter()
            .any(|w| w.contains("P-1") && w.contains("kept")),
        "{:?}",
        again.warnings
    );
    assert_eq!(books(&api), before);
}

#[test]
fn a_pull_again_that_would_change_a_locked_voucher_is_refused() {
    let (_dir, mut api) = setup();
    committed(api.import_tally_with(&fake(both()), "Test Traders", &CancelToken::new()));
    match api
        .execute(Command::LockPeriod(date!(2026 - 05 - 31)))
        .unwrap()
    {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let before = books(&api);
    let changed = invoice("Apr2016").replace(
        "<VOUCHERNUMBER>1</VOUCHERNUMBER>",
        "<VOUCHERNUMBER>1</VOUCHERNUMBER><NARRATION>Changed</NARRATION>",
    );
    let refusal = refused_again(
        &mut api,
        &fake(vec![("20260501", changed), ("20260502", purchase())]),
    );
    assert!(refusal.what.contains("2026-05-01"), "{refusal:?}");
    assert!(refusal.reason.contains("locked"), "{refusal:?}");
    assert_eq!(books(&api), before);
}

#[test]
fn a_pull_again_into_a_company_that_was_never_pulled_is_refused() {
    let (_dir, mut api) = setup();
    let refusal = refused_again(&mut api, &fake(both()));
    assert!(refusal.reason.contains("pulled"), "{refusal:?}");
    assert!(books(&api).vouchers.is_empty());
}

/// The same export with every GUID changed, as another company of the other program would give.
struct OtherCompany(Fake);

impl TallyTransport for OtherCompany {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        Ok(self.0.post(xml_request)?.replace("<GUID>", "<GUID>other-"))
    }
}

#[test]
fn a_pull_again_from_another_company_is_refused() {
    let (_dir, mut api) = setup();
    committed(api.import_tally_with(&fake(both()), "Test Traders", &CancelToken::new()));
    let before = books(&api);
    let other = OtherCompany(fake(both()));
    match api.repull_tally_with(&other, "Test Traders", &CancelToken::new()) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("another company"), "{u:?}"),
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert_eq!(books(&api), before);
}

/// A company made with the predefined Cash and Profit & Loss A/c: the first pull puts the export's
/// Cash in the predefined one's place and keeps the predefined Profit & Loss A/c (the export has
/// none). Pulling the same export again changes nothing.
#[test]
fn pulling_again_into_a_company_made_with_the_predefined_ledgers_commits_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let mut api = match Api::create_company(&path, &company(), clock()).unwrap() {
        Outcome::Value(api) => api,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let mut export = fake(both());
    export.ledgers.push_str(&ledger("Cash", "Cash-in-Hand", ""));
    committed(api.import_tally_with(&export, "Test Traders", &CancelToken::new()));
    let before = books(&api);
    let again = pulled_again(&mut api, &export);
    // derived: nothing in the export changed.
    assert_eq!(again.events, 0, "{again:?}");
    assert_eq!(books(&api), before);
    drop(api);
    assert_eq!(books(&Api::open(&path).unwrap()), before);
}

/// A new voucher type of the export named like one of the books' default types but with another
/// base kind is refused, as the first pull refuses it.
#[test]
fn a_new_voucher_type_named_like_a_default_type_with_another_kind_is_refused() {
    let (_dir, mut api) = setup();
    committed(api.import_tally_with(&fake(both()), "Test Traders", &CancelToken::new()));
    let before = books(&api);
    let export = VoucherTypeAdded(fake(both()));
    match api.repull_tally_with(&export, "Test Traders", &CancelToken::new()) {
        Ok(Outcome::Unsupported(u)) => assert!(u.what.contains("Journal"), "{u:?}"),
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert_eq!(books(&api), before);
}

/// The export with a voucher type `Journal` based on Sales.
struct VoucherTypeAdded(Fake);

impl TallyTransport for VoucherTypeAdded {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        let body = self.0.post(xml_request)?;
        if between(xml_request, "ID") == Some("LedgerlyVoucherTypes") {
            return Ok(body.replace(
                "</COLLECTION>",
                "<VOUCHERTYPE NAME=\"Journal\" RESERVEDNAME=\"\"><GUID>vt-j</GUID>\
                 <ALTERID>40</ALTERID><NAME>Journal</NAME><PARENT>Sales</PARENT></VOUCHERTYPE>\
                 </COLLECTION>",
            ));
        }
        Ok(body)
    }
}

// ---------------------------------------------------------------------------------------------
// Checking the books against the other program's own figures
//
// Provenance. The Trial Balance response copies the shape of the help's "Gathering Reports"
// sample (<https://help.tallysolutions.com/sample-xml/>, read 2026-11-28): `DSPACCNAME/DSPDISPNAME`
// then `DSPACCINFO` with `DSPCLDRAMT/DSPCLDRAMTA` (a debit, written negative, as the sample's
// "-43092.00" for Current Assets) and `DSPCLCRAMT/DSPCLCRAMTA` (a credit). The closing balances
// come from a collection of ledgers and stock items fetching `ClosingBalance` (a documented method
// of both objects, TDL reference appendix, read 2026-11-28), in the master export shape above; an
// amount is negative for a debit as `OPENINGBALANCE` is. Expected values are `derived`: the books
// hold the two vouchers of `both()`, so for 2026-27 ABC Company Limited is Dr 21546 - 6000 = 15546,
// Sales Cr 15000 + 3000 = 18000, Packing Charges Cr 900, VAT Cr 2646, Purchase Dr 6000; Sony
// 25 - 1 = 24 nos and Samsung 10 - 1 + 2 = 11 nos.
// ---------------------------------------------------------------------------------------------

fn tb_row(name: &str, debit: &str, credit: &str) -> String {
    format!(
        "<DSPACCNAME><DSPDISPNAME>{name}</DSPDISPNAME></DSPACCNAME><DSPACCINFO>\
         <DSPCLDRAMT><DSPCLDRAMTA>{debit}</DSPCLDRAMTA></DSPCLDRAMT>\
         <DSPCLCRAMT><DSPCLCRAMTA>{credit}</DSPCLCRAMTA></DSPCLCRAMT></DSPACCINFO>"
    )
}

fn closing(tag: &str, name: &str, guid: &str, value: &str) -> String {
    format!(
        "<{tag} NAME=\"{name}\" RESERVEDNAME=\"\"><GUID>{guid}</GUID><ALTERID>1</ALTERID>\
         <NAME>{name}</NAME><CLOSINGBALANCE>{value}</CLOSINGBALANCE></{tag}>"
    )
}

/// The export of `both()` and the other program's figures for 2026-27, with the Sales ledger and
/// so Sales Accounts shown as Cr 17000 instead of 18000, and Sony as 23 nos instead of 24. Its
/// ledger closings add up to its own trial balance rows, as one program's figures do. With
/// `sales` the Sales ledger alone is given another closing balance.
struct WithFigures(Fake, &'static str);

impl TallyTransport for WithFigures {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        match between(xml_request, "ID") {
            Some("Trial Balance") => Ok(format!(
                "<ENVELOPE>{}</ENVELOPE>",
                [
                    tb_row("Current Assets", "-15546.00", ""),
                    tb_row("Current Liabilities", "", "2646.00"),
                    tb_row("Sales Accounts", "", "17000.00"),
                    tb_row("Purchase Accounts", "-6000.00", ""),
                    tb_row("Indirect Incomes", "", "900.00"),
                ]
                .concat()
            )),
            Some("LedgerlyLedgerClosing") => Ok(wrap(
                &[
                    closing(
                        "LEDGER",
                        "ABC Company Limited",
                        "l-ABC Company Limited",
                        "-15546.00",
                    ),
                    closing("LEDGER", "Sales", "l-Sales", self.1),
                    closing("LEDGER", "Purchase", "l-Purchase", "-6000.00"),
                    closing("LEDGER", "Packing Charges", "l-Packing Charges", "900.00"),
                    closing("LEDGER", "VAT", "l-VAT", "2646.00"),
                ]
                .concat(),
            )),
            Some("LedgerlyStockItemClosing") => Ok(wrap(
                &[
                    closing(
                        "STOCKITEM",
                        "Sony Television 14 inches",
                        "si-sony",
                        " 23 nos",
                    ),
                    closing("STOCKITEM", "Samsung DVD Player", "si-sams", " 11 nos"),
                ]
                .concat(),
            )),
            _ => self.0.post(xml_request),
        }
    }
}

/// The printed check: it is a PDF, and the text drawn on its pages, one item a line.
fn printed_text(
    api: &Api,
    check: &ledgerly_tally_bridge::migration_check::MigrationCheck,
) -> String {
    let printed = api
        .print_migration_check(check, &ledgerly_print::setup::PrintSetup::default())
        .unwrap()
        .value()
        .unwrap();
    assert!(printed.pdf.starts_with(b"%PDF"));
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
    drawn.join("\n")
}

/// The books of `both()` pulled, then checked against [`WithFigures`] with Sales at Cr 17000.
fn checked_with_figures() -> (
    tempfile::TempDir,
    Api,
    ledgerly_tally_bridge::migration_check::MigrationCheck,
) {
    let (dir, mut api) = setup();
    committed(api.import_tally_with(&fake(both()), "Test Traders", &CancelToken::new()));
    let figures = WithFigures(fake(both()), "17000.00");
    let check = match api
        .check_tally_with(&figures, "Test Traders", &CancelToken::new())
        .unwrap()
    {
        Outcome::Value(check) => check,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    (dir, api, check)
}

#[test]
fn the_check_lists_every_figure_against_the_other_programs_and_names_each_difference() {
    use ledgerly_tally_bridge::reconcile::{LineStatus, SectionStatus};
    let (_dir, _api, check) = checked_with_figures();
    assert_eq!(check.periods.len(), 1);
    let year = &check.periods[0];
    assert_eq!(
        (year.period.from(), year.period.to()),
        (date!(2026 - 04 - 01), date!(2027 - 03 - 31))
    );
    let status = |lines: &[ledgerly_tally_bridge::reconcile::ReconLine], label: &str| {
        lines
            .iter()
            .find(|l| l.label == label)
            .unwrap_or_else(|| panic!("no line {label} in {lines:?}"))
            .status
            .clone()
    };
    assert_eq!(year.trial_balance.status, SectionStatus::Compared);
    // derived: ours Cr 18000 minus theirs Cr 17000.
    assert_eq!(
        status(&year.trial_balance.lines, "Sales Accounts"),
        LineStatus::Differs {
            debit_difference: Paise::ZERO,
            credit_difference: rupees(1_000),
        }
    );
    assert_eq!(
        status(&year.trial_balance.lines, "Current Assets"),
        LineStatus::Match
    );
    // derived: ours Cr 18000 minus theirs Cr 17000, as in the trial balance.
    assert_eq!(
        status(&year.profit_loss.lines, "Sales"),
        LineStatus::Differs {
            debit_difference: Paise::ZERO,
            credit_difference: rupees(1_000),
        }
    );
    for label in ["Purchase", "Packing Charges"] {
        assert_eq!(status(&year.profit_loss.lines, label), LineStatus::Match);
    }
    for label in ["ABC Company Limited", "VAT"] {
        assert_eq!(status(&year.balance_sheet.lines, label), LineStatus::Match);
    }
    assert!(
        !year.profit_loss.lines.iter().any(|l| l.label == "VAT"),
        "{:?}",
        year.profit_loss.lines
    );
    assert_eq!(
        status(&year.outstanding.lines, "ABC Company Limited"),
        LineStatus::Match
    );
    assert_eq!(year.outstanding.lines.len(), 1);
    assert!(!check.is_green());
}

#[test]
fn the_check_compares_stock_quantities_and_shows_and_prints_every_difference() {
    let (_dir, api, check) = checked_with_figures();
    let year = &check.periods[0];
    let item = |name: &str| year.stock.lines.iter().find(|l| l.label == name).unwrap();
    assert_eq!(
        (
            item("Samsung DVD Player").ours,
            item("Samsung DVD Player").theirs
        ),
        (Some(Decimal::from(11)), Some(Decimal::from(11)))
    );
    assert_eq!(
        (
            item("Sony Television 14 inches").ours,
            item("Sony Television 14 inches").theirs
        ),
        (Some(Decimal::from(24)), Some(Decimal::from(23)))
    );
    assert!(!item("Sony Television 14 inches").matches());
    assert!(!check.is_green());
    // Every difference is in the text the screen shows and the printed report.
    let text = check.to_string();
    assert!(text.contains("Sales Accounts"), "{text}");
    assert!(text.contains("Sony Television 14 inches"), "{text}");
    assert!(text.contains("not compared"), "{text}");
    let drawn = printed_text(&api, &check);
    for part in [
        "Check against the other program",
        "Sales Accounts",
        "Cr 17,000.00",
        "credit differs by 1,000.00",
        "Sony Television 14 inches",
        "23 nos",
        "GSTR-1",
    ] {
        assert!(drawn.contains(part), "{part} not printed in {drawn}");
    }
}

/// Figures that cannot all be compared: an amount that is not a number, a ledger and an item
/// the books do not hold, a quantity in another unit, and an item left out.
struct OddFigures(Fake);

impl TallyTransport for OddFigures {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        match between(xml_request, "ID") {
            Some("Trial Balance") => Ok("<ENVELOPE></ENVELOPE>".to_owned()),
            Some("LedgerlyLedgerClosing") => Ok(wrap(
                &[
                    closing("LEDGER", "Sales", "l-Sales", "eighteen thousand"),
                    closing("LEDGER", "Ghost Traders", "l-ghost", "-10.00"),
                ]
                .concat(),
            )),
            Some("LedgerlyStockItemClosing") => Ok(wrap(
                &[
                    closing("STOCKITEM", "Samsung DVD Player", "si-sams", " 1 Doz"),
                    closing("STOCKITEM", "Bose Speaker", "si-bose", " 4 nos"),
                ]
                .concat(),
            )),
            _ => self.0.post(xml_request),
        }
    }
}

#[test]
fn what_cannot_be_compared_is_listed_as_such_and_never_compared_against_zero() {
    use ledgerly_tally_bridge::migration_check::StockStatus;
    use ledgerly_tally_bridge::reconcile::LineStatus;
    let (_dir, mut api) = setup();
    committed(api.import_tally_with(&fake(both()), "Test Traders", &CancelToken::new()));
    let check = match api
        .check_tally_with(
            &OddFigures(fake(both())),
            "Test Traders",
            &CancelToken::new(),
        )
        .unwrap()
    {
        Outcome::Value(check) => check,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let year = &check.periods[0];
    let find = |lines: &[ledgerly_tally_bridge::reconcile::ReconLine], label: &str| {
        lines
            .iter()
            .find(|l| l.label == label)
            .unwrap_or_else(|| panic!("no line {label} in {lines:?}"))
            .clone()
    };
    // An unreadable amount keeps no side: listed as unreadable, never as a zero.
    let sales = find(&year.profit_loss.lines, "Sales");
    assert!(
        matches!(sales.status, LineStatus::Unreadable { .. }),
        "{sales:?}"
    );
    assert_eq!(sales.theirs, None);
    assert_eq!(
        find(&year.unplaced.lines, "Ghost Traders").status,
        LineStatus::NotInOurBooks
    );
    // derived: ours hold Purchase Dr 6000 and the other program's list leaves it out.
    assert_eq!(
        find(&year.profit_loss.lines, "Purchase").status,
        LineStatus::OnlyInOurs
    );
    // Our trial balance has rows the empty report does not account for.
    assert!(
        year.trial_balance
            .lines
            .iter()
            .all(|l| l.status == LineStatus::OnlyInOurs),
        "{:?}",
        year.trial_balance.lines
    );
    let item = |name: &str| year.stock.lines.iter().find(|l| l.label == name).unwrap();
    assert!(
        matches!(
            item("Samsung DVD Player").status,
            StockStatus::Unreadable { .. }
        ),
        "{:?}",
        item("Samsung DVD Player")
    );
    assert_eq!(item("Samsung DVD Player").theirs, None);
    assert_eq!(item("Bose Speaker").status, StockStatus::NotInOurBooks);
    // derived: Sony 25 - 1 = 24 nos held, and the other program does not list it.
    assert_eq!(
        item("Sony Television 14 inches").status,
        StockStatus::OnlyInOurs
    );
    assert_eq!(
        item("Sony Television 14 inches").ours,
        Some(Decimal::from(24))
    );
    assert!(!check.is_green());
}

/// The other program refuses the Trial Balance request.
struct RefusesReports(Fake);

impl TallyTransport for RefusesReports {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        match between(xml_request, "ID") {
            Some("Trial Balance") => Ok("<ENVELOPE><HEADER><VERSION>1</VERSION>\
                 <STATUS>0</STATUS></HEADER><BODY><DATA><LINEERROR>Could not find Report\
                 </LINEERROR></DATA></BODY></ENVELOPE>"
                .to_owned()),
            _ => self.0.post(xml_request),
        }
    }
}

#[test]
fn a_refused_request_stops_the_check_with_the_other_programs_message_and_changes_nothing() {
    let (_dir, mut api) = setup();
    committed(api.import_tally_with(&fake(both()), "Test Traders", &CancelToken::new()));
    let before = books(&api);
    let err = api
        .check_tally_with(
            &RefusesReports(fake(both())),
            "Test Traders",
            &CancelToken::new(),
        )
        .unwrap_err();
    assert!(
        matches!(err, ApiError::Check(_)) && err.to_string().contains("Could not find Report"),
        "{err}"
    );
    assert_eq!(books(&api), before);
}

/// Closing-balance answers whose masters carry no `CLOSINGBALANCE` element at all.
struct NoClosingField(Fake);

impl TallyTransport for NoClosingField {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        let bare = |tag: &str, name: &str, guid: &str| {
            format!(
                "<{tag} NAME=\"{name}\" RESERVEDNAME=\"\"><GUID>{guid}</GUID><ALTERID>1</ALTERID>\
                 <NAME>{name}</NAME></{tag}>"
            )
        };
        match between(xml_request, "ID") {
            Some("Trial Balance") => Ok("<ENVELOPE></ENVELOPE>".to_owned()),
            Some("LedgerlyLedgerClosing") => Ok(wrap(&bare("LEDGER", "Sales", "l-Sales"))),
            Some("LedgerlyStockItemClosing") => Ok(wrap(&bare(
                "STOCKITEM",
                "Sony Television 14 inches",
                "si-sony",
            ))),
            _ => self.0.post(xml_request),
        }
    }
}

#[test]
fn an_answer_without_the_closing_balance_field_is_unreadable_not_zero() {
    use ledgerly_tally_bridge::migration_check::StockStatus;
    use ledgerly_tally_bridge::reconcile::LineStatus;
    let (_dir, mut api) = setup();
    committed(api.import_tally_with(&fake(both()), "Test Traders", &CancelToken::new()));
    let check = match api
        .check_tally_with(
            &NoClosingField(fake(both())),
            "Test Traders",
            &CancelToken::new(),
        )
        .unwrap()
    {
        Outcome::Value(check) => check,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let year = &check.periods[0];
    let sales = year
        .profit_loss
        .lines
        .iter()
        .find(|l| l.label == "Sales")
        .unwrap();
    assert!(
        matches!(sales.status, LineStatus::Unreadable { .. }),
        "{sales:?}"
    );
    let sony = year
        .stock
        .lines
        .iter()
        .find(|l| l.label == "Sony Television 14 inches")
        .unwrap();
    assert!(
        matches!(sony.status, StockStatus::Unreadable { .. }),
        "{sony:?}"
    );
    assert_eq!(sony.theirs, None);
}

#[test]
fn ledger_closings_that_do_not_add_up_to_the_other_programs_own_trial_balance_are_not_compared() {
    use ledgerly_tally_bridge::reconcile::SectionStatus;
    let (_dir, mut api) = setup();
    committed(api.import_tally_with(&fake(both()), "Test Traders", &CancelToken::new()));
    // derived: its Sales ledger says Cr 18000 while its own Sales Accounts row says Cr 17000.
    let figures = WithFigures(fake(both()), "18000.00");
    let check = match api
        .check_tally_with(&figures, "Test Traders", &CancelToken::new())
        .unwrap()
    {
        Outcome::Value(check) => check,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let year = &check.periods[0];
    for section in [
        &year.balance_sheet,
        &year.profit_loss,
        &year.outstanding,
        &year.unplaced,
    ] {
        match &section.status {
            SectionStatus::Unsupported(u) => assert!(
                u.reason.contains("Sales Accounts") && u.reason.contains("Cr 18,000.00"),
                "{u:?}"
            ),
            other @ (SectionStatus::Compared
            | SectionStatus::NotSupplied
            | SectionStatus::Failed { .. }) => panic!("{other:?}"),
        }
        assert_eq!(
            section.lines,
            Vec::<ledgerly_tally_bridge::reconcile::ReconLine>::new()
        );
    }
    assert_eq!(year.trial_balance.status, SectionStatus::Compared);
    assert!(!check.is_green());
}

#[test]
fn after_the_first_year_every_ledger_is_compared_and_what_needs_the_stocks_value_is_not() {
    use ledgerly_tally_bridge::reconcile::{LineStatus, SectionStatus};
    let dir = tempfile::tempdir().unwrap();
    let later = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2027 - 05 - 10),
        time::Time::MIDNIGHT,
    ));
    let mut api = Api::create(&dir.path().join("company.ledgerly"), &company(), later).unwrap();
    committed(api.import_tally_with(&fake(both()), "Test Traders", &CancelToken::new()));
    let check = match api
        .check_tally_with(
            &WithFigures(fake(both()), "17000.00"),
            "Test Traders",
            &CancelToken::new(),
        )
        .unwrap()
    {
        Outcome::Value(check) => check,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    // derived: books begin 1 April 2026 and today is 10 May 2027, so 2026-27 and 2027-28.
    let got: Vec<_> = check
        .periods
        .iter()
        .map(|p| (p.period.from(), p.period.to()))
        .collect();
    assert_eq!(
        got,
        vec![
            (date!(2026 - 04 - 01), date!(2027 - 03 - 31)),
            (date!(2027 - 04 - 01), date!(2028 - 03 - 31)),
        ]
    );
    let second = &check.periods[1];
    assert!(
        matches!(second.trial_balance.status, SectionStatus::Unsupported(_)),
        "{:?}",
        second.trial_balance.status
    );
    // derived (round s110): 2027-28 has no voucher, so its Sales start and end at nil in our
    // books; the other program's answer here is the same Cr 17,000 for every period, so the line
    // differs by 0 - 17,000. (Before, our figure was both years' and nothing was compared.)
    assert_eq!(second.profit_loss.status, SectionStatus::Compared);
    let sales = second
        .profit_loss
        .lines
        .iter()
        .find(|l| l.label == "Sales")
        .unwrap();
    assert_eq!(
        sales.status,
        LineStatus::Differs {
            debit_difference: Paise::ZERO,
            credit_difference: rupees(-17_000),
        },
        "{sales:?}"
    );
    // The profit brought forward needs the value of the stock held on 31 March 2027.
    let brought = second
        .unplaced
        .lines
        .iter()
        .find(|l| l.label == "Profit & Loss A/c")
        .unwrap();
    assert!(
        matches!(brought.status, LineStatus::NotCompared { .. }),
        "{brought:?}"
    );
    assert_eq!(brought.ours, None);
    // derived: no voucher in 2027-28, so ABC Company Limited is still Dr 15546 and VAT Cr 2646.
    assert_eq!(second.balance_sheet.status, SectionStatus::Compared);
    for label in ["ABC Company Limited", "VAT"] {
        let line = second
            .balance_sheet
            .lines
            .iter()
            .find(|l| l.label == label)
            .unwrap();
        assert_eq!(line.status, LineStatus::Match, "{line:?}");
    }
    // The screen and the printout say why, and never name the other program.
    let text = format!("{check}\n{}", printed_text(&api, &check));
    assert!(
        text.contains("the value of that stock is not given to this check"),
        "{text}"
    );
    assert!(!text.to_lowercase().contains("tally"), "{text}");
}

#[test]
fn import_or_pull_again_imports_new_books_and_pulls_again_into_pulled_books_and_says_which() {
    let (_dir, mut api) = setup();
    let first = committed(api.import_or_pull_again_tally_with(
        &fake(both()),
        "Test Traders",
        &CancelToken::new(),
    ));
    assert!(!first.pulled_again);
    assert!(first.to_string().starts_with("Imported from"), "{first}");
    let again = committed(api.import_or_pull_again_tally_with(
        &fake(both()),
        "Test Traders",
        &CancelToken::new(),
    ));
    assert!(again.pulled_again);
    // derived: the same export a second time changes nothing, so nothing is committed or backed up.
    assert_eq!((again.events, again.backup.clone()), (0, None));
    let text = again.to_string();
    assert!(
        text.starts_with(
            "Pulled again from the other program's company \"Test Traders\": 0 changes committed."
        ),
        "{text}"
    );
}

#[test]
fn a_pull_again_that_commits_says_where_the_backup_is() {
    let (_dir, mut api) = setup();
    committed(api.import_tally_with(&fake(Vec::new()), "Test Traders", &CancelToken::new()));
    let again = committed(api.import_or_pull_again_tally_with(
        &fake(both()),
        "Test Traders",
        &CancelToken::new(),
    ));
    let backup = again.backup.clone().unwrap();
    let text = again.to_string();
    assert!(
        text.contains(&format!("A backup was taken first: {}", backup.display())),
        "{text}"
    );
}

#[test]
fn with_stock_the_net_profit_is_not_compared_says_why_and_does_not_count() {
    let (_dir, api, check) = checked_with_figures();
    let year = &check.periods[0];
    // derived: the books hold Sony and Samsung, and the other program's item closings are
    // quantities, so the profit's closing stock value cannot be had from it.
    assert_eq!(year.net_profit, None);
    let why = year
        .not_compared
        .iter()
        .find(|u| u.what.starts_with("Net profit"))
        .unwrap_or_else(|| panic!("{:?}", year.not_compared));
    assert!(why.reason.contains("stock"), "{why:?}");
    assert!(check.to_string().contains(&why.reason), "{check}");
    assert!(printed_text(&api, &check).contains("Net profit"));
    // derived: ABC's bills, 1 Dr 21546 and P-1 Cr 6000, leave Dr 15546 open, its closing in
    // the other program.
    let abc = &year.bill_wise.as_ref().unwrap().lines;
    assert_eq!(abc.len(), 1, "{abc:?}");
    assert_eq!(
        abc[0].status,
        ledgerly_tally_bridge::reconcile::LineStatus::Match
    );
}

/// Round s25: price lists, standard selling prices, bills of materials and a party's price level
/// are not in the pull (PARITY-GAPS), so a pull again keeps the ones entered here. Seen failing before the merge kept them: the pull again
/// altered the item and the party back to none.
#[test]
fn a_pull_again_keeps_the_price_lists_and_price_level_entered_here() {
    let (_dir, mut api) = setup();
    let first = fake(both());
    committed(api.import_tally_with(&first, "Test Traders", &CancelToken::new()));
    let pulled = books(&api);
    let mut item = pulled.masters.stock_items.values().next().unwrap().clone();
    item.prices = vec![ledgerly_model::PriceList {
        level: "Wholesale".to_owned(),
        applicable_from: date!(2026 - 04 - 01),
        slabs: vec![ledgerly_model::PriceSlab {
            from: None,
            less_than: None,
            rate: Rate(Decimal::from(100)),
            discount_percent: None,
        }],
    }];
    item.standard_prices = vec![ledgerly_model::StandardCost {
        from: date!(2026 - 04 - 01),
        rate: Rate(Decimal::from(90)),
    }];
    let other = pulled
        .masters
        .stock_items
        .keys()
        .copied()
        .find(|id| *id != item.id)
        .unwrap();
    item.boms = vec![ledgerly_model::Bom {
        name: "Standard".to_owned(),
        unit_of_manufacture: Qty(Decimal::ONE),
        lines: vec![ledgerly_model::BomLine {
            item: other,
            godown: MAIN_LOCATION,
            qty: Qty(Decimal::from(2)),
            kind: ledgerly_model::BomLineKind::Component,
        }],
    }];
    let mut party = pulled
        .masters
        .ledgers
        .values()
        .find(|l| l.party.is_some())
        .unwrap()
        .clone();
    party.party.as_mut().unwrap().price_level = Some("Wholesale".to_owned());
    match api.execute(Command::AlterStockItem(item)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    match api.execute(Command::AlterLedger(party)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let before = books(&api);
    let again = pulled_again(&mut api, &first);
    // derived: the export is the one pulled, and it holds no price list or price level, so
    // nothing changes.
    assert_eq!(again.events, 0, "{again:?}");
    assert_eq!(books(&api), before);
}

/// Round s25: the Price Level saved on a voucher is not in the pull, so a pull again keeps it.
/// Seen failing before the merge kept it: the pull again altered the voucher back to no level.
#[test]
fn a_pull_again_keeps_a_voucher_s_price_level() {
    let (_dir, mut api) = setup();
    let first = fake(both());
    committed(api.import_tally_with(&first, "Test Traders", &CancelToken::new()));
    let pulled = books(&api);
    let mut voucher = pulled.vouchers.values().next().unwrap().clone();
    voucher.rare.price_level = Some("Wholesale".into());
    match api.execute(Command::AlterVoucher(voucher)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let before = books(&api);
    let again = pulled_again(&mut api, &first);
    // derived: the export is the one pulled, and it names no price level, so nothing changes.
    assert_eq!(again.events, 0, "{again:?}");
    assert_eq!(books(&api), before);
}

#[test]
fn the_stock_items_value_is_in_the_profit_the_second_year_brings_forward() {
    use ledgerly_core::{Date, Period};
    use ledgerly_reports::{
        Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams,
    };
    let (_dir, mut api) = setup();
    committed(api.import_tally_with(&fake(both()), "Test Traders", &CancelToken::new()));
    let run = |kind, from: Date, to: Date| -> Report {
        api.report(&ReportParams {
            kind,
            period: Period::new(from, to).unwrap(),
            as_of: to,
            scenario: ledgerly_model::Scenario::Actual,
            detail: Detail::Detailed,
            columns: ColumnSpec::Single,
            filter: ReportFilter::default(),
            exceptions_only: false,
        })
        .unwrap()
        .value()
        .unwrap()
    };
    let (start, end) = (date!(2026 - 04 - 01), date!(2027 - 03 - 31));
    let second = run(
        ReportKind::TrialBalance,
        date!(2027 - 04 - 01),
        date!(2028 - 03 - 31),
    );
    let credit = |label: &str| {
        let row = second.rows.iter().find(|r| r.label == label);
        match row.map(|r| r.cells.as_slice()) {
            Some([Cell::Empty, Cell::Amount(a)]) => a.amount,
            other => panic!("{label}: {other:?}"),
        }
    };
    // derived: Sony opens at 25 x 490 = 12,250 and one is sold; Samsung opens at 10 x 3,000, two
    // are bought at 3,000 and one is sold. Stock when the books begin 12,250 + 30,000 = 42,250; on
    // 31 March 2027 24 x 490 + 11 x 3,000 = 11,760 + 33,000 = 44,760. Profit of 2026-27: sales
    // 18,000 + packing 900 - purchases 6,000 + 44,760 - 42,250 = 15,410, which 2027-28 brings
    // forward with the stock, and nothing is left of the year's sales. The items' 42,250 stands on
    // no ledger, so it is the difference in the opening balances.
    let first = run(ReportKind::ProfitAndLoss, start, end);
    assert_eq!(first.totals[0], Cell::Signed(rupees(15_410)));
    assert_eq!(credit("Profit & Loss A/c"), rupees(15_410));
    assert_eq!(credit("Difference in opening balances"), rupees(42_250));
    let stock = second.rows.iter().find(|r| r.label == "Opening stock");
    assert_eq!(
        stock.unwrap().cells,
        [Cell::Amount(SignedAmount::dr(rupees(44_760))), Cell::Empty]
    );
    assert!(second.rows.iter().all(|r| r.label != "Sales"));
}
