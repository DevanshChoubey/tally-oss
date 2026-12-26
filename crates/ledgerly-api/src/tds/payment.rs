//! The statutory payment of deducted or collected tax, with its challan.
//!
//! The product records the deposit as a payment voucher of "Type of Transaction" Stat Payment,
//! with the tax type and the period, and fills the challan details (BSR code, challan number and
//! date) on it (help.tallysolutions.com/tally/tds-payment-and-late-fee-for-tds/ and
//! /tds-outstanding-challan/, read 2026-11-29). Ledgerly builds the payment from the tax pending
//! on the duty ledgers for the period: one debit per duty ledger and one credit to the bank. The
//! deductions it covers are stored with the challan under [`CHALLAN_KEY`], so a deduction is
//! paid exactly when a payment covers it.

use std::collections::BTreeMap;

use ledgerly_core::{Date, DrCr, FinancialYear, LedgerId, Outcome, Paise, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, LedgerLine, Voucher, VoucherMode, VoucherStatus};
use ledgerly_tds::{
    DeductorOffice, TdsNature, TdsWorking, deposit_due_date, government_deposit_due_date,
};
use serde::{Deserialize, Serialize};

use super::TaxKind;
use super::deposit::{DepositDetails, extra_debits, sums};
use super::masters::{TcsLedgerRole, TdsLedgerRole};
use super::voucher::{counts, readable_workings, stored_tcs_working};
use crate::command::Command;
use crate::error::ApiError;
use crate::facade::Api;
use crate::paid_from::PaidFrom;

/// `Voucher::extra` key of a statutory payment's challan (JSON of [`Challan`]).
pub const CHALLAN_KEY: &str = "tds.challan";

/// A deduction (or collection) a payment covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoveredDeduction {
    /// The voucher that deducted the tax.
    pub voucher: VoucherId,
    /// The duty ledger credited.
    pub duty_ledger: LedgerId,
    /// The tax paid.
    pub amount: Paise,
    /// The nature of payment, on a voucher that deducted for several (round s110). Absent on any
    /// other, and then left out of the stored text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nature: Option<TdsNature>,
}

impl CoveredDeduction {
    /// Whether this pays the deduction for `nature` on its voucher.
    #[must_use]
    pub fn pays(&self, nature: Option<TdsNature>) -> bool {
        self.nature.is_none() || nature.is_none() || self.nature == nature
    }
}

/// The challan of a statutory payment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Challan {
    /// TDS or TCS.
    pub tax: TaxKind,
    /// First day of the period paid for.
    pub period_from: Date,
    /// Last day of the period paid for.
    pub period_to: Date,
    /// The bank branch's BSR code, once known.
    pub bsr_code: Option<String>,
    /// The challan serial number, once known.
    pub challan_number: Option<String>,
    /// The challan (tender) date, once known.
    pub challan_date: Option<Date>,
    /// The cheque or demand draft number, when the tax was paid by one.
    #[serde(default)]
    pub cheque_number: Option<String>,
    /// The cheque or demand draft date.
    #[serde(default)]
    pub cheque_date: Option<Date>,
    /// The deductions this payment covers.
    pub covers: Vec<CoveredDeduction>,
    /// What it deposits beside the tax (round s110); `None` on a payment with none, and then
    /// left out of the stored text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deposit: Option<DepositDetails>,
}

impl Challan {
    /// Whether the BSR code, number and date are all filled.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.bsr_code.is_some() && self.challan_number.is_some() && self.challan_date.is_some()
    }
}

/// A cheque or demand draft the tax was paid by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChequeDetails {
    /// Its number, in full (leading zeros kept).
    pub number: String,
    /// Its date.
    pub date: Date,
}

/// What challan reconciliation enters on a stat payment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChallanDetails {
    /// The bank branch's BSR code.
    pub bsr_code: String,
    /// The challan serial number.
    pub challan_number: String,
    /// The challan (tender) date.
    pub challan_date: Date,
    /// The cheque or demand draft, when the tax was paid by one.
    pub cheque: Option<ChequeDetails>,
}

/// A posted stat payment, as challan reconciliation lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StatPayment {
    /// The payment voucher.
    pub payment: VoucherId,
    /// Its number, if any.
    pub number: Option<String>,
    /// The payment date.
    pub date: Date,
    /// The tax it pays: the sum of the deductions it covers.
    pub amount: Paise,
    /// Its challan.
    pub challan: Challan,
}

