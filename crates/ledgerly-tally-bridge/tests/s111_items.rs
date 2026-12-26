//! Round s111: what the live pull brings in of stock items: alternate units, quantities in two units
//! and in several, batch dates, price lists and standard rates, and stock journals.
//!
//! Provenance. The exports are fictional and hand-written. The tags and their forms are those of
//! TallyPrime 7.2's own answers (the captures of github.com/ComplyEaze/bridge at `3b34a8dd` named in
//! the `alt_unit`, `batch_dates`, `prices` and `journal` modules, read 2026-12-25) and of
//! <https://help.tallysolutions.com/sample-xml/> (read 2026-12-25). Expected values are `derived`,
//! with the working in each test.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Decimal, Outcome, Paise, Unsupported};
use ledgerly_model::{
    Batch, JournalSide, MasterSnapshot, Masters, StockItem, ValuationMethod, Voucher,
};
use ledgerly_store::Event;
use ledgerly_tally_bridge::import::{ImportedTally, import_export_file};
use time::macros::date;

fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

fn unit(name: &str, decimals: u8) -> String {
    format!(
        "<UNIT NAME=\"{name}\"><GUID>u-{name}</GUID><ALTERID>1</ALTERID><NAME>{name}</NAME>\
         <ISSIMPLEUNIT>Yes</ISSIMPLEUNIT><DECIMALPLACES>{decimals}</DECIMALPLACES></UNIT>"
    )
}

fn item(name: &str, base: &str, more: &str) -> String {
    format!(
        "<STOCKITEM NAME=\"{name}\"><GUID>si-{name}</GUID><ALTERID>1</ALTERID><NAME>{name}</NAME>\
         <PARENT/><BASEUNITS>{base}</BASEUNITS><COSTINGMETHOD>Avg. Cost</COSTINGMETHOD>{more}\
         </STOCKITEM>"
    )
}

fn ledger(name: &str, parent: &str) -> String {
    format!(
        "<LEDGER NAME=\"{name}\"><GUID>l-{name}</GUID><ALTERID>1</ALTERID><NAME>{name}</NAME>\
         <PARENT>{parent}</PARENT><OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>"
    )
}

fn named(tag: &str, name: &str) -> String {
    format!(
        "<{tag} NAME=\"{name}\"><GUID>{tag}-{name}</GUID><ALTERID>1</ALTERID><NAME>{name}</NAME>\
         </{tag}>"
    )
}

/// The masters every test has, with `items`.
fn masters(items: &str) -> String {
    [
        unit("Nos", 0),
        unit("Box", 0),
        unit("Kgs", 3),
        unit("Doz", 0),
        "<UNIT NAME=\"Doz of 12 Nos\"><GUID>u-dz12</GUID><ALTERID>1</ALTERID>\
         <NAME>Doz of 12 Nos</NAME><ISSIMPLEUNIT>No</ISSIMPLEUNIT><BASEUNITS>Doz</BASEUNITS>\
         <ADDITIONALUNITS>Nos</ADDITIONALUNITS><CONVERSION>12</CONVERSION></UNIT>"
            .to_owned(),
        named("GODOWN", "Main Location"),
        named("GODOWN", "Factory Floor"),
        items.to_owned(),
        ledger("Buyer", "Sundry Debtors"),
        ledger("Supplier", "Sundry Creditors"),
        ledger("Sales", "Sales Accounts"),
        ledger("Purchase", "Purchase Accounts"),
        named("VOUCHERTYPE", "Sales"),
        named("VOUCHERTYPE", "Purchase"),
        named("VOUCHERTYPE", "Stock Journal"),
    ]
    .concat()
}

fn try_import(items: &str, vouchers: &str) -> Result<ImportedTally, Unsupported> {
    let xml = format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION></HEADER><BODY><DATA><TALLYMESSAGE>{}\
         </TALLYMESSAGE><TALLYMESSAGE>{vouchers}</TALLYMESSAGE></DATA></BODY></ENVELOPE>",
        masters(items)
    );
    let period = ledgerly_core::Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    match import_export_file(xml.as_bytes(), "books.xml", period).unwrap() {
        Outcome::Value(imported) => Ok(imported),
        Outcome::Unsupported(u) => Err(u),
    }
}

