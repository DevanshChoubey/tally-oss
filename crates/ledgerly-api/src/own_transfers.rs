//! What a save and a return say of a stock journal that may move goods between two of the company's
//! GSTINs (rounds s110 and s111). The rules are in [`ledgerly_gst::own_transfers`].

use std::collections::BTreeSet;

use ledgerly_core::{Outcome, Period, VoucherId};
use ledgerly_engine::EngineError;
use ledgerly_gst::own_transfers::{JournalCheck, check_stock_journal, stock_journals_to_name};
use ledgerly_model::{Books, Voucher};

use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::voucher_name;

/// Refuses a stock journal that moves goods between two distinct persons of the company: it is a
/// supply that needs a tax invoice.
pub(crate) fn refuse_supply(v: &Voucher, books: &Books) -> Result<(), EngineError> {
    let refused = |reason: String| EngineError::Invalid {
        field: "godowns".to_owned(),
        reason,
    };
    match check_stock_journal(v, books).map_err(|e| refused(e.to_string()))? {
        JournalCheck::NoSupply | JournalCheck::NotChecked(_) => Ok(()),
        JournalCheck::Supply { reason, .. } => Err(refused(reason)),
    }
}

impl Api {
    /// What a return for `period` has to say of the stock journals in it, naming each one: those
    /// that are a supply between the company's own registrations, which are not in the return, and
    /// those whose godowns do not tell. `None` when every one stays within one registration. The
    /// same for the return of every GSTIN, since either may be the supplier or the recipient.
    ///
    /// # Errors
    /// [`ApiError::Gst`] when a voucher type is missing; [`ApiError::Stale`] after a saved change
    /// whose reload failed.
    pub fn unchecked_stock_journals(
        &self,
        period: Period,
    ) -> Result<Outcome<Option<String>>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::GstReports,
            crate::security::Action::Display,
        )?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut supplies = Vec::new();
        let mut unchecked = Vec::new();
        for (id, check) in stock_journals_to_name(books, period)? {
            let name = named(books, id);
            match check {
                JournalCheck::NoSupply => {}
                JournalCheck::NotChecked(why) => unchecked.push(format!("{name}: {why}")),
                JournalCheck::Supply { reason, .. } => supplies.push(format!("{name}: {reason}")),
            }
        }
        let mut said = Vec::new();
        if !supplies.is_empty() {
            said.push(format!(
                "stock journals that are supplies are not in this return: {}",
                supplies.join("; ")
            ));
        }
        if !unchecked.is_empty() {
            said.push(format!(
                "stock journals are not checked: {}. Goods moved from one GSTIN of the company to \
                 another, or to its place in another State, are a supply with tax (CGST Act \
                 s.25(4) and (5), Schedule I para 2), and are not in this return",
                unchecked.join("; ")
            ));
        }
        Ok(Outcome::Value((!said.is_empty()).then(|| said.join(". "))))
    }
}

/// A stock journal by its type, number and date, with the godowns it touches.
fn named(books: &Books, id: VoucherId) -> String {
    let name = voucher_name(books, id);
    let lines = books.vouchers.get(&id).map(|v| &v.inventory_lines);
    let godowns: BTreeSet<&str> = lines
        .into_iter()
        .flatten()
        .flat_map(|line| &line.godowns)
        .filter_map(|a| books.masters.godowns.get(&a.godown))
        .map(|g| g.name.as_str())
        .collect();
    if godowns.is_empty() {
        return name;
    }
    let godowns: Vec<&str> = godowns.into_iter().collect();
    format!("{name} ({})", godowns.join(", "))
}
