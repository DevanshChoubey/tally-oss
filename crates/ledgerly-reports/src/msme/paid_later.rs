//! MSME Deductions on Payment (round s111): what an earlier year could not deduct because it was
//! not paid to a micro or small supplier in time ([`super::year_end`]), and the chosen year deducts
//! because it was paid in it.
//!
//! # Sources, read 2026-12-25
//!
//! * Income-tax Act, 1961 s.43B(h), inserted by the Finance Act, 2023 s.13 from 1 April 2024
//!   (assessment year 2024-25), on India Code (<https://indiacode.gov.in/>, item 123456789/622094,
//!   file `2023-8.pdf`): "any sum payable by the assessee to a micro or small enterprise beyond
//!   the time-limit specified in section 15 of the Micro, Small and Medium Enterprises Development
//!   Act, 2006", which s.43B allows only in the previous year "in which such sum is actually paid".
//!   India Code has the 1961 Act only as first passed, so the opening words of s.43B are read in
//!   the reproduction named in [`super::year_end`].
//! * Income-tax Act, 2025 (30 of 2025) s.37(1) and (2)(g), for a year from 1 April 2026: such a
//!   sum "shall be allowed as a deduction ... only in the tax year in which such sums are actually
//!   paid irrespective of ... the tax year in which the liability was incurred". A sum of an earlier
//!   year is so allowed under the 2025 Act when it is paid under it; s.536 keeps what the 1961 Act
//!   did before, and reads an earlier tax year as the previous year of that Act. India Code does
//!   not have the 2025 Act yet: it is read in the Gazette copy ICAI hosts
//!   (<https://resource.cdn.icai.org/87647dtc-aps2139-inceome-tax-act-2025.pdf>). The Finance Act,
//!   2026 (4 of 2026, India Code item 123456789/622096) amends s.536 but not s.37.
//!
//! # How a bill is worked out
//!
//! The disallowance of the earlier year is worked out again from the vouchers, by the same rules as
//! its own report, and every payment voucher of the chosen year against the bill after it became
//! disallowed is a sum paid. Without GST each rupee paid is a rupee allowed. With GST taken as input
//! credit only the expense was disallowed, and the books do not say what part of a part payment
//! was for the GST: such a bill is worked out when the whole of it is paid in the one year.
//!
//! # Refused
//!
//! A bill paid in the year whose earlier disallowance the books leave open (an opening bill, MSME
//! details not recorded, dates in two years, and the other cases of [`super::year_end`]); a debit
//! in the year tied to no bill while the bill is unpaid; a settlement that is not a payment.

use std::collections::BTreeSet;

use ledgerly_core::{Date, DrCr, FinancialYear, LedgerId, Outcome, Paise, Period};
use ledgerly_model::{BaseVoucherKind, Books, MsmeHistory, Voucher};

use super::bills::{Account, Bill, How, accounts, counted, label};
use super::year_end::{
    ACT_2025, FIRST_YEAR, Place, YearEndInput, disallowed, place_in, unclear, unrecorded,
};
use super::{Figure, add, cell, check, columns, refused};
use crate::analysis::AnalysisKind;
use crate::{Cell, DrillKey, Report, ReportError, ReportParams, ReportRow, RowKind};

/// The report's title.
pub const TITLE: &str = "MSME Deductions on Payment";

const COLUMNS: [&str; 5] = [
    "Bill Date",
    "Year Not Deducted In",
    "Not Deducted Then",
    "Paid This Year",
    "Deducted This Year",
];

/// The money columns.
#[derive(Debug, Clone)]
struct Sums {
    then: Figure,
    paid: Figure,
    allowed: Figure,
}

impl Sums {
    const ZERO: Sums = Sums {
        then: Ok(Paise::ZERO),
        paid: Ok(Paise::ZERO),
        allowed: Ok(Paise::ZERO),
    };