/// The masters and vouchers the import leaves.
fn left(imported: &ImportedTally) -> (Masters, Vec<Voucher>) {
    let mut m = Masters::default();
    let mut vouchers = Vec::new();
    for e in &imported.events {
        if let Event::MasterCreated(s) | Event::MasterAltered { after: s, .. } = e {
            if let MasterSnapshot::StockItem(i) = s {
                m.stock_items.insert(i.id, i.clone());
            }
            if let MasterSnapshot::Batch(b) = s {
                m.batches.insert(b.id, b.clone());
            }
            if let MasterSnapshot::Unit(u) = s {
                m.units.insert(u.id, u.clone());
            }
            if let MasterSnapshot::Godown(g) = s {
                m.godowns.insert(g.id, g.clone());
            }
        }
        if let Event::VoucherPosted(v) = e {
            vouchers.push(v.clone());
        }
    }
    (m, vouchers)
}

/// Why the one voucher of `vouchers` is left out (round s111: the rest of a pull comes in).
fn why_left_out(items: &str, vouchers: &str) -> String {
    let got = try_import(items, vouchers).unwrap();
    assert_eq!(got.left_out.len(), 1, "{got:?}");
    assert_eq!(left(&got).1.len(), 0);
    got.left_out[0].reason.clone()
}

fn import(items: &str, vouchers: &str) -> (ImportedTally, Masters, Vec<Voucher>) {
    let imported = try_import(items, vouchers).unwrap();
    let (m, v) = left(&imported);
    (imported, m, v)
}

fn item_of<'m>(m: &'m Masters, name: &str) -> &'m StockItem {
    m.stock_items.values().find(|i| i.name == name).unwrap()
}

fn batch_of<'m>(m: &'m Masters, name: &str) -> &'m Batch {
    m.batches.values().find(|b| b.name == name).unwrap()
}

/// The warnings whose place holds `place`, joined.
fn said(imported: &ImportedTally, place: &str) -> String {
    imported
        .warnings
        .iter()
        .filter(|w| w.place.contains(place))
        .map(|w| w.message.as_str())
        .collect::<Vec<_>>()
        .join("; ")
}

const FLAGS: &str = "<ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL>\
                     <ISPOSTDATED>No</ISPOSTDATED>";

/// A sale (or, for `Supplier`, a purchase) of one line with `qty` at `rate` for `rupees`, whose
/// batch allocation has `more`.
fn trade(
    kind: &str,
    number: &str,
    item: &str,
    qty: &str,
    rate: &str,
    rupees: i64,
    more: &str,
) -> String {
    let (party, ledger, sign, inward) = if kind == "Sales" {
        ("Buyer", "Sales", 1, "No")
    } else {
        ("Supplier", "Purchase", -1, "Yes")
    };
    let party_side = if kind == "Sales" { "Yes" } else { "No" };
    let (theirs, ours) = (-sign * rupees, sign * rupees);
    format!(
        "<VOUCHER VCHTYPE=\"{kind}\"><GUID>v-{number}</GUID><ALTERID>1</ALTERID>\
         <DATE>20260510</DATE><VOUCHERTYPENAME>{kind}</VOUCHERTYPENAME>\
         <VOUCHERNUMBER>{number}</VOUCHERNUMBER>{FLAGS}<ISINVOICE>Yes</ISINVOICE>\
         <PARTYLEDGERNAME>{party}</PARTYLEDGERNAME>\
         <LEDGERENTRIES.LIST><LEDGERNAME>{party}</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>{party_side}</ISDEEMEDPOSITIVE><AMOUNT>{theirs}.00</AMOUNT>\
         </LEDGERENTRIES.LIST>\
         <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>{item}</STOCKITEMNAME>\
         <ISDEEMEDPOSITIVE>{inward}</ISDEEMEDPOSITIVE><RATE>{rate}</RATE><AMOUNT>{ours}.00</AMOUNT>\
         <ACTUALQTY>{qty}</ACTUALQTY><BILLEDQTY>{qty}</BILLEDQTY>\
         <BATCHALLOCATIONS.LIST><GODOWNNAME>Main Location</GODOWNNAME>{more}\
         <AMOUNT>{ours}.00</AMOUNT><ACTUALQTY>{qty}</ACTUALQTY><BILLEDQTY>{qty}</BILLEDQTY>\
         </BATCHALLOCATIONS.LIST>\
         <ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>{ledger}</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>{inward}</ISDEEMEDPOSITIVE><AMOUNT>{ours}.00</AMOUNT>\
         </ACCOUNTINGALLOCATIONS.LIST></ALLINVENTORYENTRIES.LIST></VOUCHER>"
    )
}

