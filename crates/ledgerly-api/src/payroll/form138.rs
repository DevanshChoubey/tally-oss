//! Form 138 (the former Form 24Q): the salary tax deposit with its challan, and the quarterly
//! statement file.
//!
//! The salary tax deducted on the payroll vouchers is deposited by a payment voucher that debits
//! the income tax pay head's ledger and credits the bank. Its challan is stored under its own key,
//! [`SALARY_CHALLAN_KEY`], not under the TDS stat payment's `tds.challan`, so the non-salary
//! statement (Form 26Q or 140) and its challan reconciliation never see it. The challan covers
//! each employee's tax on each payroll voucher, so a deduction is paid exactly when a challan
//! covers it.
//!
//! The file layout and its refusals are [`ledgerly_tds::statement`]'s, from Protean's "Form
//! Number 138 (24Q) - Q1 to Q3" format (version 1.1, read 2026-12-01).

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, LedgerId, Outcome, Paise, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, LedgerLine, Voucher, VoucherMode, VoucherStatus};
use ledgerly_payroll::Process;
use ledgerly_payroll::income_tax::TAX_YEAR;
use ledgerly_payroll::masters::{EmployeeId, PanEntry, PayHeadType, StatutoryType, TaxComponent};
use ledgerly_tds::statement::{
    RowReason, SALARY_OTHER_THAN_GOVERNMENT, StatementChallan, StatementForm, StatementRow,
    government_salary_section, statement_file_name, write_statement,
};
use serde::{Deserialize, Serialize};
use time::Month;

use super::masters::{Needs, PayrollMasters};
use super::reports::{add, employer_nps_unsettled, holds_employer_nps, taxable_paid};
use super::vouchers::PostedPayroll;
use crate::command::Command;
use crate::error::ApiError;
use crate::facade::Api;
use crate::tds::TaxKind;
use crate::tds::masters::TdsLedgerRole;
use crate::tds::payment::challan_field_problem;
use crate::tds::payment::{first_year_end, two_years};
use crate::tds::statement::HeaderInput;

/// `Voucher::extra` key of a salary tax payment's challan (JSON of [`SalaryChallan`]).
pub const SALARY_CHALLAN_KEY: &str = "payroll.tds.challan";

/// An employee's tax on a payroll voucher that a salary challan pays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalaryCover {
    /// The payroll voucher that deducted the tax.
    pub voucher: VoucherId,
    /// The employee.
    pub employee: EmployeeId,
    /// The tax paid.
    pub amount: Paise,
}

/// The challan of a salary tax payment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalaryChallan {
    /// First day of the deductions paid for.
    pub period_from: Date,
    /// Last day of the deductions paid for.
    pub period_to: Date,
    /// The bank branch's BSR code, once known.
    pub bsr_code: Option<String>,
    /// The challan serial number, once known.
    pub challan_number: Option<String>,
    /// The challan (tender) date, once known.
    pub challan_date: Option<Date>,
    /// Interest paid by the same challan, as the challan shows it.
    pub interest: Paise,
    /// Fee paid by the same challan, as the challan shows it.
    pub fee: Paise,
    /// The deductions it pays.
    pub covers: Vec<SalaryCover>,
}

impl SalaryChallan {
    /// Whether the BSR code, number and date are all filled.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.bsr_code.is_some() && self.challan_number.is_some() && self.challan_date.is_some()
    }
}

/// What is entered from the challan counterfoil.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalaryChallanDetails {
    /// The bank branch's BSR code (7 digits).
    pub bsr_code: String,
    /// The challan serial number (5 digits).
    pub challan_number: String,
    /// The challan (tender) date.
    pub challan_date: Date,
    /// Interest paid by the challan.
    pub interest: Paise,
    /// Fee paid by the challan.
    pub fee: Paise,
}

/// Salary tax deducted and not yet covered by a salary challan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PendingSalaryTax {
    /// The payroll voucher.
    pub voucher: VoucherId,
    /// Its number, if any.
    pub number: Option<String>,
    /// Its date (the date of deduction).
    pub date: Date,
    /// The employee.
    pub employee: EmployeeId,
    /// The employee's name.
    pub name: String,
    /// The income tax pay head's ledger credited.
    pub ledger: LedgerId,
    /// Tax deducted.
    pub deducted: Paise,
    /// Tax still to be paid.
    pub pending: Paise,
}

