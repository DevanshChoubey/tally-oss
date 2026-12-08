//! S25: cost-centre allocations on a voucher line are checked before the voucher is saved.
//!
//! Source, read 2026-11-29: `help.tallysolutions.com/allocate-payments-to-cost-centre/` and
//! `help.tallysolutions.com/tally/cost-centre-allocation-tally/` (on a ledger with cost centres the
//! amount of the line is allocated, centre by centre, within a cost category; a centre belongs to
//! one category). Whether part of a line may stay unallocated is not stated there; the XML import
//! (`ledgerly-tally-bridge`, `CostSumMismatch`) already refuses a category whose allocations do
//! not add up to the line, and entry follows the same rule, recorded in design/PARITY-GAPS.md.
//!
//! Provenance: `derived`, with the paise sums written at each case.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use ledgerly_core::{
    CompanyId, CostCategoryId, CostCentreId, GroupId, LedgerId, Paise, SignedAmount, StateCode,
    VoucherId, VoucherTypeId,
};
use ledgerly_model::validate::validate_voucher;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, CostAllocation, CostCategory, CostCentre, EntityKind,
    Features, Ledger, LedgerLine, Masters, NegativeStockPolicy, NumberingConfig, NumberingMethod,
    RestartPeriod, Voucher, VoucherError, VoucherMode, VoucherStatus, VoucherType,
};
use time::macros::date;

const JOURNAL: VoucherTypeId = VoucherTypeId(2);
const CASH: LedgerId = LedgerId(10);
const TRAVEL: LedgerId = LedgerId(20);
const PRIMARY: CostCategoryId = CostCategoryId(1);
const PROJECTS: CostCategoryId = CostCategoryId(2);
const PUNE: CostCentreId = CostCentreId(31);
const NASHIK: CostCentreId = CostCentreId(32);
const DRIP: CostCentreId = CostCentreId(41);

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_string(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: vec![],
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Proprietorship,
        features: Features {
            cost_centres: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn ledger(id: LedgerId, cost: bool) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: format!("L{}", id.0),
        aliases: vec![],
        group: Some(GroupId(1)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: cost,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
    }
}

fn masters() -> Masters {
    let mut m = Masters::default();
    m.ledgers.insert(CASH, ledger(CASH, false));
    m.ledgers.insert(TRAVEL, ledger(TRAVEL, true));
    m.voucher_types.insert(
        JOURNAL,
        VoucherType {
            id: JOURNAL,
            name: "Journal".to_string(),
            base: BaseVoucherKind::Journal,
            abbreviation: String::new(),
            numbering: NumberingConfig {
                method: NumberingMethod::Automatic,
                prevent_renumbering: false,
                prefix: String::new(),
                suffix: String::new(),
                width: 0,
                restart: RestartPeriod::Never,
                series: vec![],
                start: 1,
                prefill_zero: true,
            },
            active: true,
            tally: None,
            print_after_save: false,
            renumber: ledgerly_model::Renumbering::Retain,
        },
    );
    for (id, name) in [(PRIMARY, "Primary Cost Category"), (PROJECTS, "Projects")] {
        m.cost_categories.insert(
            id,
            CostCategory {
                id,
                name: name.to_string(),
            },
        );
    }
    for (id, name, category) in [
        (PUNE, "Pune", PRIMARY),
        (NASHIK, "Nashik", PRIMARY),
        (DRIP, "Drip project", PROJECTS),
    ] {
        m.cost_centres.insert(
            id,
            CostCentre {
                id,
                name: name.to_string(),
                category,
                parent: None,
            },
        );
    }
    m
}

fn alloc(category: CostCategoryId, centre: CostCentreId, paise: i64) -> CostAllocation {
    CostAllocation {
        category,
        centre,
        amount: Paise::new(paise),
    }
}

/// A journal of Travel Dr 1,000.00 / Cash Cr 1,000.00 with `cost` on the Travel line.
fn journal(cost: Vec<CostAllocation>) -> Voucher {
    let line = |ledger, amount, cost| LedgerLine {
        ineligible_itc: None,
        ledger,
        amount,
        bills: vec![].into(),
        cost,
        bank: None,
    };
    Voucher {
        id: VoucherId(1),
        type_id: JOURNAL,
        number: None,
        series: None,
        date: date!(2026 - 06 - 10),
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(TRAVEL, SignedAmount::dr(Paise::new(100_000)), cost.into()),
            line(CASH, SignedAmount::cr(Paise::new(100_000)), vec![].into()),
        ],
        inventory_lines: vec![].into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    }
}

fn invalid_cost(r: Result<(), VoucherError>) -> String {
    match r {
        Err(VoucherError::Invalid { field, reason }) if field == "line 1 cost centres" => reason,
        other => panic!("expected a cost centre refusal on line 1, got {other:?}"),
    }
}

#[test]
fn a_line_allocated_in_full_in_each_category_is_accepted() {
    // derived: Primary 60,000 + 40,000 = 1,00,000 paise; Projects 1,00,000 paise; line 1,00,000.
    let v = journal(vec![
        alloc(PRIMARY, PUNE, 60_000),
        alloc(PRIMARY, NASHIK, 40_000),
        alloc(PROJECTS, DRIP, 100_000),
    ]);
    assert_eq!(validate_voucher(&v, &masters(), &company()), Ok(()));
}

