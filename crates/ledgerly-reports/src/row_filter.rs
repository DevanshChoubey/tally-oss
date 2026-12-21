//! Filters that leave rows out of a report without changing a figure (round s110).
//!
//! Sources, pages read 2026-12-21: <https://help.tallysolutions.com/filter-reports/> (view "only
//! the data that matches specific conditions") and
//! <https://help.tallysolutions.com/apply-filter-in-reports-faq/>, which keeps two things apart:
//! Filter Rows, "for details displayed on the report", and Calculate Values, for the "vouchers that
//! contribute to the values shown". Only the first is built here. The first page adds that a default
//! row, "such as Difference in Opening Balances", may appear without meeting the filter, so the
//! trial balance keeps that row. Neither page says what a report's total becomes, so ours is
//! explicit: every row keeps the figure it has in the whole report, a line of its own adds up the
//! rows shown, the report's totals stay the whole report's, and a note says so. A ledger or group
//! filter is read as [`crate::outstanding`] reads it: a ledger passes when it is among the ledgers
//! named (if any are) and under one of the groups named (if any are).

use std::collections::BTreeMap;

use ledgerly_core::{DrCr, GroupId, Paise, SignedAmount, VoucherId, VoucherTypeId};
use ledgerly_model::{Books, Ledger};

use crate::budgets::under_group;
use crate::{Cell, DrillKey, Report, ReportError, ReportFilter, ReportParams, ReportRow, RowKind};

/// The label of the line under a filtered trial balance.
pub const LEDGERS_SHOWN: &str = "Total of the ledgers shown";

/// The label of the line under a ledger's filtered vouchers.
pub const VOUCHERS_SHOWN: &str = "Total of the vouchers shown";

/// Whether the filter names ledgers or groups, and nothing else.
pub(crate) fn ledgers_only(filter: &ReportFilter) -> bool {
    !(filter.ledgers.is_empty() && filter.groups.is_empty())
        && filter.voucher_types.is_empty()
        && filter.items.is_empty()
}

/// Checks that every ledger, group and voucher type the filter names exists, so that a wrong
/// identifier is not read as "nothing matches".
pub(crate) fn known(books: &Books, filter: &ReportFilter) -> Result<(), ReportError> {
    let m = &books.masters;
    let missing = filter
        .ledgers
        .iter()
        .find(|id| !m.ledgers.contains_key(id))
        .map(|id| format!("ledger {} named by the filter", id.0))
        .or_else(|| {
            let id = filter.groups.iter().find(|id| !m.groups.contains_key(id))?;
            Some(format!("group {} named by the filter", id.0))
        })
        .or_else(|| {
            let mut types = filter.voucher_types.iter();
            let id = types.find(|id| !m.voucher_types.contains_key(id))?;
            Some(format!("voucher type {} named by the filter", id.0))
        });
    match missing {
        Some(what) => Err(ReportError::NotFound { what }),
        None => Ok(()),
    }
}

/// Whether `group` is, or sits under, one of `groups`; every group passes an empty list.
pub(crate) fn in_groups(
    books: &Books,
    group: Option<GroupId>,
    groups: &[GroupId],
) -> Result<bool, ReportError> {
    for wanted in groups {
        if under_group(books, group, *wanted)? {
            return Ok(true);
        }
    }
    Ok(groups.is_empty())
}

/// Whether the filter's ledgers and groups let `ledger` through.
pub(crate) fn passes(
    books: &Books,
    ledger: &Ledger,
    filter: &ReportFilter,
) -> Result<bool, ReportError> {
    Ok(
        (filter.ledgers.is_empty() || filter.ledgers.contains(&ledger.id))
            && in_groups(books, ledger.group, &filter.groups)?,
    )
}

