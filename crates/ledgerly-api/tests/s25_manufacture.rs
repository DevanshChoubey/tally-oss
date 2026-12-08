//! Round s25: bills of materials and the manufacturing journal.
//!
//! Sources, read 2026-11-29:
//! - The manage inventory in manufacturing page
//!   (<https://help.tallysolutions.com/manage-inventory-in-manufacturing-tally/>): a stock item has
//!   bills of materials, each with a Name of BOM and a Unit of manufacture; each line an item, a
//!   godown and the quantity "required to create the unit of manufacture", with an optional type
//!   (Co-Product, By-Product, Scrap) whose Rate (%) is "the percentage of the cost of
//!   production".
//! - The manufacturing journal page (<https://help.tallysolutions.com/manufacturing-journal/>):
//!   "the components specified in the `BoM` are automatically displayed under Components
//!   (Consumption)"; the Rate of each component is entered; co-products, by-products and scrap
//!   take a "% of Cost Allocation"; the Effective Cost is the total Cost of Components (and the
//!   additional cost, not built: the page does not say what its Percentage is of).
//! - The Tally.ERP 9 release 6.3 help, Manufacturing Journal Voucher
//!   (<https://help.tallysolutions.com/article/te9rel63/Voucher_Entry/Inventory_Vouchers/Manufacturing_Journal_Voucher.htm>):
//!   "Amount = Effective Cost x % of Cost Allocation", "Rate = Amount/Quantity", "Allocation to
//!   Primary Item = Effective Cost - Total cost of co-products/by-products/scrap" and "Effective
//!   Rate of Primary Item = Allocation to Primary Item/quantity of the primary item".
//!
//! Derived, not stated: the BOM quantities scale with the quantity made (each is "required to
//! create the unit of manufacture"); a scaled quantity finer than the unit allows gives no
//! prefill, and an allocation that is not a whole number of paise is not worked out (no page
//! says how either rounds). All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unnecessary_wraps,
    reason = "test code: rule B2 lets tests unwrap and panic; the cell helpers match the report's Option cells"
)]

mod s23_fixture;

use std::collections::BTreeMap;

use ledgerly_api::{ApiError, BomFill, Command};
use ledgerly_core::{
    Decimal, GodownId, Outcome, Paise, Period, Qty, Rate, SignedAmount, StockItemId, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, Bom, BomLine, BomLineKind, GodownAllocation, InventoryLine, JournalSide,
    LineRefs, Scenario, StockItem, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_reports::{Cell, ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use s23_fixture::{
    ITEM, KA_BUYER, MAIN, PURCHASE, SALES, SUPPLIER, UNIT, company_file, invoice, ok, vtype, widget,
};
use time::Date;
use time::macros::date;

const GADGET: StockItemId = StockItemId(2);
const OFFCUT: StockItemId = StockItemId(3);

fn q(n: i64) -> Qty {
    Qty(Decimal::from(n))
}

fn r(n: i64) -> Rate {
    Rate(Decimal::from(n))
}

fn rupees(n: i64) -> Paise {
    Paise::new(n * 100)
}

fn named(id: StockItemId, name: &str) -> StockItem {
    StockItem {
        id,
        name: name.to_owned(),
        ..widget()
    }
}

/// One Gadget is made of 4 Widgets and gives 1 Offcut as a by-product with 10% of the cost.
fn standard_bom() -> Bom {
    Bom {
        name: "Standard".to_owned(),
        unit_of_manufacture: q(1),
        lines: vec![
            BomLine {
                item: ITEM,
                godown: MAIN,
                qty: q(4),
                kind: BomLineKind::Component,
            },
            BomLine {
                item: OFFCUT,
                godown: MAIN,
                qty: q(1),
                kind: BomLineKind::ByProduct {
                    cost_percent: r(10),
                },
            },
        ],
    }
}

fn gadget_with(boms: Vec<Bom>) -> StockItem {
    StockItem {
        boms,
        ..named(GADGET, "Gadget")
    }
}

fn purchase(api: &mut ledgerly_api::Api, id: u64, on: Date, qty: i64, amount: i64) {
    let mut draft = invoice(
        BaseVoucherKind::Purchase,
        VoucherMode::ItemInvoice,
        SUPPLIER,
        Some(29),
        Vec::new(),
    );
    draft.inventory_lines = vec![InventoryLine {
        item: ITEM,
        qty: q(qty),
        unit: UNIT,
        rate: Rate(Decimal::from(amount) / Decimal::from(qty)),
        discount_percent: None,
        amount: rupees(amount),
        ledger: Some(PURCHASE),
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty: q(qty),
            amount: rupees(amount),
        }],
        refs: LineRefs::default(),
    }]
    .into();
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines;
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some(format!("P/{id}").into());
    draft.date = on;
    draft.id = VoucherId(id);
    ok(api.execute(Command::PostVoucher(draft)));
}

