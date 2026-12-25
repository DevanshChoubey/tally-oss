//! The pay of the months left in the tax year, for the estimate salary tax is worked on.
//!
//! Income-tax Act 2025 s.392(1) deducts tax at the average rate on the estimated salary of the
//! year, and s.392(5)(c) lets later deductions make up an excess or a deficiency (Gazette print,
//! resource.cdn.icai.org/87647dtc-aps2139-inceome-tax-act-2025.pdf, read 2026-12-21). The Act
//! gives no method for the estimate. Ledgerly's:
//! * a month left counts up to the month the employee leaves, when that is on record;
//! * a fixed pay head is taken at its rate for a full month: flat rate and on attendance by
//!   months at the rate in the salary details, a computed value on the full month's bases. In
//!   the month of leaving a head on attendance is taken for the days up to that date;
//! * a fixed pay head whose full month the salary details do not tell (a rate a day, production,
//!   a value typed in the voucher) is taken at this month's amount, and the working says so. It
//!   is not refused: the Act asks for an estimate, each later month works it again from what was
//!   paid, and a refusal would stop the salary of every such employee;
//! * a variable earning is not projected: it counts as nil, also in a value or a professional
//!   tax slab worked on it. An earning's tax calculation basis, when chosen, says so in place of
//!   its income type ([`crate::masters::TaxBasis`]);
//! * professional tax is the slab of each month left on that month's estimated pay, nothing for
//!   a month its rules refuse.
//!
//! A revision of the salary details dated in a later month is not looked at.

use std::collections::BTreeMap;

use ledgerly_core::{Date, Decimal, Outcome, Paise};

use crate::check::round;
use crate::compute::{PayInput, PayLine, Worked, base_of, days_in_month, div, mul, slab_for};
use crate::error::PayrollError;
use crate::income_tax::months_left_until;
use crate::masters::{CalcPeriod, Calculation, PayHead, SlabValue, StatutoryType, TaxComponent};
use crate::pt::{PtInput, professional_tax};
use crate::statutory::employer_nps;
use crate::tax_claims::RentMonth;

/// The estimate for the months left after the month being worked.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Projection {
    /// Fixed earnings of all the months left.
    pub pay: Paise,
    /// The employer's NPS contributions of all the months left.
    pub nps: Paise,
    /// Basic pay and dearness allowance of all the months left.
    pub nps_salary: Paise,
    /// House rent allowance and the salary it is limited by, for each month left.
    pub rent_months: Vec<RentMonth>,
    /// Professional tax of all the months left.
    pub professional_tax: Paise,
    /// Whether an earning was taken at this month's amount for want of a monthly rate.
    pub held_at_current: bool,
}

/// One month's estimate.
#[derive(Default)]
struct Month {
    pay: Paise,
    nps: Paise,
    nps_salary: Paise,
    house_rent: Paise,
    pt_wages: Option<Paise>,
    held_at_current: bool,
}

impl Projection {
    fn add(&mut self, m: &Month) -> Result<(), PayrollError> {
        self.pay = self.pay.checked_add(m.pay)?;
        self.nps = self.nps.checked_add(m.nps)?;
        self.nps_salary = self.nps_salary.checked_add(m.nps_salary)?;
        self.held_at_current |= m.held_at_current;
        Ok(())
    }
}

/// The first day of the month after `on`'s.
fn next_month(on: Date) -> Option<Date> {
    let year = if on.month() == time::Month::December {
        on.year().checked_add(1)?
    } else {
        on.year()
    };
    Date::from_calendar_date(year, on.month().next(), 1).ok()
}

