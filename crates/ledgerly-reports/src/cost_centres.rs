//! Cost-centre reports: Cost Category Summary, Cost Centre Break-up and Ledger Break-up.
//!
//! Source, read 2026-11-29: `help.tallysolutions.com/tally-prime/financial-controlling/cost-centre-or-profit-centre-tally/`
//! and `help.tallysolutions.com/docs/te9rel65/Reports/MIS_Reports/Cost_Category_Summary.htm`.
//!
//! Columns: Debit, Credit, Closing Balance. The figures are the cost-centre allocations
//! ([`ledgerly_model::CostAllocation`]) of the ledger lines of the vouchers dated in
//! `params.period`; an allocation takes the side of its line. The closing balance is debit less
//! credit, side-tagged (a nil balance is a debit of nil). A cost centre's figures include those of
//! its sub-centres; names are in alphabetical order within each level, and a row with no
//! allocation in the period is left out.
//!
//! * [`cost_category_summary`]: each cost category (a heading row with the category's totals),
//!   its cost centres under it and their sub-centres under them. Totals are not added across
//!   categories: parallel categories allocate the same amounts again.
//! * [`cost_centre_breakup`]: for one cost centre (with its sub-centres), each ledger group with
//!   the ledgers under it; the totals row is the centre's.
//! * [`ledger_breakup`]: for one ledger, each cost category with the centres it was allocated to.
//!
//! Vouchers counted: regular ones, and post-dated ones dated on or before `params.as_of` (the
//! `Actual` scenario); never optional, cancelled, memorandum or reversing-journal vouchers.
//!
//! # Unsupported (never guessed)
//!
//! A named scenario, comparative or monthly columns, filters and `exceptions_only`; an allocation
//! to a cost centre of another category than the one it names, or to a centre or category that
//! does not exist; allocations in one category that add up to more than their line.

use std::collections::BTreeMap;

use ledgerly_core::{
    CostCategoryId, CostCentreId, DrCr, GroupId, LedgerId, Outcome, Paise, SignedAmount,
};
use ledgerly_model::{BaseVoucherKind, Books, CostCentre, Scenario, Voucher, VoucherStatus};

use crate::{
    Cell, ColumnHeader, ColumnSpec, DrillKey, Report, ReportError, ReportParams, ReportRow, RowKind,
};

/// Debit and credit totals of one row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Sides {
    debit: Paise,
    credit: Paise,
}

impl Sides {
    fn add(&mut self, side: DrCr, amount: Paise) -> Result<(), ReportError> {
        match side {
            DrCr::Dr => self.debit = self.debit.checked_add(amount)?,
            DrCr::Cr => self.credit = self.credit.checked_add(amount)?,
        }
        Ok(())
    }

    fn plus(self, other: Sides) -> Result<Sides, ReportError> {
        Ok(Sides {
            debit: self.debit.checked_add(other.debit)?,
            credit: self.credit.checked_add(other.credit)?,
        })
    }

    fn cells(self) -> Result<Vec<Cell>, ReportError> {
        let side = |amount: Paise, s: fn(Paise) -> SignedAmount| {
            if amount.is_zero() {
                Cell::Empty
            } else {
                Cell::Amount(s(amount))
            }
        };
        let net = self.debit.checked_sub(self.credit)?;
        Ok(vec![
            side(self.debit, SignedAmount::dr),
            side(self.credit, SignedAmount::cr),
            Cell::Amount(SignedAmount::from_signed(net)?),
        ])
    }
}

/// One allocation counted by the reports.
struct Counted {
    ledger: LedgerId,
    category: CostCategoryId,
    centre: CostCentreId,
    side: DrCr,
    amount: Paise,
}