/// Widgets bought: 60 at 100.00 (6,000.00) on 1 May and 40 at 120.00 (4,800.00) on 1 June, in
/// Main Location. Gadget and Offcut exist; Gadget has the Standard BOM.
fn factory() -> (tempfile::TempDir, ledgerly_api::Api) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::CreateStockItem(named(OFFCUT, "Offcut"))));
    ok(api.execute(Command::CreateStockItem(gadget_with(vec![standard_bom()]))));
    purchase(&mut api, 1, date!(2026 - 05 - 01), 60, 6_000);
    purchase(&mut api, 2, date!(2026 - 06 - 01), 40, 4_800);
    let _ = (SALES, KA_BUYER);
    (dir, api)
}

fn fills(api: &ledgerly_api::Api, bom: &str, n: i64) -> Outcome<Vec<BomFill>> {
    api.bom_fill(GADGET, bom, q(n)).unwrap()
}

#[test]
fn the_bom_lines_scale_with_the_quantity_made() {
    let (_dir, api) = factory();
    // provenance: derived. The BOM makes 1 Gadget from 4 Widgets with 1 Offcut; 5 Gadgets take
    // 5 x 4 = 20 Widgets and give 5 x 1 = 5 Offcuts, the by-product keeping its 10%.
    let Outcome::Value(lines) = fills(&api, "Standard", 5) else {
        panic!("a fill");
    };
    assert_eq!(
        lines,
        vec![
            BomFill {
                item: ITEM,
                godown: MAIN,
                qty: q(20),
                kind: BomLineKind::Component,
            },
            BomFill {
                item: OFFCUT,
                godown: MAIN,
                qty: q(5),
                kind: BomLineKind::ByProduct {
                    cost_percent: r(10),
                },
            },
        ]
    );
}

#[test]
fn a_scaled_quantity_finer_than_the_unit_gives_no_fill() {
    let (_dir, mut api) = factory();
    let mut pair = standard_bom();
    pair.name = "Pair".to_owned();
    pair.unit_of_manufacture = q(2);
    pair.lines[0].qty = q(3);
    ok(api.execute(Command::AlterStockItem(gadget_with(vec![
        standard_bom(),
        pair,
    ]))));
    // provenance: derived. 2 Gadgets take 3 Widgets, so 1 Gadget takes 1.5, and pcs has no
    // decimal places: no quantity is guessed.
    assert!(matches!(fills(&api, "Pair", 1), Outcome::Unsupported(_)));
    // provenance: derived. 4 Gadgets take 6 Widgets and 2 Offcuts.
    let Outcome::Value(lines) = fills(&api, "Pair", 4) else {
        panic!("a fill");
    };
    assert_eq!((lines[0].qty, lines[1].qty), (q(6), q(2)));
    // An unknown BOM name is not a fill either.
    assert!(matches!(fills(&api, "Deluxe", 1), Outcome::Unsupported(_)));
}

fn mline(
    item: StockItemId,
    side: JournalSide,
    n: i64,
    rate: i64,
    alloc: Option<i64>,
) -> InventoryLine {
    InventoryLine {
        item,
        qty: q(n),
        unit: UNIT,
        rate: r(rate),
        discount_percent: None,
        amount: Paise::ZERO,
        ledger: None,
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty: q(n),
            amount: Paise::ZERO,
        }],
        refs: LineRefs {
            side: Some(side),
            cost_allocation: alloc.map(r),
            ..LineRefs::default()
        },
    }
}

fn journal(id: u64, on: Date, lines: Vec<InventoryLine>) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::StockJournal),
        number: Some(format!("MJ/{id}").into()),
        series: None,
        date: on,
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: Vec::new(),
        inventory_lines: lines.into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    }
}