/// Tax deducted (or collected) and not yet covered by a statutory payment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PendingDeduction {
    /// The voucher that deducted it.
    pub voucher: VoucherId,
    /// The voucher's number, if any.
    pub number: Option<String>,
    /// The voucher date (the date of deduction).
    pub date: Date,
    /// The deductee or buyer.
    pub party: Option<LedgerId>,
    /// The deductee's or buyer's name.
    pub party_name: String,
    /// The duty ledger credited.
    pub duty_ledger: LedgerId,
    /// The nature of payment, on a voucher that deducted for several; `None` on any other.
    pub nature: Option<TdsNature>,
    /// The provision, from the stored working (`None` for a TDS line entered by hand).
    pub section: Option<String>,
    /// Tax deducted on the voucher.
    pub deducted: Paise,
    /// Tax still to be paid.
    pub pending: Paise,
    /// The deposit due date.
    pub due: Outcome<Date>,
}

/// The last day of the financial year the earliest of `dates` is in, when a later one is past it:
/// both years' statements would claim the one deposit, and from 1-4-2026 they are statements
/// under different Acts. `None` when all are in one year.
pub(crate) fn first_year_end(
    dates: impl Iterator<Item = Date> + Clone,
) -> Result<Option<Date>, ApiError> {
    let (Some(first), Some(last)) = (dates.clone().min(), dates.max()) else {
        return Ok(None);
    };
    let end = FinancialYear::containing(first)
        .and_then(FinancialYear::end)
        .map_err(ledgerly_tds::TdsError::from)?;
    Ok((last > end).then_some(end))
}

/// The refusal of a payment for deductions on both sides of `end`.
pub(crate) fn two_years(tax: &str, end: Date) -> Outcome<Voucher> {
    Outcome::unsupported(
        "Tax payment for two financial years",
        format!(
            "{tax} is pending from before and after {end}, and one challan is for one year; pay \
             the deductions up to {end} first, then the later ones"
        ),
    )
}

/// Reads a payment's challan; `Err` holds the text that could not be read.
pub fn stored_challan(voucher: &Voucher) -> Option<Result<Challan, String>> {
    voucher
        .rare
        .extra
        .get(CHALLAN_KEY)
        .map(|s| serde_json::from_str(s).map_err(|_| s.clone()))
}

pub use super::patterns::{
    bsr_problem, challan_number_problem, digits_problem as challan_field_problem,
};

/// Roles reduced to what payments need: which ledgers are duty ledgers and parties.
pub(crate) struct DutyMap {
    pub(crate) duty: Vec<LedgerId>,
    pub(crate) party: Vec<LedgerId>,
}

pub(crate) fn duty_map(api: &Api, tax: TaxKind) -> Result<DutyMap, ApiError> {
    let mut duty = Vec::new();
    let mut party = Vec::new();
    match tax {
        TaxKind::Tds => {
            for (id, role) in api.tds_ledger_roles()? {
                match role {
                    TdsLedgerRole::Duty { .. } => duty.push(id),
                    TdsLedgerRole::Deductee { .. } => party.push(id),
                    TdsLedgerRole::Expense { .. } => {}
                }
            }
        }
        TaxKind::Tcs => {
            for (id, role) in api.tcs_ledger_roles()? {
                match role {
                    TcsLedgerRole::Duty { .. } => duty.push(id),
                    TcsLedgerRole::Buyer { .. } => party.push(id),
                    TcsLedgerRole::Goods { .. } => {}
                }
            }
        }
    }
    Ok(DutyMap { duty, party })
}

/// The last day to deposit tax deducted or collected on `date`: an office of the Government by
/// how it deposits (Income-tax Rules 1962 r.30(1) and r.37CA(1); Rules 2026 r.218(1)), refused
/// while that is not answered; any other office by [`deposit_due_date`].
pub(crate) fn due_date(
    date: Date,
    tcs: bool,
    office: DeductorOffice,
    government_challan: Option<bool>,
) -> Result<Outcome<Date>, ledgerly_tds::TdsError> {
    match (office, government_challan) {
        (DeductorOffice::Government, Some(challan)) => {
            government_deposit_due_date(date, tcs, challan)
        }
        (DeductorOffice::Government, None) => Ok(Outcome::unsupported(
            "Deposit due date for a Government office",
            "answer in the details whether the office deposits with an income-tax challan or \
             without one (by book entry)",
        )),
        (DeductorOffice::Other, _) => deposit_due_date(date, tcs, office),
    }
}

