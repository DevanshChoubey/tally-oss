//! Round s111: alternate units, batches with their dates, price lists and stock journals through a
//! file: written by the export and read back, imported again over prices entered here, and stock
//! journals from a workbook.
//!
//! Provenance. All data is fictional. The round trip's expected values are `derived`: what company A
//! holds is what company B must hold. The workbook has the column headings of the product's sample of
//! stock journals (`StockJournal Vouchers.xlsx`,
//! <https://help.tallysolutions.com/download-sample-excel-files-with-data-for-import/>, read
//! 2026-12-25) and its first voucher: 100 Envelopes at 10 consumed, 200 Pens at 10 produced. The
//! prices follow "updating a Price List is not supported currently"
//! (<https://help.tallysolutions.com/import-data-faq/>, read 2026-12-25).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test code: rule B2 lets tests unwrap and panic; the round trip checks every part"
)]

use std::fmt::Debug;
use std::path::Path;

use ledgerly_api::{
    Api, ApiError, Command, FileImportSummary, InventoryColumns, MappingTemplate, MasterBehaviour,
    SheetColumn, SheetMapping, XmlImport,
};
use ledgerly_core::{
    BatchId, Clock, CompanyId, Date, Decimal, GodownId, Outcome, Paise, Qty, Rate, StateCode,
    StockItemId, UnitId, VoucherId,
};
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, AltUnit, BaseVoucherKind, Batch, Books, Company, EntityKind, Features, Godown,
    GodownAllocation, InventoryLine, JournalSide, LineRefs, NegativeStockPolicy, OpeningStock,
    PriceList, PriceSlab, StandardCost, StockItem, Unit, UnitKind, ValuationMethod, Voucher,
    VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

const NOS: UnitId = UnitId(1);
const BOX: UnitId = UnitId(2);
const MAIN: GodownId = GodownId(1);
const STORE: GodownId = GodownId(2);
const WIDGET: StockItemId = StockItemId(1);
const SYRUP: StockItemId = StockItemId(2);

fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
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
        features: Features {
            inventory: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Allow,
        keyboard_preset: None,
    }
}

fn open(dir: &Path, name: &str) -> Api {
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    ok(Api::create_company(&dir.join(name), &company(), clock))
}

fn qty(n: i64) -> Qty {
    Qty(Decimal::from(n))
}

fn rate(n: i64) -> Rate {
    Rate(Decimal::from(n))
}

fn unit(id: UnitId, symbol: &str) -> Command {
    Command::CreateUnit(Unit {
        id,
        symbol: symbol.to_owned(),
        formal_name: String::new(),
        decimals: 0,
        kind: UnitKind::Simple,
        uqc: None,
        tally: None,
    })
}

fn item(id: StockItemId, name: &str) -> StockItem {
    StockItem {
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: None,
        unit: NOS,
        alt_unit: None,
        hsn: None,
        gst_history: Vec::new(),
        valuation: ValuationMethod::AverageCost,
        batches_enabled: false,
        track_mfg_date: false,
        use_expiry_dates: false,
        opening: Vec::new(),
        standard_costs: Vec::new(),
        ineligible_itc: None,
        reverse_charge: false,
        prices: Vec::new(),
        standard_prices: Vec::new(),
        boms: Vec::new(),
        tally: None,
    }
}

fn slab(from: Option<i64>, less_than: Option<i64>, at: i64, discount: Option<i64>) -> PriceSlab {
    PriceSlab {
        from: from.map(qty),
        less_than: less_than.map(qty),
        rate: rate(at),
        discount_percent: discount.map(rate),
    }
}

fn list(level: &str, applicable_from: Date, slabs: Vec<PriceSlab>) -> PriceList {
    PriceList {
        level: level.to_owned(),
        applicable_from,
        slabs,
    }
}

fn godown(name: &str) -> Command {
    Command::CreateGodown(Godown {
        id: GodownId(0),
        name: name.to_owned(),
        parent: None,
        tally: None,
        gst_place: None,
    })
}

