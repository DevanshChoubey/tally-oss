//! Card RP5: ledger vouchers and group summary tests. Hand-built books; every expected figure is
//! derived in a comment (provenance: derived, plain double-entry arithmetic from the postings).
//!
//! Chart (all names fictional):
//!
//! ```text
//! 2 Current Assets (primary, Asset)
//!   3 Cash-in-Hand        ledger 11 Cash        opening Dr 1,000
//!   4 Sundry Debtors      ledger 12 Customer One  opening Dr 100
//!                         ledger 14 Customer Two  opening nil
//! 5 Sales Accounts (primary) ledger 13 Sales
//! ```
//!
//! `rs(n)` is `n` rupees.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use ledgerly_core::{
    CompanyId, Date, DrCr, GroupId, LedgerId, Outcome, Paise, Period, SignedAmount, StateCode,
    VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, Group, Ledger, Masters, Nature,
    NegativeStockPolicy, NumberingConfig, NumberingMethod, Posting, ReservedLedger, RestartPeriod,
    Scenario, VoucherStatus, VoucherType,
};
use ledgerly_reports::{
    Cell, ColumnSpec, Detail, DrillKey, Report, ReportError, ReportKind, ReportParams, RowKind,
    ledger::{group_ledgers, group_summary, ledger_vouchers},
};
use time::macros::date;

const CASH: u64 = 11;
const CUST1: u64 = 12;
const SALES: u64 = 13;
const CUST2: u64 = 14;
const JOURNAL: u64 = 1;
const MEMO: u64 = 2;

fn rs(n: i64) -> Paise {
    Paise::new(n * 100)
}

fn group(id: u64, name: &str, parent: Option<u64>, nature: Option<Nature>) -> Group {
    Group {
        ineligible_itc: None,
        id: GroupId(id),
        name: name.to_string(),
        aliases: vec![],
        parent: parent.map(GroupId),
        reserved: None,
        nature,
        affects_gross_profit: false,
        tally: None,
    }
}

fn ledger(id: u64, name: &str, group: u64, opening: SignedAmount) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id: LedgerId(id),
        name: name.to_string(),
        aliases: vec![],
        group: Some(GroupId(group)),
        opening,
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn voucher_type(id: u64, name: &str, base: BaseVoucherKind) -> VoucherType {
    VoucherType {
        id: VoucherTypeId(id),
        name: name.to_string(),
        base,
        abbreviation: name.to_string(),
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
    }
}

fn books() -> Books {
    let mut masters = Masters::default();
    for g in [
        group(2, "Current Assets", None, Some(Nature::Asset)),
        group(3, "Cash-in-Hand", Some(2), None),
        group(4, "Sundry Debtors", Some(2), None),
        group(5, "Sales Accounts", None, Some(Nature::Income)),
    ] {
        masters.groups.insert(g.id, g);
    }
    for l in [
        ledger(CASH, "Cash", 3, SignedAmount::dr(rs(1_000))),
        ledger(CUST1, "Customer One", 4, SignedAmount::dr(rs(100))),
        ledger(SALES, "Sales", 5, SignedAmount::dr(Paise::ZERO)),
        ledger(CUST2, "Customer Two", 4, SignedAmount::dr(Paise::ZERO)),
    ] {
        masters.ledgers.insert(l.id, l);
    }
    for t in [
        voucher_type(JOURNAL, "Journal", BaseVoucherKind::Journal),
        voucher_type(MEMO, "Memorandum", BaseVoucherKind::Memorandum),
    ] {
        masters.voucher_types.insert(t.id, t);
    }
    Books {
        company: Company {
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
            features: Features::default(),
            negative_stock: NegativeStockPolicy::Block,
            keyboard_preset: None,
        },
        masters,
        vouchers: BTreeMap::new().into(),
        postings: vec![].into(),
        stock_moves: vec![].into(),
    }
}

/// One two-line voucher: Dr `dr`, Cr `cr`, `amount`.
#[expect(clippy::too_many_arguments, reason = "flat test helper")]
fn voucher(
    b: &mut Books,
    id: u64,
    on: Date,
    dr: u64,
    cr: u64,
    amount: Paise,
    status: VoucherStatus,
    type_id: u64,
) {
    for (ledger, side) in [(dr, DrCr::Dr), (cr, DrCr::Cr)] {
        b.postings.push(Posting {
            voucher: VoucherId(id),
            date: on,
            ledger: LedgerId(ledger),
            amount: SignedAmount { amount, side },
            status,
            type_id: VoucherTypeId(type_id),
        });
    }
}

fn regular(b: &mut Books, id: u64, on: Date, dr: u64, cr: u64, amount: Paise) {
    voucher(b, id, on, dr, cr, amount, VoucherStatus::Regular, JOURNAL);
}

fn params(kind: ReportKind, from: Date, to: Date) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(from, to).unwrap(),
        as_of: to,
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ledgerly_reports::ReportFilter::default(),
        exceptions_only: false,
    }
}

fn lv_params(ledger: u64, from: Date, to: Date) -> ReportParams {
    params(ReportKind::LedgerVouchers(LedgerId(ledger)), from, to)
}

fn lv(b: &Books, p: &ReportParams, ledger: u64) -> Report {
    match ledger_vouchers(b, p, LedgerId(ledger)).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("unexpectedly unsupported: {u:?}"),
    }
}

fn gs(b: &Books, p: &ReportParams, group: u64) -> Report {
    match group_summary(b, p, GroupId(group)).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("unexpectedly unsupported: {u:?}"),
    }
}

/// The balance cell (last column) of row `i` as (amount, side).
fn bal(r: &Report, i: usize) -> (Paise, DrCr) {
    match &r.rows[i].cells[6] {
        Cell::Amount(a) => (a.amount, a.side),
        other @ (Cell::Signed(_)
        | Cell::Qty(_)
        | Cell::Text(_)
        | Cell::Date(_)
        | Cell::Empty
        | Cell::Provisional { .. }
        | Cell::Unsupported(_)) => panic!("balance cell is {other:?}"),
    }
}

fn amount(c: &Cell) -> Option<SignedAmount> {
    match c {
        Cell::Amount(a) => Some(*a),
        Cell::Empty => None,
        Cell::Signed(_)
        | Cell::Qty(_)
        | Cell::Text(_)
        | Cell::Date(_)
        | Cell::Provisional { .. }
        | Cell::Unsupported(_) => panic!("unexpected cell {c:?}"),
    }
}

