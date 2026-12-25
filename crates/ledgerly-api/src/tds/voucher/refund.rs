//! An advance the party pays back (round s111).
//!
//! A receipt that credits the party Against the reference of an advance returns money the advance
//! paid. The tax deducted at the advance stands: "every person responsible for deduction ... shall
//! pay the amount so deducted ... to the credit of the Central Government" (2025 Act s.397(3)(a),
//! Gazette copy at <https://resource.cdn.icai.org/87647dtc-aps2139-inceome-tax-act-2025.pdf>, read
//! 2026-12-21 and 2026-12-25; 1961 s.200(1) alike), with nothing said of a sum paid back. It is the
//! rule a returned bill already follows ([`super::RETURNED`]). So the receipt is saved as typed,
//! the advance keeps its deduction and its row in the statement, and what was paid back is no
//! longer open for a bill to use.
//!
//! Whether a sum paid back still counts towards the year's limits is not said by the Acts, which
//! speak of the sums "credited or paid" in the year. A later voucher is worked both ways and
//! refused when the tax differs (`cover::settle`).
//!
//! Refused: a voucher other than a receipt set against such an advance (a journal may be a bill on
//! a ledger with no nature of payment, or a set-off), a receipt dated before the advance, one that
//! returns more than is open, and a reference that another kind of voucher holds too, or that
//! advances of different kinds share.

use std::collections::BTreeMap;

use ledgerly_core::{DrCr, LedgerId, Outcome, Paise, Unsupported};
use ledgerly_model::{BaseVoucherKind, BillRefKind, Books, LedgerLine, Voucher};

use super::advance::voucher_name;
use super::cover::{Advance, advances_of, alike_taxed, uses_of};
use crate::error::ApiError;
use crate::facade::Api;
use crate::tds::masters::TdsLedgerRole;

/// Whether `v` is a receipt with no nature-of-payment line: one that credits a deductee Against an
/// advance pays that advance back.
pub(super) fn is_refund(
    books: &Books,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    v: &Voucher,
) -> bool {
    books.masters.voucher_types.get(&v.type_id).map(|t| t.base) == Some(BaseVoucherKind::Receipt)
        && !v
            .ledger_lines
            .iter()
            .any(|l| matches!(roles.get(&l.ledger), Some(TdsLedgerRole::Expense { .. })))
}

/// Why the receipt `v` cannot return the advances of reference `name`, or `None`.
fn refund_problem(
    books: &Books,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    v: &Voucher,
    party: LedgerId,
    advances: &[Advance],
    name: &str,
) -> Result<Option<String>, ApiError> {
    let group: Vec<&Advance> = advances.iter().filter(|a| a.name == name).collect();
    if let Some(late) = group.iter().find(|a| a.date > v.date) {
        return Ok(Some(format!(
            "advance {} is dated after this receipt",
            late.label
        )));
    }
    if group.len() > 1 && !alike_taxed(books, roles, &group, v)? {
        return Ok(Some(format!(
            "advances of different kinds share the reference {name}"
        )));
    }
    let (uses, foreign) = uses_of(books, roles, v, party, advances);
    if let Some(others) = foreign.get(name) {
        return Ok(Some(format!(
            "the reference {name} is also used by {}",
            others.join(", ")
        )));
    }
    let sum = |total: Paise, part: Paise| -> Result<Paise, ApiError> {
        Ok(total
            .checked_add(part)
            .map_err(ledgerly_tds::TdsError::from)?)
    };
    let paid = group
        .iter()
        .try_fold(Paise::ZERO, |t, a| sum(sum(t, a.amount)?, a.gst))?;
    // Every use counts, a bill dated later too: it was saved when this part was still open.
    let taken = uses
        .iter()
        .filter(|u| u.name == name)
        .try_fold(Paise::ZERO, |t, u| sum(t, u.amount))?;
    Ok((taken > paid).then(|| {
        format!(
            "with this receipt {} is set against the reference {name}, and only {} was paid on it",
            taken.to_rupees(),
            paid.to_rupees()
        )
    }))
}

impl Api {
    /// The refusal for a voucher with no nature-of-payment line that credits the party Against an
    /// advance reference TDS was worked on, unless it is a receipt that pays the advance back.
    /// `None` when there is none.
    pub(super) fn against_advance_refusal(
        &self,
        voucher: &Voucher,
        roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    ) -> Result<Option<Unsupported>, ApiError> {
        let credits_party = |l: &LedgerLine| {
            l.amount.side == DrCr::Cr
                && matches!(roles.get(&l.ledger), Some(TdsLedgerRole::Deductee { .. }))
                && l.bills.iter().any(|b| b.kind == BillRefKind::Against)
        };
        if !voucher.ledger_lines.iter().any(credits_party) {
            return Ok(None);
        }
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Some(u)),
        };
        let refund = is_refund(&books, roles, voucher);
        for line in voucher.ledger_lines.iter().filter(|l| credits_party(l)) {
            let advances = advances_of(&books, roles, line.ledger)?;
            for b in line.bills.iter().filter(|b| b.kind == BillRefKind::Against) {
                if !advances
                    .iter()
                    .any(|a| a.name == b.name && a.voucher != voucher.id)
                {
                    continue;
                }
                let what = format!(
                    "TDS on {} set against advance {}",
                    voucher_name(voucher),
                    b.name
                );
                if !refund {
                    return Ok(Some(Unsupported {
                        what,
                        reason: "Only the party's bill, or a receipt of what the party paid back, \
                                 can be set against an advance whose tax was worked out. This \
                                 voucher is neither, so what it means for the tax on the advance \
                                 is not known and it cannot be saved."
                            .to_owned(),
                    }));
                }
                if let Some(problem) =
                    refund_problem(&books, roles, voucher, line.ledger, &advances, &b.name)?
                {
                    return Ok(Some(Unsupported {
                        what,
                        reason: format!(
                            "The advance cannot be taken as paid back: {problem}. Put that right, \
                             then save the receipt again."
                        ),
                    }));
                }
            }
        }
        Ok(None)
    }
}