/// Checks the parameters every cost-centre report shares.
fn check_params(params: &ReportParams, name: &str) -> Outcome<()> {
    match &params.scenario {
        Scenario::Actual => {}
        Scenario::Including(_) | Scenario::WithTypes(_) => {
            return Outcome::unsupported(
                format!("{name} under a named scenario"),
                "only the actual books are reported; optional vouchers are not allocated",
            );
        }
    }
    match &params.columns {
        ColumnSpec::Single => {}
        ColumnSpec::Comparative(_)
        | ColumnSpec::Monthly
        | ColumnSpec::ValuationMethods
        | ColumnSpec::Layout(_) => {
            return Outcome::unsupported(
                format!("{name} with comparative or monthly columns"),
                "the report has one set of Debit, Credit and Closing Balance columns",
            );
        }
    }
    let f = &params.filter;
    if !f.ledgers.is_empty()
        || !f.groups.is_empty()
        || !f.voucher_types.is_empty()
        || !f.items.is_empty()
        || params.exceptions_only
    {
        return Outcome::unsupported(
            format!("{name} with a filter"),
            "filters are not built for the cost-centre reports",
        );
    }
    Outcome::Value(())
}

/// Whether `v` counts in the actual books on `params`.
fn counts(books: &Books, v: &Voucher, params: &ReportParams) -> bool {
    let in_books = match v.status {
        VoucherStatus::Regular => true,
        VoucherStatus::PostDated => v.date <= params.as_of,
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    };
    let kind_counts = books
        .masters
        .voucher_types
        .get(&v.type_id)
        .is_some_and(|t| match t.base {
            BaseVoucherKind::Memorandum | BaseVoucherKind::ReversingJournal => false,
            BaseVoucherKind::Contra
            | BaseVoucherKind::Payment
            | BaseVoucherKind::Receipt
            | BaseVoucherKind::Journal
            | BaseVoucherKind::Sales
            | BaseVoucherKind::Purchase
            | BaseVoucherKind::CreditNote
            | BaseVoucherKind::DebitNote
            | BaseVoucherKind::ReceiptNote
            | BaseVoucherKind::DeliveryNote
            | BaseVoucherKind::RejectionIn
            | BaseVoucherKind::RejectionOut
            | BaseVoucherKind::StockJournal
            | BaseVoucherKind::PhysicalStock
            | BaseVoucherKind::SalesOrder
            | BaseVoucherKind::PurchaseOrder => true,
        });
    in_books && kind_counts && params.period.contains(v.date)
}

/// Every allocation of the counted vouchers, checked.
fn collect(books: &Books, params: &ReportParams) -> Result<Outcome<Vec<Counted>>, ReportError> {
    let m = &books.masters;
    let mut out = Vec::new();
    for v in books.vouchers.values().filter(|v| counts(books, v, params)) {
        for (n, line) in v.ledger_lines.iter().enumerate() {
            let mut per_category: BTreeMap<CostCategoryId, Paise> = BTreeMap::new();
            for a in &line.cost {
                let Some(category) = m.cost_categories.get(&a.category) else {
                    return Ok(Outcome::unsupported(
                        format!("cost allocation on voucher {} line {}", label(v), n + 1),
                        format!("cost category {} does not exist", a.category.0),
                    ));
                };
                let Some(centre) = m.cost_centres.get(&a.centre) else {
                    return Ok(Outcome::unsupported(
                        format!("cost allocation on voucher {} line {}", label(v), n + 1),
                        format!("cost centre {} does not exist", a.centre.0),
                    ));
                };
                if centre.category != a.category {
                    return Ok(Outcome::unsupported(
                        format!("cost allocation on voucher {} line {}", label(v), n + 1),
                        format!(
                            "cost centre '{}' is not in cost category '{}'",
                            centre.name, category.name
                        ),
                    ));
                }
                let sum = per_category.entry(a.category).or_insert(Paise::ZERO);
                *sum = sum.checked_add(a.amount)?;
                if *sum > line.amount.amount {
                    return Ok(Outcome::unsupported(
                        format!("cost allocation on voucher {} line {}", label(v), n + 1),
                        format!(
                            "the allocations in cost category '{}' add up to more than the line",
                            category.name
                        ),
                    ));
                }
                out.push(Counted {
                    ledger: line.ledger,
                    category: a.category,
                    centre: a.centre,
                    side: line.amount.side,
                    amount: a.amount,
                });
            }
        }
    }
    Ok(Outcome::Value(out))
}

fn label(v: &Voucher) -> String {
    v.number
        .as_deref()
        .map_or_else(|| format!("id {}", v.id.0), str::to_owned)
}