fn unsupported_what(r: Result<Outcome<Report>, ReportError>) -> String {
    match r.unwrap() {
        Outcome::Unsupported(u) => u.what,
        Outcome::Value(_) => panic!("expected Unsupported"),
    }
}

/// Cash: opening Dr 1,000 (1 Apr). Vouchers on Cash:
/// 5 Apr Dr 500, 10 Apr Cr 200, 20 Apr Dr 50.
fn cash_books() -> Books {
    let mut b = books();
    regular(&mut b, 1, date!(2026 - 04 - 05), CASH, CUST1, rs(500));
    regular(&mut b, 2, date!(2026 - 04 - 10), CUST1, CASH, rs(200));
    regular(&mut b, 3, date!(2026 - 04 - 20), CASH, SALES, rs(50));
    b
}

#[test]
fn running_balance_per_line() {
    // provenance: derived — running balance = opening + sum of signed lines so far (Dr positive).
    // 1,000 Dr; +500 -> 1,500 Dr; -200 -> 1,300 Dr; +50 -> 1,350 Dr.
    let b = cash_books();
    let p = lv_params(CASH, date!(2026 - 04 - 01), date!(2026 - 04 - 30));
    let r = lv(&b, &p, CASH);
    // Opening, 3 vouchers, closing.
    assert_eq!(r.rows.len(), 5);
    assert_eq!(bal(&r, 0), (rs(1_000), DrCr::Dr));
    assert_eq!(bal(&r, 1), (rs(1_500), DrCr::Dr));
    assert_eq!(bal(&r, 2), (rs(1_300), DrCr::Dr));
    assert_eq!(bal(&r, 3), (rs(1_350), DrCr::Dr));
    assert_eq!(bal(&r, 4), (rs(1_350), DrCr::Dr));
    assert_eq!(r.rows[1].key, Some(DrillKey::Voucher(VoucherId(1))));
    assert_eq!(r.rows[1].kind, RowKind::Voucher);
    // Debit total 500 + 50 = 550; credit total 200.
    assert_eq!(amount(&r.totals[4]), Some(SignedAmount::dr(rs(550))));
    assert_eq!(amount(&r.totals[5]), Some(SignedAmount::cr(rs(200))));
    assert_eq!(amount(&r.totals[6]), Some(SignedAmount::dr(rs(1_350))));
    // Debit and credit columns of a line.
    assert_eq!(amount(&r.rows[1].cells[4]), Some(SignedAmount::dr(rs(500))));
    assert_eq!(amount(&r.rows[1].cells[5]), None);
    assert_eq!(amount(&r.rows[2].cells[5]), Some(SignedAmount::cr(rs(200))));
    assert_eq!(amount(&r.rows[2].cells[4]), None);
}

#[test]
fn opening_row_is_ledger_opening_at_period_start() {
    // provenance: derived — opening of a period = ledger opening + included lines dated before it.
    // Period from 10 Apr: 1,000 + 500 (5 Apr) = 1,500 Dr. Lines in period: -200 -> 1,300; +50 -> 1,350.
    let b = cash_books();
    let p = lv_params(CASH, date!(2026 - 04 - 10), date!(2026 - 04 - 30));
    let r = lv(&b, &p, CASH);
    assert_eq!(r.rows.len(), 4);
    assert_eq!(r.rows[0].label, "Opening Balance");
    assert_eq!(bal(&r, 0), (rs(1_500), DrCr::Dr));
    assert_eq!(bal(&r, 1), (rs(1_300), DrCr::Dr));
    assert_eq!(bal(&r, 2), (rs(1_350), DrCr::Dr));
    assert_eq!(r.rows[3].label, "Closing Balance");
}

#[test]
fn opening_row_with_no_activity_is_the_master_opening() {
    // provenance: derived — no postings: opening = closing = ledger opening (Dr 1,000).
    let b = books();
    let p = lv_params(CASH, date!(2026 - 04 - 01), date!(2026 - 04 - 30));
    let r = lv(&b, &p, CASH);
    assert_eq!(r.rows.len(), 2);
    assert_eq!(bal(&r, 0), (rs(1_000), DrCr::Dr));
    assert_eq!(bal(&r, 1), (rs(1_000), DrCr::Dr));
}

#[test]
fn side_switches_when_balance_crosses_zero() {
    // provenance: derived — Customer One opening Dr 100.
    // Cr 250 -> 100 - 250 = -150 = 150 Cr; Dr 150 -> 0; Dr 30 -> 30 Dr.
    let mut b = books();
    regular(&mut b, 1, date!(2026 - 04 - 02), SALES, CUST1, rs(250));
    regular(&mut b, 2, date!(2026 - 04 - 03), CUST1, SALES, rs(150));
    regular(&mut b, 3, date!(2026 - 04 - 04), CUST1, SALES, rs(30));
    let p = lv_params(CUST1, date!(2026 - 04 - 01), date!(2026 - 04 - 30));
    let r = lv(&b, &p, CUST1);
    assert_eq!(bal(&r, 0), (rs(100), DrCr::Dr));
    assert_eq!(bal(&r, 1), (rs(150), DrCr::Cr));
    assert_eq!(bal(&r, 2).0, Paise::ZERO);
    assert_eq!(bal(&r, 3), (rs(30), DrCr::Dr));
    assert_eq!(bal(&r, 4), (rs(30), DrCr::Dr));
}

#[test]
fn opening_credit_balance_is_shown_on_the_credit_side() {
    // provenance: derived — a credit opening of 40 is -40 signed; Dr 100 -> +60 Dr.
    let mut b = books();
    b.masters.ledgers.get_mut(&LedgerId(CUST2)).unwrap().opening = SignedAmount::cr(rs(40));
    regular(&mut b, 1, date!(2026 - 04 - 02), CUST2, SALES, rs(100));
    let p = lv_params(CUST2, date!(2026 - 04 - 01), date!(2026 - 04 - 30));
    let r = lv(&b, &p, CUST2);
    assert_eq!(bal(&r, 0), (rs(40), DrCr::Cr));
    assert_eq!(bal(&r, 1), (rs(60), DrCr::Dr));
}

#[test]
fn particulars_name_the_other_ledgers_and_the_type() {
    let b = cash_books();
    let p = lv_params(CASH, date!(2026 - 04 - 01), date!(2026 - 04 - 30));
    let r = lv(&b, &p, CASH);
    // Voucher 1 posts Dr Cash / Cr Customer One; voucher 3 posts Dr Cash / Cr Sales.
    assert_eq!(r.rows[1].label, "Customer One");
    assert_eq!(r.rows[3].label, "Sales");
    assert_eq!(r.rows[1].cells[2], Cell::Text("Journal".to_string()));
    assert_eq!(r.rows[1].cells[0], Cell::Date(date!(2026 - 04 - 05)));
    // No voucher record in the books: number is empty, not invented.
    assert_eq!(r.rows[1].cells[3], Cell::Empty);
}

