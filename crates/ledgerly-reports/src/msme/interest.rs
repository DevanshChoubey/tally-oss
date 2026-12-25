//! MSME Interest (round s111): the interest MSMED Act s.16 makes a buyer owe a micro or small
//! supplier on what is paid late, as far as the Act itself settles it.
//!
//! # Sources, read 2026-12-25
//!
//! * MSMED Act, 2006 (27 of 2006) s.16, on India Code
//!   (<https://www.indiacode.nic.in/handle/123456789/2013>, which now opens
//!   <https://indiacode.gov.in/>; the item there is 123456789/496513, file `A2006-27.pdf`): a buyer
//!   who does not pay as s.15 requires is, whatever was agreed, "liable to pay compound interest
//!   with monthly rests to the supplier on that amount from the appointed day or, as the case may
//!   be, from the date immediately following the date agreed upon, at three times of the bank rate
//!   notified by the Reserve Bank". The amending Act of 2026 (16 of 2026, item 123456789/620689)
//!   does not touch s.16.
//! * General Clauses Act, 1897 s.3(35), on India Code: a "month" is one "reckoned according to the
//!   British calendar" (item 123456789/496429, file `a1897-10.pdf`).
//! * s.23: the interest is not allowed as a deduction from income.
//!
//! The Reserve Bank's site cannot be reached from here, so the bank rate and the day it applies
//! from are the user's to enter ([`ledgerly_model::BankRates`]); a month with none is refused.
//!
//! # What is worked out
//!
//! Interest runs from the day after the last day to pay ([`super::law::pay_by`]): that is the
//! appointed day where nothing is agreed in writing, and the day after the agreed one where it is.
//! The rests are monthly from that day, so a month runs to the day before the same day of the next
//! month, and each whole month adds a twelfth of three times the yearly rate to the amount with
//! its earlier interest. A bill paid in parts is a sum for each part, from the same first day to
//! the day that part was paid; compound interest is in proportion to the sum, so this needs no
//! rule for how a payment is set off.
//!
//! # What is not
//!
//! The Act says nothing of the points below, so no figure is made up for them:
//!
//! * the days after the last whole month (by days of the month, of 365 or of 366): they are counted
//!   beside the interest, not in it;
//! * a month in which the bank rate changes: the sum is refused, naming the day;
//! * rounding: the figure is the whole paise of the exact one, which is less than a paisa above it;
//! * a month that starts on a day the next month does not have (31 January): it is counted once the
//!   next month is over;
//! * interest that stays unpaid after the bill itself is paid: it is not taken further.

use ledgerly_core::{Date, Outcome, Paise};
use ledgerly_model::{BankRate, BankRates, Books};
use time::Month;

use super::bills::{Account, Bill, How, accounts, label};
use super::dues::{listed, unrecorded};
use super::law::Cover;
use super::{Figure, SupplierFacts, add, cell, check, columns, refused};
use crate::analysis::AnalysisKind;
use crate::{Cell, DrillKey, Report, ReportError, ReportParams, ReportRow, RowKind};

/// The report's title.
pub const TITLE: &str = "MSME Interest on Late Payment";

const COLUMNS: [&str; 6] = [
    "Interest From",
    "Paid On",
    "Late Amount",
    "Whole Months",
    "Interest for Whole Months",
    "Days After Them",
];

const LAW_NOTE: &str = "MSMED Act, 2006, section 16: compound interest with monthly rests from the \
     day after the last day to pay, at three times the bank rate notified by the Reserve Bank. \
     Under section 23 it is not deducted from income.";

const NOT_SETTLED: &str = "The Act does not say how to work out part of a month or how to round. \
     So the days after the last whole month are counted beside the interest and are not in it, \
     and a part of a paisa is left out: the exact interest for the whole months is less than one \
     paisa more on each line. Interest left unpaid after the bill was paid is not taken further.";

/// Decimal places of a paisa carried from month to month.
const SCALE: i128 = 1_000_000_000_000;