/// A posted salary tax payment with its challan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SalaryTaxPayment {
    /// The payment voucher.
    pub payment: VoucherId,
    /// Its number, if any.
    pub number: Option<String>,
    /// The payment date.
    pub date: Date,
    /// The tax it pays: the sum of what it covers.
    pub amount: Paise,
    /// Its challan.
    pub challan: SalaryChallan,
}

/// What the statement file asks that the books do not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form138Options {
    /// File sequence number (1 for the first file of the statement).
    pub sequence: u32,
    /// A regular Form 138 statement was filed for an earlier period (BH field 52).
    pub earlier_regular: bool,
    /// The 15-digit token number of the immediately previous regular statement (BH field 9).
    pub previous_token: Option<String>,
    /// Whether "the Amount paid to Employee" (DD field 20) counts pay for travel and conveyance on
    /// duty, which is not taxed. The format does not say, so a quarter that has such pay is refused
    /// until the person does (round s111).
    pub on_duty_counted: Option<bool>,
}

/// A Form 138 file ready to be validated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form138File {
    /// A file name for it (`<TAN>_138_Q<n>_2026-27.txt`).
    pub file_name: String,
    /// The text, records ending CR LF.
    pub text: String,
    /// Employees paid salary in the quarter with no tax deducted, who are not in the file.
    pub left_out: Vec<String>,
}

/// The Q4 refusal, before anything is read: the format read covers Q1 to Q3.
const Q4: &str = "the Q4 file of Form 138 also carries each employee's salary details, and its \
                  layout is not published (the format read is \"Form Number 138 (24Q) - Q1 to \
                  Q3\")";

fn refused<T>(what: &str, reason: impl Into<String>) -> Outcome<T> {
    Outcome::unsupported(what, reason)
}

fn sub(a: Paise, b: Paise) -> Result<Paise, ApiError> {
    a.checked_sub(b)
        .map_err(|e| ApiError::from(ledgerly_payroll::PayrollError::from(e)))
}

/// Reads a payment's salary challan; `Err` holds the text that could not be read.
pub fn stored_salary_challan(voucher: &Voucher) -> Option<Result<SalaryChallan, String>> {
    voucher
        .rare
        .extra
        .get(SALARY_CHALLAN_KEY)
        .map(|s| serde_json::from_str(s).map_err(|_| s.clone()))
}

fn challan_json(c: &SalaryChallan) -> Result<String, ApiError> {
    serde_json::to_string(c).map_err(|e| ApiError::BadSetting {
        key: SALARY_CHALLAN_KEY.to_owned(),
        value: e.to_string(),
    })
}

/// The income tax pay head lines of a working with an amount: (ledger, amount).
fn tax_lines(m: &PayrollMasters, w: &ledgerly_payroll::PayWorking) -> Vec<(LedgerId, Paise)> {
    w.lines
        .iter()
        .filter(|l| !l.amount.is_zero())
        .filter(|l| {
            m.pay_heads
                .get(&l.pay_head)
                .is_some_and(|h| h.statutory == Some(StatutoryType::IncomeTax))
        })
        .map(|l| (l.pay_head, l.amount))
        .collect()
}

/// Why the payroll voucher `id` is not cancelled or deleted: a posted salary tax payment pays the
/// tax it deducted, and would be left paying a deduction the books no longer hold.
pub(crate) fn paid_tax_refusal(
    books: &ledgerly_model::Books,
    id: VoucherId,
) -> Option<ledgerly_core::Unsupported> {
    let payment = books.vouchers.values().find(|v| {
        v.status == VoucherStatus::Regular
            && matches!(stored_salary_challan(v), Some(Ok(c)) if c.covers.iter().any(|x| x.voucher == id))
    })?;
    Some(ledgerly_core::Unsupported {
        what: "Payroll voucher".to_owned(),
        reason: format!(
            "the income tax it deducted is paid by salary tax payment {}; cancel that payment first",
            payment
                .number
                .as_deref()
                .map_or_else(|| payment.id.0.to_string(), str::to_owned)
        ),
    })
}