#[test]
fn postings_after_the_period_are_ignored_and_before_it_fold_into_opening() {
    // provenance: derived — 20 Apr line is outside 1-9 Apr, so closing = 1,000 + 500 = 1,500 Dr.
    let b = cash_books();
    let p = lv_params(CASH, date!(2026 - 04 - 01), date!(2026 - 04 - 09));
    let r = lv(&b, &p, CASH);
    assert_eq!(r.rows.len(), 3);
    assert_eq!(bal(&r, 2), (rs(1_500), DrCr::Dr));
}

#[test]
fn optional_cancelled_and_memorandum_vouchers_stay_out_of_the_actual_scenario() {
    // provenance: derived — spec invariant 3: only regular and post-dated vouchers are in the
    // books; the cancelled voucher has no amounts. Only the regular +500 counts: 1,500 Dr.
    let mut b = books();
    regular(&mut b, 1, date!(2026 - 04 - 05), CASH, CUST1, rs(500));
    voucher(
        &mut b,
        2,
        date!(2026 - 04 - 06),
        CASH,
        SALES,
        rs(70),
        VoucherStatus::Optional,
        JOURNAL,
    );
    voucher(
        &mut b,
        3,
        date!(2026 - 04 - 07),
        CASH,
        SALES,
        rs(80),
        VoucherStatus::Cancelled,
        JOURNAL,
    );
    voucher(
        &mut b,
        4,
        date!(2026 - 04 - 08),
        CASH,
        SALES,
        rs(90),
        VoucherStatus::Regular,
        MEMO,
    );
    let p = lv_params(CASH, date!(2026 - 04 - 01), date!(2026 - 04 - 30));
    let r = lv(&b, &p, CASH);
    assert_eq!(r.rows.len(), 3);
    assert_eq!(bal(&r, 2), (rs(1_500), DrCr::Dr));
}

#[test]
fn optional_vouchers_count_when_the_scenario_includes_them() {
    // provenance: derived — 1,000 + 500 + 70 (optional) = 1,570 Dr.
    let mut b = books();
    regular(&mut b, 1, date!(2026 - 04 - 05), CASH, CUST1, rs(500));
    voucher(
        &mut b,
        2,
        date!(2026 - 04 - 06),
        CASH,
        SALES,
        rs(70),
        VoucherStatus::Optional,
        JOURNAL,
    );
    let mut p = lv_params(CASH, date!(2026 - 04 - 01), date!(2026 - 04 - 30));
    p.scenario = Scenario::Including(vec![VoucherStatus::Optional]);
    let r = lv(&b, &p, CASH);
    assert_eq!(bal(&r, 3), (rs(1_570), DrCr::Dr));
}

#[test]
fn named_scenario_over_memorandum_is_unsupported() {
    let mut b = books();
    voucher(
        &mut b,
        4,
        date!(2026 - 04 - 08),
        CASH,
        SALES,
        rs(90),
        VoucherStatus::Regular,
        MEMO,
    );
    let mut p = lv_params(CASH, date!(2026 - 04 - 01), date!(2026 - 04 - 30));
    p.scenario = Scenario::Including(vec![VoucherStatus::Optional]);
    let what = unsupported_what(ledger_vouchers(&b, &p, LedgerId(CASH)));
    assert!(what.contains("named scenario"), "{what}");
}

#[test]
fn comparative_filter_and_exceptions_are_unsupported() {
    let b = cash_books();
    let base = lv_params(CASH, date!(2026 - 04 - 01), date!(2026 - 04 - 30));
    let mut comparative = base.clone();
    // Round s44: Monthly is the Ledger Monthly Summary (tests below); comparative columns stay
    // unsupported. Round s57: the period's own quarters are the summary's Auto Column (Quarterly),
    // and April alone is its one quarter clipped, so the refused list is now half of April.
    comparative.columns = ColumnSpec::Comparative(vec![
        Period::new(date!(2026 - 04 - 01), date!(2026 - 04 - 15)).unwrap(),
    ]);
    assert!(
        unsupported_what(ledger_vouchers(&b, &comparative, LedgerId(CASH))).contains("columns")
    );
    let mut quarter = base.clone();
    quarter.columns = ColumnSpec::Comparative(vec![base.period]);
    assert_eq!(lv(&b, &quarter, CASH).rows[0].label, "Closing Balance");
    let mut filtered = base.clone();
    // Round s110: a voucher type filter leaves rows out and is built (`s110_scenarios.rs`); an item
    // filter has no meaning here.
    filtered.filter.items.push(ledgerly_core::StockItemId(1));
    assert!(unsupported_what(ledger_vouchers(&b, &filtered, LedgerId(CASH))).contains("filters"));
    let mut exceptions = base;
    exceptions.exceptions_only = true;
    assert!(
        unsupported_what(ledger_vouchers(&b, &exceptions, LedgerId(CASH)))
            .contains("exceptions only")
    );
}

#[test]
fn the_profit_and_loss_ledgers_vouchers_are_listed_as_any_ledgers() {
    // provenance: derived — "You can use this account to pass adjustment entries through journal
    // vouchers. For example, transfer of profit or loss account to Capital"
    // (help.tallysolutions.com/ledgers-and-groups-in-tallyprime/, read 2026-12-21). Opening Cr 900
    // and a transfer of 400 out of it on 10 April: Cr 500. Until then this test expected the
    // ledger refused, because the profit brought forward was not worked out; in the first year
    // there is none (later years: s110_year_two.rs).
    let mut b = books();
    regular(&mut b, 1, date!(2026 - 04 - 10), SALES, CASH, rs(400));
    b.masters
        .ledgers
        .get_mut(&LedgerId(SALES))
        .unwrap()
        .reserved = Some(ReservedLedger::ProfitAndLoss);
    b.masters.ledgers.get_mut(&LedgerId(SALES)).unwrap().opening = SignedAmount::cr(rs(900));
    let p = lv_params(SALES, date!(2026 - 04 - 01), date!(2026 - 04 - 30));
    let r = lv(&b, &p, SALES);
    assert_eq!(r.rows.len(), 3);
    assert_eq!(bal(&r, 0), (rs(900), DrCr::Cr));
    assert_eq!(bal(&r, 1), (rs(500), DrCr::Cr));
    assert_eq!(bal(&r, 2), (rs(500), DrCr::Cr));
}