    fn refused(reason: &str) -> Sums {
        Sums {
            then: Err(reason.to_owned()),
            paid: Err(reason.to_owned()),
            allowed: Err(reason.to_owned()),
        }
    }

    fn add(&mut self, other: &Sums) -> Result<(), ReportError> {
        add(&mut self.then, &other.then)?;
        add(&mut self.paid, &other.paid)?;
        add(&mut self.allowed, &other.allowed)
    }

    fn cells(self, date: Cell, year: Cell) -> Vec<Cell> {
        vec![
            date,
            year,
            cell("the sum not deducted then", self.then, Cell::Signed),
            cell("the sum paid this year", self.paid, Cell::Signed),
            cell("the sum deducted this year", self.allowed, Cell::Signed),
        ]
    }
}

/// The MSME Deductions on Payment of the financial year `params.period`. Enter on a bill opens its
/// voucher. A year still running holds the payments made so far.
///
/// `Unsupported` for a period that is not one whole financial year, a year that has not begun, or
/// a year before 2024-25, the first that can follow a disallowance.
///
/// # Errors
/// As [`super::dues::msme_dues`].
pub fn msme_paid_later(
    books: &Books,
    params: &ReportParams,
    input: &YearEndInput<'_>,
) -> Result<Outcome<Report>, ReportError> {
    check(params, &AnalysisKind::MsmePaidLater)?;
    if let Some(r) = refused(params, TITLE) {
        return Ok(r);
    }
    let year = params.period;
    let earlier = match earlier_years(year, input.today)? {
        Ok(years) => years,
        Err(reason) => return Ok(Outcome::unsupported(TITLE, reason)),
    };
    let vouchers = counted(books, input.today)?;
    let mut rows = Vec::new();
    let mut total = Sums::ZERO;
    for account in accounts(books, input.facts, input.today)? {
        let Some(history) = input.facts.get(&account.ledger.id) else {
            continue;
        };
        let work = Work {
            books,
            input,
            account: &account,
            history,
            year,
            earlier: &earlier,
        };
        let (sum, mut lines) = work.supplier(&vouchers)?;
        if lines.is_empty() {
            continue;
        }
        total.add(&sum)?;
        rows.push(row(
            DrillKey::Ledger(account.ledger.id),
            &account.ledger.name,
            RowKind::Ledger,
            [Cell::Empty, Cell::Empty],
            sum,
        ));
        rows.append(&mut lines);
    }
    let mut named = BTreeSet::new();
    for before in &earlier {
        for ledger in unrecorded(books, *before, input.facts)? {
            if !debited(&vouchers, ledger.id, year) || !named.insert(ledger.id) {
                continue;
            }
            let reason = format!(
                "{} was owed money at the end of an earlier year, was paid in this one and has no \
                 MSME details recorded; record its class, even if it is none",
                ledger.name
            );
            let sums = Sums::refused(&reason);
            total.add(&sums)?;
            let key = DrillKey::Ledger(ledger.id);
            let blank = [Cell::Empty, Cell::Empty];
            rows.push(row(key, &ledger.name, RowKind::Ledger, blank, sums));
        }
    }
    Ok(Outcome::Value(Report {
        title: TITLE.to_owned(),
        params: params.clone(),
        columns: columns(&COLUMNS),
        rows,
        totals: total.cells(Cell::Empty, Cell::Empty),
        notes: notes(year, input.today),
    }))
}

fn notes(year: Period, today: Date) -> Vec<String> {
    let act = if year.from() < ACT_2025 {
        "Income-tax Act, 1961, section 43B(h)"
    } else {
        "Income-tax Act, 2025, section 37(1) and (2)(g)"
    };
    let mut out = vec![
        format!(
            "{act}: a sum an earlier year could not deduct, because it was not paid to a micro or \
             small supplier by the last day to pay under MSMED Act, 2006, section 15, is deducted \
             in the year it is paid."
        ),
        "Worked out from the vouchers in these books. Check it against the sums the earlier \
         year's return did not deduct. Sums disallowed before these books began are not shown \
         unless they are opening bills."
            .to_owned(),
    ];
    if year.to() >= today {
        out.push("The year is not over: payments to date are shown.".to_owned());
    }
    out
}

