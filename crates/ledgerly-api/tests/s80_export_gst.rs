//! Round s80: the XML export writes the GST details of ledgers and stock items, and the file
//! import reads them back equal.
//!
//! Provenance. Every expected value is `derived` by hand from the masters built here: the export
//! writes the tags `stock::ledger_gst` and `stock::stock_item` read (sources in that module's docs,
//! the product's "Schema Changes in GST Details" page, read 2026-11-29 and 2026-12-07), so each
//! field must come back as it went in. Nothing is `observed`: no file from here was given to the
//! other program, and the spellings inside `GSTDETAILS.LIST` are `pending` a capture.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;

use ledgerly_api::{Api, ApiError, Command, MasterBehaviour, XmlImport};
use ledgerly_core::{
    Clock, CompanyId, Decimal, GodownId, Hsn, LedgerId, Outcome, Paise, Qty, Rate, SignedAmount,
    StateCode, StockGroupId, StockItemId, UnitId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, Books, Company, EntityKind, Features, GstClassification, GstHistory, Ledger,
    NatureOfTransaction, NegativeStockPolicy, OpeningStock, ReservedGroup, StockGroup, StockItem,
    Taxability, Unit, UnitKind, ValuationMethod,
};
use time::OffsetDateTime;
use time::macros::date;

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Export GST Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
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

fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ))
}

fn rate(n: &str) -> Rate {
    Rate(n.parse::<Decimal>().unwrap())
}

