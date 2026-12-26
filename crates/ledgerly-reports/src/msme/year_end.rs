//! MSME Year-end Disallowance (round s110): what a closed year may not deduct because it is owed
//! to a micro or small supplier and was not paid in the time MSMED Act s.15 gives.
//!
//! # Sources
//!
//! * Income-tax Act, 1961 s.43B(h), from assessment year 2024-25 (financial year 2023-24): a
//!   deduction otherwise allowable for "any sum payable by the assessee to a micro or small
//!   enterprise beyond the time limit specified in section 15" of the MSMED Act is allowed only in
//!   the year the sum is actually paid; the proviso for payment by the due date of the return does
//!   not apply to clause (h). Read from ICAI's exposure draft of the Guidance Note on Tax Audit,
//!   paragraphs 42.1 to 42.31 and 46
//!   (<https://resource.cdn.icai.org/93172dtc-aps5776-exposure-draft.pdf>, read 2026-12-21; a
//!   reproduction, the official copy could not be opened).
//! * Income-tax Act, 2025 s.37(1), (2)(g) and (3), the same rule for a tax year beginning on or
//!   after 1 April 2026: the Gazette copy ICAI hosts
//!   (<https://resource.cdn.icai.org/87647dtc-aps2139-inceome-tax-act-2025.pdf>, read 2026-12-21).
//!   ICAI's study material works the case of a payment after the year ends but within s.15: allowed
//!   in the year (<https://resource.cdn.icai.org/93398bos-aps5909-ch3u3.pdf>, read 2026-12-21).
//!
//! So a sum is disallowed when it is unpaid on the last day of the year and was not paid by its
//! last day under s.15 either (paragraph 42.26), and only so far as it was claimed as a deduction:
//! not the dues for capital goods (paragraph 42.25), and not GST taken as input credit.
//!
//! # Tax deducted at source
//!
//! A bill entered with tax deducted owes the supplier the bill less the tax, and only that sum is
//! "payable by the assessee to a micro or small enterprise"; the tax is not disallowed under this
//! rule. The Acts say the tax is no longer owed to the supplier:
//!
//! * 1961 Act, s.198: sums deducted are, "for the purpose of computing the income of an assessee",
//!   "deemed to be income received"; s.205: the supplier "shall not be called upon to pay the tax
//!   himself to the extent to which tax has been deducted from that income". Read in ICAI's study
//!   material, paragraphs 13.6.1 and 13.6.9
//!   (<https://resource.cdn.icai.org/88894bos-aps2299-m3-ch13.pdf>, read 2026-12-21; a
//!   reproduction).
//! * 2025 Act, ss.396(a) and 401, the same two rules, in the Gazette copy above.
//!
//! The tax is deducted from the supplier's income, not from the GST charged beside it (Circular
//! No. 23/2017 of 19 July 2017, as the same study material sets it out), so what a wholly unpaid
//! bill claimed and still owes is the expense less the tax deducted. Tax that is deducted but not
//! paid over, or not deducted, has limits of its own (1961 Act s.40(a)(ia)), not worked out here.
//! Only tax credited in the bill's own voucher is read this way: a later journal that moves tax
//! out of the supplier's account is refused, and the reason names the tax.
//!
//! # Refused, naming the bill
//!
//! Every other case: see `disallowed`. The total is refused while any bill is, and while a
//! creditor of the year still owed money has no MSME details recorded, since it could be one.
//!
//! # Not in the report
//!
//! Sums of an earlier year now allowed because they were paid in this one ([`super::paid_later`]
//! has them); suppliers kept outside
//! Sundry Creditors with no details recorded; other limits on the same expense; a business that
//! keeps its books on the cash basis, to which s.43B does not apply (paragraph 42.16).

use std::collections::BTreeMap;

use ledgerly_core::{Date, DrCr, FinancialYear, LedgerId, Outcome, Paise, Period};
use ledgerly_model::{
    Books, Ledger, MsmeHistory, ReservedGroup, ReservedLedger, TaxLedgerKind, Voucher,
};
use time::macros::date;