/// The centre and every centre above it (its parents), nearest first. Stops at a cycle.
fn with_ancestors(books: &Books, centre: CostCentreId) -> Vec<CostCentreId> {
    let mut out = vec![centre];
    let mut at = centre;
    while let Some(parent) = books.masters.cost_centres.get(&at).and_then(|c| c.parent) {
        if out.contains(&parent) {
            break;
        }
        out.push(parent);
        at = parent;
    }
    out
}

/// Totals per centre, each including its sub-centres.
fn rolled_up(
    books: &Books,
    counted: &[Counted],
    keep: impl Fn(&Counted) -> bool,
) -> Result<BTreeMap<CostCentreId, Sides>, ReportError> {
    let mut totals: BTreeMap<CostCentreId, Sides> = BTreeMap::new();
    for c in counted.iter().filter(|c| keep(c)) {
        for id in with_ancestors(books, c.centre) {
            totals.entry(id).or_default().add(c.side, c.amount)?;
        }
    }
    Ok(totals)
}

fn by_name(mut centres: Vec<&CostCentre>) -> Vec<&CostCentre> {
    centres.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    centres
}

/// Rows of the centres of `category` under `parent`, depth first, from `totals`.
fn centre_rows(
    books: &Books,
    category: CostCategoryId,
    parent: Option<CostCentreId>,
    depth: u8,
    totals: &BTreeMap<CostCentreId, Sides>,
    rows: &mut Vec<ReportRow>,
) -> Result<(), ReportError> {
    let level: Vec<&CostCentre> = books
        .masters
        .cost_centres
        .values()
        .filter(|c| c.category == category && c.parent == parent && totals.contains_key(&c.id))
        .collect();
    for c in by_name(level) {
        let has_children = books
            .masters
            .cost_centres
            .values()
            .any(|s| s.parent == Some(c.id) && totals.contains_key(&s.id));
        let sides = totals.get(&c.id).copied().unwrap_or_default();
        rows.push(ReportRow {
            key: Some(DrillKey::CostCentre(c.id)),
            label: c.name.clone(),
            depth,
            kind: if has_children {
                RowKind::Group
            } else {
                RowKind::Ledger
            },
            cells: sides.cells()?,
        });
        if has_children && depth < u8::MAX {
            centre_rows(books, category, Some(c.id), depth + 1, totals, rows)?;
        }
    }
    Ok(())
}

/// Rows of every category with allocations in `counted` (after `keep`), with their centres.
fn category_rows(
    books: &Books,
    counted: &[Counted],
    keep: impl Fn(&Counted) -> bool + Copy,
) -> Result<Vec<ReportRow>, ReportError> {
    let mut categories: Vec<_> = books.masters.cost_categories.values().collect();
    categories.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    let mut rows = Vec::new();
    for cat in categories {
        let mut sides = Sides::default();
        let mut any = false;
        for c in counted.iter().filter(|c| keep(c) && c.category == cat.id) {
            sides.add(c.side, c.amount)?;
            any = true;
        }
        if !any {
            continue;
        }
        rows.push(ReportRow {
            key: None,
            label: cat.name.clone(),
            depth: 0,
            kind: RowKind::Group,
            cells: sides.cells()?,
        });
        let totals = rolled_up(books, counted, |c| keep(c) && c.category == cat.id)?;
        centre_rows(books, cat.id, None, 1, &totals, &mut rows)?;
    }
    Ok(rows)
}

fn columns() -> Vec<ColumnHeader> {
    ["Debit", "Credit", "Closing Balance"]
        .into_iter()
        .map(|label| ColumnHeader {
            label: label.to_owned(),
            period: None,
        })
        .collect()
}

const NOTE: &str = "Cost-centre allocations of the vouchers in the period; a centre includes its sub-centres. Closing Balance is Debit less Credit.";

