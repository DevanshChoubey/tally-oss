//! What a stat payment's challan deposits: whole rupees, with any interest and fee (round s110).
//!
//! The statement's file formats take the challan's tax, interest, fee and total with "no
//! fractional portion" (Form 140 CD fields 9, 10 and 12, Form 26Q CD fields 22 to 27 and 39;
//! tinpan.proteantech.in/downloads/e-tds/, read 2026-12-21), while each deduction is worked to the
//! paisa and its row may carry paise (DD fields 24 and 25). A challan must cover its rows, so the
//! least whole-rupee deposit that does is the tax raised to the next rupee, and the difference is
//! the deductor's own cost, debited to a ledger the user names. Income-tax Act 2025 s.516 rounds
//! "any amount payable ... under this Act" to the nearest ten rupees; whether that reaches each
//! deposit of tax deducted is not said there, and a deposit rounded down by it would not cover
//! its rows, so it is not applied.
//!
//! Interest and fee are what the challan shows, typed by the user and debited to a ledger of the
//! user's; the engine shows what s.398(3)(a)(ii) comes to ([`late_payment_interest`]) and never
//! enters it by itself. A statement is refused while a late payment has no answer about interest.

use ledgerly_core::{Date, DrCr, LedgerId, Outcome, Paise, SignedAmount, VoucherId};
use ledgerly_model::{Books, LedgerLine, Voucher};
use ledgerly_tds::late_payment_interest;
use serde::{Deserialize, Serialize};

use super::payment::{
    CHALLAN_KEY, Challan, CoveredDeduction, PendingDeduction, challan_json, deductions, duty_map,
    plain_line, stored_challan,
};
use crate::command::Command;
use crate::error::ApiError;
use crate::facade::Api;

/// What a deposit holds beside the tax, and the ledgers it is debited to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepositDetails {
    /// The ledger debited with what raises the tax to a whole rupee.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounding_ledger: Option<LedgerId>,
    /// Interest on the challan, whole rupees. `None`: not answered; zero is an answer (none was
    /// due, or it was paid by another challan).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interest: Option<Paise>,
    /// Late-filing fee on the challan, whole rupees; `None` is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fee: Option<Paise>,
    /// The ledger debited with the interest and the fee.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charges_ledger: Option<LedgerId>,
}

/// The deposit of a challan in full.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DepositSums {
    /// The tax of the deductions paid.
    pub tax: Paise,
    /// What raises it to a whole rupee.
    pub rounding: Paise,
    /// Interest.
    pub interest: Paise,
    /// Fee.
    pub fee: Paise,
    /// All of it, as the bank pays it.
    pub total: Paise,
}

/// What the deductions one payment covers come to in interest, when it is late.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LateDeposit {
    /// The tax deposited after its due date.
    pub tax: Paise,
    /// Interest with months counted from the day of deduction, and by calendar months touched;
    /// refused when the Act's text for a deduction was not read.
    pub interest: Outcome<LateInterestTotal>,
}

/// The interest of a late payment by the two counts of months in use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct LateInterestTotal {
    /// Months counted from the day of deduction.
    pub from_day: Paise,
    /// Calendar months touched.
    pub by_calendar: Paise,
}

impl LateDeposit {
    /// The sentence that tells the user what is due.
    #[must_use]
    pub fn text(&self) -> String {
        let tax = self.tax.to_rupees();
        match &self.interest {
            Outcome::Unsupported(u) => format!(
                "tax of {tax} is paid after its due date; the interest on it is not worked out: {}",
                u.reason
            ),
            Outcome::Value(i) if i.from_day == i.by_calendar => format!(
                "tax of {tax} is paid after its due date; interest at 1.5% a month (s.398(3)) \
                 comes to {}",
                i.from_day.to_rupees()
            ),
            Outcome::Value(i) => format!(
                "tax of {tax} is paid after its due date; interest at 1.5% a month (s.398(3)) \
                 comes to {} counting months from the day of deduction, and {} counting each \
                 calendar month touched, as the department's processing cell does",
                i.from_day.to_rupees(),
                i.by_calendar.to_rupees()
            ),
        }
    }
}

