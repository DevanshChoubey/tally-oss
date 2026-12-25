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
//! Whether a sum paid back still counts towards the year's limits is not said by the Acts. The 1961
//! Act tests "the aggregate of the amounts of such sums credited or paid or likely to be credited or
//! paid" (s.194C(5), proviso), the 2025 Act "the amount or aggregate of amounts" of the sum "credited
//! or paid" (s.393(1) and (1)(a), the Gazette copy above); neither speaks of a sum that came back, and
//! nor does ICAI's chapter 13 (resource.cdn.icai.org/94601bos-aps5939-ch13.pdf), whose only words on
//! money refunded are of a purchase returned (13.67). All read 2026-12-25. So a later voucher is
//! worked both ways (`cover::settle`), and where the tax differs the person says whether to count the
//! sum. The answer is kept on the voucher ([`ADVANCE_REPAID_KEY`]) and in its working
//! ([`ledgerly_tds::TdsWorking::paid_back`]); a later voucher to the party in the year follows the
//! one the earlier workings hold, and asks again where they differ.
//!
//! Refused: a voucher other than a receipt set against such an advance (a journal may be a bill on
//! a ledger with no nature of payment, or a set-off), a receipt dated before the advance, one that
//! returns more than is open, and a reference that another kind of voucher holds too, or that
//! advances of different kinds share.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{DrCr, FinancialYear, LedgerId, Outcome, Paise, Unsupported};
use ledgerly_model::{BaseVoucherKind, BillRefKind, Books, LedgerLine, Voucher};
use ledgerly_tds::{PaidBack, TdsWorking};

use super::advance::voucher_name;
use super::cover::{Advance, advances_of, alike_taxed, uses_of};
use super::several::readable_workings;
use super::{books_or, counts};
use crate::error::ApiError;
use crate::facade::Api;
use crate::tds::masters::TdsLedgerRole;

/// `Voucher::extra` key of what the person said of the sums a party paid back: `counted` or
/// `left_out` among the year's sums ([`paid_back_text`]).
pub const ADVANCE_REPAID_KEY: &str = "tds.advance_repaid";

/// The text to keep under [`ADVANCE_REPAID_KEY`].
#[must_use]
pub const fn paid_back_text(said: PaidBack) -> &'static str {
    match said {
        PaidBack::Counted => "counted",
        PaidBack::LeftOut => "left_out",
    }
}

/// What the person said on `voucher` of the sums the party paid back; `Err` holds a text that is
/// neither answer.
#[must_use]
pub fn stored_paid_back(voucher: &Voucher) -> Option<Result<PaidBack, String>> {
    let text = voucher.rare.extra.get(ADVANCE_REPAID_KEY)?;
    Some(
        [PaidBack::Counted, PaidBack::LeftOut]
            .into_iter()
            .find(|said| paid_back_text(*said) == text)
            .ok_or_else(|| text.clone()),
    )
}

/// The question whether what a party paid back counts towards the year's limits, for one voucher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaidBackQuestion {
    /// The answer the voucher is worked with: its own, or that of the party's earlier vouchers of the
    /// year. `None` while it has none.
    pub said: Option<PaidBack>,
    /// The voucher's tax with the sums counted; `None` where it cannot be worked out.
    pub counted: Option<Paise>,
    /// The voucher's tax with them left out.
    pub left_out: Option<Paise>,
}

/// The refusal of a voucher whose tax turns on whether a sum paid back is counted, with the tax
/// `(counted, left out)` where both are known.
pub(super) fn ask(voucher: &Voucher, tax: Option<(Paise, Paise)>) -> Unsupported {
    let taxes = tax.map_or_else(String::new, |(counted, left_out)| {
        format!(
            " The tax is {} with it counted and {} with it left out.",
            counted.to_rupees(),
            left_out.to_rupees()
        )
    });
    Unsupported {
        what: format!(
            "TDS on {} after an advance was paid back",
            voucher_name(voucher)
        ),
        reason: format!(
            "The Income-tax Act does not say whether a sum the party paid back still counts towards \
             the year's limits, and this voucher's tax turns on it.{taxes} Open the TDS working \
             (Alt+T) and choose one; it is kept with the voucher, and later vouchers to the party \
             this year follow it."
        ),
    }
}