/// 5 Gadgets from 20 Widgets typed at 100.00, with 5 Offcuts taking 10% of the cost.
fn five_gadgets(widget_rate: i64) -> Voucher {
    journal(
        3,
        date!(2026 - 08 - 01),
        vec![
            mline(GADGET, JournalSide::Destination, 5, 0, None),
            mline(ITEM, JournalSide::Source, 20, widget_rate, None),
            mline(OFFCUT, JournalSide::Destination, 5, 0, Some(10)),
        ],
    )
}

#[test]
fn the_engine_works_out_the_effective_cost_and_each_allocation() {
    let (_dir, api) = factory();
    let Outcome::Value(made) = api.manufacture(&five_gadgets(100)).unwrap() else {
        panic!("worked out");
    };
    // provenance: derived. Cost of Components 20 x 100.00 = 2,000.00 = Effective Cost (no
    // additional cost). Offcut: 2,000.00 x 10% = 200.00, Rate 200.00 / 5 = 40.00. Allocation to
    // Primary Item 2,000.00 - 200.00 = 1,800.00; Effective Rate 1,800.00 / 5 = 360.00.
    assert_eq!(made.cost_of_components, rupees(2_000));
    assert_eq!(made.effective_cost, rupees(2_000));
    assert_eq!(made.primary_allocation, rupees(1_800));
    assert_eq!(made.primary_rate, r(360));
    let l = &made.voucher.inventory_lines;
    assert_eq!((l[0].amount, l[0].rate), (rupees(1_800), r(360)));
    assert_eq!(l[0].godowns[0].amount, rupees(1_800));
    assert_eq!(
        (l[1].amount, l[1].godowns[0].amount),
        (rupees(2_000), rupees(2_000))
    );
    assert_eq!((l[2].amount, l[2].rate), (rupees(200), r(40)));
}