fn add(a: Paise, b: Paise) -> Result<Paise, ApiError> {
    Ok(a.checked_add(b).map_err(ledgerly_tds::TdsError::from)?)
}

fn sub(a: Paise, b: Paise) -> Result<Paise, ApiError> {
    Ok(a.checked_sub(b).map_err(ledgerly_tds::TdsError::from)?)
}

fn tax_of(covers: &[CoveredDeduction]) -> Result<Paise, ApiError> {
    covers.iter().try_fold(Paise::ZERO, |t, c| add(t, c.amount))
}

/// What raises `tax` to a whole rupee (nil when it is one).
fn to_next_rupee(tax: Paise) -> Paise {
    Paise::new((100 - tax.get().rem_euclid(100)).rem_euclid(100))
}

/// The deposit `challan` stands for. A payment posted before round s110 has no details: its tax
/// is as posted, with any paise.
pub(crate) fn sums(challan: &Challan) -> Result<DepositSums, ApiError> {
    let tax = tax_of(&challan.covers)?;
    let d = challan.deposit.clone().unwrap_or_default();
    let rounding = if d.rounding_ledger.is_some() {
        to_next_rupee(tax)
    } else {
        Paise::ZERO
    };
    let interest = d.interest.unwrap_or(Paise::ZERO);
    let fee = d.fee.unwrap_or(Paise::ZERO);
    Ok(DepositSums {
        tax,
        rounding,
        interest,
        fee,
        total: add(add(add(tax, rounding)?, interest)?, fee)?,
    })
}

/// The debits beside the tax, one for each ledger; `Err` says why the details cannot be posted.
pub(crate) fn extra_debits(
    books: &Books,
    tax_ledgers: &[LedgerId],
    challan: &Challan,
) -> Result<Result<Vec<LedgerLine>, String>, ApiError> {
    let s = sums(challan)?;
    let d = challan.deposit.clone().unwrap_or_default();
    if s.tax.get().rem_euclid(100) != 0 && d.rounding_ledger.is_none() {
        return Ok(Err(format!(
            "the tax is {} with paise, and a challan deposits whole rupees; name the ledger to \
             debit with the {} that makes it a whole rupee (a Round Off ledger, for example)",
            s.tax.to_rupees(),
            to_next_rupee(s.tax).to_rupees()
        )));
    }
    for (what, amount) in [("interest", s.interest), ("fee", s.fee)] {
        if amount.is_negative() || amount.get().rem_euclid(100) != 0 {
            return Ok(Err(format!(
                "the {what} is {}; a challan takes it in whole rupees",
                amount.to_rupees()
            )));
        }
    }
    let charges = add(s.interest, s.fee)?;
    let mut lines: Vec<LedgerLine> = Vec::new();
    for (ledger, amount) in [(d.rounding_ledger, s.rounding), (d.charges_ledger, charges)] {
        if amount.is_zero() {
            continue;
        }
        let Some(ledger) = ledger else {
            return Ok(Err(
                "name the ledger to debit with the interest and the fee".to_owned(),
            ));
        };
        if !books.masters.ledgers.contains_key(&ledger) {
            return Ok(Err(format!("there is no ledger with id {}", ledger.0)));
        }
        if tax_ledgers.contains(&ledger) {
            return Ok(Err(
                "the rounding, interest and fee go to a ledger of their own, not to a duty \
                 ledger or the ledger paid from"
                    .to_owned(),
            ));
        }
        if let Some(line) = lines.iter_mut().find(|l| l.ledger == ledger) {
            line.amount.amount = add(line.amount.amount, amount)?;
        } else {
            lines.push(plain_line(ledger, SignedAmount::dr(amount)));
        }
    }
    Ok(Ok(lines))
}