use super::bills::{
    Account, Bill, How, Settlement, accounts, counted, label, moved, without_facts,
};
use super::law::{Cover, cover};
use super::{Figure, SupplierFacts, add, cell, check, columns, refused};
use crate::analysis::AnalysisKind;
use crate::cash_flow::under;
use crate::{Cell, DrillKey, Report, ReportError, ReportParams, ReportRow, RowKind};

/// The report's title.
pub const TITLE: &str = "MSME Year-end Disallowance";

const COLUMNS: [&str; 6] = [
    "Bill Date",
    "Accepted On",
    "Last Day to Pay",
    "Bill Amount",
    "Not Paid in Time",
    "Disallowed",
];

/// The first day of the first year s.43B(h) applies to.
pub(super) const FIRST_YEAR: Date = date!(2023 - 04 - 01);

/// The first day of the first tax year of the Income-tax Act, 2025 (s.1(3)).
pub(super) const ACT_2025: Date = date!(2026 - 04 - 01);

/// Reads the input tax credit claimable on a purchase; the GST engine is not a dependency of the
/// reports, so the caller passes it.
pub type CreditOf<'a> = dyn Fn(&Voucher) -> Outcome<Paise> + 'a;

/// What the report reads besides the books.
pub struct YearEndInput<'a> {
    /// The recorded facts of the suppliers.
    pub facts: &'a SupplierFacts,
    /// The day the report is run: the year must have closed before it, and a bill whose time is
    /// still running on it is refused.
    pub today: Date,
    /// The input tax credit claimable on a purchase.
    pub credit: &'a CreditOf<'a>,
}

/// The MSME Year-end Disallowance of the financial year `params.period`. Enter on a bill opens
/// its voucher.
///
/// `Unsupported` for a period that is not one whole financial year, a year that has not closed,
/// or a year before 2023-24.
///
/// # Errors
/// As [`super::dues::msme_dues`].
pub fn msme_year_end(
    books: &Books,
    params: &ReportParams,
    input: &YearEndInput<'_>,
) -> Result<Outcome<Report>, ReportError> {
    check(params, &AnalysisKind::MsmeYearEnd)?;
    if let Some(r) = refused(params, TITLE) {
        return Ok(r);
    }
    if let Some(reason) = not_a_closed_year(params.period, input.today)? {
        return Ok(Outcome::unsupported(TITLE, reason));
    }
    let mut rows = Vec::new();
    let mut total: Sums = Sums::ZERO;
    for account in accounts(books, input.facts, input.today)? {
        let Some(history) = input.facts.get(&account.ledger.id) else {
            continue;
        };
        let (sums, mut lines) = supplier(books, params.period, input, &account, history)?;
        if lines.is_empty() {
            continue;
        }
        total.add(&sums)?;
        rows.push(row(
            DrillKey::Ledger(account.ledger.id),
            &account.ledger.name,
            RowKind::Ledger,
            [Cell::Empty, Cell::Empty, Cell::Empty],
            sums,
        ));
        rows.append(&mut lines);
    }
    for ledger in unrecorded(books, params.period, input.facts)? {
        let reason = format!(
            "{} is owed money at the end of the year and has no MSME details recorded; record its \
             class, even if it is none",
            ledger.name
        );
        let sums = Sums::refused(Err(reason.clone()), &reason);
        total.add(&sums)?;
        rows.push(row(
            DrillKey::Ledger(ledger.id),
            &ledger.name,
            RowKind::Ledger,
            [Cell::Empty, Cell::Empty, Cell::Empty],
            sums,
        ));
    }
    Ok(Outcome::Value(Report {
        title: TITLE.to_owned(),
        params: params.clone(),
        columns: columns(&COLUMNS),
        rows,
        totals: total.cells([Cell::Empty, Cell::Empty, Cell::Empty]),
        notes: notes(params.period.from()),
    }))
}

fn notes(year_start: Date) -> Vec<String> {
    let act = if year_start < ACT_2025 {
        "Income-tax Act, 1961, section 43B(h)"
    } else {
        "Income-tax Act, 2025, section 37(2)(g)"
    };
    vec![
        format!(
            "{act}: what was claimed as an expense of the year, was unpaid on its last day and was \
             not paid by the last day to pay under MSMED Act, 2006, section 15, is deducted only \
             in the year it is paid. Payment before the return is filed does not help."
        ),
        "Not shown: sums of an earlier year paid in this one and so deducted in it, creditors kept \
         outside Sundry Creditors with no MSME details recorded, and other limits on the same \
         expenses. Section 43B does not apply to books kept on the cash basis."
            .to_owned(),
    ]
}