/// Cost Category Summary: each category with its cost centres and their sub-centres.
///
/// # Errors
/// [`ReportError::Money`] on overflow.
pub fn cost_category_summary(
    books: &Books,
    params: &ReportParams,
) -> Result<Outcome<Report>, ReportError> {
    if let Outcome::Unsupported(u) = check_params(params, "cost category summary") {
        return Ok(Outcome::Unsupported(u));
    }
    let counted = match collect(books, params)? {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let rows = category_rows(books, &counted, |_| true)?;
    Ok(Outcome::Value(Report {
        title: "Cost Category Summary".to_owned(),
        params: params.clone(),
        columns: columns(),
        rows,
        totals: Vec::new(),
        notes: vec![NOTE.to_owned()],
    }))
}

/// Cost Centre Break-up of `centre`: its ledgers by group, sub-centres included.
///
/// # Errors
/// [`ReportError::NotFound`] when `centre` does not exist; [`ReportError::Money`] on overflow.
pub fn cost_centre_breakup(
    books: &Books,
    params: &ReportParams,
    centre: CostCentreId,
) -> Result<Outcome<Report>, ReportError> {
    let Some(master) = books.masters.cost_centres.get(&centre) else {
        return Err(ReportError::NotFound {
            what: format!("cost centre {}", centre.0),
        });
    };
    if let Outcome::Unsupported(u) = check_params(params, "cost centre break-up") {
        return Ok(Outcome::Unsupported(u));
    }
    let counted = match collect(books, params)? {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let mut per_ledger: BTreeMap<LedgerId, Sides> = BTreeMap::new();
    let mut total = Sides::default();
    for c in counted
        .iter()
        .filter(|c| with_ancestors(books, c.centre).contains(&centre))
    {
        per_ledger
            .entry(c.ledger)
            .or_default()
            .add(c.side, c.amount)?;
        total.add(c.side, c.amount)?;
    }
    let mut per_group: BTreeMap<Option<GroupId>, Vec<(LedgerId, Sides)>> = BTreeMap::new();
    for (ledger, sides) in &per_ledger {
        let group = books.masters.ledgers.get(ledger).and_then(|l| l.group);
        per_group.entry(group).or_default().push((*ledger, *sides));
    }
    let group_name = |g: &Option<GroupId>| {
        g.and_then(|id| books.masters.groups.get(&id))
            .map_or_else(|| "(no group)".to_owned(), |g| g.name.clone())
    };
    let ledger_name = |l: &LedgerId| {
        books
            .masters
            .ledgers
            .get(l)
            .map_or_else(|| format!("ledger {}", l.0), |l| l.name.clone())
    };
    let mut groups: Vec<_> = per_group.into_iter().collect();
    groups.sort_by_key(|(g, _)| group_name(g));
    let mut rows = Vec::new();
    for (group, mut ledgers) in groups {
        let mut sides = Sides::default();
        for (_, s) in &ledgers {
            sides = sides.plus(*s)?;
        }
        rows.push(ReportRow {
            key: group.map(DrillKey::Group),
            label: group_name(&group),
            depth: 0,
            kind: RowKind::Group,
            cells: sides.cells()?,
        });
        ledgers.sort_by_key(|(l, _)| ledger_name(l));
        for (ledger, s) in ledgers {
            rows.push(ReportRow {
                key: Some(DrillKey::Ledger(ledger)),
                label: ledger_name(&ledger),
                depth: 1,
                kind: RowKind::Ledger,
                cells: s.cells()?,
            });
        }
    }
    Ok(Outcome::Value(Report {
        title: format!("Cost Centre Break-up: {}", master.name),
        params: params.clone(),
        columns: columns(),
        rows,
        totals: total.cells()?,
        notes: vec![NOTE.to_owned()],
    }))
}

/// Ledger Break-up of `ledger`: the cost categories and centres it was allocated to.
///
/// # Errors
/// [`ReportError::NotFound`] when `ledger` does not exist; [`ReportError::Money`] on overflow.
pub fn ledger_breakup(
    books: &Books,
    params: &ReportParams,
    ledger: LedgerId,
) -> Result<Outcome<Report>, ReportError> {
    let Some(master) = books.masters.ledgers.get(&ledger) else {
        return Err(ReportError::NotFound {
            what: format!("ledger {}", ledger.0),
        });
    };
    if let Outcome::Unsupported(u) = check_params(params, "ledger break-up") {
        return Ok(Outcome::Unsupported(u));
    }
    let counted = match collect(books, params)? {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let rows = category_rows(books, &counted, |c| c.ledger == ledger)?;
    Ok(Outcome::Value(Report {
        title: format!("Ledger Break-up: {}", master.name),
        params: params.clone(),
        columns: columns(),
        rows,
        totals: Vec::new(),
        notes: vec![NOTE.to_owned()],
    }))
}