/// What the covered deductions deposited on `paid` come to in interest: `None` when none is past
/// its due date (or no due date is known for it).
fn late_deposit<'a>(
    covered: impl Iterator<Item = (&'a PendingDeduction, Paise)>,
    paid: Date,
) -> Result<Option<LateDeposit>, ApiError> {
    let mut tax = Paise::ZERO;
    let mut total = Outcome::Value(LateInterestTotal::default());
    for (d, amount) in covered {
        let late = matches!(d.due, Outcome::Value(due) if paid > due);
        if !late || amount.is_zero() {
            continue;
        }
        tax = add(tax, amount)?;
        let one = late_payment_interest(amount, d.date, paid)?;
        total = match (total, one) {
            (Outcome::Value(t), Outcome::Value(i)) => Outcome::Value(LateInterestTotal {
                from_day: add(t.from_day, i.from_day)?,
                by_calendar: add(t.by_calendar, i.by_calendar)?,
            }),
            (Outcome::Unsupported(u), _) | (Outcome::Value(_), Outcome::Unsupported(u)) => {
                Outcome::Unsupported(u)
            }
        };
    }
    Ok((!tax.is_zero()).then_some(LateDeposit {
        tax,
        interest: total,
    }))
}

impl Api {
    /// What the stat payment `payment` comes to in interest for being late: `None` when it is not
    /// late. It is paid on the challan's date once that is entered, and on the voucher's until
    /// then.
    ///
    /// `Unsupported` when the voucher is not a stat payment or the tax is not enabled.
    ///
    /// # Errors
    /// As [`Api::pending_deductions`].
    pub fn late_deposit(
        &self,
        payment: VoucherId,
    ) -> Result<Outcome<Option<LateDeposit>>, ApiError> {
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let (v, challan) = match payment_of(&books, payment)? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(Outcome::Value(self.late_deposit_of(
            &books,
            &challan,
            challan.challan_date.unwrap_or(v.date),
        )?))
    }

    /// As [`Api::late_deposit`], for a payment voucher that need not be posted (a draft of
    /// [`Api::stat_payment_draft`]).
    ///
    /// # Errors
    /// As [`Api::late_deposit`].
    pub fn late_deposit_of_draft(&self, draft: &Voucher) -> Result<Option<LateDeposit>, ApiError> {
        let (Some(Ok(challan)), Outcome::Value(books)) = (stored_challan(draft), self.books()?)
        else {
            return Ok(None);
        };
        self.late_deposit_of(&books, &challan, challan.challan_date.unwrap_or(draft.date))
    }

    pub(crate) fn late_deposit_of(
        &self,
        books: &Books,
        challan: &Challan,
        paid: Date,
    ) -> Result<Option<LateDeposit>, ApiError> {
        let Some(details) = self.deductor_details(challan.tax)? else {
            return Ok(None);
        };
        let map = duty_map(self, challan.tax)?;
        let all = deductions(
            books,
            &map,
            challan.tax,
            details.office,
            details.government_challan,
            None,
        )?;
        late_deposit(
            challan.covers.iter().filter_map(|c| {
                all.iter()
                    .find(|d| {
                        d.voucher == c.voucher && d.duty_ledger == c.duty_ledger && c.pays(d.nature)
                    })
                    .map(|d| (d, c.amount))
            }),
            paid,
        )
    }