/// What the person said of the sums `party` paid back, for `current`: on the voucher itself, else on
/// the party's earlier vouchers of the year. `None` when nobody has said; `Unsupported` when the
/// earlier vouchers differ or the text kept cannot be read.
pub(super) fn said_of(
    books: &Books,
    current: &Voucher,
    party: LedgerId,
) -> Result<Outcome<Option<PaidBack>>, ApiError> {
    match stored_paid_back(current) {
        Some(Ok(said)) => return Ok(Outcome::Value(Some(said))),
        Some(Err(_)) => return Ok(Outcome::Unsupported(ask(current, None))),
        None => {}
    }
    let year = FinancialYear::containing(current.date)
        .and_then(FinancialYear::period)
        .map_err(ledgerly_tds::TdsError::from)?;
    let earlier: BTreeSet<PaidBack> = books
        .vouchers
        .values()
        .filter(|v| counts(v) && v.id != current.id)
        .filter(|v| year.contains(v.date) && v.date <= current.date)
        .filter(|v| v.ledger_lines.iter().any(|l| l.ledger == party))
        .flat_map(readable_workings)
        .filter_map(|w| w.paid_back)
        .collect();
    if earlier.len() > 1 {
        return Ok(Outcome::Unsupported(ask(current, None)));
    }
    Ok(Outcome::Value(earlier.into_iter().next()))
}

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
    /// Whether, and with what tax each way, `voucher` turns on a sum the party paid back; `None` when
    /// it does not.
    ///
    /// # Errors
    /// As [`Api::tds_workings`].
    pub fn paid_back_question(
        &self,
        voucher: &Voucher,
    ) -> Result<Option<PaidBackQuestion>, ApiError> {
        let work = |said: Option<PaidBack>| -> Result<Option<Vec<TdsWorking>>, ApiError> {
            let mut v = voucher.clone();
            if let Some(said) = said {
                v.rare.extra.insert(
                    ADVANCE_REPAID_KEY.to_owned(),
                    paid_back_text(said).to_owned(),
                );
            }
            Ok(match self.tds_workings(&v)? {
                Outcome::Value(w) => Some(w),
                Outcome::Unsupported(_) => None,
            })
        };
        let counted = work(Some(PaidBack::Counted))?;
        let left_out = work(Some(PaidBack::LeftOut))?;
        let turns = [&counted, &left_out]
            .into_iter()
            .flatten()
            .flatten()
            .any(|w| w.paid_back.is_some());
        if !turns {
            return Ok(None);
        }
        let tax = |all: Option<Vec<TdsWorking>>| -> Result<Option<Paise>, ApiError> {
            all.map(|all| {
                all.iter()
                    .try_fold(Paise::ZERO, |t, w| t.checked_add(w.total_tax))
                    .map_err(|e| ledgerly_tds::TdsError::from(e).into())
            })
            .transpose()
        };
        let (counted, left_out) = (tax(counted)?, tax(left_out)?);
        let said = work(None)?.and_then(|all| all.iter().find_map(|w| w.paid_back));
        if said.is_none() && counted == left_out {
            return Ok(None);
        }
        Ok(Some(PaidBackQuestion {
            said,
            counted,
            left_out,
        }))
    }

    /// Whether `voucher` is a receipt of an advance a party pays back whose TDS was worked out: later
    /// vouchers to the party can then ask whether the sum still counts towards the year's limits.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::BadSetting`].
    pub fn pays_back_an_advance(&self, voucher: &Voucher) -> Result<bool, ApiError> {
        let roles = self.tds_ledger_roles()?;
        let books = match books_or::<()>(self)? {
            Ok(books) => books,
            Err(_) => return Ok(false),
        };
        if !is_refund(&books, &roles, voucher) {
            return Ok(false);
        }
        for line in &voucher.ledger_lines {
            if line.amount.side != DrCr::Cr
                || !matches!(
                    roles.get(&line.ledger),
                    Some(TdsLedgerRole::Deductee { .. })
                )
            {
                continue;
            }
            let advances = advances_of(&books, &roles, line.ledger)?;
            if line.bills.iter().any(|b| {
                b.kind == BillRefKind::Against && advances.iter().any(|a| a.name == b.name)
            }) {
                return Ok(true);
            }
        }
        Ok(false)
    }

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
