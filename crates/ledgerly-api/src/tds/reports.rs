//! TDS/TCS outstandings and the quarterly return data.
//!
//! * Outstandings follow the product's "TDS Outstandings" report: tax deducted and not yet paid,
//!   by nature of payment, with "Pending Amount", "Due On" and "Overdue By Days"
//!   (help.tallysolutions.com/tally-prime/india-tds/tds-outstanding-challan/, read 2026-11-29).
//! * The return data gives, for one quarter, the deductee (or collectee) rows and the challan rows
//!   the statement is built from, and lists what needs correcting, as the product's return
//!   screens do ("Included in Return", "Uncertain Transactions (Corrections needed)", "Deduction
//!   Details", "TDS Payment Details": help.tallysolutions.com/tally-prime/india-tds/form-26q-tally/
//!   and /tally/form-27eq/, read 2026-11-29). From tax year 2026-27 Form 140 and Form 143 take the
//!   place of Form 26Q and Form 27EQ (the same pages).
//!
//! The statement file the return utility validates is built from this data in
//! [`super::statement`].

use ledgerly_core::{Date, LedgerId, Month, Outcome, Paise, Rate, VoucherId};
use ledgerly_tds::{
    DeducteeType, DeductorOffice, NonResidentIncome, RateBasis, Regime, TcsAbroad, TcsNature,
    TdsNature, regime_for,
};
use serde::Serialize;

use super::TaxKind;
use super::payment::{PendingDeduction, deductions, due_date, duty_map, stored_challan};
use super::untaxed::{UntaxedSum, untaxed_sums};
use super::voucher::{
    Residence, counts, readable_workings, residence, shown_name, stored_tcs_working,
};
use crate::error::ApiError;
use crate::facade::Api;

/// One deduction still to be paid, with how late it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutstandingRow {
    /// The deduction.
    pub deduction: PendingDeduction,
    /// Days past the due date on the report date (0 when not yet due); `None` when the due date
    /// is unsupported.
    pub overdue_days: Option<i64>,
}

/// Income tax deducted on salary and not yet paid. It is paid by its own payment (the payroll
/// screen's income tax tab), so it is no row of [`Outstandings`] and not in its total.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SalaryOutstanding {
    /// Tax pending on payroll vouchers dated on or before the report date.
    pub pending: Paise,
    /// What of it is past its due date; `None` when a due date is unsupported.
    pub overdue: Option<Paise>,
}

/// Tax deducted (or collected) and not yet paid, as on a date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Outstandings {
    /// TDS or TCS.
    pub tax: TaxKind,
    /// The report date.
    pub as_of: Date,
    /// Deductions dated on or before the report date with tax pending, in date order.
    pub rows: Vec<OutstandingRow>,
    /// Pending tax by provision, in the order first met (`"—"` for lines entered by hand).
    pub by_section: Vec<(String, Paise)>,
    /// Total pending.
    pub total_pending: Paise,
    /// Salary's income tax still to be paid, besides the rows; `None` when there is none, for
    /// TCS, and for a company without payroll statutory.
    pub salary: Outcome<Option<SalaryOutstanding>>,
}

/// The challan a deduction was paid with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChallanRef {
    /// The payment voucher.
    pub payment: VoucherId,
    /// BSR code, if entered.
    pub bsr_code: Option<String>,
    /// Challan serial number, if entered.
    pub challan_number: Option<String>,
    /// Challan date, if entered.
    pub challan_date: Option<Date>,
}

/// The nature of payment (TDS) or of goods (TCS) of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RowNature {
    /// A nature of payment.
    Tds(TdsNature),
    /// A nature of goods.
    Tcs(TcsNature),
}