/// Why `period` is not a closed financial year the rule applies to, if it is not.
fn not_a_closed_year(period: Period, today: Date) -> Result<Option<String>, ReportError> {
    let whole = FinancialYear::containing(period.from())?.period()?;
    Ok(if whole != period {
        Some("the disallowance is worked out for one whole financial year; choose the year".into())
    } else if period.to() >= today {
        Some(format!(
            "the year ends on {}; the disallowance is worked out once it has closed",
            period.to()
        ))
    } else if period.from() < FIRST_YEAR {
        Some("section 43B(h) applies from the financial year 2023-24".into())
    } else {
        None
    })
}

/// The money columns.
#[derive(Debug, Clone)]
struct Sums {
    amount: Figure,
    late: Figure,
    disallowed: Figure,
}

impl Sums {
    const ZERO: Sums = Sums {
        amount: Ok(Paise::ZERO),
        late: Ok(Paise::ZERO),
        disallowed: Ok(Paise::ZERO),
    };

    fn refused(amount: Figure, reason: &str) -> Sums {
        Sums {
            amount,
            late: Err(reason.to_owned()),
            disallowed: Err(reason.to_owned()),
        }
    }

    fn add(&mut self, other: &Sums) -> Result<(), ReportError> {
        add(&mut self.amount, &other.amount)?;
        add(&mut self.late, &other.late)?;
        add(&mut self.disallowed, &other.disallowed)
    }

    fn cells(self, dates: [Cell; 3]) -> Vec<Cell> {
        let mut out = Vec::from(dates);
        out.push(cell("the bill amount", self.amount, Cell::Signed));
        out.push(cell("the amount not paid in time", self.late, Cell::Signed));
        out.push(cell("the disallowance", self.disallowed, Cell::Signed));
        out
    }
}

fn row(key: DrillKey, label: &str, kind: RowKind, dates: [Cell; 3], sums: Sums) -> ReportRow {
    ReportRow {
        key: Some(key),
        label: label.to_owned(),
        depth: u8::from(kind == RowKind::Bill),
        kind,
        cells: sums.cells(dates),
    }
}

/// The creditors with no recorded facts that were credited in the year and are owed money at its
/// end.
pub(super) fn unrecorded<'a>(
    books: &'a Books,
    year: Period,
    facts: &SupplierFacts,
) -> Result<Vec<&'a Ledger>, ReportError> {
    let vouchers = counted(books, year.to())?;
    let credited = moved(&vouchers, DrCr::Cr, |d| year.contains(d));
    let mut ledgers = without_facts(books, facts, |l| Ok(credited.contains(&l.id)))?;
    let mut balances = BTreeMap::new();
    for l in &ledgers {
        balances.insert(l.id, l.opening.to_signed()?);
    }
    for line in vouchers.iter().flat_map(|(_, v)| &v.ledger_lines) {
        if let Some(balance) = balances.get_mut(&line.ledger) {
            *balance = balance.checked_add(line.amount.to_signed()?)?;
        }
    }
    ledgers.retain(|l| balances.get(&l.id).is_some_and(|b| b.is_negative()));
    Ok(ledgers)
}