/// Every salary working with income tax, as (voucher, working), in date order.
fn salary_workings(
    posted: &[PostedPayroll],
) -> Vec<(&PostedPayroll, &ledgerly_payroll::PayWorking)> {
    let mut out: Vec<_> = posted
        .iter()
        .filter(|p| p.record.process == Process::Salary)
        .flat_map(|p| p.record.workings.iter().map(move |w| (p, w)))
        .collect();
    out.sort_by_key(|(p, w)| (p.date, p.voucher, w.employee));
    out
}

impl Api {
    /// Refuses when an income tax pay head's ledger is also a TDS duty ledger: a non-salary stat
    /// payment could then pay the same tax.
    fn salary_tax_apart(&self, m: &PayrollMasters) -> Result<Outcome<()>, ApiError> {
        let roles = self.tds_ledger_roles()?;
        for (ledger, h) in &m.pay_heads {
            if h.statutory != Some(StatutoryType::IncomeTax) {
                continue;
            }
            match roles.get(ledger) {
                Some(TdsLedgerRole::Duty { .. }) => {
                    let name = match self.books()? {
                        Outcome::Value(b) => b
                            .masters
                            .ledgers
                            .get(ledger)
                            .map_or_else(|| ledger.0.to_string(), |l| l.name.clone()),
                        Outcome::Unsupported(_) => ledger.0.to_string(),
                    };
                    return Ok(refused(
                        "Salary tax",
                        format!(
                            "{name} is also set as a TDS duty ledger for non-salary deductions \
                             (Form 26Q or 140), so a TDS stat payment could pay the same tax; \
                             clear its TDS role, or use a separate ledger for salary tax"
                        ),
                    ));
                }
                Some(TdsLedgerRole::Deductee { .. } | TdsLedgerRole::Expense { .. }) | None => {}
            }
        }
        Ok(Outcome::Value(()))
    }

    /// Every employee's salary tax still to be paid, in date order.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read; [`ApiError::BadSetting`] for a challan
    /// this build cannot read.
    pub fn pending_salary_tax(&self) -> Result<Outcome<Vec<PendingSalaryTax>>, ApiError> {
        self.pending_salary_tax_paid_by(None)
    }

    /// As [`Api::pending_salary_tax`], counting only the payments dated on or before
    /// `paid_until`, when it is given.
    pub(crate) fn pending_salary_tax_paid_by(
        &self,
        paid_until: Option<Date>,
    ) -> Result<Outcome<Vec<PendingSalaryTax>>, ApiError> {
        if let Outcome::Unsupported(u) = self.payroll_gate("Salary tax", Needs::Statutory)? {
            return Ok(Outcome::Unsupported(u));
        }
        let (m, posted) = match self.payroll_report_data()? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let payments = match self.salary_tax_payments()? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut paid: BTreeMap<(VoucherId, EmployeeId), Paise> = BTreeMap::new();
        let in_time = |date: Date| paid_until.is_none_or(|day| date <= day);
        for p in payments.iter().filter(|p| in_time(p.date)) {
            for c in &p.challan.covers {
                let e = paid.entry((c.voucher, c.employee)).or_insert(Paise::ZERO);
                *e = add(*e, c.amount)?;
            }
        }
        let mut out = Vec::new();
        for (p, w) in salary_workings(&posted) {
            let lines = tax_lines(&m, w);
            let (ledger, deducted) = match lines.as_slice() {
                [] => continue,
                [one] => *one,
                [..] => {
                    return Ok(refused(
                        "Salary tax",
                        "a working has more than one income tax pay head; a challan pays one",
                    ));
                }
            };
            let done = paid
                .get(&(p.voucher, w.employee))
                .copied()
                .unwrap_or(Paise::ZERO);
            let pending = sub(deducted, done)?;
            if pending.is_zero() {
                continue;
            }
            out.push(PendingSalaryTax {
                voucher: p.voucher,
                number: p.number.clone(),
                date: p.date,
                employee: w.employee,
                name: m
                    .employees
                    .get(&w.employee)
                    .map_or_else(String::new, |e| e.name.clone()),
                ledger,
                deducted,
                pending,
            });
        }
        Ok(Outcome::Value(out))
    }