#[test]
fn errors_for_wrong_kind_missing_ledger_and_period_before_books() {
    let b = cash_books();
    let p = lv_params(CASH, date!(2026 - 04 - 01), date!(2026 - 04 - 30));
    assert!(matches!(
        ledger_vouchers(&b, &p, LedgerId(CUST1)),
        Err(ReportError::Invalid { .. })
    ));
    let p99 = lv_params(99, date!(2026 - 04 - 01), date!(2026 - 04 - 30));
    assert!(matches!(
        ledger_vouchers(&b, &p99, LedgerId(99)),
        Err(ReportError::NotFound { .. })
    ));
    let early = lv_params(CASH, date!(2026 - 01 - 01), date!(2026 - 03 - 31));
    assert!(matches!(
        ledger_vouchers(&b, &early, LedgerId(CASH)),
        Err(ReportError::Invalid { .. })
    ));
}

#[test]
fn posting_before_books_begin_is_an_error() {
    let mut b = books();
    regular(&mut b, 1, date!(2026 - 03 - 15), CASH, SALES, rs(10));
    let p = lv_params(CASH, date!(2026 - 04 - 01), date!(2026 - 04 - 30));
    assert!(matches!(
        ledger_vouchers(&b, &p, LedgerId(CASH)),
        Err(ReportError::Invalid { .. })
    ));
}

#[test]
fn group_summary_rolls_up_one_level_down() {
    // provenance: derived — as of 30 Apr, Current Assets (group 2):
    //   Cash-in-Hand: Cash 1,000 + 500 - 200 + 50 = 1,350 Dr.
    //   Sundry Debtors: Customer One 100 + (Cr 500 on 5 Apr) - 0 ... voucher 1 is Dr Cash / Cr Cust1
    //   so Customer One = 100 - 500 + 200 = -200 = 200 Cr; Customer Two nil. Debtors net 200 Cr.
    //   Group net = 1,350 - 200 = 1,150 Dr. Dr column total 1,350, Cr column total 200.
    let b = cash_books();
    let p = params(
        ReportKind::GroupSummary(GroupId(2)),
        date!(2026 - 04 - 01),
        date!(2026 - 04 - 30),
    );
    let r = gs(&b, &p, 2);
    assert_eq!(r.rows.len(), 3);
    assert_eq!(r.rows[0].label, "Cash-in-Hand");
    assert_eq!(r.rows[0].key, Some(DrillKey::Group(GroupId(3))));
    assert_eq!(
        amount(&r.rows[0].cells[0]),
        Some(SignedAmount::dr(rs(1_350)))
    );
    assert_eq!(r.rows[1].label, "Sundry Debtors");
    assert_eq!(amount(&r.rows[1].cells[1]), Some(SignedAmount::cr(rs(200))));
    assert_eq!(r.rows[2].kind, RowKind::Subtotal);
    assert_eq!(
        amount(&r.rows[2].cells[0]),
        Some(SignedAmount::dr(rs(1_150)))
    );
    assert_eq!(amount(&r.totals[0]), Some(SignedAmount::dr(rs(1_350))));
    assert_eq!(amount(&r.totals[1]), Some(SignedAmount::cr(rs(200))));
}

#[test]
fn group_summary_lists_ledgers_of_a_leaf_group_and_hides_nil_rows() {
    // provenance: derived — group 4 as of 30 Apr: Customer One = 200 Cr (see above),
    // Customer Two nil and left out. Net 200 Cr.
    let b = cash_books();
    let p = params(
        ReportKind::GroupSummary(GroupId(4)),
        date!(2026 - 04 - 01),
        date!(2026 - 04 - 30),
    );
    let r = gs(&b, &p, 4);
    assert_eq!(r.rows.len(), 2);
    assert_eq!(r.rows[0].label, "Customer One");
    assert_eq!(r.rows[0].key, Some(DrillKey::Ledger(LedgerId(CUST1))));
    assert_eq!(amount(&r.rows[0].cells[1]), Some(SignedAmount::cr(rs(200))));
    assert_eq!(amount(&r.rows[1].cells[1]), Some(SignedAmount::cr(rs(200))));
}

#[test]
fn group_summary_respects_as_of() {
    // provenance: derived — as of 7 Apr only voucher 1 (5 Apr) counts: Cash 1,500 Dr.
    let b = cash_books();
    let p = params(
        ReportKind::GroupSummary(GroupId(3)),
        date!(2026 - 04 - 01),
        date!(2026 - 04 - 07),
    );
    let r = gs(&b, &p, 3);
    assert_eq!(
        amount(&r.rows[0].cells[0]),
        Some(SignedAmount::dr(rs(1_500)))
    );
}

#[test]
fn group_summary_errors_and_unsupported() {
    let b = cash_books();
    let p = params(
        ReportKind::GroupSummary(GroupId(2)),
        date!(2026 - 04 - 01),
        date!(2026 - 04 - 30),
    );
    assert!(matches!(
        group_summary(&b, &p, GroupId(3)),
        Err(ReportError::Invalid { .. })
    ));
    let p99 = params(
        ReportKind::GroupSummary(GroupId(99)),
        date!(2026 - 04 - 01),
        date!(2026 - 04 - 30),
    );
    assert!(matches!(
        group_summary(&b, &p99, GroupId(99)),
        Err(ReportError::NotFound { .. })
    ));
    let mut monthly = p.clone();
    monthly.columns = ColumnSpec::Monthly;
    assert!(unsupported_what(group_summary(&b, &monthly, GroupId(2))).contains("columns"));
}

fn gl(b: &Books, p: &ReportParams, group: u64) -> Report {
    match group_ledgers(b, p, GroupId(group)).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("unexpectedly unsupported: {u:?}"),
    }
}