/// The rows of one supplier and their sums: the bills with a sum not paid in time, and those that
/// cannot be worked out.
fn supplier(
    books: &Books,
    year: Period,
    input: &YearEndInput<'_>,
    account: &Account<'_>,
    history: &MsmeHistory,
) -> Result<(Sums, Vec<ReportRow>), ReportError> {
    let mut sum = Sums::ZERO;
    let mut rows = Vec::new();
    let ledger_key = DrillKey::Ledger(account.ledger.id);
    let mut push = |key, label: &str, dates, sums: Sums| -> Result<(), ReportError> {
        sum.add(&sums)?;
        rows.push(row(key, label, RowKind::Bill, dates, sums));
        Ok(())
    };
    let blank = || [Cell::Empty, Cell::Empty, Cell::Empty];
    if let Some(fault) = &account.fault {
        let sums = Sums::refused(Err(fault.clone()), fault);
        push(ledger_key.clone(), &account.ledger.name, blank(), sums)?;
    }
    for bill in &account.bills {
        let place = match place_in(bill, year) {
            Place::Outside => continue,
            Place::Inside(v) => Ok(v),
            Place::Unsettled(reason) => Err(reason),
        };
        let worked = disallowed(books, year.to(), input, account, history, bill, place)?;
        let sums = match worked {
            Ok(None) => continue,
            Ok(Some((late, part))) => Sums {
                amount: Ok(bill.amount),
                late: Ok(late),
                disallowed: Ok(part),
            },
            Err(reason) => Sums::refused(Ok(bill.amount), &format!("bill {}: {reason}", bill.name)),
        };
        let key = bill
            .voucher
            .map_or(ledger_key.clone(), |v| DrillKey::Voucher(v.id));
        let dates = [
            Cell::Date(bill.date),
            cell("the day of acceptance", bill.accepted.clone(), Cell::Date),
            cell("the last day to pay", bill.pay_by.clone(), Cell::Date),
        ];
        push(key, &bill.name, dates, sums)?;
    }
    for (v, amount) in account
        .unbilled
        .iter()
        .filter(|(v, _)| year.contains(v.date))
    {
        let reason = format!(
            "voucher {} credits the supplier without naming a bill (a New Ref), so its payment \
             cannot be followed",
            label(v)
        );
        let sums = Sums::refused(Ok(*amount), &reason);
        push(DrillKey::Voucher(v.id), &label(v), blank(), sums)?;
    }
    Ok((sum, rows))
}

/// Whether a bill is an expense of the year.
pub(super) enum Place<'a> {
    /// Entered, invoiced and accepted in the year.
    Inside(&'a Voucher),
    /// None of them is in the year.
    Outside,
    /// Some are and some are not, or an opening bill is dated in the year.
    Unsettled(String),
}

pub(super) fn place_in<'a>(bill: &Bill<'a>, year: Period) -> Place<'a> {
    let Some(v) = bill.voucher else {
        return if year.contains(bill.date) {
            Place::Unsettled(
                "it is an opening bill of this year, entered before these books begin".to_owned(),
            )
        } else {
            Place::Outside
        };
    };
    let days = [Some(v.date), v.reference_date, v.rare.acceptance_date];
    let inside = |d: &Date| year.contains(*d);
    if days.iter().flatten().all(inside) {
        Place::Inside(v)
    } else if days.iter().flatten().any(inside) {
        Place::Unsettled(
            "its voucher date, invoice date and day of acceptance are not all in the year, so the \
             year the sum became payable in is not settled by the books"
                .to_owned(),
        )
    } else {
        Place::Outside
    }
}

/// The sum of `bill` not paid in time and the part of it disallowed; `None` when nothing is; or
/// why the Act's words and the books do not settle it.
pub(super) type Worked = Result<Option<(Paise, Paise)>, String>;