/// One deduction on a duty line: its nature, provision and tax.
type LinePart = (Option<TdsNature>, Option<String>, Paise);

/// What stat payments have paid of a voucher's tax on a duty ledger, with the nature paid.
type PaidParts = BTreeMap<(VoucherId, LedgerId), Vec<(Option<TdsNature>, Paise)>>;

/// The deductions a duty line holds: its nature, provision and tax. A voucher of several natures
/// (round s110) has one for each nature credited to the line's ledger; when these do not add up to
/// the line, it was changed by hand and is one deduction with no provision. Any other voucher's
/// line is one deduction, of its one working's (or its TCS working's) provision.
fn line_parts(
    line: &LedgerLine,
    workings: &[TdsWorking],
    tcs_section: Option<&String>,
) -> Result<Vec<LinePart>, ApiError> {
    let whole = |section: Option<String>| vec![(None, section, line.amount.amount)];
    match workings {
        [] => Ok(whole(tcs_section.cloned())),
        [one] => Ok(whole(Some(one.section.clone()))),
        several => {
            let mut parts = Vec::new();
            let mut total = Paise::ZERO;
            for w in several
                .iter()
                .filter(|w| w.duty_ledger == Some(line.ledger) && !w.total_tax.is_zero())
            {
                total = total
                    .checked_add(w.total_tax)
                    .map_err(ledgerly_tds::TdsError::from)?;
                parts.push((Some(w.nature), Some(w.section.clone()), w.total_tax));
            }
            Ok(if total == line.amount.amount {
                parts
            } else {
                whole(None)
            })
        }
    }
}

/// Every deduction with what is still pending on it, in date order.
pub(crate) fn deductions(
    books: &Books,
    map: &DutyMap,
    tax: TaxKind,
    office: DeductorOffice,
    government_challan: Option<bool>,
    paid_until: Option<Date>,
) -> Result<Vec<PendingDeduction>, ApiError> {
    let mut paid = PaidParts::new();
    let in_time = |v: &&Voucher| paid_until.is_none_or(|day| v.date <= day);
    for v in books
        .vouchers
        .values()
        .filter(|v| counts(v))
        .filter(in_time)
    {
        if let Some(Ok(c)) = stored_challan(v)
            && c.tax == tax
        {
            for cov in c.covers {
                paid.entry((cov.voucher, cov.duty_ledger))
                    .or_default()
                    .push((cov.nature, cov.amount));
            }
        }
    }
    let mut out = Vec::new();
    let mut vouchers: Vec<&Voucher> = books
        .vouchers
        .values()
        .filter(|v| counts(v) && stored_challan(v).is_none())
        .collect();
    vouchers.sort_by_key(|v| (v.date, v.id));
    for v in vouchers {
        let party = v
            .ledger_lines
            .iter()
            .find(|l| map.party.contains(&l.ledger))
            .map(|l| l.ledger);
        let (workings, tcs_section) = match tax {
            TaxKind::Tds => (readable_workings(v), None),
            TaxKind::Tcs => (
                Vec::new(),
                stored_tcs_working(v)
                    .and_then(Result::ok)
                    .map(|w| w.section),
            ),
        };
        for line in &v.ledger_lines {
            if !map.duty.contains(&line.ledger) || line.amount.side != DrCr::Cr {
                continue;
            }
            let paid_here = paid
                .get(&(v.id, line.ledger))
                .map_or(&[][..], Vec::as_slice);
            let due = due_date(
                v.date,
                matches!(tax, TaxKind::Tcs),
                office,
                government_challan,
            )?;
            for (nature, section, deducted) in line_parts(line, &workings, tcs_section.as_ref())? {
                let done = paid_here
                    .iter()
                    .filter(|(n, _)| nature.is_none() || *n == nature)
                    .try_fold(Paise::ZERO, |t, (_, a)| t.checked_add(*a))
                    .map_err(ledgerly_tds::TdsError::from)?;
                out.push(PendingDeduction {
                    voucher: v.id,
                    number: v.number.as_deref().map(str::to_owned),
                    date: v.date,
                    party,
                    party_name: party
                        .and_then(|p| books.masters.ledgers.get(&p))
                        .map_or_else(String::new, |l| l.name.clone()),
                    duty_ledger: line.ledger,
                    nature,
                    section,
                    deducted,
                    pending: deducted
                        .checked_sub(done)
                        .map_err(ledgerly_tds::TdsError::from)?,
                    due: due.clone(),
                });
            }
        }
    }
    Ok(out)
}