/// `n` of `item` at `at` rupees on one side of a stock journal.
fn moved(
    side: JournalSide,
    item: StockItemId,
    godown: GodownId,
    batch: Option<BatchId>,
    (n, at): (i64, i64),
) -> InventoryLine {
    let amount = Paise::new(n * at * 100);
    InventoryLine {
        item,
        qty: qty(n),
        unit: NOS,
        rate: rate(at),
        discount_percent: None,
        amount,
        ledger: None,
        godowns: vec![GodownAllocation {
            godown,
            batch,
            qty: qty(n),
            amount,
        }],
        refs: LineRefs {
            side: Some(side),
            ..LineRefs::default()
        },
    }
}

fn journal(id: u64, on: Date, lines: Vec<InventoryLine>) -> Command {
    let type_id = default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::StockJournal)
        .unwrap()
        .id;
    Command::PostVoucher(Voucher {
        id: VoucherId(id),
        type_id,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: Vec::new().into(),
        inventory_lines: lines.into(),
        gst: None,
        tally: None,
    })
}

fn batch(id: u64, name: &str, mfg: Date, expiry: Date) -> Command {
    Command::CreateBatch(Batch {
        id: BatchId(id),
        item: SYRUP,
        name: name.to_owned(),
        mfg: Some(mfg),
        expiry: Some(expiry),
    })
}

/// Widget: 30 nos at 100, 10 to a box, with prices. Syrup: 50 nos at 20 in batch B1. Batch B2 has no
/// stock. 1 May: 10 Widgets and 5 of B1 go to the Store. 2 May: 3 Widgets make 2 Syrups in batch B3.
fn company_a(dir: &Path) -> Api {
    let mut a = open(dir, "a.ledgerly");
    let mut widget = item(WIDGET, "Widget");
    widget.alt_unit = Some(AltUnit {
        unit: BOX,
        base_per_alt: Decimal::from(10),
    });
    widget.opening = vec![OpeningStock {
        godown: MAIN,
        batch: None,
        qty: qty(30),
        rate: rate(100),
    }];
    widget.prices = vec![
        list(
            "Retail",
            date!(2026 - 04 - 01),
            vec![
                slab(Some(0), Some(100), 140, Some(10)),
                slab(Some(100), None, 130, None),
            ],
        ),
        list(
            "Wholesale",
            date!(2026 - 04 - 01),
            vec![slab(None, None, 120, None)],
        ),
    ];
    widget.standard_prices = vec![StandardCost {
        from: date!(2026 - 04 - 01),
        rate: rate(150),
    }];
    widget.standard_costs = vec![StandardCost {
        from: date!(2026 - 04 - 01),
        rate: rate(95),
    }];
    let mut syrup = item(SYRUP, "Syrup");
    syrup.batches_enabled = true;
    syrup.track_mfg_date = true;
    syrup.use_expiry_dates = true;
    let mut stocked = syrup.clone();
    stocked.opening = vec![OpeningStock {
        godown: MAIN,
        batch: Some(BatchId(1)),
        qty: qty(50),
        rate: rate(20),
    }];
    let (source, destination) = (JournalSide::Source, JournalSide::Destination);
    let b1 = Some(BatchId(1));
    for c in [
        unit(NOS, "nos"),
        unit(BOX, "box"),
        godown("Store"),
        Command::CreateStockItem(widget),
        Command::CreateStockItem(syrup),
        batch(1, "B1", date!(2026 - 03 - 01), date!(2027 - 02 - 28)),
        batch(2, "B2", date!(2026 - 03 - 01), date!(2027 - 02 - 28)),
        batch(3, "B3", date!(2026 - 05 - 02), date!(2027 - 05 - 02)),
        Command::AlterStockItem(stocked),
        journal(
            1,
            date!(2026 - 05 - 01),
            vec![
                moved(source, WIDGET, MAIN, None, (10, 100)),
                moved(source, SYRUP, MAIN, b1, (5, 20)),
                moved(destination, WIDGET, STORE, None, (10, 100)),
                moved(destination, SYRUP, STORE, b1, (5, 20)),
            ],
        ),
        journal(
            2,
            date!(2026 - 05 - 02),
            vec![
                moved(source, WIDGET, MAIN, None, (3, 100)),
                moved(destination, SYRUP, MAIN, Some(BatchId(3)), (2, 150)),
            ],
        ),
    ] {
        ok(a.execute(c));
    }
    a
}

