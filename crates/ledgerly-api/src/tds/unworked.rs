//! TDS and TCS on vouchers saved without a working: those imported from a file (round s111).
//!
//! An import saves a voucher as the file has it, and works no tax out, so a bill it brought with a
//! TDS line has no working and the quarter's statement cannot use it. Here the tax is worked out
//! on such a voucher as on a typed one, in date order, and compared with what the voucher holds.
//! Where every ledger's amount comes out the same, the working is stored with the voucher and no
//! line, amount or reference of it changes. Where it does not, nothing is written: the voucher is
//! named with both amounts, for the person to look at. The import itself still changes nothing and
//! asks nothing; this runs when the person asks for it.

use std::collections::BTreeMap;

use ledgerly_core::{Date, DrCr, LedgerId, Outcome, Paise, VoucherId};
use ledgerly_model::{TaxLedgerKind, Voucher};

use super::payment::CHALLAN_KEY;
use super::voucher::{TCS_WORKING_KEY, TDS_WORKING_KEY, counts};
use crate::command::Command;
use crate::error::ApiError;
use crate::facade::Api;
use crate::payroll::form138::SALARY_CHALLAN_KEY;
use crate::payroll::vouchers::PAYROLL_KEY;

/// What [`Api::record_unworked_tax`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnworkedTax {
    /// The vouchers whose tax is as the engine works it out; the working is stored now.
    pub recorded: Vec<VoucherId>,
    /// The vouchers left as they are, with why.
    pub differing: Vec<UnworkedVoucher>,
}

/// A voucher whose tax is not as the engine works it out, or cannot be worked out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnworkedVoucher {
    /// The voucher.
    pub voucher: VoucherId,
    /// Its number, else its id.
    pub number: String,
    /// Its date.
    pub date: Date,
    /// What differs, in words.
    pub reason: String,
}

/// What the check of one voucher came to.
enum Checked {
    /// The tax is as worked out: the voucher with its working.
    Same(Box<Voucher>),
    /// Neither tax concerns it.
    None,
    /// It differs, or cannot be worked out.
    Differs(String),
}

impl Api {
    /// Works out the TDS and TCS of every voucher dated in `from..=to` that has a tax line or a
    /// ledger the tax applies to and no working, and stores the working on those where the tax is
    /// what the voucher holds. No line of any voucher changes.
    ///
    /// # Errors
    /// [`ApiError::Store`] when a working cannot be saved; [`ApiError::BadSetting`] or
    /// [`ApiError::Tds`] as [`Api::apply_tax_at_source`].
    pub fn record_unworked_tax(
        &mut self,
        from: Date,
        to: Date,
    ) -> Result<Outcome<UnworkedTax>, ApiError> {
        let mut vouchers: Vec<(Date, VoucherId)> = match self.cached_books()? {
            Outcome::Value(books) => books
                .vouchers
                .values()
                .filter(|v| counts(v) && v.date >= from && v.date <= to && unworked(v))
                .map(|v| (v.date, v.id))
                .collect(),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        vouchers.sort_unstable();
        let mut out = UnworkedTax::default();
        for (date, id) in vouchers {
            let stored = match self.cached_books()? {
                Outcome::Value(books) => books.vouchers.get(&id).cloned(),
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
            let Some(stored) = stored else {
                continue;
            };
            let number = stored
                .number
                .as_deref()
                .map_or_else(|| id.0.to_string(), str::to_owned);
            let reason = match self.check_unworked(stored)? {
                Checked::None => continue,
                Checked::Differs(reason) => reason,
                Checked::Same(worked) => match self.execute(Command::AlterVoucher(*worked)) {
                    Ok(Outcome::Value(_)) => {
                        out.recorded.push(id);
                        continue;
                    }
                    Ok(Outcome::Unsupported(u)) => u.reason,
                    // The period is locked, for one: the voucher stays as it is.
                    Err(ApiError::Engine(e)) => e.to_string(),
                    Err(other) => return Err(other),
                },
            };
            out.differing.push(UnworkedVoucher {
                voucher: id,
                number,
                date,
                reason,
            });
        }
        Ok(Outcome::Value(out))
    }

    fn check_unworked(&self, stored: Voucher) -> Result<Checked, ApiError> {
        let worked = match self.apply_tax_at_source(stored.clone())? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => {
                return Ok(Checked::Differs(format!("{}: {}", u.what, u.reason)));
            }
        };
        let kept = [TDS_WORKING_KEY, TCS_WORKING_KEY].map(|key| worked.rare.extra.get(key));
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(_) => return Ok(Checked::None),
        };
        let kind_of = |l: LedgerId| {
            let ledger = books.masters.ledgers.get(&l)?;
            ledger.tax.map(|t| t.kind)
        };
        if kept == [None, None] {
            let tax_line = stored.ledger_lines.iter().any(|l| {
                l.amount.side == DrCr::Cr
                    && matches!(
                        kind_of(l.ledger),
                        Some(TaxLedgerKind::Tds | TaxLedgerKind::Tcs)
                    )
            });
            return Ok(if tax_line {
                Checked::Differs(
                    "it has a TDS or TCS line, and no ledger with a nature of payment or of goods \
                     and a deductee or buyer beside it; give the ledgers their TDS or TCS details"
                        .to_owned(),
                )
            } else {
                Checked::None
            });
        }
        let (before, after) = (totals(&stored)?, totals(&worked)?);
        if before == after {
            let mut same = stored;
            for (key, text) in [TDS_WORKING_KEY, TCS_WORKING_KEY].iter().zip(kept) {
                if let Some(text) = text {
                    same.rare.extra.insert((*key).to_owned(), text.clone());
                }
            }
            return Ok(Checked::Same(Box::new(same)));
        }
        let tax = |of: &BTreeMap<LedgerId, Paise>| -> Result<Paise, ApiError> {
            of.iter()
                .filter(|(l, _)| {
                    matches!(kind_of(**l), Some(TaxLedgerKind::Tds | TaxLedgerKind::Tcs))
                })
                .try_fold(Paise::ZERO, |t, (_, a)| t.checked_sub(*a))
                .map_err(|e| ledgerly_tds::TdsError::from(e).into())
        };
        let (held, due) = (tax(&before)?, tax(&after)?);
        Ok(Checked::Differs(if held == due {
            "the tax is the same, and is on another ledger or came off another line".to_owned()
        } else {
            format!(
                "it holds {} of tax, and {} is worked out",
                held.to_rupees(),
                due.to_rupees()
            )
        }))
    }
}

/// Whether `v` has no working of either tax and is neither a payment of the tax nor a payroll
/// voucher, whose tax on salaries is payroll's own working.
fn unworked(v: &Voucher) -> bool {
    ![
        TDS_WORKING_KEY,
        TCS_WORKING_KEY,
        CHALLAN_KEY,
        PAYROLL_KEY,
        SALARY_CHALLAN_KEY,
    ]
    .iter()
    .any(|key| v.rare.extra.contains_key(*key))
}

/// Each ledger's total on the voucher, a debit positive.
fn totals(v: &Voucher) -> Result<BTreeMap<LedgerId, Paise>, ApiError> {
    let mut out: BTreeMap<LedgerId, Paise> = BTreeMap::new();
    for l in &v.ledger_lines {
        let signed = l.amount.to_signed().map_err(ledgerly_tds::TdsError::from)?;
        let held = out.entry(l.ledger).or_insert(Paise::ZERO);
        *held = held
            .checked_add(signed)
            .map_err(ledgerly_tds::TdsError::from)?;
    }

    out.retain(|_, amount| !amount.is_zero());
    Ok(out)
}
