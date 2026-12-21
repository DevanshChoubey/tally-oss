//! The facts the user states of a supplier under the MSMED Act, 2006, and the day a supplier's
//! bill was accepted (round s110). What each fact is for is in [`ledgerly_model::msme`]; what is
//! worked out from them is in the MSME reports.
//!
//! The facts of a supplier are one audited setting, `msme.supplier.<ledger id>`, holding the
//! ledger's whole [`MsmeHistory`]; an empty value clears it.

use std::collections::BTreeMap;

use ledgerly_core::{Date, GroupId, LedgerId, Outcome, VoucherId};
use ledgerly_model::{Books, MsmeHistory, ReservedGroup};

use crate::command::{Command, CommandResult};
use crate::error::ApiError;
use crate::facade::Api;

/// Prefix of a supplier's facts setting (`msme.supplier.<ledger id>`).
pub const MSME_SUPPLIER_PREFIX: &str = "msme.supplier.";

/// What a refusal of the supplier facts names.
const FACTS: &str = "the supplier's MSME details";

impl Api {
    /// The recorded facts of every supplier that has any, by ledger.
    ///
    /// # Errors
    /// [`ApiError::BadSetting`] for a stored value this build cannot read; [`ApiError::Store`]
    /// when the journal cannot be read.
    pub fn msme_suppliers(&self) -> Result<BTreeMap<LedgerId, MsmeHistory>, ApiError> {
        let mut out = BTreeMap::new();
        for (ledger, key, value) in self.ledger_settings(MSME_SUPPLIER_PREFIX)? {
            if value.is_empty() {
                continue;
            }
            let history: MsmeHistory =
                serde_json::from_str(&value).map_err(|_| ApiError::BadSetting {
                    key: key.clone(),
                    value: value.clone(),
                })?;
            if !history.is_empty() {
                out.insert(ledger, history);
            }
        }
        Ok(out)
    }

    /// Records the facts of `supplier`, replacing those it had; an empty history clears them.
    /// `Unsupported` when the ledger is missing or is not a party (under Sundry Creditors or
    /// Sundry Debtors).
    ///
    /// # Errors
    /// [`ApiError::Store`] when the change cannot be committed; [`ApiError::Stale`] when the
    /// books are not loaded.
    pub fn set_msme_supplier(
        &mut self,
        supplier: LedgerId,
        history: &MsmeHistory,
    ) -> Result<Outcome<()>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(ledger) = books.masters.ledgers.get(&supplier) else {
            return Ok(Outcome::unsupported(
                FACTS,
                format!("there is no ledger with id {}", supplier.0),
            ));
        };
        if !is_party(books, ledger.group) {
            return Ok(Outcome::unsupported(
                FACTS,
                format!(
                    "{} is not a party: it is under neither Sundry Creditors nor Sundry Debtors",
                    ledger.name
                ),
            ));
        }
        let key = format!("{MSME_SUPPLIER_PREFIX}{}", supplier.0);
        let value = if history.is_empty() {
            String::new()
        } else {
            serde_json::to_string(history).map_err(|e| ApiError::BadSetting {
                key: key.clone(),
                value: e.to_string(),
            })?
        };
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// Records the day the goods or services of the stored bill `voucher` were accepted, or with
    /// `None` that they were accepted on the invoice date. The bill is altered as any voucher is,
    /// so a locked period refuses it.
    ///
    /// # Errors
    /// As [`Api::execute`].
    pub fn set_bill_acceptance(
        &mut self,
        voucher: VoucherId,
        accepted: Option<Date>,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(stored) = books.vouchers.get(&voucher) else {
            return Ok(Outcome::unsupported(
                "the day a bill was accepted",
                format!("there is no voucher with id {}", voucher.0),
            ));
        };
        let mut altered = stored.clone();
        altered.rare.acceptance_date = accepted;
        self.execute(Command::AlterVoucher(altered))
    }
}

/// Whether `group` is under Sundry Creditors or Sundry Debtors.
fn is_party(books: &Books, group: Option<GroupId>) -> bool {
    let mut next = group;
    // The hop bound stops a cyclic chart.
    for _ in 0..=books.masters.groups.len() {
        let Some(g) = next.and_then(|id| books.masters.groups.get(&id)) else {
            return false;
        };
        if matches!(
            g.reserved,
            Some(ReservedGroup::SundryCreditors | ReservedGroup::SundryDebtors)
        ) {
            return true;
        }
        next = g.parent;
    }
    false
}