/// One deductee (TDS) or collectee (TCS) row of the quarter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeducteeRow {
    /// The voucher that deducted the tax.
    pub voucher: VoucherId,
    /// The party ledger, if the line names one.
    pub party: Option<LedgerId>,
    /// The deductee or buyer kind the working used.
    pub party_type: DeducteeType,
    /// The nature the working used.
    pub nature: RowNature,
    /// Date of payment or credit (the voucher date).
    pub date: Date,
    /// Deductee's name.
    pub party_name: String,
    /// The PAN, or `PANNOTAVBL` when none is recorded (the product's word for it).
    pub pan: String,
    /// The provision.
    pub section: String,
    /// The rate applied.
    pub rate: Rate,
    /// Where the rate came from.
    pub rate_basis: RateBasis,
    /// The lower-deduction certificate, if used.
    pub certificate: Option<String>,
    /// Amount paid or credited (for TDS, this bill plus earlier bills caught up).
    pub amount: Paise,
    /// Tax deducted or collected.
    pub tax: Paise,
    /// The challan it was paid with, if paid.
    pub challan: Option<ChallanRef>,
    /// For a sum to a non-resident (Form 27Q or Form 144): what its s.195 working held.
    pub abroad: Option<AbroadDetail>,
    /// For TCS on a sale to a buyer outside India: the split of `tax` its working held. `None`
    /// for a buyer in India, and for a working made before the split was built.
    pub tcs_abroad: Option<TcsAbroad>,
}

/// What a row to a non-resident carries besides a resident's row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AbroadDetail {
    /// The kind of income the working used.
    pub income: NonResidentIncome,
    /// Income-tax out of the tax.
    pub income_tax: Paise,
    /// Surcharge out of the tax.
    pub surcharge: Paise,
    /// Health and Education Cess out of the tax.
    pub cess: Paise,
    /// The country the party's address names now.
    pub country: String,
}

/// One challan row of the quarter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChallanRow {
    /// The payment voucher.
    pub payment: VoucherId,
    /// The payment date.
    pub date: Date,
    /// BSR code, if entered.
    pub bsr_code: Option<String>,
    /// Challan serial number, if entered.
    pub challan_number: Option<String>,
    /// Challan date, if entered.
    pub challan_date: Option<Date>,
    /// Tax paid on the quarter's deductions.
    pub amount: Paise,
    /// How many of the quarter's deductions it pays.
    pub deductions: usize,
}

/// The data of one quarter's TDS or TCS statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReturnData {
    /// TDS or TCS.
    pub tax: TaxKind,
    /// The form: Form 26Q / 27EQ / 27Q under the 1961 Act, Form 140 / 143 / 144 under the 2025
    /// Act.
    pub form: &'static str,
    /// The Act.
    pub regime: Regime,
    /// First day of the quarter.
    pub from: Date,
    /// Last day of the quarter.
    pub to: Date,
    /// Deductee or collectee rows, in date order.
    pub deductees: Vec<DeducteeRow>,
    /// Challan rows, in date order.
    pub challans: Vec<ChallanRow>,
    /// What needs correcting before filing.
    pub uncertain: Vec<String>,
    /// The quarter's sums with no tax on them, which have no row above.
    pub untaxed: Vec<UntaxedSum>,
}

impl Api {
    /// Income tax deducted on salary on or before `as_of` and not yet paid.
    fn salary_outstanding(
        &self,
        as_of: Date,
    ) -> Result<Outcome<Option<SalaryOutstanding>>, ApiError> {
        if !self.payroll_features()?.statutory_on() {
            return Ok(Outcome::Value(None));
        }
        let rows = match self.pending_salary_tax_paid_by(Some(as_of)) {
            Ok(Outcome::Value(rows)) => rows,
            Ok(Outcome::Unsupported(u)) => return Ok(Outcome::Unsupported(u)),
            // A level that may see the TDS reports and not the payroll ones keeps the rest.
            Err(ApiError::AccessDenied(why)) => {
                return Ok(crate::home::not_shown("tax on salary", &why));
            }
            Err(e) => return Err(e),
        };
        let details = self.deductor_details(TaxKind::Tds)?;
        let office = details.as_ref().map_or(DeductorOffice::Other, |d| d.office);
        let by_challan = details.as_ref().and_then(|d| d.government_challan);
        let mut pending = Paise::ZERO;
        let mut overdue = Some(Paise::ZERO);
        for r in rows.iter().filter(|r| r.date <= as_of) {
            pending = add(pending, r.pending)?;
            overdue = match (overdue, due_date(r.date, false, office, by_challan)?) {
                (Some(late), Outcome::Value(due)) if due < as_of => Some(add(late, r.pending)?),
                (Some(late), Outcome::Value(_)) => Some(late),
                (None, _) | (Some(_), Outcome::Unsupported(_)) => None,
            };
        }
        Ok(Outcome::Value(
            (!pending.is_zero()).then_some(SalaryOutstanding { pending, overdue }),
        ))
    }