#[test]
fn group_ledgers_gives_opening_debit_credit_and_closing_for_the_period() {
    // provenance: derived — group 4 (Sundry Debtors), period 10 Apr to 30 Apr, cash_books():
    //   Customer One: opening master Dr 100; voucher 1 (5 Apr, before the period) is Cr 500, so
    //   the period opens at 100 - 500 = 400 Cr. Voucher 2 (10 Apr) is Dr 200: debit 200, no
    //   credit; closing 400 Cr - 200 Dr = 200 Cr.
    //   Customer Two: nothing anywhere: opens nil, no movement, closes nil, still listed (it is
    //   a ledger of the group).
    //   Group total closing = 200 Cr + nil = 200 Cr.
    let b = cash_books();
    let p = params(
        ReportKind::GroupLedgers(GroupId(4)),
        date!(2026 - 04 - 10),
        date!(2026 - 04 - 30),
    );
    let r = gl(&b, &p, 4);
    let heads: Vec<&str> = r.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(heads, ["GSTIN", "Opening", "Debit", "Credit", "Closing"]);
    assert_eq!(r.rows.len(), 3);
    assert_eq!(r.rows[0].label, "Customer One");
    assert_eq!(r.rows[0].key, Some(DrillKey::Ledger(LedgerId(CUST1))));
    assert_eq!(amount(&r.rows[0].cells[1]), Some(SignedAmount::cr(rs(400))));
    assert_eq!(amount(&r.rows[0].cells[2]), Some(SignedAmount::dr(rs(200))));
    assert_eq!(amount(&r.rows[0].cells[3]), None);
    assert_eq!(amount(&r.rows[0].cells[4]), Some(SignedAmount::cr(rs(200))));
    assert_eq!(r.rows[1].label, "Customer Two");
    assert_eq!(
        amount(&r.rows[1].cells[1]),
        Some(SignedAmount::dr(Paise::ZERO))
    );
    assert_eq!(
        amount(&r.rows[1].cells[4]),
        Some(SignedAmount::dr(Paise::ZERO))
    );
    assert_eq!(r.rows[2].kind, RowKind::Subtotal);
    assert_eq!(amount(&r.rows[2].cells[4]), Some(SignedAmount::cr(rs(200))));
}

#[test]
fn group_ledgers_rolls_sub_groups_up() {
    // provenance: derived — group 2 (Current Assets), period 10 Apr to 30 Apr, cash_books():
    //   Cash-in-Hand: opening Dr 1,000 + voucher 1 (5 Apr) Dr 500 = 1,500 Dr; period: voucher 2
    //   (10 Apr) Cr 200, voucher 3 (20 Apr) Dr 50; debit 50, credit 200; closing 1,350 Dr.
    //   Sundry Debtors: as the previous test: 400 Cr, debit 200, credit nil, 200 Cr.
    //   Total closing 1,350 - 200 = 1,150 Dr.
    let b = cash_books();
    let p = params(
        ReportKind::GroupLedgers(GroupId(2)),
        date!(2026 - 04 - 10),
        date!(2026 - 04 - 30),
    );
    let r = gl(&b, &p, 2);
    assert_eq!(r.rows.len(), 3);
    assert_eq!(r.rows[0].label, "Cash-in-Hand");
    assert_eq!(r.rows[0].key, Some(DrillKey::Group(GroupId(3))));
    assert_eq!(
        amount(&r.rows[0].cells[1]),
        Some(SignedAmount::dr(rs(1_500)))
    );
    assert_eq!(amount(&r.rows[0].cells[2]), Some(SignedAmount::dr(rs(50))));
    assert_eq!(amount(&r.rows[0].cells[3]), Some(SignedAmount::cr(rs(200))));
    assert_eq!(
        amount(&r.rows[0].cells[4]),
        Some(SignedAmount::dr(rs(1_350)))
    );
    assert_eq!(r.rows[1].label, "Sundry Debtors");
    assert_eq!(amount(&r.rows[1].cells[4]), Some(SignedAmount::cr(rs(200))));
    assert_eq!(
        amount(&r.rows[2].cells[4]),
        Some(SignedAmount::dr(rs(1_150)))
    );
}

// ---------------------------------------------------------------------------------------------
// Round s44: the Ledger Monthly Summary (`ColumnSpec::Monthly` on ledger vouchers).
//
// Sources, read 2026-12-07: the Cash/Bank Book page
// (<https://help.tallysolutions.com/cash-bank-book-tally/>): the Ledger Monthly Summary shows the
// Debit and Credit amounts of the vouchers and the closing balance for each month of the period;
// the Accounting FAQ (<https://help.tallysolutions.com/accounting-faq/>): F6 (Monthly) on a
// ledger's vouchers shows the monthly summary. The Opening Balance row is ours, the ledger
// vouchers report's own, so the closings follow on from it.

/// [`cash_books`] and 15 May: Customer Two Dr, Cash Cr 1,500.
fn cash_books_may() -> Books {
    let mut b = cash_books();
    regular(&mut b, 4, date!(2026 - 05 - 15), CUST2, CASH, rs(1_500));
    b
}

fn monthly(b: &Books, from: Date, to: Date) -> Report {
    let mut p = lv_params(CASH, from, to);
    p.columns = ColumnSpec::Monthly;
    lv(b, &p, CASH)
}

/// Row `i` as (label, debit, credit, closing).
fn month_row(
    r: &Report,
    i: usize,
) -> (
    String,
    Option<SignedAmount>,
    Option<SignedAmount>,
    Option<SignedAmount>,
) {
    let row = &r.rows[i];
    (
        row.label.clone(),
        amount(&row.cells[0]),
        amount(&row.cells[1]),
        amount(&row.cells[2]),
    )
}

#[test]
fn ledger_monthly_summary_shows_each_months_debit_credit_and_closing() {
    let r = monthly(
        &cash_books_may(),
        date!(2026 - 04 - 01),
        date!(2026 - 05 - 31),
    );
    assert_eq!(
        r.columns
            .iter()
            .map(|c| c.label.as_str())
            .collect::<Vec<_>>(),
        vec!["Debit", "Credit", "Closing Balance"]
    );
    // provenance: derived. Opening Dr 1,000. April: Dr 500 + 50 = 550, Cr 200, closing
    // 1,000 + 550 - 200 = Dr 1,350. May: no debit, Cr 1,500, closing 1,350 - 1,500 = Cr 150.
    assert_eq!(
        (0..r.rows.len())
            .map(|i| month_row(&r, i))
            .collect::<Vec<_>>(),
        vec![
            (
                "Opening Balance".to_owned(),
                None,
                None,
                Some(SignedAmount::dr(rs(1_000)))
            ),
            (
                "Apr 2026".to_owned(),
                Some(SignedAmount::dr(rs(550))),
                Some(SignedAmount::cr(rs(200))),
                Some(SignedAmount::dr(rs(1_350)))
            ),
            (
                "May 2026".to_owned(),
                None,
                Some(SignedAmount::cr(rs(1_500))),
                Some(SignedAmount::cr(rs(150)))
            ),
        ]
    );
    // provenance: derived. Totals: Dr 550, Cr 200 + 1,500 = 1,700, closing Cr 150.
    assert_eq!(
        r.totals.iter().map(amount).collect::<Vec<_>>(),
        vec![
            Some(SignedAmount::dr(rs(550))),
            Some(SignedAmount::cr(rs(1_700))),
            Some(SignedAmount::cr(rs(150)))
        ]
    );
    // Each month opens the ledger's vouchers.
    assert_eq!(r.rows[1].key, Some(DrillKey::Ledger(LedgerId(CASH))));
    assert_eq!(r.rows[0].key, None);
}

