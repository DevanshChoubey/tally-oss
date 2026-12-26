//! The facts the user states of a supplier under the MSMED Act, 2006, and the day a supplier's
//! bill was accepted (round s110). What each fact is for is in [`ledgerly_model::msme`]; what is
//! worked out from them is in [`ledgerly_reports::msme`].
//!
//! The facts of a supplier are one audited setting, `msme.supplier.<ledger id>`, holding the
//! ledger's whole [`MsmeHistory`]; an empty value clears it. The bank rates for the interest on a
//! late payment are one more, [`MSME_BANK_RATE_KEY`] (round s111).

use std::collections::BTreeMap;

use ledgerly_core::{Date, LedgerId, Outcome, VoucherId};
use ledgerly_engine::credit_limit::takes_credit_terms;
use ledgerly_gst::registration::registration_books;
use ledgerly_gst::unpaid_bills::claimable_credit;
use ledgerly_model::{BankRates, Books, MsmeHistory, Voucher, registration_for};
use ledgerly_reports::msme::paid_later::msme_paid_later;
use ledgerly_reports::msme::year_end::{YearEndInput, msme_year_end};
use ledgerly_reports::{Report, ReportError, ReportParams};

use crate::command::{Command, CommandResult};
use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::bundled_pack;

/// Prefix of a supplier's facts setting (`msme.supplier.<ledger id>`).
pub const MSME_SUPPLIER_PREFIX: &str = "msme.supplier.";

/// The setting of the bank rates the interest on a late payment is worked out from (round s111).
pub const MSME_BANK_RATE_KEY: &str = "msme.bank_rate";

/// What a refusal of the supplier facts names.
const FACTS: &str = "the supplier's MSME details";

/// The key and value that keep `history` for `supplier`, a party of `books`; `Unsupported` when it
/// is not one.
pub(crate) fn msme_setting(
    books: &Books,
    supplier: LedgerId,
    history: &MsmeHistory,
) -> Result<Outcome<(String, String)>, ApiError> {
    let Some(ledger) = books.masters.ledgers.get(&supplier) else {
        return Ok(Outcome::unsupported(
            FACTS,
            format!("there is no ledger with id {}", supplier.0),
        ));
    };
    if !takes_credit_terms(books, ledger) {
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
    Ok(Outcome::Value((key, value)))
}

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
        let (key, value) = match msme_setting(books, supplier, history)? {
            Outcome::Value(setting) => setting,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// The bank rates recorded for the interest of MSMED Act s.16, in date order; none when none
    /// were entered.
    ///
    /// # Errors
    /// As [`Api::msme_suppliers`].
    pub fn msme_bank_rates(&self) -> Result<BankRates, ApiError> {
        let Some(value) = self.setting(MSME_BANK_RATE_KEY)?.filter(|v| !v.is_empty()) else {
            return Ok(BankRates::default());
        };
        // Held to what is asked when rates are recorded: interest is worked out from them.
        serde_json::from_str::<BankRates>(&value)
            .ok()
            .and_then(|stored| BankRates::new(stored.rates().to_vec()).ok())
            .ok_or_else(|| ApiError::BadSetting {
                key: MSME_BANK_RATE_KEY.to_owned(),
                value,
            })
    }

    /// Records the bank rates, replacing those there were; none clears them.
    ///
    /// # Errors
    /// As [`Api::set_msme_supplier`].
    pub fn set_msme_bank_rates(&mut self, rates: &BankRates) -> Result<(), ApiError> {
        let value = if rates.rates().is_empty() {
            String::new()
        } else {
            serde_json::to_string(rates).map_err(|e| ApiError::BadSetting {
                key: MSME_BANK_RATE_KEY.to_owned(),
                value: e.to_string(),
            })?
        };
        self.change_setting(MSME_BANK_RATE_KEY, &value)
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

/// The MSME Year-end Disallowance of `p`'s year, judged on today's date, with the input credit of
/// a purchase read from the GST engine.
pub(crate) fn year_end(
    api: &Api,
    books: &Books,
    p: &ReportParams,
) -> Result<Outcome<Report>, ApiError> {
    with_credit(api, books, p, msme_year_end)
}

/// The MSME Deductions on Payment of `p`'s year, read as [`year_end`] is.
pub(crate) fn paid_later(
    api: &Api,
    books: &Books,
    p: &ReportParams,
) -> Result<Outcome<Report>, ApiError> {
    with_credit(api, books, p, msme_paid_later)
}

/// Runs `report` with the suppliers' facts and the input credit of a purchase.
fn with_credit(
    api: &Api,
    books: &Books,
    p: &ReportParams,
    report: fn(&Books, &ReportParams, &YearEndInput<'_>) -> Result<Outcome<Report>, ReportError>,
) -> Result<Outcome<Report>, ApiError> {
    let facts = api.msme_suppliers()?;
    let pack = bundled_pack()?;
    // What is recorded of the returns decides whether a credit was taken in time (CGST Act
    // s.16(4)); past its limit it is no credit, and the bill's GST is then a cost. Both the
    // returns and the vouchers are those of one registration (CGST Act s.25(4)).
    let mut each = Vec::new();
    for r in &books.company.registrations {
        let view = registration_books(books, &r.gstin)?;
        each.push((&r.gstin, api.return_facts(&r.gstin)?, view));
    }
    let refused = |reason: String| Outcome::unsupported("the input credit of the purchase", reason);
    let credit = |v: &Voucher| {
        let own = match registration_for(&books.company, v) {
            Ok(own) => &own.gstin,
            Err(e) => return refused(e.to_string()),
        };
        let Some((_, facts, view)) = each.iter().find(|(gstin, ..)| *gstin == own) else {
            return refused(format!("{own} is not one of the company's registrations"));
        };
        match view {
            Outcome::Unsupported(u) => Outcome::Unsupported(u.clone()),
            Outcome::Value(view) => match claimable_credit(view, &pack, v, facts) {
                Ok(credit) => credit,
                // The bill is refused with the engine's own words rather than the whole report
                // failing.
                Err(e) => refused(e.to_string()),
            },
        }
    };
    let input = YearEndInput {
        facts: &facts,
        today: api.clock_date(),
        credit: &credit,
    };
    Ok(report(books, p, &input)?)
}