    /// Tax deducted (or collected) on or before `as_of` and not paid by the end of that day: a
    /// payment dated later does not count.
    ///
    /// # Errors
    /// As [`Api::pending_deductions`].
    pub fn tds_outstandings(
        &self,
        tax: TaxKind,
        as_of: Date,
    ) -> Result<Outcome<Outstandings>, ApiError> {
        let pending = match self.pending_deductions_on(tax, as_of)? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut rows = Vec::new();
        let mut by_section: Vec<(String, Paise)> = Vec::new();
        let mut total_pending = Paise::ZERO;
        for d in pending.into_iter().filter(|d| d.date <= as_of) {
            let overdue_days = match d.due {
                Outcome::Value(due) => Some((as_of - due).whole_days().max(0)),
                Outcome::Unsupported(_) => None,
            };
            let section = d.section.clone().unwrap_or_else(|| "—".to_owned());
            match by_section.iter_mut().find(|(s, _)| *s == section) {
                Some((_, amount)) => *amount = add(*amount, d.pending)?,
                None => by_section.push((section, d.pending)),
            }
            total_pending = add(total_pending, d.pending)?;
            rows.push(OutstandingRow {
                deduction: d,
                overdue_days,
            });
        }
        let salary = match tax {
            TaxKind::Tds => self.salary_outstanding(as_of)?,
            TaxKind::Tcs => Outcome::Value(None),
        };
        Ok(Outcome::Value(Outstandings {
            tax,
            as_of,
            rows,
            by_section,
            total_pending,
            salary,
        }))
    }