impl Api {
    /// Every deduction (or collection) with tax still to be paid, in date order.
    ///
    /// # Errors
    /// [`ApiError::Store`], [`ApiError::BadSetting`] or [`ApiError::Tds`].
    pub fn pending_deductions(
        &self,
        tax: TaxKind,
    ) -> Result<Outcome<Vec<PendingDeduction>>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::TdsReports,
            crate::security::Action::Display,
        )?;
        self.deductions_to_pay(tax, None)
    }

    /// [`Api::pending_deductions`] as the books stood at the end of `day`: a payment dated after it
    /// had not been made, so its tax was still owed (round s111).
    pub(crate) fn pending_deductions_on(
        &self,
        tax: TaxKind,
        day: Date,
    ) -> Result<Outcome<Vec<PendingDeduction>>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::TdsReports,
            crate::security::Action::Display,
        )?;
        self.deductions_to_pay(tax, Some(day))
    }

    /// [`Api::pending_deductions`] for the payment drafted from them, which a level that may not
    /// see the TDS reports may still enter.
    fn deductions_to_pay(
        &self,
        tax: TaxKind,
        paid_until: Option<Date>,
    ) -> Result<Outcome<Vec<PendingDeduction>>, ApiError> {
        let Some(details) = self.deductor_details(tax)? else {
            return Ok(Outcome::unsupported(
                format!("{} not enabled", tax.label()),
                "Enable it for the company with its TAN first.",
            ));
        };
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let map = duty_map(self, tax)?;
        Ok(Outcome::Value(
            deductions(
                &books,
                &map,
                tax,
                details.office,
                details.government_challan,
                paid_until,
            )?
            .into_iter()
            .filter(|d| !d.pending.is_zero())
            .collect(),
        ))
    }

    /// A statutory payment voucher for the tax pending on deductions dated `from` to `to`: a
    /// debit to each duty ledger and a credit to the ledger `paid_from` names, with its bank
    /// details (see [`PaidFrom`]), dated `date`, with the challan stored. Nothing is posted;
    /// post it with [`Command::PostVoucher`].
    ///
    /// `Unsupported` as [`Api::pending_deductions`], and when nothing is pending in the period,
    /// the company has no payment type, or `paid_from` is refused (see [`PaidFrom`]).
    ///
    /// # Errors
    /// As [`Api::pending_deductions`].
    pub fn stat_payment_draft(
        &self,
        tax: TaxKind,
        from: Date,
        to: Date,
        paid_from: &PaidFrom,
        date: Date,
        id: VoucherId,
    ) -> Result<Outcome<Voucher>, ApiError> {
        self.stat_payment_draft_with(tax, (from, to), paid_from, date, id, None)
    }

    /// As [`Api::stat_payment_draft`], with what the challan deposits beside the tax: the paise
    /// that make it a whole rupee, the interest and the fee, each debited to the ledger
    /// `deposit` names. Refused when the tax holds paise and no ledger is named for them.
    ///
    /// # Errors
    /// As [`Api::pending_deductions`].
    #[allow(
        clippy::too_many_lines,
        reason = "the stat payment built in the order of the screen"
    )]
    pub fn stat_payment_draft_with(
        &self,
        tax: TaxKind,
        (from, to): (Date, Date),
        paid_from: &PaidFrom,
        date: Date,
        id: VoucherId,
        deposit: Option<DepositDetails>,
    ) -> Result<Outcome<Voucher>, ApiError> {
        let pending = match self.deductions_to_pay(tax, None)? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let covered: Vec<&PendingDeduction> = pending
            .iter()
            .filter(|p| p.date >= from && p.date <= to)
            .collect();
        if covered.is_empty() {
            return Ok(Outcome::unsupported(
                "Stat payment",
                format!(
                    "no {} is pending for deductions from {from} to {to}",
                    tax.label()
                ),
            ));
        }
        if let Some(end) = first_year_end(covered.iter().map(|p| p.date))? {
            return Ok(two_years(tax.label(), end));
        }
        let mut by_ledger: BTreeMap<LedgerId, Paise> = BTreeMap::new();
        for p in &covered {
            let e = by_ledger.entry(p.duty_ledger).or_insert(Paise::ZERO);
            *e = e
                .checked_add(p.pending)
                .map_err(ledgerly_tds::TdsError::from)?;
        }
        let mut taken: Vec<LedgerId> = by_ledger.keys().copied().collect();
        taken.push(paid_from.ledger);
        let mut lines: Vec<LedgerLine> = by_ledger
            .into_iter()
            .map(|(ledger, amount)| plain_line(ledger, SignedAmount::dr(amount)))
            .collect();
        let challan = Challan {
            tax,
            period_from: from,
            period_to: to,
            bsr_code: None,
            challan_number: None,
            challan_date: None,
            cheque_number: None,
            cheque_date: None,
            covers: covered
                .iter()
                .map(|p| CoveredDeduction {
                    voucher: p.voucher,
                    duty_ledger: p.duty_ledger,
                    amount: p.pending,
                    nature: p.nature,
                })
                .collect(),
            deposit,
        };
        match extra_debits(&books, &taken, &challan)? {
            Ok(extra) => lines.extend(extra),
            Err(reason) => return Ok(Outcome::unsupported("Stat payment", reason)),
        }
        match paid_from.line(&books, SignedAmount::cr(sums(&challan)?.total)) {
            Ok(line) => lines.push(line),
            Err(reason) => return Ok(Outcome::unsupported("Stat payment", reason)),
        }
        let Some(type_id) = books
            .masters
            .voucher_types
            .values()
            .find(|t| t.base == BaseVoucherKind::Payment)
            .map(|t| t.id)
        else {
            return Ok(Outcome::unsupported(
                "Stat payment",
                "the company has no payment voucher type",
            ));
        };
        let mut extra = BTreeMap::new();
        extra.insert(CHALLAN_KEY.to_owned(), challan_json(&challan)?);
        Ok(Outcome::Value(Voucher {
            id,
            type_id,
            number: None,
            rare: ledgerly_model::RareFields {
                extra: extra.into(),
                ..ledgerly_model::RareFields::EMPTY
            }
            .into(),
            date,
            status: VoucherStatus::Regular,
            mode: VoucherMode::AsVoucher,
            party: None,
            place_of_supply: None,
            reverse_charge: false,
            reference: None,
            reference_date: None,
            narration: format!("{} paid for {from} to {to}", tax.label()).into(),
            ledger_lines: lines.into(),
            inventory_lines: Vec::new().into(),
            gst: None,
            tally: None,
        }))
    }

    /// Fills the challan details of a posted statutory payment and saves the voucher.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::Engine`] when the change cannot be saved.
    pub fn set_challan(
        &mut self,
        payment: VoucherId,
        bsr_code: &str,
        challan_number: &str,
        challan_date: Date,
    ) -> Result<Outcome<()>, ApiError> {
        for (what, problem) in [
            ("BSR code", bsr_problem(bsr_code)),
            ("Challan No.", challan_number_problem(challan_number)),
        ] {
            if let Some(problem) = problem {
                return Ok(Outcome::unsupported(what, problem));
            }
        }
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(mut v) = books.vouchers.get(&payment).cloned() else {
            return Ok(Outcome::unsupported(
                "Challan",
                format!("there is no voucher with id {}", payment.0),
            ));
        };
        let mut challan = match stored_challan(&v) {
            Some(Ok(c)) => c,
            Some(Err(text)) => {
                return Err(ApiError::BadSetting {
                    key: CHALLAN_KEY.to_owned(),
                    value: text,
                });
            }
            None => {
                return Ok(Outcome::unsupported(
                    "Challan",
                    "this voucher is not a statutory payment",
                ));
            }
        };
        challan.bsr_code = Some(bsr_code.to_owned());
        challan.challan_number = Some(challan_number.to_owned());
        challan.challan_date = Some(challan_date);
        v.rare
            .extra
            .insert(CHALLAN_KEY.to_owned(), challan_json(&challan)?);
        Ok(self.execute(Command::AlterVoucher(v))?.map(|_| ()))
    }
}

