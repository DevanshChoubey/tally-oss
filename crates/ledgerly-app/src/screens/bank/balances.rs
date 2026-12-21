//! The two balances over the statement's lines (round s110).
//!
//! The product shows "Balance as per Bank Statement" as the imported statement gives it, beside the
//! books' balance (<https://help.tallysolutions.com/bank-recon-reports/>, read 2026-12-21). Here both
//! are on the day the statement closes, so that a line the books lack shows as a difference.

use ledgerly_api::{Api, BankStatement};
use ledgerly_core::{Date, LedgerId, Paise};

/// The two balances over the statement's lines, on the day the statement closes: what it closes with
/// itself, and what the books have on that day. The reconciliation statement's own date is another
/// one (the last voucher's), so its figures are not these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosingBalances {
    /// The day the statement closes: the end date it states, else its last line's. `None` for a
    /// statement with neither.
    pub on: Option<Date>,
    /// The statement's closing balance.
    pub statement: Paise,
    /// The books' balance on that day, when the engine gives one.
    pub books: Option<Paise>,
}

/// The balances of `statement`, a statement of `ledger`, both from the engine.
pub(super) fn closing_balances(
    api: &Api,
    ledger: LedgerId,
    statement: &BankStatement,
) -> Result<ClosingBalances, String> {
    let on = statement
        .end_date()
        .or_else(|| statement.period().map(|(_, last)| last));
    let books = match on {
        Some(on) => api
            .brs(ledger, on)
            .map_err(|e| e.to_string())?
            .value()
            .map(|brs| brs.books_balance),
        None => None,
    };
    Ok(ClosingBalances {
        on,
        statement: statement.closing(),
        books,
    })
}

/// The day the books' reports close on, when the books can be read.
pub(super) fn last_day(api: &Api) -> Option<Date> {
    let books = api.books().ok()?.value()?;
    Some(ledgerly_api::default_report_period(&books).ok()?.to())
}