/// A rate of 1 percent a year in the units [`units`] gives, times 400: a twelfth of three times a
/// yearly percentage is that percentage over 400.
const MONTH_DIVISOR: i128 = 400 * 10_i128.pow(BankRates::PLACES);

/// The interest on one late sum.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Interest {
    /// The whole months it was late.
    months: u32,
    /// The interest for them, whole paise, or why it cannot be told.
    amount: Figure,
    /// The days after them, the day it was paid included.
    days: i64,
}

/// The day the `n`th month from `start` is over and the next one starts: the same day of that
/// month, or the first of the month after when that month is shorter. `None` past the calendar.
fn rest(start: Date, n: u32) -> Option<Date> {
    let months = i64::from(start.year())
        .checked_mul(12)?
        .checked_add(i64::from(u8::from(start.month())))?
        .checked_sub(1)?;
    let at = |months: i64, day: u8| -> Option<Result<Date, time::error::ComponentRange>> {
        let year = i32::try_from(months.div_euclid(12)).ok()?;
        let month = u8::try_from(months.rem_euclid(12)).ok()?.checked_add(1)?;
        Some(Date::from_calendar_date(
            year,
            Month::try_from(month).ok()?,
            day,
        ))
    };
    let months = months.checked_add(i64::from(n))?;
    match at(months, start.day())? {
        Ok(day) => Some(day),
        Err(_) => at(months.checked_add(1)?, 1)?.ok(),
    }
}

/// The percentage in units of its last kept place.
fn units(rate: BankRate) -> Option<i128> {
    let mut p = rate.percent;
    p.rescale(BankRates::PLACES);
    (p.scale() == BankRates::PLACES).then(|| p.mantissa())
}

/// The bank rate of the month from `from` until `until`.
fn rate_of(rates: &BankRates, from: Date, until: Date) -> Result<BankRate, String> {
    let rate = rates.on(from).ok_or_else(|| {
        format!(
            "the bank rate notified by the Reserve Bank for {from} is not recorded; enter it with \
             the day it applies from"
        )
    })?;
    match rates
        .rates()
        .iter()
        .find(|r| r.from > from && r.from < until && r.percent != rate.percent)
    {
        None => Ok(rate),
        Some(change) => Err(format!(
            "the bank rate changes on {}, inside the month that starts on {from}, and section 16 \
             does not say how such a month is worked out",
            change.from
        )),
    }
}

/// The interest on `amount`, due from `start` and paid (or still unpaid) on `to`, which is not
/// before `start`.
fn interest(amount: Paise, start: Date, to: Date, rates: &BankRates) -> Interest {
    let mut months: u32 = 0;
    let mut since = start;
    let mut ends = Vec::new();
    while let Some(next) = rest(start, months.saturating_add(1)).filter(|d| *d <= to) {
        ends.push((since, next));
        since = next;
        months = months.saturating_add(1);
    }
    Interest {
        months,
        amount: compound(amount, &ends, rates),
        days: (to - since).whole_days().saturating_add(1),
    }
}

/// The interest on `amount` over the whole `months`, each from a day until the next one's first.
///
/// The sum is carried as a lower and an upper bound a million-millionth of a paisa wide at each
/// step, so the whole paise are right or the figure is refused.
fn compound(amount: Paise, months: &[(Date, Date)], rates: &BankRates) -> Figure {
    let too_large = || "the amount is too large to work the interest out on".to_owned();
    let first = i128::from(amount.get())
        .checked_mul(SCALE)
        .ok_or_else(too_large)?;
    let (mut low, mut high) = (first, first);
    for (from, until) in months {
        let rate = units(rate_of(rates, *from, *until)?).ok_or_else(too_large)?;
        let factor = MONTH_DIVISOR.checked_add(rate).ok_or_else(too_large)?;
        let step = |x: i128| x.checked_mul(factor).ok_or_else(too_large);
        low = step(low)?.div_euclid(MONTH_DIVISOR);
        let up = step(high)?;
        high = up.div_euclid(MONTH_DIVISOR) + i128::from(up.rem_euclid(MONTH_DIVISOR) != 0);
    }
    let whole = low.div_euclid(SCALE);
    if whole != high.div_euclid(SCALE) {
        return Err(
            "the exact interest is too close to a whole paisa to tell its paise".to_owned(),
        );
    }
    let whole = i64::try_from(whole).map_err(|_| too_large())?;
    whole
        .checked_sub(amount.get())
        .map(Paise::new)
        .ok_or_else(too_large)
}