/// The financial years before `year` whose sums it can deduct, latest last; or why there are none.
fn earlier_years(year: Period, today: Date) -> Result<Result<Vec<Period>, String>, ReportError> {
    if FinancialYear::containing(year.from())?.period()? != year {
        return Ok(Err(
            "the deductions are worked out for one whole financial year; choose the year"
                .to_owned(),
        ));
    }
    if year.from() > today {
        return Ok(Err(format!(
            "the year has not begun; it starts on {}",
            year.from()
        )));
    }
    let mut out = Vec::new();
    let mut from = FIRST_YEAR;
    while from < year.from() {
        let one = FinancialYear::containing(from)?.period()?;
        out.push(one);
        let Some(next) = one.to().next_day() else {
            break;
        };
        from = next;
    }
    if out.is_empty() {
        return Ok(Err(
            "section 43B(h) applies from the financial year 2023-24, so the first year with such a \
             deduction is 2024-25"
                .to_owned(),
        ));
    }
    Ok(Ok(out))
}

fn row(key: DrillKey, label: &str, kind: RowKind, lead: [Cell; 2], sums: Sums) -> ReportRow {
    let [date, year] = lead;
    ReportRow {
        key: Some(key),
        label: label.to_owned(),
        depth: u8::from(kind == RowKind::Bill),
        kind,
        cells: sums.cells(date, year),
    }
}

/// Whether `vouchers` debit `ledger` in `year`.
fn debited(vouchers: &[(BaseVoucherKind, &Voucher)], ledger: LedgerId, year: Period) -> bool {
    vouchers.iter().any(|(_, v)| {
        year.contains(v.date)
            && v.ledger_lines
                .iter()
                .any(|l| l.ledger == ledger && l.amount.side == DrCr::Dr)
    })
}

/// A financial year as "2024-25".
fn year_name(year: Period) -> String {
    format!(
        "{}-{:02}",
        year.from().year(),
        year.to().year().rem_euclid(100)
    )
}

/// One bill's answer: the year it was disallowed in and the sums; `None` when the chosen year
/// deducts nothing for it; or why it cannot be told.
type Allowed = Result<Option<(Period, Sums)>, String>;

/// What one supplier's bills are worked out from.
struct Work<'a> {
    books: &'a Books,
    input: &'a YearEndInput<'a>,
    account: &'a Account<'a>,
    history: &'a MsmeHistory,
    year: Period,
    earlier: &'a [Period],
}

