//! The closing value of every stock item, ours against the other program's (round s111).
//!
//! The help's page on the Line definition repeats a line over the Stock Item collection, sets its
//! amount field to `$ClosingValue` and explains that this line "shows the closing value"
//! (<https://help.tallysolutions.com/line-definition-attributes/>, read 2026-12-25). So the stock
//! item request fetches `ClosingValue` beside `ClosingBalance`.
//!
//! The field's name in the answer (`CLOSINGVALUE`, as `ClosingBalance` answers `CLOSINGBALANCE`)
//! and its sign (debit negative, as an exported `OPENINGVALUE` is) are pending observation. Both
//! fail safe: with no such field in the answer nothing is compared and the check says so, and a
//! value on the other side is listed as a difference.
//!
//! Ours is the value of our stock summary at the end of the period, given by the caller. An item
//! we do not value, or value only provisionally, is listed as not compared with the reason.

use std::collections::BTreeMap;

use ledgerly_core::{Outcome, Paise, StockItemId};
use ledgerly_model::Books;
use ledgerly_tally_xml::masters::MasterRecord;
use ledgerly_tally_xml::vouchers::parse_amount;

use super::{ItemClosing, PeriodCheck, TheirFigures, compared, item_ids};
use crate::reconcile::{LineKind, LineStatus, ReconAmount, ReconLine, SectionReport, compare};

/// The section name of the closing stock values.
pub const STOCK_VALUE: &str = "Closing stock value";

/// Our closing value of each stock item at the end of a period, or why the item has none;
/// `Unsupported` when no item can be valued.
pub type OurStockValues = Outcome<BTreeMap<StockItemId, Result<Paise, String>>>;

/// The closing value written on `rec`: `None` when the answer has no such field for it.
pub(super) fn read(rec: &MasterRecord) -> Option<Result<ReconAmount, String>> {
    let raw = rec.extra.iter().find(|e| e.name == "CLOSINGVALUE")?;
    let raw = raw.text.trim();
    if raw.is_empty() {
        return Some(Ok(ReconAmount::ZERO));
    }
    Some(
        parse_amount("CLOSINGVALUE", raw)
            .map_err(|e| e.to_string())
            // Written debit negative; `columns` takes debit positive.
            .and_then(|p| p.checked_neg().map_err(|e| e.to_string()))
            .and_then(columns),
    )
}

/// A value, debit positive, as debit and credit columns.
fn columns(value: Paise) -> Result<ReconAmount, String> {
    let size = value.checked_abs().map_err(|e| e.to_string())?;
    Ok(if value.is_negative() {
        ReconAmount {
            debit: Paise::ZERO,
            credit: size,
        }
    } else {
        ReconAmount {
            debit: size,
            credit: Paise::ZERO,
        }
    })
}

impl PeriodCheck {
    /// This check with the closing value of every stock item compared: `theirs` is what the check
    /// was made from and `values` is ours at the end of the period. Nothing is added when the
    /// answer has no closing value at all; what is not compared then says so.
    #[must_use]
    pub fn with_stock_values(
        mut self,
        books: &Books,
        theirs: &TheirFigures,
        values: &OurStockValues,
    ) -> PeriodCheck {
        if theirs.items.iter().any(|i| i.value.is_some()) {
            self.stock_value = Some(section(books, &theirs.items, values));
        }
        self
    }
}

fn section(books: &Books, theirs: &[ItemClosing], values: &OurStockValues) -> SectionReport {
    let ids = item_ids(books, theirs);
    let mut times: BTreeMap<StockItemId, usize> = BTreeMap::new();
    for id in ids
        .iter()
        .filter_map(|r| r.as_ref().ok().copied().flatten())
    {
        let n = times.entry(id).or_insert(0);
        *n = n.saturating_add(1);
    }
    let our_value = |id: StockItemId| -> Result<ReconAmount, String> {
        match values {
            Outcome::Unsupported(u) => Err(u.reason.clone()),
            Outcome::Value(all) => match all.get(&id) {
                Some(value) => value.clone().and_then(columns),
                None => Err("our books give no closing value for it".to_owned()),
            },
        }
    };
    let mut lines = Vec::new();
    for (row, id) in theirs.iter().zip(ids) {
        let their_value = row.value.as_ref().and_then(|v| v.as_ref().ok()).copied();
        let mut line = ReconLine {
            label: row.name.clone(),
            kind: LineKind::Figure,
            ours: None,
            theirs: their_value,
            status: LineStatus::Match,
        };
        let id = match id {
            Ok(Some(id)) => id,
            Ok(None) => {
                line.kind = LineKind::Unmatched;
                line.status = LineStatus::NotInOurBooks;
                lines.push(line);
                continue;
            }
            Err(reason) => {
                line.status = LineStatus::Ambiguous { reason };
                lines.push(line);
                continue;
            }
        };
        let ours = our_value(id);
        line.ours = ours.as_ref().ok().copied();
        line.status = if times.get(&id).copied().unwrap_or(0) > 1 {
            LineStatus::Ambiguous {
                reason: format!(
                    "the other program lists {} more than once, so no row can be matched to it",
                    row.name
                ),
            }
        } else {
            against(ours, row)
        };
        lines.push(line);
    }
    for item in books.masters.stock_items.values() {
        if times.contains_key(&item.id) {
            continue;
        }
        let (ours, status) = match our_value(item.id) {
            Ok(value) if value == ReconAmount::ZERO => continue,
            Ok(value) => (Some(value), LineStatus::OnlyInOurs),
            Err(reason) => (None, LineStatus::NotCompared { reason }),
        };
        lines.push(ReconLine {
            label: item.name.clone(),
            kind: LineKind::Figure,
            ours,
            theirs: None,
            status,
        });
    }
    compared(lines)
}

/// How `ours` came out against the value of `row`.
fn against(ours: Result<ReconAmount, String>, row: &ItemClosing) -> LineStatus {
    match (ours, &row.value) {
        (_, None) => LineStatus::Unreadable {
            reason: "the other program's answer carries no closing value for it (no CLOSINGVALUE \
                     element)"
                .to_owned(),
        },
        (_, Some(Err(reason))) => LineStatus::Unreadable {
            reason: reason.clone(),
        },
        (Err(reason), Some(Ok(_))) => LineStatus::NotCompared { reason },
        (Ok(ours), Some(Ok(theirs))) => compare(ours, *theirs),
    }
}