impl Api {
    /// Every posted stat payment of `tax`, in date order, with its challan.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read; [`ApiError::BadSetting`] for a challan
    /// this build cannot read; [`ApiError::Tds`] on overflow.
    pub fn stat_payments(&self, tax: TaxKind) -> Result<Outcome<Vec<StatPayment>>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::TdsReports,
            crate::security::Action::Display,
        )?;
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut out = Vec::new();
        for v in books.vouchers.values() {
            // As the deductions count them: a post-dated payment pays its deductions there.
            if !counts(v) {
                continue;
            }
            let challan = match stored_challan(v) {
                None => continue,
                Some(Ok(c)) => c,
                Some(Err(text)) => {
                    return Err(ApiError::BadSetting {
                        key: CHALLAN_KEY.to_owned(),
                        value: text,
                    });
                }
            };
            if challan.tax != tax {
                continue;
            }
            let amount = challan
                .covers
                .iter()
                .try_fold(Paise::ZERO, |acc, c| acc.checked_add(c.amount))
                .map_err(ledgerly_tds::TdsError::from)?;
            out.push(StatPayment {
                payment: v.id,
                number: v.number.as_deref().map(str::to_owned),
                date: v.date,
                amount,
                challan,
            });
        }
        out.sort_by_key(|p| (p.date, p.payment));
        Ok(Outcome::Value(out))
    }

    /// Challan reconciliation: enters the BSR code, challan number and date, and the cheque or
    /// demand draft, on a posted stat payment.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::Engine`] when the change cannot be saved.
    pub fn reconcile_challan(
        &mut self,
        payment: VoucherId,
        details: &ChallanDetails,
    ) -> Result<Outcome<()>, ApiError> {
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(mut v) = books.vouchers.get(&payment).cloned() else {
            return Ok(Outcome::unsupported(
                "Challan",
                format!("there is no voucher with id {}", payment.0),
            ));
        };
        let mut challan = match stored_challan(&v) {
            Some(Ok(c)) => c,
            Some(Err(text)) => {
                return Err(ApiError::BadSetting {
                    key: CHALLAN_KEY.to_owned(),
                    value: text,
                });
            }
            None => {
                return Ok(Outcome::unsupported(
                    "Challan",
                    "this voucher is not a statutory payment",
                ));
            }
        };
        // What the challan already holds is kept as it is (files saved before the lengths were
        // checked); only what is changed is checked.
        let cheque = details.cheque.as_ref().map(|c| c.number.as_str());
        for (what, held, new, problem) in [
            (
                "BSR code",
                challan.bsr_code.as_deref(),
                Some(details.bsr_code.as_str()),
                bsr_problem as fn(&str) -> Option<&'static str>,
            ),
            (
                "Challan No.",
                challan.challan_number.as_deref(),
                Some(details.challan_number.as_str()),
                challan_number_problem,
            ),
            ("Cheque/DD No.", None, cheque, challan_field_problem),
        ] {
            if held != new
                && let Some(problem) = new.and_then(problem)
            {
                return Ok(Outcome::unsupported(what, problem));
            }
        }
        challan.bsr_code = Some(details.bsr_code.clone());
        challan.challan_number = Some(details.challan_number.clone());
        challan.challan_date = Some(details.challan_date);
        challan.cheque_number = details.cheque.as_ref().map(|c| c.number.clone());
        challan.cheque_date = details.cheque.as_ref().map(|c| c.date);
        v.rare
            .extra
            .insert(CHALLAN_KEY.to_owned(), challan_json(&challan)?);
        Ok(self.execute(Command::AlterVoucher(v))?.map(|_| ()))
    }
}

pub(super) fn plain_line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: ledgerly_model::LineRare::new(),
    }
}

pub(super) fn challan_json(c: &Challan) -> Result<String, ApiError> {
    serde_json::to_string(c).map_err(|e| ApiError::BadSetting {
        key: CHALLAN_KEY.to_owned(),
        value: e.to_string(),
    })
}