/// The two money columns.
#[derive(Debug, Clone)]
struct Sums {
    late: Figure,
    interest: Figure,
}

impl Sums {
    const ZERO: Sums = Sums {
        late: Ok(Paise::ZERO),
        interest: Ok(Paise::ZERO),
    };

    fn add(&mut self, other: &Sums) -> Result<(), ReportError> {
        add(&mut self.late, &other.late)?;
        add(&mut self.interest, &other.interest)
    }

    fn cells(self, from: Cell, paid: Cell, months: Cell, days: Cell) -> Vec<Cell> {
        vec![
            from,
            paid,
            cell("the late amount", self.late, Cell::Signed),
            months,
            cell("the interest under section 16", self.interest, Cell::Signed),
            days,
        ]
    }

    fn total(self) -> Vec<Cell> {
        self.cells(Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty)
    }
}

/// The interest under MSMED Act s.16 on what was paid late in `params.period`, and on what is late
/// and unpaid on `params.as_of`, for the suppliers in `facts`. Enter on a line opens its bill.
///
/// # Errors
/// As [`super::dues::msme_dues`].
pub fn msme_interest(
    books: &Books,
    params: &ReportParams,
    facts: &SupplierFacts,
    rates: &BankRates,
) -> Result<Outcome<Report>, ReportError> {
    check(params, &AnalysisKind::MsmeInterest)?;
    if let Some(r) = refused(params, TITLE) {
        return Ok(r);
    }
    let mut rows = Vec::new();
    let mut total = Sums::ZERO;
    for account in accounts(books, facts, params.as_of)? {
        let (sum, mut lines) = supplier(&account, params, rates)?;
        if lines.is_empty() {
            continue;
        }
        total.add(&sum)?;
        rows.push(ReportRow {
            key: Some(DrillKey::Ledger(account.ledger.id)),
            label: account.ledger.name.clone(),
            depth: 0,
            kind: RowKind::Ledger,
            cells: sum.total(),
        });
        rows.append(&mut lines);
    }
    let mut notes = vec![LAW_NOTE.to_owned(), NOT_SETTLED.to_owned()];
    notes.extend(unrecorded(books, params.as_of, facts)?);
    Ok(Outcome::Value(Report {
        title: TITLE.to_owned(),
        params: params.clone(),
        columns: columns(&COLUMNS),
        rows,
        totals: total.total(),
        notes,
    }))
}

fn supplier(
    account: &Account<'_>,
    params: &ReportParams,
    rates: &BankRates,
) -> Result<(Sums, Vec<ReportRow>), ReportError> {
    let mut sum = Sums::ZERO;
    let mut rows = Vec::new();
    let ledger = DrillKey::Ledger(account.ledger.id);
    if let Some(fault) = &account.fault {
        rows.push(refused_row(account.ledger.name.clone(), ledger, fault));
        sum.add(&refused_sums(fault))?;
        return Ok((sum, rows));
    }
    for bill in &account.bills {
        let paid_in_it = bill.settled.iter().any(|s| params.period.contains(s.date));
        if bill.cover == Cover::Not || !(paid_in_it || listed(bill, params)?) {
            continue;
        }
        let key = bill
            .voucher
            .map_or(ledger.clone(), |v| DrillKey::Voucher(v.id));
        match late_parts(account, bill, params)? {
            Err(reason) => {
                sum.add(&refused_sums(&reason))?;
                rows.push(refused_row(bill.name.clone(), key, &reason));
            }
            Ok(parts) => {
                for part in parts {
                    let worked = interest(part.amount, part.from, part.to, rates);
                    let sums = Sums {
                        late: Ok(part.amount),
                        interest: worked.amount,
                    };
                    sum.add(&sums)?;
                    rows.push(line(
                        bill.name.clone(),
                        key.clone(),
                        &part,
                        sums,
                        worked.months,
                        worked.days,
                    ));
                }
            }
        }
    }
    for (v, _) in &account.unbilled {
        let reason = format!(
            "voucher {} credits the supplier without naming a bill (a New Ref), so its payment \
             cannot be followed",
            label(v)
        );
        sum.add(&refused_sums(&reason))?;
        rows.push(refused_row(label(v), DrillKey::Voucher(v.id), &reason));
    }
    Ok((sum, rows))
}