#[test]
fn ledger_monthly_summary_clips_the_first_month_and_lists_a_quiet_month() {
    let r = monthly(
        &cash_books_may(),
        date!(2026 - 04 - 10),
        date!(2026 - 06 - 30),
    );
    // provenance: derived. Opening on 10 Apr: 1,000 + 500 (5 Apr) = Dr 1,500. 10 to 30 Apr:
    // Dr 50, Cr 200, closing Dr 1,350. May: Cr 1,500, closing Cr 150. June: nothing, closing Cr
    // 150.
    assert_eq!(
        (0..r.rows.len())
            .map(|i| month_row(&r, i))
            .collect::<Vec<_>>(),
        vec![
            (
                "Opening Balance".to_owned(),
                None,
                None,
                Some(SignedAmount::dr(rs(1_500)))
            ),
            (
                "Apr 2026".to_owned(),
                Some(SignedAmount::dr(rs(50))),
                Some(SignedAmount::cr(rs(200))),
                Some(SignedAmount::dr(rs(1_350)))
            ),
            (
                "May 2026".to_owned(),
                None,
                Some(SignedAmount::cr(rs(1_500))),
                Some(SignedAmount::cr(rs(150)))
            ),
            (
                "Jun 2026".to_owned(),
                None,
                None,
                Some(SignedAmount::cr(rs(150)))
            ),
        ]
    );
}

#[test]
fn ledger_monthly_summary_keeps_the_ledgers_refusals() {
    let b = cash_books_may();
    let mut p = lv_params(CASH, date!(2026 - 04 - 01), date!(2026 - 05 - 31));
    p.columns = ColumnSpec::Monthly;
    p.filter.voucher_types.push(VoucherTypeId(JOURNAL));
    assert!(unsupported_what(ledger_vouchers(&b, &p, LedgerId(CASH))).contains("filters"));
}

// ---------------------------------------------------------------------------------------------
// Round s56: the Daily Breakup of Ledger (`ColumnSpec::Comparative` of each day of the period on
// ledger vouchers).
//
// Source, read 2026-12-08: the Cash/Bank Book page
// (<https://help.tallysolutions.com/cash-bank-book-tally/>), "Daily Breakup of Ledgers": select the
// Cash ledger, drill down to the required month and "Press Ctrl+F6 (Daily) to view the Daily
// Breakup of the Ledger"; it shows the balances of the selected month. The page names no columns:
// the Debit, Credit and Closing Balance columns are the Ledger Monthly Summary's, carried over.

fn daily_params(from: Date, to: Date, days: Vec<Period>) -> ReportParams {
    let mut p = lv_params(CASH, from, to);
    p.columns = ColumnSpec::Comparative(days);
    p
}

fn days(from: Date, to: Date) -> Vec<Period> {
    let mut out = Vec::new();
    let mut d = from;
    while d <= to {
        out.push(Period::new(d, d).unwrap());
        d = d.next_day().unwrap();
    }
    out
}

#[test]
fn daily_breakup_shows_each_days_debit_credit_and_closing() {
    let (from, to) = (date!(2026 - 04 - 04), date!(2026 - 04 - 10));
    let p = daily_params(from, to, days(from, to));
    let r = match ledger_vouchers(&cash_books(), &p, LedgerId(CASH)).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("the daily breakup was refused: {u:?}"),
    };
    assert_eq!(r.title, "Daily Breakup of Ledger: Cash");
    assert_eq!(
        r.columns
            .iter()
            .map(|c| c.label.as_str())
            .collect::<Vec<_>>(),
        vec!["Debit", "Credit", "Closing Balance"]
    );
    // provenance: derived. Opening on 4 Apr: Dr 1,000 (nothing before). 5 Apr: Dr 500, closing
    // Dr 1,500. 6 to 9 Apr: nothing, closing Dr 1,500. 10 Apr: Cr 200, closing 1,500 - 200 =
    // Dr 1,300. Every day of the period is a row, a quiet day too.
    let dr = |n| Some(SignedAmount::dr(rs(n)));
    let quiet = |label: &str| (label.to_owned(), None, None, dr(1_500));
    assert_eq!(
        (0..r.rows.len())
            .map(|i| month_row(&r, i))
            .collect::<Vec<_>>(),
        vec![
            ("Opening Balance".to_owned(), None, None, dr(1_000)),
            ("04-Apr-2026".to_owned(), None, None, dr(1_000)),
            ("05-Apr-2026".to_owned(), dr(500), None, dr(1_500)),
            quiet("06-Apr-2026"),
            quiet("07-Apr-2026"),
            quiet("08-Apr-2026"),
            quiet("09-Apr-2026"),
            (
                "10-Apr-2026".to_owned(),
                None,
                Some(SignedAmount::cr(rs(200))),
                dr(1_300)
            ),
        ]
    );
    // provenance: derived. Totals: Dr 500, Cr 200, closing Dr 1,300.
    assert_eq!(
        r.totals.iter().map(amount).collect::<Vec<_>>(),
        vec![dr(500), Some(SignedAmount::cr(rs(200))), dr(1_300)]
    );
    // Each day opens the ledger's vouchers.
    assert_eq!(r.rows[2].key, Some(DrillKey::Ledger(LedgerId(CASH))));
}

