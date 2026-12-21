//! Items of one voucher that post to the same ledger (round s110).
//!
//! The import form writes an accounting allocation under each item
//! (<https://help.tallysolutions.com/sample-xml/>, read 2026-12-21), so a purchase of three items
//! names its purchase ledger three times. An invoice entered here posts one line for that ledger,
//! and the returns look the ledger up expecting one. The allocations are therefore added up into
//! one line where nothing is lost by it: the same ledger, the same side, no bills, and cost
//! centres that still add up to the line in every category. Items of which only some have cost
//! centres stay on lines of their own, since one line cannot be allocated in part.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{CostCategoryId, CostCentreId, DrCr, LedgerId, MoneyError, Paise};
use ledgerly_model::{BillAllocation, CostAllocation, LedgerLine};

fn categories(cost: &[CostAllocation]) -> BTreeSet<CostCategoryId> {
    cost.iter().map(|c| c.category).collect()
}

/// Whether `line` can be added to `held` with nothing lost.
fn joins(held: &LedgerLine, line: &LedgerLine) -> bool {
    held.ledger == line.ledger
        && held.amount.side == line.amount.side
        && held.bills.is_empty()
        && line.bills.is_empty()
        && held.rare == line.rare
        && held.rare.bank.is_none()
        && categories(&held.cost) == categories(&line.cost)
}

/// Adds `line` to the first of `lines` it can join, or as a line of its own.
pub(crate) fn add_line(lines: &mut Vec<LedgerLine>, line: LedgerLine) -> Result<(), MoneyError> {
    let Some(held) = lines.iter_mut().find(|h| joins(h, &line)) else {
        lines.push(line);
        return Ok(());
    };
    held.amount.amount = held.amount.amount.checked_add(line.amount.amount)?;
    for part in &line.cost {
        let same = held
            .cost
            .iter_mut()
            .find(|c| c.category == part.category && c.centre == part.centre);
        match same {
            Some(c) => c.amount = c.amount.checked_add(part.amount)?,
            None => held.cost.push(*part),
        }
    }
    Ok(())
}

/// What the lines of one ledger and side post together.
#[derive(Default, PartialEq)]
struct Posted {
    amount: Paise,
    bills: Vec<BillAllocation>,
    cost: BTreeMap<(CostCategoryId, CostCentreId), Paise>,
}

/// The totals of `lines` by ledger and side (`true` for a debit), or `None` when a line holds
/// details that belong to it alone (a bank instrument, an input credit mark) or a sum overflows.
fn posted(lines: &[LedgerLine]) -> Option<BTreeMap<(LedgerId, bool), Posted>> {
    let mut out: BTreeMap<(LedgerId, bool), Posted> = BTreeMap::new();
    for line in lines {
        if !line.rare.is_empty() {
            return None;
        }
        let at = out
            .entry((line.ledger, line.amount.side == DrCr::Dr))
            .or_default();
        at.amount = at.amount.checked_add(line.amount.amount).ok()?;
        at.bills.extend(line.bills.iter().cloned());
        for c in &line.cost {
            let part = at.cost.entry((c.category, c.centre)).or_default();
            *part = part.checked_add(c.amount).ok()?;
        }
    }
    Some(out)
}

/// Whether `a` and `b` post the same amounts, bills and cost centres to the same ledgers, however
/// they are split into lines.
pub(crate) fn same_postings(a: &[LedgerLine], b: &[LedgerLine]) -> bool {
    matches!((posted(a), posted(b)), (Some(x), Some(y)) if x == y)
}