impl Work<'_> {
    fn supplier(
        &self,
        vouchers: &[(BaseVoucherKind, &Voucher)],
    ) -> Result<(Sums, Vec<ReportRow>), ReportError> {
        let account = self.account;
        let ledger = DrillKey::Ledger(account.ledger.id);
        let mut sum = Sums::ZERO;
        let mut rows = Vec::new();
        if let Some(fault) = &account.fault {
            if debited(vouchers, account.ledger.id, self.year) {
                let sums = Sums::refused(fault);
                sum.add(&sums)?;
                let blank = [Cell::Empty, Cell::Empty];
                rows.push(row(
                    ledger,
                    &account.ledger.name,
                    RowKind::Bill,
                    blank,
                    sums,
                ));
            }
            return Ok((sum, rows));
        }
        for bill in &account.bills {
            let (year, sums) = match self.bill(bill)? {
                Ok(None) => continue,
                Ok(Some((year, sums))) => (Cell::Text(year_name(year)), sums),
                Err(reason) => (
                    Cell::Empty,
                    Sums::refused(&format!("bill {}: {reason}", bill.name)),
                ),
            };
            sum.add(&sums)?;
            let key = bill
                .voucher
                .map_or(ledger.clone(), |v| DrillKey::Voucher(v.id));
            let lead = [Cell::Date(bill.date), year];
            rows.push(row(key, &bill.name, RowKind::Bill, lead, sums));
        }
        if self.loose().is_some() {
            for (v, _) in account
                .unbilled
                .iter()
                .filter(|(v, _)| self.earlier.iter().any(|y| y.contains(v.date)))
            {
                let sums = Sums::refused(&format!(
                    "voucher {} credits the supplier without naming a bill (a New Ref), so its \
                     payment cannot be followed",
                    label(v)
                ));
                sum.add(&sums)?;
                let blank = [Cell::Empty, Cell::Empty];
                let key = DrillKey::Voucher(v.id);
                rows.push(row(key, &label(v), RowKind::Bill, blank, sums));
            }
        }
        Ok((sum, rows))
    }

    /// What debits the supplier in the chosen year without paying a bill, if anything.
    fn loose(&self) -> Option<&str> {
        self.account
            .loose
            .iter()
            .find(|(d, _)| self.year.contains(*d))
            .map(|(_, by)| by.as_str())
    }

    fn bill(&self, bill: &Bill<'_>) -> Result<Allowed, ReportError> {
        let settled = bill.settled.iter().any(|s| self.year.contains(s.date));
        if !settled && self.loose().is_none() {
            return Ok(Ok(None));
        }
        // Paid by its last day to pay: no year could not deduct it.
        if let Ok(last) = &bill.pay_by
            && bill.unpaid_on(*last)? == Ok(Paise::ZERO)
        {
            return Ok(Ok(None));
        }
        for before in self.earlier {
            let place = match place_in(bill, *before) {
                Place::Outside => continue,
                Place::Inside(v) => Ok(v),
                Place::Unsettled(reason) => Err(reason),
            };
            let (books, input) = (self.books, self.input);
            let worked = disallowed(
                books,
                before.to(),
                input,
                self.account,
                self.history,
                bill,
                place,
            )?;
            return match worked {
                Ok(None) => continue,
                Err(reason) => Ok(Err(reason)),
                Ok(Some((late, part))) => Ok(self
                    .paid(bill, *before, late, part)?
                    .map(|sums| sums.map(|s| (*before, s)))),
            };
        }
        Ok(Ok(None))
    }

    /// The chosen year's deduction for `bill`, of which `late` was unpaid when `part` of it was
    /// disallowed in the year `before`; `None` when nothing was paid on it in the chosen year.
    fn paid(
        &self,
        bill: &Bill<'_>,
        before: Period,
        late: Paise,
        part: Paise,
    ) -> Result<Result<Option<Sums>, String>, ReportError> {
        // `disallowed` judged what was unpaid on the later of these two days.
        let since = bill
            .pay_by
            .as_ref()
            .map_or(before.to(), |last| before.to().max(*last));
        let mut paid = Paise::ZERO;
        for s in &bill.settled {
            if s.date <= since || s.date > self.year.to() {
                continue;
            }
            if s.how != How::Paid {
                return Ok(Err(unclear(self.books, s)));
            }
            if self.year.contains(s.date) {
                paid = paid.checked_add(s.amount)?;
            }
        }
        let left = match bill.unpaid_on(self.year.to())? {
            Ok(left) => left,
            Err(reason) => return Ok(Err(reason)),
        };
        if !left.is_zero()
            && let Some(by) = self.loose()
        {
            return Ok(Err(format!(
                "{by} is paid or debited to the supplier without a bill, so it may pay this one; \
                 set it against its bill"
            )));
        }
        if paid.is_zero() {
            return Ok(Ok(None));
        }
        let allowed = if part == late {
            paid
        } else if paid == late {
            part
        } else {
            return Ok(Err(
                "it was not paid in full in this one year, and the books do not say how much of \
                 the payment was for the GST"
                    .to_owned(),
            ));
        };
        Ok(Ok(Some(Sums {
            then: Ok(part),
            paid: Ok(paid),
            allowed: Ok(allowed),
        })))
    }
}