/// 30 Nos at 100.00, 10 to a Box, as an export writes them.
fn pen() -> String {
    item(
        "Pen",
        "Nos",
        "<ADDITIONALUNITS>Box</ADDITIONALUNITS><DENOMINATOR> 1</DENOMINATOR>\
         <CONVERSION> 10</CONVERSION><OPENINGBALANCE> 30 Nos =  3 Box</OPENINGBALANCE>\
         <OPENINGVALUE>-3000.00</OPENINGVALUE><OPENINGRATE>100.00/Nos</OPENINGRATE>",
    )
}

// derived: 30 Nos are 3 Box, so a Box is 10 Nos whichever tag holds the 10; the opening is 30 at
// 3,000 / 30 = 100. `Avg. Cost` is the export's word for Average Cost.
#[test]
fn an_alternate_unit_comes_in_when_a_quantity_shows_its_conversion() {
    for (denominator, conversion) in [("1", "10"), ("10", "1")] {
        let xml = pen()
            .replace("<DENOMINATOR> 1<", &format!("<DENOMINATOR> {denominator}<"))
            .replace("<CONVERSION> 10<", &format!("<CONVERSION> {conversion}<"));
        let (_, m, _) = import(&xml, "");
        let pen = item_of(&m, "Pen");
        let alt = pen.alt_unit.unwrap();
        assert_eq!(m.units[&alt.unit].symbol, "Box");
        assert_eq!(alt.base_per_alt, dec("10"));
        assert_eq!(pen.opening.len(), 1);
        assert_eq!(pen.opening[0].qty.0, dec("30"));
        assert_eq!(pen.opening[0].rate.0, dec("100"));
        assert_eq!(pen.valuation, ValuationMethod::AverageCost);
    }
}

// derived: with no quantity of the item in both units, 10 and 1 may be 10 Nos to a Box or 10 Boxes
// to a Nos, so neither is taken; the item comes in and its sale in Nos does too.
#[test]
fn an_alternate_unit_no_quantity_explains_is_left_out_and_said() {
    let bare = item(
        "Pen",
        "Nos",
        "<ADDITIONALUNITS>Box</ADDITIONALUNITS><DENOMINATOR> 1</DENOMINATOR>\
         <CONVERSION> 10</CONVERSION>",
    );
    let sale = trade(
        "Sales",
        "S1",
        "Pen",
        " 20 Nos =  2 Box",
        "100.00/Nos",
        2000,
        "",
    );
    let (got, m, v) = import(&bare, &sale);
    assert_eq!(item_of(&m, "Pen").alt_unit, None);
    let note = said(&got, "stock item 'Pen'");
    assert!(
        note.contains("alternate unit 'Box' is not imported"),
        "{note}"
    );
    assert_eq!(v[0].inventory_lines[0].qty.0, dec("20"));
    // `Not Applicable`, as the export writes no alternate unit, says nothing.
    let unset = item(
        "Pen",
        "Nos",
        "<ADDITIONALUNITS>&#4; Not Applicable</ADDITIONALUNITS><DENOMINATOR> 1</DENOMINATOR>\
         <CONVERSION>0</CONVERSION>",
    );
    let (got, m, _) = import(&unset, "");
    assert_eq!(item_of(&m, "Pen").alt_unit, None);
    assert!(!said(&got, "stock item 'Pen'").contains("alternate"));
}

