//! What a return says of the stock journals it does not check, when the company has several GSTINs
//! (round s110). Why they cannot be checked is in [`ledgerly_gst::own_transfers`].

use std::collections::BTreeSet;

use ledgerly_core::{Outcome, Period, VoucherId};
use ledgerly_gst::own_transfers::unchecked_stock_journals;
use ledgerly_model::Books;

use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::voucher_name;

impl Api {
    /// What a return for `period` has to say of the stock journals in it, naming each one: they
    /// may be supplies between the company's own registrations, and nothing in the books tells.
    /// `None` when there are none, and for a company with at most one GSTIN. The same for the
    /// return of every GSTIN, since either may be the supplier or the recipient.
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
        let found = unchecked_stock_journals(books, period)?;
        if found.is_empty() {
            return Ok(Outcome::Value(None));
        }
        let named: Vec<String> = found.into_iter().map(|id| named(books, id)).collect();
        Ok(Outcome::Value(Some(format!(
            "stock journals are not checked: {}. The company has several GSTINs, and a godown does \
             not say which State it is in. Goods moved from one State to another are a supply \
             between the company's registrations, with tax (CGST Act s.25(4) and Schedule I para \
             2), and are not in this return",
            named.join("; ")
        ))))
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