    /// The statement data for quarter `quarter` (1 to 4) of the financial year starting in April
    /// of `fy_start_year`: Form 26Q or 140 for TDS on residents, Form 27EQ or 143 for TCS. A sum
    /// to a non-resident is left out; it is in [`Api::non_resident_return`].
    ///
    /// # Errors
    /// As [`Api::pending_deductions`].
    pub fn quarterly_return(
        &self,
        tax: TaxKind,
        fy_start_year: i32,
        quarter: u8,
    ) -> Result<Outcome<ReturnData>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::TdsReports,
            crate::security::Action::Display,
        )?;
        self.return_for(tax, fy_start_year, quarter, false)
    }

    /// The Form 27Q (Form 144 under the 2025 Act) statement data for a quarter: TDS on sums to
    /// non-residents (1961 s.195; 2025 s.393(2) Table Sl. 17).
    ///
    /// # Errors
    /// As [`Api::pending_deductions`].
    pub fn non_resident_return(
        &self,
        fy_start_year: i32,
        quarter: u8,
    ) -> Result<Outcome<ReturnData>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::TdsReports,
            crate::security::Action::Display,
        )?;
        self.return_for(TaxKind::Tds, fy_start_year, quarter, true)
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the statement's deductee and challan rows, read in the order of the return"
    )]
    pub(crate) fn return_for(
        &self,
        tax: TaxKind,
        fy_start_year: i32,
        quarter: u8,
        abroad: bool,
    ) -> Result<Outcome<ReturnData>, ApiError> {
        let Some((from, to)) = quarter_dates(fy_start_year, quarter) else {
            return Ok(Outcome::unsupported(
                "Quarter",
                "a quarter is 1 (April to June) to 4 (January to March)",
            ));
        };
        let regime = match regime_for(from) {
            Outcome::Value(r) => r,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        // 2023-24 (round s61): Protean's file formats for Forms 26Q (v7.8), 27Q (v7.5) and 27EQ
        // (v6.9), sheet "File Format_R", take a statement for any financial year from 2007-08,
        // and the codes a 2023-24 row takes carry no later "applicable from"
        // (tinpan.proteantech.in/downloads/e-tds/, read 2026-12-08). `regime_for` refuses a
        // quarter before 2023-24.
        let form = match (tax, regime, abroad) {
            (TaxKind::Tds, Regime::Act1961, false) => "Form 26Q",
            (TaxKind::Tds, Regime::Act2025, false) => "Form 140",
            (TaxKind::Tds, Regime::Act1961, true) => "Form 27Q",
            (TaxKind::Tds, Regime::Act2025, true) => "Form 144",
            (TaxKind::Tcs, Regime::Act1961, _) => "Form 27EQ",
            (TaxKind::Tcs, Regime::Act2025, _) => "Form 143",
        };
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
        let all = deductions(
            &books,
            &map,
            tax,
            details.office,
            details.government_challan,
            None,
        )?;
        let in_quarter = |d: Date| d >= from && d <= to;

        // Challans and what they cover.
        let mut payments: Vec<(VoucherId, Date, super::payment::Challan)> = books
            .vouchers
            .values()
            .filter(|v| counts(v))
            .filter_map(|v| match stored_challan(v) {
                Some(Ok(c)) if c.tax == tax => Some((v.id, v.date, c)),
                Some(Ok(_) | Err(_)) | None => None,
            })
            .collect();
        payments.sort_by_key(|(id, date, _)| (*date, *id));

        let mut uncertain = Vec::new();
        let mut deductees = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        // The vouchers this return holds, for its challan rows.
        let mut included = std::collections::BTreeSet::new();
        for d in all.iter().filter(|d| in_quarter(d.date)) {
            // One row for each voucher, and on a voucher of several natures one for each nature.
            if !seen.insert((d.voucher, d.nature)) {
                continue;
            }
            let Some(v) = books.vouchers.get(&d.voucher) else {
                continue;
            };
            let label = d.number.clone().unwrap_or_else(|| d.voucher.0.to_string());
            // Whether another of the voucher's deductions belongs to this row.
            let same_row = |x: &PendingDeduction| x.voucher == d.voucher && x.nature == d.nature;
            // The working of this row; none when the voucher has several and the line is not one
            // nature's (it was changed by hand).
            let working = match tax {
                TaxKind::Tds => {
                    let mut workings = readable_workings(v);
                    if workings.len() > 1 {
                        workings.retain(|w| Some(w.nature) == d.nature);
                    }
                    workings.pop()
                }
                TaxKind::Tcs => None,
            };
            // The working saved with the voucher says whether the sum went to a non-resident;
            // a later change to the party's address does not move it between returns.
            let non_resident = working.as_ref().and_then(|w| w.non_resident.clone());
            // A line typed by the user has no working to say so: the party's address does.
            let to_abroad = match &working {
                Some(w) => w.non_resident.is_some(),
                None => {
                    tax == TaxKind::Tds
                        && d.party
                            .is_some_and(|p| matches!(residence(&books, p), Residence::Outside))
                }
            };
            if to_abroad != abroad {
                continue;
            }
            included.insert(d.voucher);
            let abroad_detail = non_resident.map(|nr| AbroadDetail {
                income: nr.income,
                income_tax: nr.income_tax,
                surcharge: nr.surcharge,
                cess: nr.cess,
                country: d
                    .party
                    .and_then(|p| books.masters.ledgers.get(&p))
                    .and_then(|l| l.party.as_ref())
                    .map_or_default(|p| p.address.country.trim().to_owned()),
            });
            let row = match tax {
                TaxKind::Tds => working.map(|w| {
                    let amount = w
                        .catch_up
                        .iter()
                        .try_fold(w.base, |acc, c| acc.checked_add(c.amount));
                    (
                        (RowNature::Tds(w.nature), w.deductee),
                        w.section,
                        w.rate,
                        w.rate_basis,
                        w.certificate,
                        amount,
                        w.total_tax,
                        None,
                    )
                }),
                TaxKind::Tcs => stored_tcs_working(v).and_then(Result::ok).map(|w| {
                    (
                        (RowNature::Tcs(w.nature), w.buyer),
                        w.section,
                        w.rate,
                        w.rate_basis,
                        w.certificate,
                        Ok(w.base),
                        w.tax,
                        w.abroad,
                    )
                }),
            };
            let Some((
                (nature, party_type),
                section,
                rate,
                rate_basis,
                certificate,
                amount,
                tax_amount,
                tcs_abroad,
            )) = row
            else {
                uncertain.push(format!(
                    "Voucher {label}: a {} line without the engine's working; enter it again \
                     with {} applied, or, when the tax is one that is not worked out here, make \
                     this quarter's statement outside Ledgerly.",
                    tax.label(),
                    tax.label()
                ));
                continue;
            };
            let amount = amount.map_err(ledgerly_tds::TdsError::from)?;
            let on_voucher = all
                .iter()
                .filter(|x| same_row(x))
                .try_fold(Paise::ZERO, |acc, x| acc.checked_add(x.deducted))
                .map_err(ledgerly_tds::TdsError::from)?;
            if on_voucher != tax_amount {
                uncertain.push(format!(
                    "Voucher {label}: the {} line does not match the working; apply {} again.",
                    tax.label(),
                    tax.label()
                ));
            }
            let challan = payments
                .iter()
                .find(|(_, _, c)| {
                    c.covers
                        .iter()
                        .any(|x| x.voucher == d.voucher && x.pays(d.nature))
                })
                .map(|(id, _, c)| ChallanRef {
                    payment: *id,
                    bsr_code: c.bsr_code.clone(),
                    challan_number: c.challan_number.clone(),
                    challan_date: c.challan_date,
                });
            if all.iter().any(|x| same_row(x) && !x.pending.is_zero()) {
                uncertain.push(format!(
                    "Voucher {label}: {} deducted but not paid.",
                    tax.label()
                ));
            }
            let pan = d
                .party
                .and_then(|p| books.masters.ledgers.get(&p))
                .and_then(|l| l.party.as_ref())
                .and_then(|p| match rate_basis {
                    // Taxed as without a PAN: one read out of the GSTIN since does not go on it.
                    RateBasis::NoPan => p.pan.as_ref().map(ledgerly_core::Pan::as_str),
                    RateBasis::Normal | RateBasis::LowerCertificate | RateBasis::NonFiler => {
                        p.pan_on_record()
                    }
                })
                .map_or_else(|| "PANNOTAVBL".to_owned(), str::to_owned);
            deductees.push(DeducteeRow {
                voucher: d.voucher,
                party: d.party,
                party_type,
                nature,
                date: d.date,
                party_name: d.party_name.clone(),
                pan,
                section,
                rate,
                rate_basis,
                certificate,
                amount,
                tax: tax_amount,
                challan,
                abroad: abroad_detail,
                tcs_abroad,
            });
        }

        let mut challans = Vec::new();
        for (id, date, c) in &payments {
            let mut amount = Paise::ZERO;
            let mut count = 0;
            for cov in &c.covers {
                let Some(v) = books.vouchers.get(&cov.voucher) else {
                    continue;
                };
                if in_quarter(v.date) && included.contains(&cov.voucher) {
                    amount = add(amount, cov.amount)?;
                    count += 1;
                }
            }
            if count == 0 {
                continue;
            }
            if !c.is_complete() {
                uncertain.push(format!(
                    "{}: enter the BSR code, challan number and challan date.",
                    shown_name(&books, *id)
                ));
            }
            challans.push(ChallanRow {
                payment: *id,
                date: *date,
                bsr_code: c.bsr_code.clone(),
                challan_number: c.challan_number.clone(),
                challan_date: c.challan_date,
                amount,
                deductions: count,
            });
        }
        Ok(Outcome::Value(ReturnData {
            tax,
            form,
            regime,
            from,
            to,
            deductees,
            challans,
            uncertain,
            untaxed: untaxed_sums(&books, &map, tax, (from, to), abroad)?,
        }))
    }
}

fn add(a: Paise, b: Paise) -> Result<Paise, ApiError> {
    Ok(a.checked_add(b).map_err(ledgerly_tds::TdsError::from)?)
}

/// First and last day of quarter `q` of the financial year starting in April of `year`.
#[must_use]
pub fn quarter_dates(year: i32, q: u8) -> Option<(Date, Date)> {
    let (y, from_month, to_month, last) = match q {
        1 => (year, Month::April, Month::June, 30),
        2 => (year, Month::July, Month::September, 30),
        3 => (year, Month::October, Month::December, 31),
        4 => (year.checked_add(1)?, Month::January, Month::March, 31),
        _ => return None,
    };
    let from = Date::from_calendar_date(y, from_month, 1).ok()?;
    let to = Date::from_calendar_date(y, to_month, last).ok()?;
    Some((from, to))
}
