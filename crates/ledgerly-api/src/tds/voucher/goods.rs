//! The purchase of goods (1961 s.194Q; 2025 s.393(1) Table Sl. 8(ii)): how much of the year's
//! purchases above fifty lakh rupees the earlier bills took tax on.
//!
//! The tax is on "the sum exceeding fifty lakh rupees" (2025 Act, Note 1(b)) at credit or payment,
//! so each bill owes it on its own part. A bill saved before the ledgers had their TDS roles, or
//! a bill dated before one that already took tax, leaves a part of the excess untaxed. The
//! product's help puts the tax on that bill itself: "Don't worry if you have already passed the
//! transaction without deducting the TDS amount. You can always alter the transaction ... and
//! apply TDS" (help.tallysolutions.com/tds-on-purchase-of-goods-under-section-194q/, read
//! 2026-12-20). So the next bill does not take it: it is refused, naming the earlier ones.
//!
//! An advance is a payment before the credit, so it owes the tax on its own part of the excess
//! (round s111; that the provision reaches advances: CBDT Circular 13/2021 as ICAI gives it,
//! <https://resource.cdn.icai.org/94601bos-aps5939-ch13.pdf>, 13.68, read 2026-12-25). A bill set
//! against it adds to the year only what the advance did not pay, so what is left to tax is the
//! year's excess, each sum counted once, less what was taxed before, the advance's tax included.
//! Which rupees of the advance were taxed does not enter into it.

use ledgerly_core::{Date, Outcome, Paise};
use ledgerly_model::Books;
use ledgerly_tds::pack::TaxBase;
use ledgerly_tds::{DeductionStatus, EarlierCredit, TdsNature, tds_rule};

use super::advance::voucher_name;
use super::cover::CreditBook;
use super::several::{readable_workings, stored_tds_workings};
use super::voucher_ref;
use crate::error::ApiError;

/// How many bills the refusal names one by one.
const NAMED: usize = 5;

fn add(a: Paise, b: Paise) -> Result<Paise, ApiError> {
    Ok(a.checked_add(b).map_err(ledgerly_tds::TdsError::from)?)
}

fn above(sum: Paise, limit: Paise) -> Result<Paise, ApiError> {
    Ok(sum
        .checked_sub(limit)
        .map_err(ledgerly_tds::TdsError::from)?
        .max(Paise::ZERO))
}

/// How much of the year's excess over the limit the `earlier` bills of `nature` took tax on;
/// `None` for a nature taxed on whole sums. `used_up` are the year's advances that bills have used
/// wholly: their sums are in the bills, and the tax taken on them counts. `Unsupported` when they
/// took it on less than their own excess, naming those that fell short.
pub(super) fn excess_taxed(
    books: &Books,
    nature: TdsNature,
    on: Date,
    earlier: &[EarlierCredit],
    used_up: &[String],
) -> Result<Outcome<Option<Paise>>, ApiError> {
    let Outcome::Value(rule) = tds_rule(nature, on) else {
        // The engine refuses the bill itself with the rule's reason.
        return Ok(Outcome::Value(None));
    };
    let TaxBase::ExcessOver(limit) = rule.base else {
        return Ok(Outcome::Value(None));
    };
    let mut own: Vec<&EarlierCredit> = earlier.iter().filter(|e| e.nature == nature).collect();
    own.sort_by_key(|e| e.date);
    let mut so_far = Paise::ZERO;
    let mut taxed = Paise::ZERO;
    let mut short: Vec<(String, bool)> = Vec::new();
    for e in own {
        let before = above(so_far, limit)?;
        so_far = add(so_far, e.amount)?;
        // The bill's own part of the excess, by the order of the dates.
        let part = above(above(so_far, limit)?, before)?;
        let voucher = books.vouchers.values().find(|v| voucher_ref(v.id) == e.id);
        let working = voucher.and_then(|v| {
            readable_workings(v)
                .into_iter()
                .find(|w| w.nature == nature && w.status == DeductionStatus::Deducted)
        });
        let took = match working {
            Some(w) => match w.taxed {
                Some(t) => t,
                None => above(w.year_total, limit)?.min(w.base),
            },
            // A TDS line entered by hand or imported is taken as the tax on the bill's part.
            None if e.tds_deducted => part,
            None => Paise::ZERO,
        };
        taxed = add(taxed, took)?;
        if took < part {
            let name = voucher.map_or_else(|| e.id.clone(), voucher_name);
            let worked = voucher.is_some_and(|v| stored_tds_workings(v).is_some());
            short.push((format!("{name} of {}", e.date), worked));
        }
    }
    for id in used_up {
        let voucher = books.vouchers.values().find(|v| voucher_ref(v.id) == *id);
        for w in voucher.map_or_default(readable_workings) {
            if w.nature == nature && w.status == DeductionStatus::Deducted {
                taxed = add(taxed, w.taxed.unwrap_or(Paise::ZERO))?;
            }
        }
    }
    let excess = above(so_far, limit)?;
    if taxed >= excess {
        return Ok(Outcome::Value(Some(taxed)));
    }
    let missing = above(excess, taxed)?;
    Ok(Outcome::unsupported(
        format!("{}: tax not deducted on earlier purchases", rule.section),
        format!(
            "This party's purchases since 1 April already exceed {} by {}, and no tax was \
             deducted on {} of that. {} Then enter this bill. Interest at 1% a month can be due \
             for the late deduction (1961 s.201(1A); 2025 s.398(3)).",
            limit.to_rupees(),
            excess.to_rupees(),
            missing.to_rupees(),
            what_to_do(&short)
        ),
    ))
}

/// Works out, for each reading of `book` that leaves out what the party paid back, how much of its
/// excess was taxed before. A reading whose earlier bills fell short keeps `taxed`, the figure of the
/// book itself.
///
/// The tax taken on a sum paid back is counted in either reading: for a purchase returned for money
/// it "may be adjusted against the next purchase from the same seller" (CBDT Circular 13/2021, as
/// ICAI gives it, 13.67).
pub(super) fn other_reading(
    books: &Books,
    nature: TdsNature,
    on: Date,
    taxed: Option<Paise>,
    book: &mut CreditBook,
) -> Result<(), ApiError> {
    for alt in book.alts.iter_mut().filter(|a| a.refunds) {
        alt.goods = match excess_taxed(books, nature, on, &alt.earlier, &alt.used_up)? {
            Outcome::Value(own) => own,
            Outcome::Unsupported(_) => taxed,
        };
    }
    Ok(())
}

/// What puts the tax on the bills that fell short: a bill with no TDS working takes it when it is
/// altered and saved; one worked with other sums before it has to be entered again.
fn what_to_do(short: &[(String, bool)]) -> String {
    let list = |worked: bool| -> Option<String> {
        let names: Vec<&str> = short
            .iter()
            .filter(|(_, w)| *w == worked)
            .map(|(n, _)| n.as_str())
            .collect();
        if names.is_empty() {
            return None;
        }
        let shown = names
            .iter()
            .take(NAMED)
            .copied()
            .collect::<Vec<_>>()
            .join(", ");
        Some(match names.len().checked_sub(NAMED) {
            Some(more) if more > 0 => format!("{shown} and {more} more"),
            Some(_) | None => shown,
        })
    };
    let mut out = Vec::new();
    if let Some(names) = list(false) {
        out.push(format!(
            "Alter and save, oldest first, so that the tax is deducted: {names}."
        ));
    }
    if let Some(names) = list(true) {
        out.push(format!(
            "Cancel and enter again, so that the tax is worked with the bills before it: {names}."
        ));
    }
    out.join(" ")
}