fn report() -> ReportParams {
    ReportParams {
        kind: ReportKind::StockSummary,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2027 - 03 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn closing(api: &ledgerly_api::Api, name: &str) -> (Option<Cell>, Option<Cell>) {
    let summary = ok(api.report(&report()));
    let row = summary
        .rows
        .iter()
        .find(|r| r.depth == 0 && r.label == name)
        .unwrap_or_else(|| panic!("a row for {name}"));
    (row.cells.get(6).cloned(), row.cells.get(7).cloned())
}

fn qty(n: i64) -> Option<Cell> {
    Some(Cell::Qty(q(n)))
}

fn dr(n: i64) -> Option<Cell> {
    Some(Cell::Amount(SignedAmount::dr(rupees(n))))
}

#[test]
fn a_posted_manufacturing_journal_values_the_goods_made_at_their_allocation() {
    let (_dir, mut api) = factory();
    // The typed component rate (100.00) differs from the Widget's average cost (108.00).
    let Outcome::Value(made) = api.manufacture(&five_gadgets(100)).unwrap() else {
        panic!("worked out");
    };
    ok(api.execute(Command::PostVoucher(made.voucher)));
    // provenance: derived. The Widgets consumed leave at the Widget's own costing method
    // (journal.rs: consumption is an issue like any other): average cost pool 100 for 10,800.00,
    // rate 108.00; closing 100 - 20 = 80 x 108.00 = 8,640.00. The goods made arrive at the
    // amounts the engine allocated: 5 Gadgets for 1,800.00 and 5 Offcuts for 200.00.
    assert_eq!(closing(&api, "Widget"), (qty(80), dr(8_640)));
    assert_eq!(closing(&api, "Gadget"), (qty(5), dr(1_800)));
    assert_eq!(closing(&api, "Offcut"), (qty(5), dr(200)));
}

#[test]
fn an_allocation_that_is_not_a_whole_number_of_paise_is_not_worked_out() {
    let (_dir, api) = factory();
    let mut v = five_gadgets(100);
    // 20 Widgets at 16.6667 would not be whole paise either; use 3 Widgets at 111.11 = 333.33.
    v.inventory_lines[1] = mline(ITEM, JournalSide::Source, 3, 0, None);
    v.inventory_lines[1].rate = Rate(Decimal::new(11_111, 2));
    // provenance: derived. 333.33 x 10% = 33.333, not a whole number of paise; no page says how
    // it rounds.
    let out = api.manufacture(&v).unwrap();
    assert!(matches!(out, Outcome::Unsupported(_)), "{out:?}");
}

fn refusal(out: Result<Outcome<ledgerly_api::CommandResult>, ApiError>) -> String {
    match out {
        Err(e) => e.to_string(),
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_journal_whose_allocated_amounts_do_not_follow_the_cost_is_refused() {
    let (_dir, mut api) = factory();
    let Outcome::Value(made) = api.manufacture(&five_gadgets(100)).unwrap() else {
        panic!("worked out");
    };
    let mut v = made.voucher;
    // provenance: derived. 10% of 2,000.00 is 200.00; 250.00 typed for the Offcut is refused.
    v.inventory_lines[2].amount = rupees(250);
    v.inventory_lines[2].godowns[0].amount = rupees(250);
    v.inventory_lines[0].amount = rupees(1_750);
    v.inventory_lines[0].godowns[0].amount = rupees(1_750);
    let text = refusal(api.execute(Command::PostVoucher(v)));
    assert!(text.contains("% of Cost Allocation"), "{text}");
    assert!(api.books().is_ok());
}

#[test]
fn an_allocation_on_a_component_or_a_journal_without_one_primary_item_is_refused() {
    let (_dir, mut api) = factory();
    let mut on_source = five_gadgets(100);
    on_source.inventory_lines[1].refs.cost_allocation = Some(r(5));
    let text = refusal(api.execute(Command::PostVoucher(on_source)));
    assert!(text.contains("consumed"), "{text}");
    let two_primary = journal(
        3,
        date!(2026 - 08 - 01),
        vec![
            mline(GADGET, JournalSide::Destination, 5, 360, None),
            mline(ITEM, JournalSide::Source, 20, 100, None),
            mline(OFFCUT, JournalSide::Destination, 5, 40, None),
            mline(OFFCUT, JournalSide::Destination, 1, 40, Some(10)),
        ],
    );
    let out = api.manufacture(&two_primary).unwrap();
    assert!(matches!(out, Outcome::Unsupported(_)), "{out:?}");
    let all = journal(
        3,
        date!(2026 - 08 - 01),
        vec![
            mline(GADGET, JournalSide::Destination, 5, 0, None),
            mline(ITEM, JournalSide::Source, 20, 100, None),
            mline(OFFCUT, JournalSide::Destination, 5, 0, Some(100)),
        ],
    );
    // provenance: derived. 100% to the Offcut leaves nothing for the Gadget, and a production
    // line with no amount is refused (journal.rs).
    let out = api.manufacture(&all).unwrap();
    assert!(matches!(out, Outcome::Unsupported(_)), "{out:?}");
}

fn refused_bom(bom: Bom) -> String {
    let (_dir, mut api) = factory();
    let text = refusal(api.execute(Command::AlterStockItem(gadget_with(vec![bom]))));
    assert!(api.books().is_ok());
    text
}

#[test]
fn a_bom_that_cannot_make_anything_is_refused() {
    let blank = refused_bom(Bom {
        name: " ".to_owned(),
        ..standard_bom()
    });
    assert!(blank.contains("Name of BOM"), "{blank}");
    let zero = refused_bom(Bom {
        unit_of_manufacture: q(0),
        ..standard_bom()
    });
    assert!(zero.contains("Unit of manufacture"), "{zero}");
    let mut no_component = standard_bom();
    no_component.lines.remove(0);
    let none = refused_bom(no_component);
    assert!(none.contains("component"), "{none}");
    let mut itself = standard_bom();
    itself.lines[0].item = GADGET;
    let own = refused_bom(itself);
    assert!(own.contains("itself"), "{own}");
    let mut unknown = standard_bom();
    unknown.lines[0].item = StockItemId(99);
    let missing = refused_bom(unknown);
    assert!(missing.contains("99"), "{missing}");
    let mut nowhere = standard_bom();
    nowhere.lines[0].godown = GodownId(99);
    let godown = refused_bom(nowhere);
    assert!(godown.contains("godown"), "{godown}");
    let mut empty = standard_bom();
    empty.lines[0].qty = q(0);
    let qty_zero = refused_bom(empty);
    assert!(qty_zero.contains("quantity"), "{qty_zero}");
}

#[test]
fn a_bom_whose_percentages_leave_nothing_for_the_item_is_refused() {
    let mut all = standard_bom();
    all.lines[1].kind = BomLineKind::Scrap {
        cost_percent: r(100),
    };
    let text = refused_bom(all);
    assert!(text.contains("100"), "{text}");
    let mut both = standard_bom();
    both.lines.push(BomLine {
        item: ITEM,
        godown: MAIN,
        qty: q(1),
        kind: BomLineKind::CoProduct { cost_percent: r(5) },
    });
    let text = refused_bom(both);
    assert!(text.contains("both"), "{text}");
}

#[test]
fn two_boms_of_one_name_are_refused() {
    let (_dir, mut api) = factory();
    let mut again = standard_bom();
    again.name = "STANDARD".to_owned();
    let text = refusal(api.execute(Command::AlterStockItem(gadget_with(vec![
        standard_bom(),
        again,
    ]))));
    assert!(text.contains("twice"), "{text}");
}

#[test]
fn an_item_or_godown_named_in_a_bom_cannot_be_deleted() {
    let (_dir, mut api) = factory();
    let text = refusal(api.execute(Command::DeleteStockItem(OFFCUT)));
    assert!(text.contains("Gadget"), "{text}");
    let store = ledgerly_model::Godown {
        id: GodownId(2),
        name: "Store Room".to_owned(),
        parent: None,
        tally: None,
    };
    ok(api.execute(Command::CreateGodown(store)));
    let mut bom = standard_bom();
    bom.lines[1].godown = GodownId(2);
    ok(api.execute(Command::AlterStockItem(gadget_with(vec![bom]))));
    let text = refusal(api.execute(Command::DeleteGodown(GodownId(2))));
    assert!(text.contains("Gadget"), "{text}");
}

const WAGES: ledgerly_core::LedgerId = ledgerly_core::LedgerId(40);

/// The factory with a Manufacturing wages ledger for the additional cost.
fn factory_with_wages() -> (tempfile::TempDir, ledgerly_api::Api) {
    let (dir, mut api) = factory();
    ok(api.execute(Command::CreateLedger(s23_fixture::plain(
        WAGES,
        "Manufacturing wages",
        ledgerly_model::ReservedGroup::DirectExpenses,
    ))));
    (dir, api)
}

fn with_wages(mut v: Voucher, rupees_: i64) -> Voucher {
    v.additional_costs = vec![ledgerly_model::AdditionalCost {
        ledger: WAGES,
        amount: rupees(rupees_),
    }]
    .into();
    v
}

/// Sources: the Tally.ERP 9 release 4.9 manufacturing journal voucher page
/// (<https://help.tallysolutions.com/docs/te9rel49/03_VOUCHER_ENTRY_IN_TALLY/02_Inventory_Vouchers/Manufacturing_Journal_Voucher.htm>,
/// read 2026-11-29): the additional cost incurred is entered, and its worked example takes
/// 20,00,000 of components and 20,000 of additional cost to an Effective Cost of 20,20,000, the
/// by-product's share taken of that; the release 6.5 page
/// (<https://help.tallysolutions.com/docs/te9rel65/Voucher_Entry/Inventory_Vouchers/Manufacturing_Journal_Voucher.htm>):
/// the value of additional cost "will be added to the stock item cost" and is not posted to the
/// ledger.
#[test]
fn an_additional_cost_is_added_to_the_effective_cost_and_shared_by_the_allocation() {
    let (_dir, mut api) = factory_with_wages();
    let Outcome::Value(made) = api
        .manufacture(&with_wages(five_gadgets(100), 100))
        .unwrap()
    else {
        panic!("worked out");
    };
    // provenance: derived. Cost of Components 20 x 100.00 = 2,000.00; Effective Cost 2,000.00 +
    // 100.00 = 2,100.00; Offcut 10% = 210.00, Rate 210.00 / 5 = 42.00; primary 2,100.00 - 210.00
    // = 1,890.00, Effective Rate 1,890.00 / 5 = 378.00.
    assert_eq!(made.cost_of_components, rupees(2_000));
    assert_eq!(made.effective_cost, rupees(2_100));
    assert_eq!(made.primary_allocation, rupees(1_890));
    assert_eq!(made.primary_rate, r(378));
    assert_eq!(made.voucher.inventory_lines[2].amount, rupees(210));
    ok(api.execute(Command::PostVoucher(made.voucher)));
    // provenance: derived. The goods made carry the additional cost; no account changes, since
    // the journal has no ledger line.
    assert_eq!(closing(&api, "Gadget"), (qty(5), dr(1_890)));
    assert_eq!(closing(&api, "Offcut"), (qty(5), dr(210)));
    let books = ok(api.books());
    let posted = books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some("MJ/3"))
        .unwrap();
    assert_eq!(posted.ledger_lines, Vec::new());
    assert_eq!(posted.additional_costs.len(), 1);
}

#[test]
fn amounts_that_leave_out_the_additional_cost_are_refused() {
    let (_dir, mut api) = factory_with_wages();
    let Outcome::Value(made) = api.manufacture(&five_gadgets(100)).unwrap() else {
        panic!("worked out");
    };
    // provenance: derived. Worked out without the 100.00, the Offcut holds 200.00, but 10% of
    // 2,100.00 is 210.00.
    let text = refusal(api.execute(Command::PostVoucher(with_wages(made.voucher, 100))));
    assert!(text.contains("% of Cost Allocation"), "{text}");
}

#[test]
fn an_additional_cost_needs_a_manufacturing_journal_a_ledger_and_an_amount() {
    let (_dir, mut api) = factory_with_wages();
    let Outcome::Value(made) = api
        .manufacture(&with_wages(five_gadgets(100), 100))
        .unwrap()
    else {
        panic!("worked out");
    };
    let mut no_amount = made.voucher.clone();
    no_amount.additional_costs[0].amount = Paise::ZERO;
    let text = refusal(api.execute(Command::PostVoucher(no_amount)));
    assert!(text.contains("additional cost"), "{text}");
    let mut nowhere = made.voucher.clone();
    nowhere.additional_costs[0].ledger = ledgerly_core::LedgerId(99);
    let text = refusal(api.execute(Command::PostVoucher(nowhere)));
    assert!(text.contains("99"), "{text}");
    // A plain stock journal (no line takes an allocation and none is the primary item of a
    // manufacture) takes no additional cost either.
    let mut transfer = journal(
        4,
        date!(2026 - 08 - 01),
        vec![
            mline(ITEM, JournalSide::Source, 2, 100, None),
            mline(ITEM, JournalSide::Destination, 2, 100, None),
        ],
    );
    for l in &mut transfer.inventory_lines {
        l.amount = rupees(200);
        l.godowns[0].amount = rupees(200);
    }
    let text = refusal(api.execute(Command::PostVoucher(with_wages(transfer, 50))));
    assert!(text.contains("additional cost"), "{text}");
}

/// Seen failing (round s25): the earlier exactness check took 1,800.00 / 7 as exact, since the
/// 28-digit quotient multiplied back to 1,800.00, and worked out a rate. Checked by mutation too:
/// the message without the item's name failed it.
#[test]
fn a_rate_that_is_not_exact_names_the_item_and_is_not_worked_out() {
    let (_dir, api) = factory();
    let mut v = five_gadgets(100);
    v.inventory_lines[0] = mline(GADGET, JournalSide::Destination, 7, 0, None);
    // provenance: derived. 2,000.00 less the Offcut's 200.00 leaves 1,800.00 for 7 Gadgets, and
    // 1,800.00 / 7 is not an exact rate; no page says how a rate rounds.
    let Outcome::Unsupported(u) = api.manufacture(&v).unwrap() else {
        panic!("not worked out");
    };
    assert_eq!(
        u.reason,
        "Gadget: 1800.00 over 7 is not an exact rate; no page says how the rate rounds"
    );
}

/// Seen failing (round s25): the refusal read "bill of materials: bill of materials: Standard:
/// ...", the field named twice, since the stock crate's error already carries it.
#[test]
fn a_bom_refusal_names_the_field_once() {
    let mut all = standard_bom();
    all.lines[1].kind = BomLineKind::Scrap {
        cost_percent: r(100),
    };
    // provenance: derived. The Offcut takes 100 per cent of the cost, which leaves nothing for
    // the Gadget (check_boms: a total of 100 or more is refused).
    assert_eq!(
        refused_bom(all),
        "bill of materials: Standard: the Rate (%) of the lines made total 100, so 100 per cent \
         or more of the cost leaves nothing for Gadget"
    );
}