#[test]
fn a_line_with_no_allocation_is_accepted() {
    assert_eq!(
        validate_voucher(&journal(vec![]), &masters(), &company()),
        Ok(())
    );
}

#[test]
fn a_category_allocated_short_of_the_line_is_refused() {
    // derived: 60,000 paise allocated against a 1,00,000 paise line: 40,000 short.
    let v = journal(vec![alloc(PRIMARY, PUNE, 60_000)]);
    let reason = invalid_cost(validate_voucher(&v, &masters(), &company()));
    assert!(
        reason.contains("Primary Cost Category")
            && reason.contains("600.00")
            && reason.contains("1,000.00"),
        "{reason}"
    );
}

#[test]
fn a_category_allocated_beyond_the_line_is_refused() {
    // derived: 60,000 + 50,000 = 1,10,000 paise against a 1,00,000 paise line.
    let v = journal(vec![
        alloc(PRIMARY, PUNE, 60_000),
        alloc(PRIMARY, NASHIK, 50_000),
    ]);
    let reason = invalid_cost(validate_voucher(&v, &masters(), &company()));
    assert!(reason.contains("1,100.00"), "{reason}");
}

#[test]
fn a_centre_outside_its_category_is_refused() {
    let v = journal(vec![alloc(PRIMARY, DRIP, 100_000)]);
    let reason = invalid_cost(validate_voucher(&v, &masters(), &company()));
    assert!(reason.contains("Drip project"), "{reason}");
}

#[test]
fn an_unknown_centre_or_category_is_refused() {
    let v = journal(vec![alloc(PRIMARY, CostCentreId(99), 100_000)]);
    invalid_cost(validate_voucher(&v, &masters(), &company()));
    let v = journal(vec![alloc(CostCategoryId(9), PUNE, 100_000)]);
    invalid_cost(validate_voucher(&v, &masters(), &company()));
}

#[test]
fn a_negative_allocation_is_refused() {
    let v = journal(vec![
        alloc(PRIMARY, PUNE, 110_000),
        alloc(PRIMARY, NASHIK, -10_000),
    ]);
    invalid_cost(validate_voucher(&v, &masters(), &company()));
}

// Round s47: the cost centres of an item invoice line, kept with the line (`LineRefs::cost`).
// Source: help.tallysolutions.com/tally-prime/sales-process/salesperson-details-collection-commission-tally/
// (read 2026-12-07): in an item invoice the sales ledger is chosen for the item, and its Cost
// Centre Allocations take the item's value. The parts of a category add up to the line, as on a
// ledger line above.

/// The journal above with one item line of 1,000.00 to Travel carrying `cost`.
fn with_item(cost: Vec<CostAllocation>) -> Voucher {
    let mut v = journal(vec![]);
    v.inventory_lines = vec![ledgerly_model::InventoryLine {
        item: ledgerly_core::StockItemId(1),
        qty: ledgerly_core::Qty(rust_decimal::Decimal::from(4)),
        unit: ledgerly_core::UnitId(1),
        rate: ledgerly_core::Rate(rust_decimal::Decimal::from(250)),
        discount_percent: None,
        amount: Paise::new(100_000),
        ledger: Some(TRAVEL),
        godowns: vec![],
        refs: ledgerly_model::LineRefs {
            cost: cost.into(),
            ..ledgerly_model::LineRefs::default()
        },
    }]
    .into();
    v
}

fn invalid_item_cost(r: Result<(), VoucherError>) -> String {
    match r {
        Err(VoucherError::Invalid { field, reason })
            if field == "inventory line 1 cost centres" =>
        {
            reason
        }
        other => panic!("expected a cost centre refusal on inventory line 1, got {other:?}"),
    }
}

#[test]
fn an_item_line_allocated_in_full_is_accepted() {
    // derived: 60,000 + 40,000 = 1,00,000 paise, the line's amount.
    let v = with_item(vec![
        alloc(PRIMARY, PUNE, 60_000),
        alloc(PRIMARY, NASHIK, 40_000),
    ]);
    assert_eq!(validate_voucher(&v, &masters(), &company()), Ok(()));
}

#[test]
fn an_item_line_allocated_short_is_refused() {
    // derived: 60,000 paise allocated of a 1,00,000 paise line.
    let v = with_item(vec![alloc(PRIMARY, PUNE, 60_000)]);
    let reason = invalid_item_cost(validate_voucher(&v, &masters(), &company()));
    assert!(
        reason.contains("Primary Cost Category")
            && reason.contains("600.00")
            && reason.contains("1,000.00"),
        "{reason}"
    );
}

#[test]
fn an_item_line_centre_of_another_category_is_refused() {
    let v = with_item(vec![alloc(PRIMARY, DRIP, 100_000)]);
    let reason = invalid_item_cost(validate_voucher(&v, &masters(), &company()));
    assert!(reason.contains("Drip project"), "{reason}");
}

#[test]
fn an_item_line_cost_is_kept_in_the_stored_form() {
    let v = with_item(vec![alloc(PRIMARY, PUNE, 100_000)]);
    let text = serde_json::to_string(&v).unwrap();
    let back: Voucher = serde_json::from_str(&text).unwrap();
    assert_eq!(back, v);
    // An item line with no cost and no other reference stores no "refs", as before round s47.
    let plain = serde_json::to_value(&with_item(vec![]).inventory_lines[0]).unwrap();
    assert!(plain.get("refs").is_none(), "{plain}");
}