/// The estimate for the months left, from the month's `lines` worked so far.
pub(crate) fn project(input: &PayInput<'_>, lines: &[PayLine]) -> Result<Projection, PayrollError> {
    let e = input.employee;
    let mut out = Projection::default();
    let left = months_left_until(input.from, e.resigned);
    if left == 0 {
        return Ok(out);
    }
    let full = month(input, lines, Decimal::ONE)?;
    let mut from = input.from;
    for _ in 0..left {
        let Some(next) = next_month(from) else {
            return Ok(out);
        };
        from = next;
        let days = days_in_month(from);
        // The days employed, in the month of leaving when that is not its last day.
        let part = e
            .resigned
            .filter(|r| (r.year(), r.month()) == (from.year(), from.month()) && r.day() < days);
        let last;
        let m = match part {
            None => &full,
            Some(r) => {
                last = month(
                    input,
                    lines,
                    div(Decimal::from(r.day()), Decimal::from(days))?,
                )?;
                &last
            }
        };
        out.add(m)?;
        out.rent_months.push(RentMonth {
            month: from,
            received: m.house_rent,
            salary: m.nps_salary,
        });
        if let Some(wages) = m.pt_wages
            && let Outcome::Value(pt) = professional_tax(&PtInput {
                state: e.pt_state,
                wages,
                from,
                whole_month: part.is_none(),
                gender: e.gender,
            })
        {
            out.professional_tax = out.professional_tax.checked_add(pt.tax)?;
        }
    }
    Ok(out)
}

/// A month with full attendance, or with `share` of it.
fn month(input: &PayInput<'_>, lines: &[PayLine], share: Decimal) -> Result<Month, PayrollError> {
    let mut worked = Worked {
        amounts: BTreeMap::new(),
        earnings: Paise::ZERO,
        pf_gross: None,
        pf_wages: None,
    };
    let mut m = Month::default();
    // `lines` holds the pay heads worked before the income tax pay head.
    for line in lines {
        let Some(head) = input.heads.get(&line.pay_head) else {
            continue;
        };
        let rate = input
            .details
            .lines
            .iter()
            .find(|l| l.pay_head == line.pay_head)
            .and_then(|l| l.rate)
            .unwrap_or(Paise::ZERO);
        if let Calculation::Statutory { compute } = &head.calculation
            && head.statutory == Some(StatutoryType::ProfessionalTax)
            && let Outcome::Value(wages) = base_of(compute, &worked)?
        {
            m.pt_wages = Some(wages);
        }
        let estimate = head_amount(input, head, rate, share, &worked)?;
        let fixed = head.projected();
        let amount = if head.kind.is_earning() && !fixed {
            Paise::ZERO
        } else {
            estimate.unwrap_or(line.amount)
        };
        worked.amounts.insert(head.ledger, amount);
        if head.kind.is_earning() {
            worked.earnings = worked.earnings.checked_add(amount)?;
            if fixed {
                if head.tax_component != TaxComponent::OnDuty {
                    m.pay = m.pay.checked_add(amount)?;
                }
                m.held_at_current |= estimate.is_none();
                if head.tax_component == TaxComponent::HouseRent {
                    m.house_rent = m.house_rent.checked_add(amount)?;
                }
                if head.nps_salary {
                    m.nps_salary = m.nps_salary.checked_add(amount)?;
                }
            }
        } else if fixed && employer_nps(head) {
            m.nps = m.nps.checked_add(amount)?;
        }
    }
    Ok(m)
}

/// A pay head's amount for the month; `None` when the salary details do not tell it.
fn head_amount(
    input: &PayInput<'_>,
    head: &PayHead,
    rate: Paise,
    share: Decimal,
    worked: &Worked,
) -> Result<Option<Paise>, PayrollError> {
    if !head.projected() {
        return Ok(None);
    }
    Ok(match &head.calculation {
        Calculation::FlatRate => Some(round(rate.to_rupees(), head.rounding)?),
        Calculation::OnAttendance {
            period: CalcPeriod::Months,
            ..
        } => Some(round(mul(rate.to_rupees(), share)?, head.rounding)?),
        Calculation::Computed { compute, revisions } => match base_of(compute, worked)? {
            Outcome::Unsupported(_) => None,
            Outcome::Value(base) => Some(match slab_for(revisions, input.to, base) {
                None => Paise::ZERO,
                Some(s) => match s.value {
                    SlabValue::Amount(a) => a,
                    SlabValue::Percent(ledgerly_core::Rate(p)) => round(
                        div(mul(base.to_rupees(), p)?, Decimal::ONE_HUNDRED)?,
                        head.rounding,
                    )?,
                },
            }),
        },
        Calculation::OnAttendance {
            period: CalcPeriod::Days,
            ..
        }
        | Calculation::OnProduction { .. }
        | Calculation::UserDefined
        | Calculation::Statutory { .. }
        | Calculation::IncomeTaxSlab => None,
    })
}
