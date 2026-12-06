//! The company's UPI address, printed as a payment QR code on its sales invoices (round s23).
//!
//! Kept as a `SettingChanged` event under `upi.address` (empty for none); the last one is in
//! force. The address is checked by building a payment link with it (`ledgerly-bank`
//! `upi_payload`), so an address that link refuses is never stored. The payee name on the code
//! is the company's mailing name, or its name.

use ledgerly_bank::upi::upi_payload;
use ledgerly_core::{Outcome, Paise};
use ledgerly_store::Event;

use crate::error::ApiError;
use crate::facade::Api;

/// The setting key of the UPI address.
const UPI_KEY: &str = "upi.address";

impl Api {
    /// The company's UPI address, or `None` when none was set.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read.
    pub fn upi_address(&self) -> Result<Option<String>, ApiError> {
        let records = self.journal()?;
        let last = records.iter().rev().find_map(|r| match &r.event {
            Event::SettingChanged { key, after, .. } if key == UPI_KEY => Some(after.clone()),
            Event::SettingChanged { .. }
            | Event::MasterCreated(_)
            | Event::MasterAltered { .. }
            | Event::MasterDeleted(_)
            | Event::VoucherPosted(_)
            | Event::VoucherAltered { .. }
            | Event::VoucherCancelled { .. }
            | Event::VoucherDeleted { .. }
            | Event::PeriodLocked { .. }
            | Event::StatementImported(_)
            | Event::MatchConfirmed(_)
            | Event::MatchRemoved(_)
            | Event::AiProposalRecorded(_)
            | Event::BankStatementStored { .. }
            | Event::Gstr2bImported { .. }
            | Event::ImsActionRecorded { .. }
            | Event::Gstr3bFiled { .. }
            | Event::DuplicateDismissed { .. }
            | Event::AiActivityRecorded(_)
            | Event::EDocRecorded(_) => None,
        });
        Ok(last.filter(|a| !a.is_empty()))
    }

    /// Sets (or, with `None`, clears) the company's UPI address as an audited setting change.
    ///
    /// `Unsupported` when the address is not one a UPI payment link takes (`name@handle`).
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read or the change cannot be committed.
    pub fn set_upi_address(&mut self, address: Option<&str>) -> Result<Outcome<()>, ApiError> {
        let after = address.map_or_else(String::new, |a| a.trim().to_owned());
        if !after.is_empty() {
            let shape_ok = after
                .split_once('@')
                .is_some_and(|(n, h)| !n.is_empty() && !h.is_empty() && !h.contains('@'));
            if !shape_ok {
                return Ok(Outcome::unsupported(
                    "UPI address",
                    format!("{after:?} is not a UPI address (name@handle)"),
                ));
            }
            if let Err(e) = upi_payload(&after, "Payee", Paise::new(100), "") {
                return Ok(Outcome::unsupported("UPI address", e.to_string()));
            }
        }
        let before = self.upi_address()?.unwrap_or_default();
        if before == after {
            return Ok(Outcome::Value(()));
        }
        let event = Event::SettingChanged {
            key: UPI_KEY.to_owned(),
            before,
            after,
        };
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(Outcome::Value(()))
    }
}