/// Works out one bill of the year.
///
/// A bill paid in full by the last day of the year is outside the rule whatever its cover. What
/// is left is refused when: `place` says the bill's year is not settled; the bill's cover, day of acceptance or last day to pay is not known;
/// the supplier's cover changes before the last day that counts; the time to pay had not run out
/// when the report was run; the bill is settled by something other than a payment, or partly by a
/// debit note; the supplier holds a payment tied to no bill; or the bill's lines do not say what
/// part of the unpaid sum was claimed ([`claimed`]).
pub(super) fn disallowed(
    books: &Books,
    year_end: Date,
    input: &YearEndInput<'_>,
    account: &Account<'_>,
    history: &MsmeHistory,
    bill: &Bill<'_>,
    place: Result<&Voucher, String>,
) -> Result<Worked, ReportError> {
    let not_covered = bill.cover == Cover::Not;
    if not_covered && changes(history, bill, year_end).is_none() {
        return Ok(Ok(None));
    }
    if let Some(s) = bill
        .settled
        .iter()
        .find(|s| s.how == How::Unclear && s.date <= year_end)
    {
        return Ok(Err(unclear(books, s)));
    }
    let at_end = match bill.unpaid_on(year_end)? {
        Ok(left) => left,
        Err(reason) => return Ok(Err(reason)),
    };
    if at_end.is_zero() {
        return Ok(Ok(None));
    }
    let v = match place {
        Ok(v) => v,
        Err(reason) => return Ok(Err(reason)),
    };
    let counts_to = match (&bill.pay_by, not_covered) {
        (_, true) => year_end,
        (Ok(day), false) => year_end.max(*day),
        (Err(reason), false) => return Ok(Err(reason.clone())),
    };
    if let Some(reason) = changes(history, bill, counts_to) {
        return Ok(Err(reason));
    }
    if let Some(s) = bill
        .settled
        .iter()
        .find(|s| s.how != How::Paid && (s.how == How::Reduced || s.date <= counts_to))
    {
        return Ok(Err(if s.how == How::Reduced {
            format!(
                "a debit note of {} reduces it, and which part of what is left was claimed is not \
                 settled by the books",
                s.date
            )
        } else {
            unclear(books, s)
        }));
    }
    let left = match bill.unpaid_on(counts_to)? {
        Ok(left) => left,
        Err(reason) => return Ok(Err(reason)),
    };
    if left.is_zero() {
        return Ok(Ok(None));
    }
    if counts_to >= input.today {
        return Ok(Err(format!(
            "it can still be paid in time, until {counts_to}; run the report after that day"
        )));
    }
    if let Some((_, by)) = account.loose.iter().find(|(d, _)| *d <= counts_to) {
        return Ok(Err(format!(
            "{by} is paid or debited to the supplier without a bill, so it may pay this one; set \
             it against its bill"
        )));
    }
    Ok(claimed(books, input, account.ledger.id, bill, v, left)?
        .map(|part| (!part.is_zero()).then_some((left, part))))
}

/// Why `s`, neither a payment nor a debit note, does not settle its bill for certain.
pub(super) fn unclear(books: &Books, s: &Settlement) -> String {
    let day = s.date;
    let takes_tax = books.vouchers.get(&s.voucher).is_some_and(|v| {
        v.ledger_lines.iter().any(|line| {
            line.amount.side == DrCr::Cr
                && books
                    .masters
                    .ledgers
                    .get(&line.ledger)
                    .is_some_and(|l| matches!(sort_of(books, l), Sort::Tds))
        })
    });
    if takes_tax {
        return format!(
            "TDS on it is entered by a separate voucher of {day}, not in the bill's own; enter the \
             tax deducted at source in the bill's voucher"
        );
    }
    format!(
        "a voucher of {day} that is neither a payment nor a debit note settles it, and whether \
         that is payment is not settled by the books"
    )
}

/// Why the supplier's cover is not one from acceptance to `until`, if it is not.
fn changes(history: &MsmeHistory, bill: &Bill<'_>, until: Date) -> Option<String> {
    let accepted = bill.accepted.as_ref().ok()?;
    let covered = |c: &Cover| matches!(c, Cover::Covered(_));
    let at_first = covered(&bill.cover);
    history
        .facts()
        .iter()
        .filter(|f| f.from > *accepted && f.from <= until)
        .find(|f| covered(&cover(history, f.from)) != at_first)
        .map(|f| {
            format!(
                "the supplier's class or trade changes on {}, after the bill was accepted, and \
                 which one the Act means is not settled",
                f.from
            )
        })
}