// derived: 20 Nos = 2 Box. A rate per Box keeps the line in boxes, 2 x 1,000 = 2,000; a rate per
// Nos keeps it in Nos, 20 x 100 = 2,000. The godown's share is in the line's unit.
#[test]
fn a_line_keeps_the_unit_its_rate_is_written_in() {
    let sales = [
        trade(
            "Sales",
            "S1",
            "Pen",
            " 20 Nos =  2 Box",
            "1000.00/Box",
            2000,
            "",
        ),
        trade(
            "Sales",
            "S2",
            "Pen",
            " 20 Nos =  2 Box",
            "100.00/Nos",
            2000,
            "",
        ),
    ]
    .concat();
    let (_, m, v) = import(&pen(), &sales);
    let line = |n: usize| {
        let l = &v[n].inventory_lines[0];
        (
            m.units[&l.unit].symbol.as_str(),
            l.qty.0,
            l.rate.0,
            l.amount,
            l.godowns[0].qty.0,
        )
    };
    let amount = Paise::new(200_000);
    assert_eq!(line(0), ("Box", dec("2"), dec("1000"), amount, dec("2")));
    assert_eq!(line(1), ("Nos", dec("20"), dec("100"), amount, dec("20")));
}

// derived: 25 Nos are 2.5 Box and not 2, so the second quantity is not the first: the stock is
// 25 Nos and the note says what was left out.
#[test]
fn a_second_quantity_that_differs_is_said_and_the_first_is_kept() {
    let sale = trade(
        "Sales",
        "S1",
        "Pen",
        " 25 Nos =  2 Box",
        "100.00/Nos",
        2500,
        "",
    );
    let (got, _, v) = import(&pen(), &sale);
    assert_eq!(v[0].inventory_lines[0].qty.0, dec("25"));
    let note = said(&got, "voucher S1");
    assert!(note.contains("2 Box is not 25 Nos"), "{note}");
}

// derived: 12 Nos to a Doz, and 100.00 / 12 is 8.333..., no exact rate per Nos.
#[test]
fn a_rate_that_is_not_exact_in_the_unit_is_refused() {
    let clip = item(
        "Clip",
        "Nos",
        "<ADDITIONALUNITS>Doz</ADDITIONALUNITS><DENOMINATOR> 1</DENOMINATOR>\
         <CONVERSION> 12</CONVERSION><OPENINGBALANCE> 24 Nos =  2 Doz</OPENINGBALANCE>\
         <OPENINGVALUE>-240.00</OPENINGVALUE><OPENINGRATE>10.00/Nos</OPENINGRATE>",
    );
    let sale = trade("Sales", "S1", "Clip", " 5 Nos", "100.00/Doz", 42, "");
    let refused = why_left_out(&clip, &sale);
    assert!(
        refused.contains("is not an exact rate per 'Nos'"),
        "{refused}"
    );
}

// derived: an item kept in `Doz of 12 Nos` counts dozens: 2 Doz 6 Nos = 2 + 6/12 = 2.5, and
// 2.5 x 120 = 300. 5 Nos are 5/12 of a dozen, which no decimal holds.
#[test]
fn a_quantity_in_several_units_is_summed_when_it_is_exact() {
    let egg = item("Egg", "Doz of 12 Nos", "");
    let sale = trade("Sales", "S1", "Egg", " 2 Doz 6 Nos", "120.00/Doz", 300, "");
    let (_, _, v) = import(&egg, &sale);
    let line = &v[0].inventory_lines[0];
    assert_eq!((line.qty.0, line.rate.0), (dec("2.5"), dec("120")));
    let odd = trade("Sales", "S1", "Egg", " 2 Doz 5 Nos", "120.00/Doz", 290, "");
    let refused = why_left_out(&egg, &odd);
    assert!(refused.contains("not an exact number of"), "{refused}");
}