    /// A payment voucher depositing the salary tax pending on payroll vouchers dated `from` to
    /// `to`: a debit to each income tax pay head's ledger and a credit to the ledger `paid_from`
    /// names, with its bank details (see [`crate::PaidFrom`]), dated `date`, with the challan
    /// stored under [`SALARY_CHALLAN_KEY`]. Nothing is posted.
    ///
    /// # Errors
    /// As [`Api::pending_salary_tax`].
    #[allow(
        clippy::too_many_lines,
        reason = "the payment built as the TDS stat payment is, in the order of the voucher"
    )]
    pub fn salary_tax_payment_draft(
        &self,
        from: Date,
        to: Date,
        paid_from: &crate::PaidFrom,
        date: Date,
        id: VoucherId,
    ) -> Result<Outcome<Voucher>, ApiError> {
        let m = self.payroll_masters()?;
        if let Outcome::Unsupported(u) = self.salary_tax_apart(&m)? {
            return Ok(Outcome::Unsupported(u));
        }
        let pending = match self.pending_salary_tax()? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let covered: Vec<&PendingSalaryTax> = pending
            .iter()
            .filter(|p| p.date >= from && p.date <= to)
            .collect();
        if covered.is_empty() {
            return Ok(refused(
                "Salary tax",
                format!("no salary tax is pending on payroll vouchers from {from} to {to}"),
            ));
        }
        if let Some(end) = first_year_end(covered.iter().map(|p| p.date))? {
            return Ok(two_years("salary tax", end));
        }
        // A deposit is not made before the tax is deducted.
        if let Some(last) = covered.iter().map(|p| p.date).max()
            && date < last
        {
            return Ok(refused(
                "Salary tax",
                format!(
                    "the payment date ({date}) is before the tax was deducted ({last}); date it on that day or after"
                ),
            ));
        }
        let mut by_ledger: BTreeMap<LedgerId, Paise> = BTreeMap::new();
        let mut total = Paise::ZERO;
        for p in &covered {
            let e = by_ledger.entry(p.ledger).or_insert(Paise::ZERO);
            *e = add(*e, p.pending)?;
            total = add(total, p.pending)?;
        }
        let mut lines: Vec<LedgerLine> = by_ledger
            .into_iter()
            .map(|(ledger, amount)| plain_line(ledger, SignedAmount::dr(amount)))
            .collect();
        match paid_from.line(&books, SignedAmount::cr(total)) {
            Ok(line) => lines.push(line),
            Err(reason) => return Ok(refused("Salary tax", reason)),
        }
        let challan = SalaryChallan {
            period_from: from,
            period_to: to,
            bsr_code: None,
            challan_number: None,
            challan_date: None,
            interest: Paise::ZERO,
            fee: Paise::ZERO,
            covers: covered
                .iter()
                .map(|p| SalaryCover {
                    voucher: p.voucher,
                    employee: p.employee,
                    amount: p.pending,
                })
                .collect(),
        };
        let Some(type_id) = books
            .masters
            .voucher_types
            .values()
            .find(|t| t.base == BaseVoucherKind::Payment)
            .map(|t| t.id)
        else {
            return Ok(refused(
                "Salary tax",
                "the company has no payment voucher type",
            ));
        };
        let mut extra = BTreeMap::new();
        extra.insert(SALARY_CHALLAN_KEY.to_owned(), challan_json(&challan)?);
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
            narration: format!("Income tax on salary paid for {from} to {to}").into(),
            ledger_lines: lines.into(),
            inventory_lines: Vec::new().into(),
            gst: None,
            tally: None,
        }))
    }

    /// Enters the challan counterfoil on a posted salary tax payment: the BSR code and challan
    /// number (digits, as many as the statement file takes: 7 and 5), the date, and the interest
    /// and fee the challan also paid (whole rupees, as the file's challan amounts are).
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::Engine`] when the change cannot be saved.
    pub fn set_salary_challan(
        &mut self,
        payment: VoucherId,
        details: &SalaryChallanDetails,
    ) -> Result<Outcome<()>, ApiError> {
        for (what, text, digits) in [
            ("BSR code", details.bsr_code.as_str(), 7),
            ("Challan No.", details.challan_number.as_str(), 5),
        ] {
            if let Some(problem) = challan_field_problem(text) {
                return Ok(refused(what, problem));
            }
            if text.len() != digits {
                return Ok(refused(what, format!("it has {digits} digits")));
            }
        }
        for (what, amount) in [("Interest", details.interest), ("Fee", details.fee)] {
            if amount.get() < 0 {
                return Ok(refused(what, "cannot be negative"));
            }
            if amount.get() % 100 != 0 {
                return Ok(refused(
                    what,
                    "a challan deposits whole rupees; enter it without paise",
                ));
            }
        }
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(mut v) = books.vouchers.get(&payment).cloned() else {
            return Ok(refused(
                "Challan",
                format!("there is no voucher with id {}", payment.0),
            ));
        };
        let mut challan = match stored_salary_challan(&v) {
            Some(Ok(c)) => c,
            Some(Err(text)) => {
                return Err(ApiError::BadSetting {
                    key: SALARY_CHALLAN_KEY.to_owned(),
                    value: text,
                });
            }
            None => {
                return Ok(refused(
                    "Challan",
                    "this voucher is not a salary tax payment",
                ));
            }
        };
        challan.bsr_code = Some(details.bsr_code.clone());
        challan.challan_number = Some(details.challan_number.clone());
        challan.challan_date = Some(details.challan_date);
        challan.interest = details.interest;
        challan.fee = details.fee;
        v.rare
            .extra
            .insert(SALARY_CHALLAN_KEY.to_owned(), challan_json(&challan)?);
        Ok(self.execute(Command::AlterVoucher(v))?.map(|_| ()))
    }

    /// Every posted salary tax payment, in date order.
    ///
    /// # Errors
    /// [`ApiError::Store`]; [`ApiError::BadSetting`] for a challan this build cannot read.
    pub fn salary_tax_payments(&self) -> Result<Outcome<Vec<SalaryTaxPayment>>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::Payroll,
            crate::security::Action::Display,
        )?;
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut out = Vec::new();
        for v in books.vouchers.values() {
            if v.status != VoucherStatus::Regular {
                continue;
            }
            let challan = match stored_salary_challan(v) {
                None => continue,
                Some(Ok(c)) => c,
                Some(Err(text)) => {
                    return Err(ApiError::BadSetting {
                        key: SALARY_CHALLAN_KEY.to_owned(),
                        value: text,
                    });
                }
            };
            let mut amount = Paise::ZERO;
            for c in &challan.covers {
                amount = add(amount, c.amount)?;
            }
            out.push(SalaryTaxPayment {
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

    /// The Form 138 statement file for quarter `quarter` (1 to 3) of the 2026-27 tax year.
    ///
    /// A row is one employee's salary tax on one payroll voucher dated in the quarter (the date
    /// of payment or credit and of deduction, DD fields 19 and 27), under the challan that pays
    /// it. Employees whose salary in the quarter had no tax are not in the file and are listed
    /// in [`Form138File::left_out`].
    ///
    /// Unsupported: Q4 (its layout is not published); an earning that is not taxable, an employer's
    /// NPS contribution, or a reimbursement, loan or gratuity paid on a row (DD field 20, "the
    /// Amount paid to Employee", is not settled for them; pay for travel or conveyance on duty is
    /// asked about, [`Form138Options::on_duty_counted`]); tax not paid by exactly one salary challan, or a
    /// challan without its counterfoil; a statutory or autonomous body or local authority (its
    /// employees' section code); and whatever
    /// [`write_statement`] refuses.
    ///
    /// # Errors
    /// As [`Api::pending_salary_tax`].
    #[allow(
        clippy::too_many_lines,
        reason = "the rows, then the challans, then the header, in the order of the file"
    )]
    pub fn form_138_file(
        &self,
        quarter: u8,
        options: &Form138Options,
    ) -> Result<Outcome<Form138File>, ApiError> {
        const WHAT: &str = "Form 138";
        self.guard_report(
            crate::security::ReportFacility::Payroll,
            crate::security::Action::Print,
        )?;
        if let Outcome::Unsupported(u) = self.payroll_gate(WHAT, Needs::Statutory)? {
            return Ok(Outcome::Unsupported(u));
        }
        let y = TAX_YEAR.0.year();
        let (first, last) = match quarter {
            1 => ((y, Month::April, 1), (y, Month::June, 30)),
            2 => ((y, Month::July, 1), (y, Month::September, 30)),
            3 => ((y, Month::October, 1), (y, Month::December, 31)),
            4 => return Ok(refused(WHAT, Q4)),
            _ => return Ok(refused(WHAT, "a quarter is 1 to 4")),
        };
        let ymd = |(y, m, d): (i32, Month, u8)| Date::from_calendar_date(y, m, d).ok();
        let (Some(start), Some(end)) = (ymd(first), ymd(last)) else {
            return Ok(refused(WHAT, "the quarter's dates could not be formed"));
        };
        let (m, posted) = match self.payroll_report_data()? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Outcome::Unsupported(u) = self.salary_tax_apart(&m)? {
            return Ok(Outcome::Unsupported(u));
        }
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let head_name = |id: LedgerId| {
            books
                .masters
                .ledgers
                .get(&id)
                .map_or_else(|| id.0.to_string(), |l| l.name.clone())
        };
        let payments = match self.salary_tax_payments()? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut left_out: Vec<String> = Vec::new();
        let mut taxed: BTreeSet<EmployeeId> = BTreeSet::new();
        // (payment, row) pairs, in date order.
        let mut placed: Vec<(VoucherId, StatementRow)> = Vec::new();
        for (p, w) in salary_workings(&posted) {
            if p.date < start || p.date > end {
                continue;
            }
            let Some(e) = m.employees.get(&w.employee) else {
                continue;
            };
            let (_, tax) = taxable_paid(&m, w)?;
            if tax.is_zero() {
                if !left_out.contains(&e.name) {
                    left_out.push(e.name.clone());
                }
                continue;
            }
            taxed.insert(e.id);
            if holds_employer_nps(&m, w) {
                return Ok(refused(WHAT, employer_nps_unsettled(&e.name)));
            }
            let mut amount = Paise::ZERO;
            for l in w.lines.iter().filter(|l| l.included && !l.amount.is_zero()) {
                let Some(h) = m.pay_heads.get(&l.pay_head) else {
                    continue;
                };
                let unsettled = match h.kind {
                    PayHeadType::Earnings | PayHeadType::Reimbursements
                        if h.statutory.is_none() && h.tax_component == TaxComponent::OnDuty =>
                    {
                        let Some(counted) = options.on_duty_counted else {
                            return Ok(refused(
                                WHAT,
                                format!(
                                    "{} was paid {} for travel or conveyance on duty on {}; say \
                                     whether \"the Amount paid to Employee\" (DD field 20) counts \
                                     such pay, which the format does not settle",
                                    e.name,
                                    head_name(l.pay_head),
                                    p.date
                                ),
                            ));
                        };
                        if counted {
                            amount = add(amount, l.amount)?;
                        }
                        None
                    }
                    PayHeadType::Earnings if h.statutory.is_none() => {
                        if h.taxed() {
                            amount = add(amount, l.amount)?;
                            None
                        } else {
                            Some("an earning that is not taxable")
                        }
                    }
                    PayHeadType::Reimbursements => Some("a reimbursement"),
                    PayHeadType::LoansAndAdvances => Some("a loan or advance"),
                    PayHeadType::Gratuity => Some("gratuity"),
                    PayHeadType::Earnings
                    | PayHeadType::Deductions
                    | PayHeadType::EmployeeStatutoryDeductions
                    | PayHeadType::EmployerStatutoryContributions
                    | PayHeadType::EmployerOtherCharges
                    | PayHeadType::NotApplicable => None,
                };
                if let Some(kind) = unsettled {
                    return Ok(refused(
                        WHAT,
                        format!(
                            "{} was paid {} ({}) on {}; DD field 20 asks for \"the Amount paid \
                             to Employee\", and whether that counts it is not settled by the \
                             format",
                            e.name,
                            kind,
                            head_name(l.pay_head),
                            p.date
                        ),
                    ));
                }
            }
            let pan = match &e.pan {
                PanEntry::Pan(pan) => pan.clone(),
                PanEntry::Applied | PanEntry::Invalid | PanEntry::NotAvailable => {
                    return Ok(refused(
                        WHAT,
                        format!(
                            "{} has no PAN on record ({}); enter it in the employee master",
                            e.name,
                            e.pan.shown()
                        ),
                    ));
                }
            };
            let covering: Vec<(VoucherId, Paise)> = payments
                .iter()
                .flat_map(|pay| {
                    pay.challan
                        .covers
                        .iter()
                        .filter(|c| c.voucher == p.voucher && c.employee == e.id)
                        .map(|c| (pay.payment, c.amount))
                })
                .collect();
            let [(payment, covered)] = covering.as_slice() else {
                return Ok(refused(
                    WHAT,
                    format!(
                        "the tax of {} on {} ({}) is paid by {} salary challans; the file gives \
                         a row one challan",
                        e.name,
                        p.date,
                        tax.to_rupees(),
                        covering.len()
                    ),
                ));
            };
            if *covered != tax {
                return Ok(refused(
                    WHAT,
                    format!(
                        "the salary challan pays {} of the tax of {} on {} ({})",
                        covered.to_rupees(),
                        e.name,
                        p.date,
                        tax.to_rupees()
                    ),
                ));
            }
            placed.push((
                *payment,
                StatementRow {
                    pan,
                    reference: String::new(),
                    name: e.name.clone(),
                    party_code: String::new(),
                    // Set from the deductor's office below.
                    section_code: String::new(),
                    date: p.date,
                    amount,
                    tax,
                    tax_date: p.date,
                    // Form 138 has no rate field.
                    rate: ledgerly_core::Rate(ledgerly_core::Decimal::ZERO),
                    reason: RowReason::None,
                    certificate: None,
                    non_resident: false,
                    permanent_establishment: None,
                    collected_split: None,
                    opted_out: false,
                    abroad: None,
                },
            ));
        }
        left_out.retain(|n| {
            m.employees
                .values()
                .any(|e| &e.name == n && !taxed.contains(&e.id))
        });
        let mut challans: Vec<StatementChallan> = Vec::new();
        for pay in &payments {
            let rows: Vec<StatementRow> = placed
                .iter()
                .filter(|(id, _)| *id == pay.payment)
                .map(|(_, r)| r.clone())
                .collect();
            if rows.is_empty() {
                continue;
            }
            let c = &pay.challan;
            let (Some(bsr), Some(number), Some(on)) =
                (&c.bsr_code, &c.challan_number, c.challan_date)
            else {
                return Ok(refused(
                    WHAT,
                    format!(
                        "salary tax payment {}: enter the BSR code, challan number and challan \
                         date",
                        pay.number
                            .clone()
                            .unwrap_or_else(|| pay.payment.0.to_string())
                    ),
                ));
            };
            challans.push(StatementChallan {
                // The deposit as per the challan: the whole payment.
                amount: pay.amount,
                interest: c.interest,
                fee: c.fee,
                bsr_code: bsr.clone(),
                challan_number: number.clone(),
                date: on,
                // Only Form 27Q reads the challan's income-tax, surcharge and cess.
                split: None,
                rows,
            });
        }
        let input = HeaderInput {
            form: StatementForm::Form138,
            year: TAX_YEAR.0.year(),
            quarter,
            to: end,
            sequence: options.sequence,
            earlier_regular: options.earlier_regular,
            previous_token: options.previous_token.clone(),
            address_changed: false,
            responsible_address_changed: false,
        };
        let (header, _) = match self.statement_header(TaxKind::Tds, &input)? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        // Annexure 2: 1002 for employees other than Government employees; a Government office's
        // by its category.
        let section = match &header.government {
            None => SALARY_OTHER_THAN_GOVERNMENT,
            Some(g) => match government_salary_section(g.category) {
                Outcome::Value(code) => code,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            },
        };
        for r in challans.iter_mut().flat_map(|c| c.rows.iter_mut()) {
            section.clone_into(&mut r.section_code);
        }
        // General note 7: "No date should be a future date".
        let today = header.created;
        let latest = challans
            .iter()
            .flat_map(|c| std::iter::once(c.date).chain(c.rows.iter().map(|r| r.date)))
            .max();
        if let Some(latest) = latest.filter(|d| *d > today) {
            return Ok(refused(
                WHAT,
                format!(
                    "the file may hold no date after the day it is made ({today}); the quarter \
                     has {latest}"
                ),
            ));
        }
        let text = match write_statement(&header, &challans)? {
            Outcome::Value(t) => t,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(Outcome::Value(Form138File {
            file_name: statement_file_name(StatementForm::Form138, 2026, quarter),
            text,
            left_out,
        }))
    }
}

fn plain_line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: ledgerly_model::LineRare::new(),
    }
}