    /// Enters what the challan of the posted stat payment `payment` deposits beside the tax: the
    /// paise that make it a whole rupee, the interest and the fee. The voucher's debits for them
    /// are replaced and the ledger paid from is credited with the whole deposit, so a payment
    /// posted with paise before round s110 becomes the whole rupees the bank paid.
    ///
    /// `Unsupported` when the voucher is not a stat payment, was changed by hand, its bank line
    /// is already reconciled, or `details` cannot be posted (the reason says what is missing).
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::Engine`] when the change cannot be saved.
    pub fn set_deposit(
        &mut self,
        payment: VoucherId,
        details: &DepositDetails,
    ) -> Result<Outcome<()>, ApiError> {
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let (mut v, mut challan) = match payment_of(&books, payment)? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let by_hand = || {
            Outcome::unsupported(
                "Challan deposit",
                "the payment's lines are not the ones the stat payment posted (it was changed by \
                 hand); cancel it and post the stat payment again",
            )
        };
        let duty: Vec<LedgerId> = challan.covers.iter().map(|c| c.duty_ledger).collect();
        let before = sums(&challan)?;
        // The payment as posted: the tax on the duty ledgers, what the details added, one credit.
        let mut tax_lines = Vec::new();
        let mut tax = Paise::ZERO;
        let mut others = Paise::ZERO;
        let mut credits = Vec::new();
        for line in &v.ledger_lines {
            match line.amount.side {
                DrCr::Cr => credits.push(line.clone()),
                DrCr::Dr if duty.contains(&line.ledger) => {
                    tax = add(tax, line.amount.amount)?;
                    tax_lines.push(line.clone());
                }
                DrCr::Dr => others = add(others, line.amount.amount)?,
            }
        }
        let [paid_from] = &mut credits[..] else {
            return Ok(by_hand());
        };
        if tax != before.tax
            || others != sub(before.total, before.tax)?
            || paid_from.amount.amount != before.total
        {
            return Ok(by_hand());
        }
        challan.deposit = Some(details.clone());
        let after = sums(&challan)?;
        let mut taken = duty;
        taken.push(paid_from.ledger);
        let extra = match extra_debits(&books, &taken, &challan)? {
            Ok(lines) => lines,
            Err(reason) => return Ok(Outcome::unsupported("Challan deposit", reason)),
        };
        let reconciled = paid_from
            .rare
            .bank
            .as_ref()
            .is_some_and(|b| b.bank_date.is_some());
        if after.total != before.total && reconciled {
            return Ok(Outcome::unsupported(
                "Challan deposit",
                format!(
                    "the payment's bank line is reconciled at {}, and the deposit would be {}; \
                     take its bank date off in Bank Reconciliation first",
                    before.total.to_rupees(),
                    after.total.to_rupees()
                ),
            ));
        }
        paid_from.amount.amount = after.total;
        tax_lines.extend(extra);
        tax_lines.extend(credits);
        v.ledger_lines = tax_lines.into();
        v.rare
            .extra
            .insert(CHALLAN_KEY.to_owned(), challan_json(&challan)?);
        Ok(self.execute(Command::AlterVoucher(v))?.map(|_| ()))
    }
}

/// The stat payment `payment` and its challan.
fn payment_of(books: &Books, payment: VoucherId) -> Result<Outcome<(Voucher, Challan)>, ApiError> {
    let Some(v) = books.vouchers.get(&payment).cloned() else {
        return Ok(Outcome::unsupported(
            "Challan",
            format!("there is no voucher with id {}", payment.0),
        ));
    };
    match stored_challan(&v) {
        Some(Ok(c)) => Ok(Outcome::Value((v, c))),
        Some(Err(text)) => Err(ApiError::BadSetting {
            key: CHALLAN_KEY.to_owned(),
            value: text,
        }),
        None => Ok(Outcome::unsupported(
            "Challan",
            "this voucher is not a statutory payment",
        )),
    }
}

/// Why the statement cannot carry `challan` as recorded, or `None`: paise in the deposit, or a
/// late payment with nothing said about interest.
pub(crate) fn statement_problem(
    payment: &str,
    challan: &Challan,
    late: Option<&LateDeposit>,
) -> Result<Option<String>, ApiError> {
    let s = sums(challan)?;
    if s.total.get().rem_euclid(100) != 0 {
        return Ok(Some(format!(
            "payment {payment} is posted at {} with paise; a challan deposits whole rupees. On \
             the TDS and TCS screen's Challans tab, press Enter on the payment and name the \
             ledger for the {} that makes it a whole rupee (or `ledgerly tds challan \
             --rounding-ledger`)",
            s.total.to_rupees(),
            to_next_rupee(s.total).to_rupees()
        )));
    }
    let answered = challan
        .deposit
        .as_ref()
        .is_some_and(|d| d.interest.is_some());
    Ok(match late {
        Some(l) if !answered => Some(format!(
            "payment {payment}: {}. Interest is paid before the statement is furnished; enter \
             the interest the challan shows on the TDS and TCS screen's Challans tab (or \
             `ledgerly tds challan --interest`), or 0 if none is on this challan",
            l.text()
        )),
        Some(_) | None => None,
    })
}