const DATED: &str = "<ISBATCHWISEON>Yes</ISBATCHWISEON><HASMFGDATE>Yes</HASMFGDATE>\
                     <ISPERISHABLEON>Yes</ISPERISHABLEON>";

fn batch(name: &str, mfg: &str, expiry: &str) -> String {
    format!(
        "<BATCHNAME>{name}</BATCHNAME><MFDON>{mfg}</MFDON>\
         <EXPIRYPERIOD JD=\"46152\" P=\"{expiry}\">{expiry}</EXPIRYPERIOD>"
    )
}

// derived: `31-Mar-27` is 31 March 2027; 3 months from 15 January 2026 is 15 April 2026; 3 months from
// 30 November 2025 would be 30 February, so it is left out and said, and the batch has its
// manufacturing date. A later line that gives batch A another expiry changes nothing and is said.
#[test]
fn a_batch_comes_in_with_its_dates() {
    let syrup = item("Syrup", "Nos", DATED);
    let bought = |number: &str, more: &str| {
        trade("Purchase", number, "Syrup", " 1 Nos", "10.00/Nos", 10, more)
    };
    let vouchers = [
        bought("P1", &batch("A", "20260401", "31-Mar-27")),
        bought("P2", &batch("B", "20260115", "3 Months")),
        bought("P3", &batch("C", "20251130", "3 Months")),
        bought("P4", &batch("A", "", "30-Jun-2027")),
    ]
    .concat();
    let (got, m, _) = import(&syrup, &vouchers);
    let dates = |name: &str| {
        let b = batch_of(&m, name);
        (b.mfg, b.expiry)
    };
    assert_eq!(
        dates("A"),
        (Some(date!(2026 - 04 - 01)), Some(date!(2027 - 03 - 31)))
    );
    assert_eq!(
        dates("B"),
        (Some(date!(2026 - 01 - 15)), Some(date!(2026 - 04 - 15)))
    );
    assert_eq!(dates("C"), (Some(date!(2025 - 11 - 30)), None));
    let syrup = item_of(&m, "Syrup");
    assert!(syrup.batches_enabled && syrup.track_mfg_date && syrup.use_expiry_dates);
    assert!(said(&got, "voucher P3").contains("no day 30"));
    let other = said(&got, "voucher P4");
    assert!(other.contains("2027-06-30 (kept: 2027-03-31)"), "{other}");
}

// derived: the slabs are those of the help's sample workbook (0 to 100 at 100 less 10 per cent, 100 to
// 200 at 95 less 11, 200 on at 90 less 12); the capture's list has blank bounds and a discount of 0,
// which is none; the standard selling price is the help's own sample, its date day first.
#[test]
fn price_lists_and_standard_rates_come_in() {
    let slab = |from: &str, to: &str, rate: &str, discount: &str| {
        format!(
            "<PRICELEVELLIST.LIST><ENDINGAT>{to}</ENDINGAT><STARTINGFROM>{from}</STARTINGFROM>\
             <RATE>{rate}/Nos</RATE><DISCOUNT>{discount}</DISCOUNT></PRICELEVELLIST.LIST>"
        )
    };
    let list = |level: &str, slabs: &str| {
        format!(
            "<FULLPRICELIST.LIST><DATE>20250401</DATE><PRICELEVEL>{level}</PRICELEVEL>{slabs}\
             </FULLPRICELIST.LIST>"
        )
    };
    let more = [
        list(
            "Retail",
            &[
                slab(" 0 Nos", " 100 Nos", "100.00", "10"),
                slab(" 100 Nos", " 200 Nos", "95.00", "11"),
                slab(" 200 Nos", "", "90.00", "12"),
            ]
            .concat(),
        ),
        list("Wholesale", &slab("", "", "80.00", "0")),
        list("Broken", &slab(" 5 Nos", " 5 Nos", "80.00", "0")),
        "<STANDARDPRICELIST.LIST><DATE>14092016</DATE><RATE>1145.99</RATE></STANDARDPRICELIST.LIST>\
         <STANDARDCOSTLIST.LIST><DATE>20260401</DATE><RATE>875.23/Nos</RATE></STANDARDCOSTLIST.LIST>"
            .to_owned(),
    ]
    .concat();
    let (got, m, _) = import(&item("Pen", "Nos", &more), "");
    let pen = item_of(&m, "Pen");
    assert_eq!(pen.prices.len(), 2);
    let retail = &pen.prices[0];
    assert_eq!(retail.level, "Retail");
    assert_eq!(retail.applicable_from, date!(2025 - 04 - 01));
    let slabs: Vec<_> = retail
        .slabs
        .iter()
        .map(|s| {
            (
                s.from.map(|q| q.0),
                s.less_than.map(|q| q.0),
                s.rate.0,
                s.discount_percent.map(|d| d.0),
            )
        })
        .collect();
    let some = |t: &str| Some(dec(t));
    assert_eq!(
        slabs,
        [
            (some("0"), some("100"), dec("100"), some("10")),
            (some("100"), some("200"), dec("95"), some("11")),
            (some("200"), None, dec("90"), some("12")),
        ]
    );
    let wholesale = &pen.prices[1].slabs[0];
    assert_eq!(
        (
            wholesale.from,
            wholesale.less_than,
            wholesale.discount_percent
        ),
        (None, None, None)
    );
    // From 5 to less than 5 holds no quantity: the list is refused by the rule a typed one meets.
    assert!(said(&got, "stock item 'Pen'").contains("a price list is not imported"));
    assert_eq!(pen.standard_prices[0].from, date!(2016 - 09 - 14));
    assert_eq!(pen.standard_prices[0].rate.0, dec("1145.99"));
    assert_eq!(pen.standard_costs[0].rate.0, dec("875.23"));
}