fn ledger(id: u64, name: &str, kind: ReservedGroup, gst: Option<GstClassification>) -> Ledger {
    let group = reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id;
    Ledger {
        ineligible_itc: None,
        id: LedgerId(id),
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn classification(
    taxability: Taxability,
    rate_percent: Option<Rate>,
    hsn: Option<&str>,
    nature: Option<NatureOfTransaction>,
    reverse_charge: bool,
) -> GstClassification {
    GstClassification {
        hsn: hsn.map(|h| Hsn::parse(h).unwrap()),
        taxability,
        rate_percent,
        nature,
        reverse_charge,
    }
}

fn item(id: u64, name: &str, history: Vec<GstHistory>) -> StockItem {
    StockItem {
        ineligible_itc: None,
        id: StockItemId(id),
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(StockGroupId(1)),
        unit: UnitId(1),
        alt_unit: None,
        hsn: None,
        gst_history: history,
        valuation: ValuationMethod::AverageCost,
        batches_enabled: false,
        track_mfg_date: false,
        use_expiry_dates: false,
        reverse_charge: false,
        opening: Vec::new(),
        standard_costs: Vec::new(),
        tally: None,
        prices: Vec::new(),
        standard_prices: Vec::new(),
        boms: Vec::new(),
    }
}

fn entry(from: time::Date, taxability: Taxability, pct: Option<Rate>) -> GstHistory {
    GstHistory {
        effective_from: from,
        taxability,
        rate_percent: pct,
    }
}

/// The three ledgers: two taxable ones and an exempt one.
fn ledger_commands() -> Vec<Command> {
    let sales = ReservedGroup::SalesAccounts;
    let taxable = |rate_text, hsn, nature, rc| {
        classification(Taxability::Taxable, Some(rate(rate_text)), hsn, nature, rc)
    };
    vec![
        Command::CreateLedger(ledger(
            100,
            "Export Sales",
            sales,
            Some(taxable(
                "18",
                Some("9983"),
                Some(NatureOfTransaction::ExportsLutBond),
                false,
            )),
        )),
        Command::CreateLedger(ledger(
            101,
            "Hire Charges",
            ReservedGroup::IndirectExpenses,
            Some(taxable("12.5", None, None, true)),
        )),
        Command::CreateLedger(ledger(
            102,
            "Exempt Sales",
            sales,
            Some(classification(
                Taxability::Exempt,
                None,
                Some("0101"),
                None,
                false,
            )),
        )),
    ]
}

/// The unit and the stock group the items use.
fn unit_and_group_commands() -> Vec<Command> {
    vec![
        Command::CreateUnit(Unit {
            id: UnitId(1),
            symbol: "pcs".to_owned(),
            formal_name: "Pieces".to_owned(),
            decimals: 0,
            kind: UnitKind::Simple,
            uqc: None,
            tally: None,
        }),
        Command::CreateStockGroup(StockGroup {
            id: StockGroupId(1),
            name: "Hardware".to_owned(),
            parent: None,
            ineligible_itc: None,
            tally: None,
        }),
    ]
}

/// Widget (two dated rates, HSN, mark, alias, opening), Chemical (an exemption begins) and
/// Batchy (kept in batches).
fn item_commands() -> Vec<Command> {
    let mut widget = item(
        1,
        "Widget",
        vec![
            entry(date!(2025 - 04 - 01), Taxability::Taxable, Some(rate("12"))),
            entry(date!(2026 - 04 - 01), Taxability::Taxable, Some(rate("18"))),
        ],
    );
    widget.hsn = Some(Hsn::parse("8471").unwrap());
    widget.reverse_charge = true;
    widget.aliases = vec!["Wdgt".to_owned()];
    widget.opening = vec![OpeningStock {
        godown: GodownId(1),
        batch: None,
        qty: Qty(Decimal::from(10)),
        rate: Rate("150.5".parse::<Decimal>().unwrap()),
    }];
    let chem = item(
        2,
        "Chemical",
        vec![
            entry(date!(2025 - 04 - 01), Taxability::Taxable, Some(rate("18"))),
            entry(date!(2026 - 04 - 01), Taxability::Exempt, None),
        ],
    );
    let mut batchy = item(3, "Batchy", Vec::new());
    batchy.batches_enabled = true;
    [widget, chem, batchy]
        .into_iter()
        .map(Command::CreateStockItem)
        .collect()
}

fn company_a(dir: &std::path::Path) -> Api {
    let mut a = ok(Api::create_company(
        &dir.join("a.ledgerly"),
        &company(),
        clock(),
    ));
    let all = ledger_commands()
        .into_iter()
        .chain(unit_and_group_commands())
        .chain(item_commands());
    for c in all {
        ok(a.execute(c));
    }
    a
}

fn books_of(api: &Api) -> Books {
    ok(api.books())
}

fn ledger_named(b: &Books, name: &str) -> Ledger {
    b.masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap()
        .clone()
}

fn item_named(b: &Books, name: &str) -> Option<StockItem> {
    b.masters
        .stock_items
        .values()
        .find(|i| i.name == name)
        .cloned()
}

#[test]
fn gst_details_of_ledgers_and_items_read_back_equal_and_the_rest_is_listed() {
    let dir = tempfile::tempdir().unwrap();
    let a = company_a(dir.path());
    let out = dir.path().join("export");
    std::fs::create_dir(&out).unwrap();
    let summary = ok(a.export_tally_xml(&out));
    let mut b = ok(Api::create_company(
        &dir.path().join("b.ledgerly"),
        &company(),
        clock(),
    ));
    let imported = ok(b.import_tally_xml_file(
        XmlImport::Masters(MasterBehaviour::ModifyWithNewData),
        &summary.masters_path,
    ));
    assert_eq!(imported.errors, 0, "{:?}", imported.exceptions);
    let (ba, bb) = (books_of(&a), books_of(&b));

    // derived: a taxable ledger's five fields are written and read as written.
    for name in ["Export Sales", "Hire Charges"] {
        assert_eq!(
            ledger_named(&bb, name).gst,
            ledger_named(&ba, name).gst,
            "{name}"
        );
    }
    // derived: an exempt classification is not one the import reads, so it is listed, not written.
    assert_eq!(ledger_named(&bb, "Exempt Sales").gst, None);
    let listed = |object: &str, part: &str| {
        summary
            .left_out
            .iter()
            .any(|l| l.object == object && l.reason.contains(part))
    };
    assert!(
        listed("ledger 'Exempt Sales'", "GST classification"),
        "{:?}",
        summary.left_out
    );

    // derived: Widget's HSN, both dated rates, mark, alias, group and opening come back equal.
    let (wa, wb) = (
        item_named(&ba, "Widget").unwrap(),
        item_named(&bb, "Widget").unwrap(),
    );
    assert_eq!(wb.hsn, wa.hsn);
    assert_eq!(wb.gst_history, wa.gst_history);
    assert_eq!(wb.reverse_charge, wa.reverse_charge);
    assert_eq!(wb.aliases, wa.aliases);
    assert_eq!(wb.opening, wa.opening);
    assert_eq!(wb.valuation, wa.valuation);
    assert!(
        !summary
            .left_out
            .iter()
            .any(|l| l.object == "stock item 'Widget'")
    );

    // derived: an exempt entry cannot be read back, so no rate of Chemical is written (the
    // taxable entry alone would give 18 per cent after the exemption began); it is listed.
    assert_eq!(item_named(&bb, "Chemical").unwrap().gst_history, Vec::new());
    assert!(
        listed("stock item 'Chemical'", "dated GST rates"),
        "{:?}",
        summary.left_out
    );
    // derived: an item kept in batches goes out with that setting (round s111; left out whole before).
    assert!(item_named(&bb, "Batchy").unwrap().batches_enabled);
    assert!(!listed("stock item 'Batchy'", ""), "{:?}", summary.left_out);
}