#[test]
fn daily_breakup_refuses_days_that_do_not_cover_the_period_in_order() {
    // provenance: derived. A posting goes in the row whose day holds it; days with a gap, out of
    // order, short of the period or longer than a day would put one on the wrong row, so they are
    // refused, never laid out.
    let (from, to) = (date!(2026 - 04 - 04), date!(2026 - 04 - 10));
    let all = days(from, to);
    let mut gap = all.clone();
    gap.remove(2);
    let mut reversed = all.clone();
    reversed.reverse();
    let short = all[..6].to_vec();
    let mut longer = all.clone();
    longer[0] = Period::new(date!(2026 - 04 - 03), date!(2026 - 04 - 04)).unwrap();
    for (case, list) in [
        ("gap", gap),
        ("reversed", reversed),
        ("short", short),
        ("longer", longer),
    ] {
        let p = daily_params(from, to, list);
        match ledger_vouchers(&cash_books(), &p, LedgerId(CASH)).unwrap() {
            Outcome::Unsupported(u) => assert!(u.what.contains("columns"), "{case}: {u:?}"),
            Outcome::Value(r) => panic!("{case}: laid out as {:?}", r.title),
        }
    }
}

// Round s57: the Ledger Monthly Summary's Auto Column (Quarterly) and Show Total Column, and the
// Daily Breakup's Show Highest Balance & Lowest Balance. Source, read 2026-12-08: the Cash/Bank
// Book page (help.tallysolutions.com/cash-bank-book-tally/): "Press Alt+N (Auto Column) and select
// Quarterly"; "Set the Show Total Column to Yes if you want the total of Closing Balances to appear
// in the report"; the summary "displays the Closing Balance of both the quarters side-by-side";
// in the Daily Breakup of Ledger, F12 "Show Highest Balance & Lowest Balance" shows "the highest or
// lowest cash balance recorded in the month".

fn quarterly_books() -> Books {
    let mut b = cash_books_may();
    regular(&mut b, 5, date!(2026 - 07 - 10), CASH, SALES, rs(400));
    b
}

fn quarter_params(from: Date, to: Date, periods: Vec<Period>) -> ReportParams {
    let mut p = lv_params(CASH, from, to);
    p.columns = ColumnSpec::Comparative(periods);
    p
}

#[test]
fn ledger_quarterly_summary_shows_each_quarters_closing_balance_side_by_side_and_their_total() {
    let (from, to) = (date!(2026 - 04 - 01), date!(2026 - 07 - 31));
    let quarters = vec![
        Period::new(date!(2026 - 04 - 01), date!(2026 - 06 - 30)).unwrap(),
        Period::new(date!(2026 - 07 - 01), date!(2026 - 07 - 31)).unwrap(),
    ];
    let p = quarter_params(from, to, quarters.clone());
    let r = lv(&quarterly_books(), &p, CASH);
    assert_eq!(r.title, "Ledger Monthly Summary: Cash");
    // One column per quarter, then the total.
    assert_eq!(
        r.columns.iter().map(|c| c.period).collect::<Vec<_>>(),
        vec![Some(quarters[0]), Some(quarters[1]), None]
    );
    assert_eq!(r.columns[2].label, "Total");
    // provenance: derived. Opening Dr 1,000; April +500 -200 +50 = Dr 1,350; 15 May -1,500 =
    // Cr 150 at 30 Jun. 10 Jul +400: Dr 250 at 31 Jul. Total of the closing balances, as the page
    // words it: -150 + 250 = Dr 100.
    assert_eq!(r.rows.len(), 1);
    assert_eq!(r.rows[0].label, "Closing Balance");
    assert_eq!(r.rows[0].key, Some(DrillKey::Ledger(LedgerId(CASH))));
    assert_eq!(
        r.rows[0].cells.iter().map(amount).collect::<Vec<_>>(),
        vec![
            Some(SignedAmount::cr(rs(150))),
            Some(SignedAmount::dr(rs(250))),
            Some(SignedAmount::dr(rs(100))),
        ]
    );
}

#[test]
fn a_comparative_list_that_is_not_the_periods_quarters_is_still_refused() {
    // provenance: derived. Only the period's own quarters (or days) in order are laid out.
    let (from, to) = (date!(2026 - 04 - 01), date!(2026 - 07 - 31));
    let q1 = Period::new(date!(2026 - 04 - 01), date!(2026 - 06 - 30)).unwrap();
    let q2 = Period::new(date!(2026 - 07 - 01), date!(2026 - 07 - 31)).unwrap();
    for (case, list) in [("reversed", vec![q2, q1]), ("short", vec![q1])] {
        let p = quarter_params(from, to, list);
        match ledger_vouchers(&quarterly_books(), &p, LedgerId(CASH)).unwrap() {
            Outcome::Unsupported(u) => assert!(u.what.contains("columns"), "{case}: {u:?}"),
            Outcome::Value(r) => panic!("{case}: laid out as {:?}", r.title),
        }
    }
}

#[test]
fn the_daily_breakups_highest_and_lowest_balance_name_every_day_that_holds_them() {
    use ledgerly_reports::ledger::highest_and_lowest;
    let (from, to) = (date!(2026 - 04 - 04), date!(2026 - 04 - 10));
    let r = lv(&cash_books(), &daily_params(from, to, days(from, to)), CASH);
    let Outcome::Value(x) = highest_and_lowest(&r).unwrap() else {
        panic!("refused");
    };
    // provenance: derived. Day closings: 4 Apr Dr 1,000; 5 to 9 Apr Dr 1,500; 10 Apr Dr 1,300.
    assert_eq!(x.highest.balance, SignedAmount::dr(rs(1_500)));
    assert_eq!(
        x.highest.days,
        vec![
            date!(2026 - 04 - 05),
            date!(2026 - 04 - 06),
            date!(2026 - 04 - 07),
            date!(2026 - 04 - 08),
            date!(2026 - 04 - 09),
        ]
    );
    assert_eq!(x.lowest.balance, SignedAmount::dr(rs(1_000)));
    assert_eq!(x.lowest.days, vec![date!(2026 - 04 - 04)]);
}

#[test]
fn a_credit_balance_is_lower_than_any_debit_balance() {
    use ledgerly_reports::ledger::highest_and_lowest;
    let (from, to) = (date!(2026 - 05 - 14), date!(2026 - 05 - 16));
    let r = lv(
        &cash_books_may(),
        &daily_params(from, to, days(from, to)),
        CASH,
    );
    let Outcome::Value(x) = highest_and_lowest(&r).unwrap() else {
        panic!("refused");
    };
    // provenance: derived. 14 May Dr 1,350; 15 May 1,350 - 1,500 = Cr 150; 16 May Cr 150. A
    // credit cash balance is a negative one (the page shows it in red), so it ranks lowest.
    assert_eq!(x.highest.balance, SignedAmount::dr(rs(1_350)));
    assert_eq!(x.highest.days, vec![date!(2026 - 05 - 14)]);
    assert_eq!(x.lowest.balance, SignedAmount::cr(rs(150)));
    assert_eq!(
        x.lowest.days,
        vec![date!(2026 - 05 - 15), date!(2026 - 05 - 16)]
    );
}

