//! Which vouchers a report's [`Scenario`] takes, as every report reads it (round s110).
//!
//! The rule and its sources are the engine's ([`ledgerly_engine::scenario`]); this module looks up
//! the voucher type, names the scenario in a report's notes, and refuses the scenarios whose stock
//! is not known: the books keep the stock movements of the actual vouchers only, so a scenario
//! that adds a voucher moving stock would show its purchase or sale without its stock.

use std::collections::BTreeSet;

use ledgerly_core::{Date, Outcome, VoucherId, VoucherTypeId};
pub(crate) use ledgerly_engine::scenario::Inclusion;
use ledgerly_model::{BaseVoucherKind, Books, Posting, Scenario, Voucher, VoucherStatus};

use crate::ReportError;

/// Whether `posting`, dated on or before `cut`, counts under `scenario`.
pub(crate) fn posting(
    books: &Books,
    posting: &Posting,
    scenario: &Scenario,
    cut: Date,
) -> Result<Inclusion, ReportError> {
    let of_type = (posting.type_id, base_of(books, posting.type_id)?);
    Ok(ledgerly_engine::scenario::inclusion(
        of_type,
        posting.status,
        posting.date,
        scenario,
        cut,
    ))
}

fn base_of(books: &Books, id: VoucherTypeId) -> Result<BaseVoucherKind, ReportError> {
    books
        .masters
        .voucher_types
        .get(&id)
        .map(|t| t.base)
        .ok_or_else(|| ReportError::NotFound {
            what: format!("voucher type {}", id.0),
        })
}

/// Checks that every voucher type the scenario names exists.
pub(crate) fn check(books: &Books, scenario: &Scenario) -> Result<(), ReportError> {
    match scenario {
        Scenario::Actual | Scenario::Including(_) => Ok(()),
        Scenario::WithTypes(types) => types
            .iter()
            .try_for_each(|id| base_of(books, *id).map(drop)),
    }
}

/// The scenario as a report's note states it.
pub(crate) fn words(books: &Books, scenario: &Scenario) -> String {
    match scenario {
        Scenario::Actual => "Scenario: Actual.".to_owned(),
        Scenario::Including(statuses) => {
            let names: Vec<&str> = statuses.iter().map(|s| status_name(*s)).collect();
            format!("Scenario: Actual plus {}.", names.join(", "))
        }
        Scenario::WithTypes(types) => {
            let names: Vec<&str> = types
                .iter()
                .filter_map(|id| books.masters.voucher_types.get(id))
                .map(|t| t.name.as_str())
                .collect();
            format!(
                "Scenario: Actual plus the provisional vouchers of {}.",
                names.join(", ")
            )
        }
    }
}

fn status_name(status: VoucherStatus) -> &'static str {
    match status {
        VoucherStatus::Regular => "Regular",
        VoucherStatus::Optional => "Optional",
        VoucherStatus::PostDated => "PostDated",
        VoucherStatus::Cancelled => "Cancelled",
    }
}

/// `Unsupported` when `scenario` adds a voucher with stock items dated on or before `cut` to a
/// statement (`report`) that values stock: the stock values it is given leave that voucher out.
pub(crate) fn unvalued_stock(
    books: &Books,
    scenario: &Scenario,
    cut: Date,
    report: &str,
) -> Result<Outcome<()>, ReportError> {
    Ok(
        match added_with_stock(books, scenario, cut, &BTreeSet::new())? {
            None => Outcome::Value(()),
            Some(voucher) => Outcome::unsupported(
                format!("{report}: a scenario with a voucher that moves stock"),
                format!(
                    "voucher {} is not in the actual books, and the stock it moves is not valued; use \
                 the actual scenario",
                    shown_number(voucher)
                ),
            ),
        },
    )
}

/// The refusal of a stock summary when `scenario` adds a voucher with stock items whose movements
/// the books do not hold.
pub(crate) fn missing_moves<T>(
    books: &Books,
    scenario: &Scenario,
    cut: Date,
) -> Result<Option<Outcome<T>>, ReportError> {
    if *scenario == Scenario::Actual {
        return Ok(None);
    }
    let held: BTreeSet<VoucherId> = books.stock_moves.iter().map(|m| m.voucher).collect();
    Ok(
        added_with_stock(books, scenario, cut, &held)?.map(|voucher| {
            Outcome::unsupported(
                "stock summary: a scenario with a voucher that moves stock",
                format!(
                    "the books do not hold the stock movements of voucher {}, which is not in the \
                 actual books; use the actual scenario",
                    shown_number(voucher)
                ),
            )
        }),
    )
}

fn shown_number(voucher: &Voucher) -> String {
    match voucher.number.as_deref() {
        Some(number) => format!("{number} of {}", voucher.date),
        None => format!("{} of {}", voucher.id.0, voucher.date),
    }
}

/// The first voucher with stock items, dated on or before `cut` and not in `except`, that
/// `scenario` adds to the actual ones. An order has items but moves no stock.
fn added_with_stock<'a>(
    books: &'a Books,
    scenario: &Scenario,
    cut: Date,
    except: &BTreeSet<VoucherId>,
) -> Result<Option<&'a Voucher>, ReportError> {
    if *scenario == Scenario::Actual {
        return Ok(None);
    }
    for v in books.vouchers.values() {
        if v.inventory_lines.is_empty() || v.date > cut || except.contains(&v.id) {
            continue;
        }
        let base = base_of(books, v.type_id)?;
        if matches!(
            base,
            BaseVoucherKind::SalesOrder | BaseVoucherKind::PurchaseOrder
        ) {
            continue;
        }
        let under = |s: &Scenario| {
            ledgerly_engine::scenario::inclusion((v.type_id, base), v.status, v.date, s, cut)
        };
        // One no rule places is refused by the report itself, or here: either way it is not left out.
        if under(&Scenario::Actual) == Inclusion::Exclude && under(scenario) != Inclusion::Exclude {
            return Ok(Some(v));
        }
    }
    Ok(None)
}