/// A part of a bill that was late: from its first late day to the day it was paid, or to the
/// report date while it is unpaid.
struct Part {
    amount: Paise,
    from: Date,
    to: Date,
    paid: bool,
}

/// The late parts of `bill`: those paid in the period and the one unpaid on the report date; or
/// why they cannot be told.
fn late_parts(
    account: &Account<'_>,
    bill: &Bill<'_>,
    params: &ReportParams,
) -> Result<Result<Vec<Part>, String>, ReportError> {
    let unpaid = match bill.unpaid_on(params.as_of)? {
        Ok(left) => left,
        Err(reason) => return Ok(Err(reason)),
    };
    let last = match &bill.pay_by {
        Ok(day) => *day,
        Err(reason) => return Ok(Err(reason.clone())),
    };
    let Some(from) = last.next_day() else {
        return Ok(Err("the day is outside the supported calendar".to_owned()));
    };
    let mut parts = Vec::new();
    for s in bill.settled.iter().filter(|s| s.date > last) {
        match s.how {
            How::Paid if params.period.contains(s.date) => parts.push(Part {
                amount: s.amount,
                from,
                to: s.date,
                paid: true,
            }),
            How::Paid => {}
            How::Reduced => {
                return Ok(Err(format!(
                    "a debit note of {} reduces the bill after it was due, and whether interest \
                     ran on that part is not settled by the books",
                    s.date
                )));
            }
            How::Unclear => {
                return Ok(Err(format!(
                    "a voucher of {} that is neither a payment nor a debit note settles it, which \
                     does not say when the supplier was paid",
                    s.date
                )));
            }
        }
    }
    if !unpaid.is_zero() && params.as_of > last {
        if let Some((_, by)) = account.loose.first() {
            return Ok(Err(format!(
                "{by} is paid or debited to the supplier without a bill, so it may pay this one; \
                 set it against its bill"
            )));
        }
        parts.push(Part {
            amount: unpaid,
            from,
            to: params.as_of,
            paid: false,
        });
    }
    Ok(Ok(parts))
}

fn line(
    label: String,
    key: DrillKey,
    part: &Part,
    sums: Sums,
    months: u32,
    days: i64,
) -> ReportRow {
    let paid = if part.paid {
        Cell::Date(part.to)
    } else {
        Cell::Empty
    };
    ReportRow {
        key: Some(key),
        label,
        depth: 1,
        kind: RowKind::Bill,
        cells: sums.cells(
            Cell::Date(part.from),
            paid,
            Cell::Text(months.to_string()),
            Cell::Text(days.to_string()),
        ),
    }
}

fn refused_sums(reason: &str) -> Sums {
    Sums {
        late: Err(reason.to_owned()),
        interest: Err(reason.to_owned()),
    }
}