#[test]
fn highest_and_lowest_are_refused_on_any_report_but_a_daily_breakup() {
    use ledgerly_reports::ledger::highest_and_lowest;
    let monthly = monthly(&cash_books(), date!(2026 - 04 - 01), date!(2026 - 04 - 30));
    match highest_and_lowest(&monthly).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("Daily Breakup"), "{u:?}"),
        Outcome::Value(x) => panic!("answered on a monthly summary: {x:?}"),
    }
}

// ---------------------------------------------------------------------------------------------
// Round s58: the group ledgers report with Auto Column.
//
// Source, read 2026-12-08: the product's How to Use Reports page
// (<https://help.tallysolutions.com/working-with-reports/>): "Press Alt+N (Auto Column) to repeat
// the columns of the current report based on the selected option." So each Monthly or
// Comparative column repeats the report's own columns (GSTIN, Opening, Debit, Credit, Closing)
// for that column's period.

fn gl_columns(b: &Books, p: &ReportParams, group: u64) -> Report {
    match ledgerly_reports::columns::group_ledgers_columns(b, p, GroupId(group)).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("unexpectedly unsupported: {u:?}"),
    }
}

#[test]
fn monthly_group_ledgers_repeat_opening_debit_credit_and_closing_per_month() {
    // provenance: derived — group 4 (Sundry Debtors), April and May 2026, cash_books_may():
    //   April (1 to 30 Apr): Customer One opens at the master's Dr 100; voucher 1 (5 Apr) Cr 500,
    //   voucher 2 (10 Apr) Dr 200: debit 200, credit 500, closing 100 - 500 + 200 = 200 Cr.
    //   Customer Two: nil, no movement, nil. Total closing 200 Cr.
    //   May (1 to 31 May): Customer One opens at April's 200 Cr, no movement, closes 200 Cr.
    //   Customer Two opens nil; voucher 4 (15 May) Dr 1,500: debit 1,500, closing 1,500 Dr.
    //   Total closing 1,500 Dr - 200 Cr = 1,300 Dr.
    let b = cash_books_may();
    let mut p = params(
        ReportKind::GroupLedgers(GroupId(4)),
        date!(2026 - 04 - 01),
        date!(2026 - 05 - 31),
    );
    p.columns = ColumnSpec::Monthly;
    let r = gl_columns(&b, &p, 4);
    let heads: Vec<&str> = r.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        heads,
        [
            "Apr 2026 GSTIN",
            "Apr 2026 Opening",
            "Apr 2026 Debit",
            "Apr 2026 Credit",
            "Apr 2026 Closing",
            "May 2026 GSTIN",
            "May 2026 Opening",
            "May 2026 Debit",
            "May 2026 Credit",
            "May 2026 Closing",
        ]
    );
    assert_eq!(r.rows.len(), 3);
    let one = &r.rows[0];
    assert_eq!(one.label, "Customer One");
    assert_eq!(amount(&one.cells[1]), Some(SignedAmount::dr(rs(100))));
    assert_eq!(amount(&one.cells[2]), Some(SignedAmount::dr(rs(200))));
    assert_eq!(amount(&one.cells[3]), Some(SignedAmount::cr(rs(500))));
    assert_eq!(amount(&one.cells[4]), Some(SignedAmount::cr(rs(200))));
    assert_eq!(amount(&one.cells[6]), Some(SignedAmount::cr(rs(200))));
    assert_eq!(amount(&one.cells[7]), None);
    assert_eq!(amount(&one.cells[8]), None);
    assert_eq!(amount(&one.cells[9]), Some(SignedAmount::cr(rs(200))));
    let two = &r.rows[1];
    assert_eq!(two.label, "Customer Two");
    assert_eq!(amount(&two.cells[6]), Some(SignedAmount::dr(Paise::ZERO)));
    assert_eq!(amount(&two.cells[7]), Some(SignedAmount::dr(rs(1_500))));
    assert_eq!(amount(&two.cells[9]), Some(SignedAmount::dr(rs(1_500))));
    assert_eq!(r.rows[2].kind, RowKind::Subtotal);
    assert_eq!(amount(&r.rows[2].cells[4]), Some(SignedAmount::cr(rs(200))));
    assert_eq!(
        amount(&r.rows[2].cells[9]),
        Some(SignedAmount::dr(rs(1_300)))
    );
}

#[test]
fn monthly_group_ledgers_chain_and_agree_with_the_single_report() {
    // provenance: derived — the chain the columns must keep, whatever the figures: each month
    // opens at the previous month's closing; the months' debits and credits add up to the whole
    // period's; the last month's closing is the whole period's closing (group 2, which rolls up
    // Cash-in-Hand and Sundry Debtors, April and May of cash_books_may()).
    let b = cash_books_may();
    let single = params(
        ReportKind::GroupLedgers(GroupId(2)),
        date!(2026 - 04 - 01),
        date!(2026 - 05 - 31),
    );
    let whole = gl(&b, &single, 2);
    let mut p = single.clone();
    p.columns = ColumnSpec::Monthly;
    let r = gl_columns(&b, &p, 2);
    assert_eq!(r.rows.len(), whole.rows.len());
    let signed = |c: &Cell| amount(c).map_or(0, |a| a.to_signed().unwrap().get());
    for (row, single_row) in r.rows.iter().zip(&whole.rows) {
        assert_eq!(row.label, single_row.label);
        if row.kind != RowKind::Subtotal {
            assert_eq!(
                signed(&row.cells[6]),
                signed(&row.cells[4]),
                "{}",
                row.label
            );
            for (col, other) in [(2, 7), (3, 8)] {
                assert_eq!(
                    signed(&row.cells[col]) + signed(&row.cells[other]),
                    signed(&single_row.cells[col]),
                    "{} column {col}",
                    row.label
                );
            }
            assert_eq!(signed(&row.cells[1]), signed(&single_row.cells[1]));
        }
        assert_eq!(signed(&row.cells[9]), signed(&single_row.cells[4]));
    }
}

#[test]
fn single_column_group_ledgers_through_the_columns_entry_is_the_report_itself() {
    let b = cash_books();
    let p = params(
        ReportKind::GroupLedgers(GroupId(4)),
        date!(2026 - 04 - 10),
        date!(2026 - 04 - 30),
    );
    assert_eq!(gl_columns(&b, &p, 4), gl(&b, &p, 4));
}