fn item_of(b: &Books, name: &str) -> StockItem {
    b.masters
        .stock_items
        .values()
        .find(|i| i.name == name)
        .unwrap()
        .clone()
}

/// A stock journal's lines by name: side, item, quantity and unit, rate, amount, place and batch.
type Line = (
    Option<JournalSide>,
    String,
    Decimal,
    String,
    Decimal,
    Paise,
    Vec<(String, Option<String>, Decimal, Paise)>,
);

fn lines_by_name(b: &Books) -> Vec<(Date, VoucherMode, Vec<Line>)> {
    let m = &b.masters;
    let of = |l: &InventoryLine| -> Line {
        (
            l.refs.side,
            m.item_name(l.item),
            l.qty.0,
            m.units[&l.unit].symbol.clone(),
            l.rate.0,
            l.amount,
            l.godowns
                .iter()
                .map(|g| {
                    (
                        m.godowns[&g.godown].name.clone(),
                        g.batch.map(|id| m.batches[&id].name.clone()),
                        g.qty.0,
                        g.amount,
                    )
                })
                .collect(),
        )
    };
    b.vouchers
        .values()
        .map(|v| (v.date, v.mode, v.inventory_lines.iter().map(of).collect()))
        .collect()
}

fn read(api: &mut Api, what: XmlImport, path: &Path) -> FileImportSummary {
    let s = ok(api.import_tally_xml_file(what, path));
    assert_eq!(s.errors, 0, "{:?}", s.exceptions);
    s
}

const MODIFY: XmlImport = XmlImport::Masters(MasterBehaviour::ModifyWithNewData);

// derived: each part of A's items and both of its journals are in B as they were, by name; batch
// B2 is in no opening and no journal, so it is the one batch listed.
#[test]
fn items_with_batches_and_prices_and_stock_journals_read_back_equal() {
    let dir = tempfile::tempdir().unwrap();
    let a = company_a(dir.path());
    let out = dir.path().join("export");
    std::fs::create_dir(&out).unwrap();
    let files = ok(a.export_tally_xml(&out));
    let listed = |object: &str| files.left_out.iter().any(|l| l.object.contains(object));
    assert!(listed("batch 'B2' of 'Syrup'"), "{:?}", files.left_out);
    for whole in ["batch 'B1'", "batch 'B3'", "stock item", "voucher "] {
        assert!(!listed(whole), "{whole}: {:?}", files.left_out);
    }

    let mut b = open(dir.path(), "b.ledgerly");
    read(&mut b, MODIFY, &files.masters_path);
    read(
        &mut b,
        XmlImport::default_transactions(),
        &files.vouchers_path,
    );
    let (ba, bb) = (ok(a.books()), ok(b.books()));

    let (wa, wb) = (item_of(&ba, "Widget"), item_of(&bb, "Widget"));
    let alt = wb.alt_unit.unwrap();
    assert_eq!(bb.masters.units[&alt.unit].symbol, "box");
    assert_eq!(alt.base_per_alt, Decimal::from(10));
    assert_eq!(wb.prices, wa.prices);
    assert_eq!(wb.standard_prices, wa.standard_prices);
    assert_eq!(wb.standard_costs, wa.standard_costs);
    assert_eq!(
        (wb.opening[0].qty, wb.opening[0].rate),
        (qty(30), rate(100))
    );

    let sb = item_of(&bb, "Syrup");
    assert!(sb.batches_enabled && sb.track_mfg_date && sb.use_expiry_dates);
    let batches = |b: &Books| {
        let mut out: Vec<_> = b
            .masters
            .batches
            .values()
            .map(|b| (b.name.clone(), b.mfg, b.expiry))
            .collect();
        out.sort();
        out
    };
    let mut expected = batches(&ba);
    expected.retain(|b| b.0 != "B2");
    assert_eq!(batches(&bb), expected);
    let opening = sb.opening[0];
    assert_eq!((opening.qty, opening.rate), (qty(50), rate(20)));
    assert_eq!(
        bb.masters.batches[&opening.batch.unwrap()].name,
        "B1".to_owned()
    );

    assert_eq!(lines_by_name(&bb), lines_by_name(&ba));

    // The same masters again change neither item: the openings in batches are the ones held.
    read(&mut b, MODIFY, &files.masters_path);
    let again = ok(b.books());
    assert_eq!(item_of(&again, "Widget"), wb);
    assert_eq!(item_of(&again, "Syrup"), sb);
}