/// One line of a stock journal in the list `tag`.
fn moved(tag: &str, inward: &str, rate: &str, amount: &str, godown: &str) -> String {
    let godown = if godown.is_empty() {
        String::new()
    } else {
        format!(
            "<GODOWNNAME>{godown}</GODOWNNAME>\
             <DESTINATIONGODOWNNAME>Factory Floor</DESTINATIONGODOWNNAME>"
        )
    };
    format!(
        "<{tag}><STOCKITEMNAME>Acid</STOCKITEMNAME><ADDLAMOUNT/>\
         <ISDEEMEDPOSITIVE>{inward}</ISDEEMEDPOSITIVE><RATE>{rate}</RATE><AMOUNT>{amount}</AMOUNT>\
         <ACTUALQTY> 10.000 Kgs</ACTUALQTY><BILLEDQTY> 10.000 Kgs</BILLEDQTY>\
         <BATCHALLOCATIONS.LIST>{godown}<BATCHNAME>H-1</BATCHNAME>\
         <ORDERNO>&#4; Not Applicable</ORDERNO><AMOUNT>{amount}</AMOUNT>\
         <ACTUALQTY> 10.000 Kgs</ACTUALQTY><BILLEDQTY> 10.000 Kgs</BILLEDQTY>\
         <EXPIRYPERIOD JD=\"46152\" P=\"31-Mar-27\">31-Mar-27</EXPIRYPERIOD>\
         </BATCHALLOCATIONS.LIST></{tag}>"
    )
}

fn journal(lines: &str) -> String {
    format!(
        "<VOUCHER VCHTYPE=\"Stock Journal\"><GUID>v-sj</GUID><ALTERID>1</ALTERID>\
         <DATE>20260511</DATE><VOUCHERTYPENAME>Stock Journal</VOUCHERTYPENAME>\
         <VOUCHERNUMBER>1</VOUCHERNUMBER>{FLAGS}<ISINVOICE>No</ISINVOICE>\
         <ALLLEDGERENTRIES.LIST>      </ALLLEDGERENTRIES.LIST>{lines}</VOUCHER>"
    )
}