fn refused_row(label: String, key: DrillKey, reason: &str) -> ReportRow {
    let from = cell(
        "the day interest runs from",
        Err::<Date, String>(reason.to_owned()),
        Cell::Date,
    );
    ReportRow {
        key: Some(key),
        label,
        depth: 1,
        kind: RowKind::Bill,
        cells: refused_sums(reason).cells(from, Cell::Empty, Cell::Empty, Cell::Empty),
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]
mod tests {
    //! Provenance: `derived` from MSMED Act s.16 (read on India Code 2026-12-25), by hand.
    use ledgerly_core::Decimal;
    use time::macros::date;

    use super::*;

    /// Bank rate 6.5 percent from 1 April 2023: three times is 19.5 a year, 1.625 a month.
    fn rates(more: &[(Date, i64)]) -> BankRates {
        let first = BankRate {
            from: date!(2023 - 04 - 01),
            percent: Decimal::new(65, 1),
        };
        let more = more.iter().map(|(from, hundredths)| BankRate {
            from: *from,
            percent: Decimal::new(*hundredths, 2),
        });
        BankRates::new(std::iter::once(first).chain(more).collect()).unwrap()
    }

    const LAKH: Paise = Paise::new(10_000_000);

    #[test]
    fn each_whole_month_adds_a_twelfth_of_three_times_the_rate_on_the_sum_with_its_interest() {
        // 16 April to 15 June 2024 is two months; the third starts on 16 June, so on 20 June five
        // days of it (16, 17, 18, 19 and 20 June) are left over.
        //   1,00,000.00 x 1.625% = 1,625.00
        //   1,01,625.00 x 1.625% = 1,651.40625
        //   together 3,276.40625: whole paise 3,276.40
        let worked = interest(
            LAKH,
            date!(2024 - 04 - 16),
            date!(2024 - 06 - 20),
            &rates(&[]),
        );
        assert_eq!(
            worked,
            Interest {
                months: 2,
                amount: Ok(Paise::new(327_640)),
                days: 5,
            }
        );
    }

    #[test]
    fn a_month_is_whole_once_its_last_day_is_past() {
        // On 15 May the month from 16 April is on its last day: 30 days (15 of April, 15 of May).
        let r = rates(&[]);
        let on = |to| interest(LAKH, date!(2024 - 04 - 16), to, &r);
        assert_eq!(
            (
                on(date!(2024 - 05 - 15)).months,
                on(date!(2024 - 05 - 15)).days
            ),
            (0, 30)
        );
        assert_eq!(on(date!(2024 - 05 - 15)).amount, Ok(Paise::ZERO));
        assert_eq!(
            (
                on(date!(2024 - 05 - 16)).months,
                on(date!(2024 - 05 - 16)).days
            ),
            (1, 1)
        );
        assert_eq!(on(date!(2024 - 05 - 16)).amount, Ok(Paise::new(162_500)));
    }

    #[test]
    fn a_day_the_next_month_does_not_have_waits_for_that_month_to_be_over() {
        let start = date!(2024 - 01 - 31);
        assert_eq!(rest(start, 1), Some(date!(2024 - 03 - 01)));
        assert_eq!(rest(start, 2), Some(date!(2024 - 03 - 31)));
        assert_eq!(rest(date!(2024 - 12 - 16), 1), Some(date!(2025 - 01 - 16)));
    }

    #[test]
    fn a_rate_that_changes_inside_a_month_or_is_missing_is_refused() {
        let from = date!(2024 - 04 - 16);
        let to = date!(2024 - 06 - 16);
        // From 16 May the rate is 6.25: 1,625.00 for the first month, then 18.75 a year, 1.5625 a
        // month: 1,01,625.00 x 1.5625% = 1,587.890625; together 3,212.890625.
        let on_a_rest = rates(&[(date!(2024 - 05 - 16), 625)]);
        assert_eq!(
            interest(LAKH, from, to, &on_a_rest).amount,
            Ok(Paise::new(321_289))
        );
        let inside = rates(&[(date!(2024 - 05 - 20), 625)]);
        let why = interest(LAKH, from, to, &inside).amount.unwrap_err();
        assert!(why.contains("2024-05-20"), "{why}");
        // The same rate entered again is no change.
        let again = rates(&[(date!(2024 - 05 - 20), 650)]);
        assert_eq!(
            interest(LAKH, from, to, &again).amount,
            Ok(Paise::new(327_640))
        );
        let why = interest(LAKH, date!(2023 - 03 - 16), to, &rates(&[]))
            .amount
            .unwrap_err();
        assert!(why.contains("not recorded"), "{why}");
    }
}