fn masters_file(dir: &Path, body: &str) -> std::path::PathBuf {
    let path = dir.join("masters.xml");
    let xml = format!(
        "<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY><IMPORTDATA>\
         <REQUESTDESC><REPORTNAME>All Masters</REPORTNAME></REQUESTDESC><REQUESTDATA>\
         <TALLYMESSAGE xmlns:UDF=\"TallyUDF\">{body}</TALLYMESSAGE></REQUESTDATA></IMPORTDATA>\
         </BODY></ENVELOPE>"
    );
    std::fs::write(&path, xml).unwrap();
    path
}

fn file_list(level: &str, date: &str, rate: &str) -> String {
    format!(
        "<FULLPRICELIST.LIST><DATE>{date}</DATE><PRICELEVEL>{level}</PRICELEVEL>\
         <PRICELEVELLIST.LIST><RATE>{rate}/nos</RATE></PRICELEVELLIST.LIST></FULLPRICELIST.LIST>"
    )
}

fn priced(lists: &str, level: &str) -> String {
    format!(
        "<UNIT><NAME>nos</NAME><ISSIMPLEUNIT>Yes</ISSIMPLEUNIT></UNIT>\
         <STOCKITEM><NAME>Pen</NAME><BASEUNITS>nos</BASEUNITS>{lists}</STOCKITEM>\
         <LEDGER><NAME>Buyer</NAME><PARENT>Sundry Debtors</PARENT>\
         <LEDSTATENAME>Karnataka</LEDSTATENAME>\
         <GSTREGISTRATIONTYPE>Unregistered/Consumer</GSTREGISTRATIONTYPE>\
         <PRICELEVEL>{level}</PRICELEVEL></LEDGER>"
    )
}

// derived: the first file brings Retail at 100 from 1 April. Here Retail becomes 120 and Wholesale
// is added. The second file has Retail at 100 from April (120 is kept and the difference said), a new
// Retail at 130 from October (added), and another price level for the buyer (kept and said).
#[test]
fn an_import_again_adds_new_prices_and_keeps_the_ones_entered_here() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = open(dir.path(), "c.ledgerly");
    let april = file_list("Retail", "20260401", "100.00");
    let first = masters_file(dir.path(), &priced(&april, "Retail"));
    read(&mut api, MODIFY, &first);
    let books = ok(api.books());
    let level = |b: &Books| {
        let buyer = b.masters.ledgers.values().find(|l| l.name == "Buyer");
        buyer.unwrap().party.as_ref().unwrap().price_level.clone()
    };
    assert_eq!(level(&books).as_deref(), Some("Retail"));
    let mut pen = item_of(&books, "Pen");
    let open_list =
        |level: &str, on: Date, at: i64| list(level, on, vec![slab(None, None, at, None)]);
    let (from_april, from_october) = (date!(2026 - 04 - 01), date!(2026 - 10 - 01));
    assert_eq!(pen.prices, [open_list("Retail", from_april, 100)]);
    pen.prices = vec![
        open_list("Retail", from_april, 120),
        open_list("Wholesale", from_april, 90),
    ];
    ok(api.execute(Command::AlterStockItem(pen)));

    let lists = [april, file_list("Retail", "20261001", "130.00")].concat();
    let second = masters_file(dir.path(), &priced(&lists, "Wholesale"));
    let s = read(&mut api, MODIFY, &second);
    let books = ok(api.books());
    assert_eq!(
        item_of(&books, "Pen").prices,
        [
            open_list("Retail", from_april, 120),
            open_list("Wholesale", from_april, 90),
            open_list("Retail", from_october, 130),
        ]
    );
    assert_eq!(level(&books).as_deref(), Some("Retail"));
    let said: Vec<String> = s.warnings.iter().map(ToString::to_string).collect();
    let says = |part: &str| said.iter().any(|w| w.contains(part));
    assert!(
        says("price list Retail from 2026-04-01 differs"),
        "{said:?}"
    );
    assert!(
        says("price level is 'Wholesale' in the export; 'Retail' is kept"),
        "{said:?}"
    );
}

