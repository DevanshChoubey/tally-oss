//! Altering a saved inventory voucher on its own screen (round s33, mock states
//! `stock-journal.alter`, `stock-note.alter`, `order.alter` and `physical-stock.alter`).
//!
//! The product opens a voucher from the Day Book or the last level of a report with Enter
//! ("Press Enter to open the transaction", <https://help.tallysolutions.com/day-book-tally/>, read
//! 2026-12-06) in alteration mode ("Open such master or voucher in alteration mode",
//! <https://help.tallysolutions.com/edit-log-for-masters-transactions/>, read 2026-12-06), and
//! Ctrl+A saves it. The type of a saved voucher does not change (the engine's own rule,
//! `alter_voucher_with`).
//!
//! A stock journal, a delivery, receipt or rejection note, an order and a physical stock voucher
//! carry no accounting lines and no tax, so the screen's own draft builds every figure: the date,
//! the party of a note or order, the purpose of a delivery note, the stock lines and the narration.
//! Everything else is kept from
//! the stored voucher: id, type, number, series, status, mode and anything a draft does not hold.
//!
//! One guard keeps a figure from changing that the user did not touch: the draft a stored voucher
//! opens as must build the stored voucher back exactly ([`faithful`]). A voucher it does not (a
//! count imported with its own rate, a godown allocation whose amount is not its quantity at the
//! line's rate) is refused with the difference
//! named, and opens for display instead. A line spread over several godowns opens with each
//! further godown under its row (round s34, [`crate::screens::godown_spread`]); a manufacturing
//! journal's Destination is checked against its inputs and worked out by the engine on saving.

use ledgerly_core::{Decimal, Outcome};
use ledgerly_model::{Voucher, VoucherStatus};

/// A saved inventory voucher open for alteration: the voucher as stored, the draft it opened as,
/// and whether the engine took the change.
#[derive(Debug, Clone)]
pub(crate) struct StockAlteration<D> {
    /// The voucher as stored.
    pub(crate) stored: Voucher,
    /// The draft as it opened, so Esc on it leaves without asking.
    pub(crate) opened: D,
    /// The engine took the alteration: the screen goes back.
    pub(crate) saved: bool,
}

/// Why stored voucher `v` cannot be altered on an inventory screen whatever its lines, or `None`.
#[must_use]
pub(crate) fn refusal(v: &Voucher) -> Option<String> {
    if let Some(why) = refusal_but_costs(v) {
        return Some(why);
    }
    if !v.rare.additional_costs.is_empty() {
        return Some(
            "the voucher has additional costs, which this screen does not show".to_owned(),
        );
    }
    None
}

/// [`refusal`] for the stock journal screen, which shows a manufacturing journal's additional
/// costs (round s34).
#[must_use]
pub(crate) fn refusal_but_costs(v: &Voucher) -> Option<String> {
    match v.status {
        VoucherStatus::Cancelled => {
            return Some("the voucher is cancelled; it has no lines to alter".to_owned());
        }
        VoucherStatus::Regular | VoucherStatus::Optional | VoucherStatus::PostDated => {}
    }
    if !v.ledger_lines.is_empty() {
        return Some(
            "the voucher has accounting lines, which this screen does not show".to_owned(),
        );
    }
    if v.gst.is_some() {
        return Some("the voucher carries tax, which this screen does not show".to_owned());
    }
    if !v.rare.forex.is_empty() {
        return Some("the voucher has amounts in a foreign currency".to_owned());
    }
    None
}

/// The voucher to save: `stored` with what the screen's draft holds taken from `built` (the date,
/// the party, the stock lines and the narration).
#[must_use]
pub(crate) fn merged(stored: &Voucher, built: &Voucher) -> Voucher {
    let mut v = stored.clone();
    v.date = built.date;
    v.party = built.party;
    v.narration.clone_from(&built.narration);
    v.inventory_lines = built.inventory_lines.clone();
    // Only the stock journal screen holds additional costs (round s34); the other screens refuse
    // a voucher with any, so theirs build none and none are stored.
    v.rare.additional_costs = built.rare.additional_costs.clone();
    // The note screen holds what a delivery note's goods move for (round s94), so an alteration
    // keeps it, or changes it when the user picked another.
    if v.rare.delivery_purpose != built.rare.delivery_purpose {
        v.rare.delivery_purpose = built.rare.delivery_purpose;
    }
    // The GSTIN a delivery note belongs to is on the note screen too (round s110); the other
    // screens hold none, and leave the voucher's as stored.
    if built.rare.gst_registration.is_some()
        && v.rare.gst_registration != built.rare.gst_registration
    {
        v.rare
            .gst_registration
            .clone_from(&built.rare.gst_registration);
    }
    v
}

/// `Ok` when `untouched` (the opened draft, built and merged) is the stored voucher exactly;
/// otherwise what would change.
///
/// # Errors
/// What differs.
pub(crate) fn faithful(stored: &Voucher, untouched: &Voucher) -> Result<(), String> {
    if stored == untouched {
        return Ok(());
    }
    let what = if stored.inventory_lines == untouched.inventory_lines {
        "a detail the screen does not show would change"
    } else {
        "its stock lines as stored are not the ones the screen makes from the same entries"
    };
    Err(format!(
        "{what}, so saving it here would change figures nobody touched"
    ))
}

/// The draft of `stored` checked against it: the draft when it builds `stored` back exactly,
/// otherwise `Unsupported` for `what` with the reason.
pub(crate) fn checked<D>(
    what: &str,
    stored: &Voucher,
    draft: Result<D, String>,
    build: impl FnOnce(&D) -> Result<Voucher, String>,
) -> Outcome<D> {
    checked_against(what, stored, stored, draft, build)
}

/// [`checked`] against `expected`, the voucher the untouched draft must build: the stored voucher,
/// or a manufacturing journal's inputs, whose Destination the engine works out (round s34).
pub(crate) fn checked_against<D>(
    what: &str,
    stored: &Voucher,
    expected: &Voucher,
    draft: Result<D, String>,
    build: impl FnOnce(&D) -> Result<Voucher, String>,
) -> Outcome<D> {
    let draft = match draft {
        Ok(d) => d,
        Err(why) => return Outcome::unsupported(what, why),
    };
    let rebuilt = match build(&draft) {
        Ok(v) => v,
        Err(why) => {
            return Outcome::unsupported(
                what,
                format!("the voucher as stored does not read back on the screen: {why}"),
            );
        }
    };
    match faithful(expected, &merged(stored, &rebuilt)) {
        Ok(()) => Outcome::Value(draft),
        Err(why) => Outcome::unsupported(what, why),
    }
}

/// A decimal as typed: no trailing zeros.
#[must_use]
pub(crate) fn decimal_text(d: Decimal) -> String {
    d.normalize().to_string()
}