/// 100 Kgs at 30.00 in batch H-1 at Main Location.
fn acid() -> String {
    item(
        "Acid",
        "Kgs",
        "<ISBATCHWISEON>Yes</ISBATCHWISEON><ISPERISHABLEON>Yes</ISPERISHABLEON>\
         <BATCHALLOCATIONS.LIST><GODOWNNAME>Main Location</GODOWNNAME><BATCHNAME>H-1</BATCHNAME>\
         <EXPIRYPERIOD>31-Mar-27</EXPIRYPERIOD><OPENINGBALANCE> 100.000 Kgs</OPENINGBALANCE>\
         <OPENINGVALUE>-3000.00</OPENINGVALUE><OPENINGRATE>30.00/Kgs</OPENINGRATE>\
         </BATCHALLOCATIONS.LIST>",
    )
}

/// The capture's transfer: the Destination line first, with no rate or amount, and both lines
/// again in the lists of the two sides, with no godown.
fn transfer() -> String {
    journal(
        &[
            moved("INVENTORYENTRIESIN.LIST", "Yes", "", "", ""),
            moved("INVENTORYENTRIESOUT.LIST", "No", "30.00/Kgs", "300.00", ""),
            moved("ALLINVENTORYENTRIES.LIST", "Yes", "", "", "Factory Floor"),
            moved(
                "ALLINVENTORYENTRIES.LIST",
                "No",
                "30.00/Kgs",
                "300.00",
                "Main Location",
            ),
        ]
        .concat(),
    )
}

// derived: 10 Kgs leave Main Location at 30.00 = 300.00 and reach Factory Floor; the Destination line
// takes the 300.00 of the Source, 300 / 10 = 30.00 a Kgs.
#[test]
fn a_transfer_comes_in_with_both_sides_at_one_value() {
    let (_, m, v) = import(&acid(), &transfer());
    let godown = |name: &str| m.godowns.values().find(|g| g.name == name).unwrap().id;
    let h1 = batch_of(&m, "H-1");
    assert_eq!(h1.expiry, Some(date!(2027 - 03 - 31)));
    let lines: Vec<_> = v[0]
        .inventory_lines
        .iter()
        .map(|l| (l.refs.side, l.qty.0, l.rate.0, l.amount, l.godowns[0]))
        .collect();
    let side = |s: JournalSide, at: &str| {
        (
            Some(s),
            dec("10"),
            dec("30"),
            Paise::new(30_000),
            ledgerly_model::GodownAllocation {
                godown: godown(at),
                batch: Some(h1.id),
                qty: ledgerly_core::Qty(dec("10")),
                amount: Paise::new(30_000),
            },
        )
    };
    assert_eq!(
        lines,
        [
            side(JournalSide::Destination, "Factory Floor"),
            side(JournalSide::Source, "Main Location"),
        ]
    );
    assert!(v[0].ledger_lines.is_empty());
    let kept: Vec<_> = v[0]
        .rare
        .extra
        .keys()
        .filter(|k| k.contains("INVENTORY"))
        .collect();
    assert!(kept.is_empty(), "{kept:?}");
}

// derived: 9 Kgs arrive of the 10 sent, so what they are worth is not said; an additional cost
// has nowhere to go; a side's own list with no godown does not say where the goods are.
#[test]
fn a_stock_journal_the_books_cannot_hold_is_refused_with_the_reason() {
    let sent = moved(
        "ALLINVENTORYENTRIES.LIST",
        "No",
        "30.00/Kgs",
        "300.00",
        "Main Location",
    );
    let short = moved("ALLINVENTORYENTRIES.LIST", "Yes", "", "", "Factory Floor")
        .replace("10.000", "9.000");
    let why = |lines: &str| why_left_out(&acid(), &journal(lines));
    let said = why(&[sent.clone(), short].concat());
    assert!(
        said.contains("not a transfer of the whole quantity"),
        "{said}"
    );
    let cost = sent.replace("<ADDLAMOUNT/>", "<ADDLAMOUNT>25.00</ADDLAMOUNT>");
    assert!(why(&cost).contains("additional cost"));
    let nowhere = moved("INVENTORYENTRIESOUT.LIST", "No", "30.00/Kgs", "300.00", "");
    assert!(why(&nowhere).contains("names no godown"));
}