fn header(text: &str) -> SheetColumn {
    SheetColumn::Header(text.to_owned())
}

fn journals_template(side: Option<SheetColumn>) -> MappingTemplate {
    MappingTemplate {
        name: "Stock journals".to_owned(),
        sheet: None,
        header_row: 1,
        mapping: SheetMapping::Inventory(InventoryColumns {
            date: header("Voucher Date"),
            voucher_type: header("Voucher Type Name"),
            number: None,
            party: None,
            item: header("Item Name"),
            quantity: header("Billed Quantity"),
            rate: header("Item Rate"),
            amount: Some(header("Item Amount")),
            godown: Some(header("Item Allocations - Godown Name")),
            narration: None,
            side,
        }),
    }
}

// derived: row 2-3 are the sample's first voucher, 100 x 10 = 1,000.00 consumed at Main Location and
// 200 x 10 = 2,000.00 produced at Finished Goods. Row 4 has no side, row 5 a side on a note, and row 6
// a word that is neither.
#[test]
fn a_stock_journal_comes_in_from_a_workbook_with_a_side_column() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = open(dir.path(), "d.ledgerly");
    for c in [
        unit(NOS, "Nos"),
        godown("Finished Goods"),
        Command::CreateStockItem(item(StockItemId(1), "Envelope")),
        Command::CreateStockItem(item(StockItemId(2), "Pen")),
    ] {
        ok(api.execute(c));
    }
    let file = dir.path().join("journals.csv");
    let side = "Consumption/Production (Stock Journal)";
    std::fs::write(
        &file,
        format!(
            "Voucher Date,Voucher Type Name,Item Name,Billed Quantity,Item Rate,Item Amount,\
             Item Allocations - Godown Name,{side}\n\
             01-04-2026,Stock Journal,Envelope,100,10,1000,Main Location,Consumption\n\
             ,,Pen,200,10,2000,Finished Goods,Production\n\
             02-04-2026,Stock Journal,Pen,1,10,,,\n\
             03-04-2026,Receipt Note,Pen,1,10,,,Production\n\
             04-04-2026,Stock Journal,Pen,1,10,,,Both\n"
        ),
    )
    .unwrap();
    let template = journals_template(Some(header(side)));
    let plan = ok(api.preview_sheet_import(&template, &file));
    let rows: Vec<u32> = plan.exceptions.iter().map(|e| e.row).collect();
    assert_eq!(rows, [4, 5, 6], "{:?}", plan.exceptions);
    assert!(plan.exceptions[0].reason.contains("Side is blank"));
    assert!(
        plan.exceptions[1]
            .reason
            .contains("Stock Journal line only")
    );
    assert!(plan.exceptions[2].reason.contains("'Both'"));
    let s = ok(api.import_sheet(&template, &file));
    assert_eq!(s.created, 1, "{:?}", s.exceptions);
    let books = ok(api.books());
    let v = books.vouchers.values().next().unwrap();
    let lines: Vec<_> = v
        .inventory_lines
        .iter()
        .map(|l| (l.refs.side, l.qty, l.amount, l.godowns[0].godown))
        .collect();
    assert_eq!(
        lines,
        [
            (
                Some(JournalSide::Source),
                qty(100),
                Paise::new(100_000),
                MAIN
            ),
            (
                Some(JournalSide::Destination),
                qty(200),
                Paise::new(200_000),
                STORE
            ),
        ]
    );
    // Without the column every stock journal is refused, naming it.
    let plan = ok(api.preview_sheet_import(&journals_template(None), &file));
    assert!(plan.exceptions[0].reason.contains("map the Side column"));
}