/// `whole` (the detailed trial balance) with only the ledgers `params`'s filter lets through, in
/// the order they had, then the total of those rows and the difference in opening balances, if any,
/// which the whole totals count. Group rows are left out: a group's figure covers ledgers the
/// filter hides.
pub(crate) fn selected_ledgers(
    books: &Books,
    whole: Report,
    params: &ReportParams,
) -> Result<Report, ReportError> {
    known(books, &params.filter)?;
    let mut rows = Vec::new();
    let mut difference = None;
    let (mut dr, mut cr) = (Paise::ZERO, Paise::ZERO);
    for mut row in whole.rows {
        if row.kind == RowKind::Difference {
            difference = Some(row);
            continue;
        }
        let Some(DrillKey::Ledger(id)) = row.key else {
            continue;
        };
        let master = books
            .masters
            .ledgers
            .get(&id)
            .ok_or_else(|| ReportError::NotFound {
                what: format!("ledger {}", id.0),
            })?;
        if !passes(books, master, &params.filter)? {
            continue;
        }
        add_cells(&row.cells, &mut dr, &mut cr)?;
        row.depth = 0;
        rows.push(row);
    }
    rows.push(ReportRow {
        key: None,
        label: LEDGERS_SHOWN.to_owned(),
        depth: 0,
        kind: RowKind::Subtotal,
        cells: vec![
            Cell::Amount(SignedAmount::dr(dr)),
            Cell::Amount(SignedAmount::cr(cr)),
        ],
    });
    rows.extend(difference);
    let mut notes = whole.notes;
    notes.push(
        "Filtered: only the ledgers selected are listed. The report's totals are those of the \
         whole trial balance."
            .to_owned(),
    );
    Ok(Report {
        params: params.clone(),
        rows,
        notes,
        ..whole
    })
}

/// `whole` (a ledger's vouchers) with only the vouchers of the `wanted` types, then their total,
/// between its opening and closing balance. `types` gives each voucher's type.
pub(crate) fn selected_vouchers(
    whole: Report,
    wanted: &[VoucherTypeId],
    types: &BTreeMap<VoucherId, VoucherTypeId>,
) -> Result<Report, ReportError> {
    let mut rows = Vec::new();
    let (mut dr, mut cr) = (Paise::ZERO, Paise::ZERO);
    for row in whole.rows {
        if row.kind == RowKind::Subtotal {
            rows.push(ReportRow {
                key: None,
                label: VOUCHERS_SHOWN.to_owned(),
                depth: 0,
                kind: RowKind::Subtotal,
                cells: vec![
                    Cell::Empty,
                    Cell::Text(VOUCHERS_SHOWN.to_owned()),
                    Cell::Empty,
                    Cell::Empty,
                    Cell::Amount(SignedAmount::dr(dr)),
                    Cell::Amount(SignedAmount::cr(cr)),
                    Cell::Empty,
                ],
            });
        }
        if let Some(DrillKey::Voucher(id)) = &row.key {
            if !types.get(id).is_some_and(|t| wanted.contains(t)) {
                continue;
            }
            // Debit and Credit; the last column is the balance.
            add_cells(row.cells.get(4..6).unwrap_or_default(), &mut dr, &mut cr)?;
        }
        rows.push(row);
    }
    let mut notes = whole.notes;
    notes.push(
        "Filtered: only the vouchers of the types selected are listed. Every balance, and the \
         report's totals, are those of all the ledger's vouchers."
            .to_owned(),
    );
    Ok(Report {
        rows,
        notes,
        ..whole
    })
}

/// Adds a row's amounts to the side each stands on.
fn add_cells(cells: &[Cell], dr: &mut Paise, cr: &mut Paise) -> Result<(), ReportError> {
    for cell in cells {
        match cell {
            Cell::Amount(a) => {
                let sum = match a.side {
                    DrCr::Dr => &mut *dr,
                    DrCr::Cr => &mut *cr,
                };
                *sum = sum.checked_add(a.amount)?;
            }
            Cell::Empty => {}
            Cell::Signed(_)
            | Cell::Qty(_)
            | Cell::Text(_)
            | Cell::Date(_)
            | Cell::Provisional { .. }
            | Cell::Unsupported(_) => {
                return Err(ReportError::Invalid {
                    field: "rows".to_owned(),
                    reason: "a row to be added up holds something other than an amount".to_owned(),
                });
            }
        }
    }
    Ok(())
}