/// The part of `left`, the unpaid sum of `bill`, that the year claimed as an expense, or why the
/// voucher does not say.
///
/// The voucher's other lines are sorted by what they are: expense (purchases, direct and indirect
/// expenses, the invoice round-off), GST, tax deducted at source, or a fixed asset. The tax deducted
/// is not owed to the supplier, so it is in neither `left` nor the answer. With no GST and only expense the whole
/// of `left` was claimed. With GST, all of it taken as input credit, the claimed part of a bill
/// not paid at all is what it owes less the GST; a part-payment does not say which part it paid. A
/// bill for fixed assets alone claimed nothing.
fn claimed(
    books: &Books,
    input: &YearEndInput<'_>,
    supplier: LedgerId,
    bill: &Bill<'_>,
    v: &Voucher,
    left: Paise,
) -> Result<Figure, ReportError> {
    if v.reverse_charge {
        return Ok(Err(
            "it is under reverse charge, whose tax is not owed to the supplier".to_owned(),
        ));
    }
    let mut credited = Paise::ZERO;
    let (mut expense, mut tax, mut asset) = (Paise::ZERO, Paise::ZERO, Paise::ZERO);
    let mut deducted = Paise::ZERO;
    for line in &v.ledger_lines {
        let amount = line.amount.to_signed()?;
        if line.ledger == supplier {
            credited = credited.checked_sub(amount)?;
            continue;
        }
        let ledger =
            books
                .masters
                .ledgers
                .get(&line.ledger)
                .ok_or_else(|| ReportError::NotFound {
                    what: format!("ledger {} named by voucher {}", line.ledger.0, v.id.0),
                })?;
        match sort_of(books, ledger) {
            Sort::Expense => expense = expense.checked_add(amount)?,
            Sort::Gst => tax = tax.checked_add(amount)?,
            Sort::Asset if line.amount.side == DrCr::Dr => asset = asset.checked_add(amount)?,
            // Kept back from the supplier, so `left` holds none of it.
            Sort::Tds if line.amount.side == DrCr::Cr => {
                deducted = deducted.checked_sub(amount)?;
            }
            Sort::Tds | Sort::Asset | Sort::Other => {
                return Ok(Err(format!(
                    "its voucher also posts to {}, which is not an expense, GST, tax deducted at \
                     source or a fixed asset bought",
                    ledger.name
                )));
            }
        }
    }
    if credited != bill.amount {
        return Ok(Err(
            "it is not the whole of what its voucher owes the supplier".to_owned(),
        ));
    }
    if expense.is_zero() && !asset.is_zero() {
        return Ok(Ok(Paise::ZERO));
    }
    if !asset.is_zero() || expense.checked_sub(deducted)?.is_negative() {
        return Ok(Err(
            "its voucher holds both an expense and a fixed asset, or a negative expense, or \
             more tax deducted at source than expense"
                .to_owned(),
        ));
    }
    if tax.is_zero() {
        return Ok(Ok(left));
    }
    match (input.credit)(v) {
        Outcome::Unsupported(u) => return Ok(Err(u.reason)),
        Outcome::Value(credit) if credit != tax => {
            return Ok(Err(
                "not all of its GST is input credit, so part of the GST is itself a cost"
                    .to_owned(),
            ));
        }
        Outcome::Value(_) => {}
    }
    if left != bill.amount {
        return Ok(Err(
            "it is paid in part, and the books do not say how much of the payment was for the GST"
                .to_owned(),
        ));
    }
    Ok(Ok(left.checked_sub(tax)?))
}

/// What a line of a supplier's bill is.
enum Sort {
    Expense,
    Gst,
    /// Tax deducted at source.
    Tds,
    Asset,
    Other,
}

fn sort_of(books: &Books, ledger: &Ledger) -> Sort {
    if ledger.reserved == Some(ReservedLedger::InvoiceRounding)
        || under(
            books,
            ledger.group,
            &[
                ReservedGroup::PurchaseAccounts,
                ReservedGroup::DirectExpenses,
                ReservedGroup::IndirectExpenses,
            ],
        )
    {
        return Sort::Expense;
    }
    if under(books, ledger.group, &[ReservedGroup::FixedAssets]) {
        return Sort::Asset;
    }
    match ledger.tax.as_ref().map(|t| t.kind) {
        Some(
            TaxLedgerKind::Cgst
            | TaxLedgerKind::Sgst
            | TaxLedgerKind::Utgst
            | TaxLedgerKind::Igst
            | TaxLedgerKind::Cess,
        ) => Sort::Gst,
        Some(TaxLedgerKind::Tds) => Sort::Tds,
        Some(TaxLedgerKind::Tcs | TaxLedgerKind::Other) | None => Sort::Other,
    }
}
