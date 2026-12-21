//! The answers GSTR-3B's payment of tax (table 6.1) needs from the user, stored in the company
//! file as audited settings (round s70).
//!
//! [`Api::gstr3b_payment_with`] takes the opening balance of the electronic credit ledger and the
//! answers to the exceptions of Rule 86B ([`ledgerly_gst::setoff::PaymentInputs`]). Before this
//! round only a caller of that method could give them, so a business with over fifty lakh rupees
//! of taxable sales in a month was refused with nowhere to answer. [`Api::gstr3b_payment`] now
//! reads what is stored here, so Home's tile and the GST screen use it.
//!
//! # What is stored, and for how long an answer holds
//!
//! Every answer is optional: absent is "not answered", and the engine then refuses or works as it
//! did before (with nothing stored every result is the same as it was). Clearing an answer
//! removes it. A stored value this build cannot read is [`ApiError::BadSetting`], as for the
//! TCS answers of `tds::masters`.
//!
//! * **Opening balance of the credit ledger: per registration (GSTIN) and calendar month**, as
//!   the portal shows it on the first day of the month. Month by month it is never carried
//!   forward from the closing balance of the month before: refunds, DRC-03 payments, reversals,
//!   interest and late-fee debits move the ledger outside this working, so a closing figure is
//!   only something the user may copy into the next month after checking it against the portal.
//! * **Clauses (a), (b) and (c) of Rule 86B: per registration and financial year.** Clause (a)
//!   looks at income tax paid in each of "the last two financial years" whose return time limit
//!   has expired, and clauses (b) and (c) at a refund in "the preceding financial year". All
//!   three look at earlier years, so the answer is the same for every month of one financial
//!   year (April to March) and changes when the year changes.
//! * **Clause (d): per registration and month.** It is the cash paid and output tax liability of
//!   the earlier months of the financial year "applied cumulatively, upto the said month", so
//!   the figures change every month.
//! * **Clause (e) (a Government Department, public sector undertaking, local authority or
//!   statutory body), the Commissioner's order removing the restriction, and clause (f): per
//!   registration and month.** They are facts that can change: a body can be set up or
//!   reclassified, an order can be given or withdrawn, and a person can begin supplying rule 31D
//!   goods. An answer is therefore not allowed to reach a month the user did not give it for.
//!   It costs one answer a month; that is the price of never applying an old fact to a new month.
//!
//! Answers are kept only for a calendar month: a quarter (QRMP) is refused when saved and reads
//! as nothing stored, since the rule's test is monthly and the engine does not work a quarter
//! over the limit.
//!
//! Saving writes up to three settings one after the other (the balance, the year's answers, the
//! month's answers); every check is made before the first is written, so only a failure to
//! commit can leave one saved and not the next.

use ledgerly_core::{Gstin, Outcome, Paise, Period};
use ledgerly_gst::GstError;
use ledgerly_gst::setoff::{
    PaymentInputs, Rule86bAnswers, Rule86bEarlierMonths, rule_86b_clause_f_in_force,
};
use ledgerly_gst_formats::gstr3b::Gstr3bTaxAmounts;
use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::facade::Api;
use crate::gstr3b_payment::month_of;

/// What the user answered for the payment of tax of one registration and month: the electronic
/// credit ledger's opening balance and the exceptions of Rule 86B. `None` is "not answered".
/// Which answers are kept per month and which per financial year is in the module docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gstr3bPaymentAnswers {
    /// The balance of the electronic credit ledger the GST portal shows for each tax head on the
    /// first day of the month.
    pub opening_credit: Option<Gstr3bTaxAmounts>,
    /// The exceptions of Rule 86B.
    pub rule_86b: Rule86bAnswers,
}

/// The stored opening balance, in paise.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
struct OpeningStored {
    integrated: i64,
    central: i64,
    state_ut: i64,
    cess: i64,
}

/// The stored answers of one financial year: clauses (a), (b) and (c).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
struct YearStored {
    income_tax: Option<bool>,
    refund_clause_i: Option<bool>,
    refund_clause_ii: Option<bool>,
}

/// The stored cumulative figures of the earlier months, in paise.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct EarlierStored {
    cash_paid: i64,
    output_tax: i64,
}

/// The stored answers of one month: clause (d), clause (e), the Commissioner's order, clause (f).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
struct MonthStored {
    earlier_months: Option<EarlierStored>,
    public_body: Option<bool>,
    removed_by_commissioner: Option<bool>,
    non_manufacturer_of_rule_31d_goods: Option<bool>,
}

impl YearStored {
    fn is_empty(self) -> bool {
        self.income_tax.is_none()
            && self.refund_clause_i.is_none()
            && self.refund_clause_ii.is_none()
    }
}

impl MonthStored {
    fn is_empty(&self) -> bool {
        self.earlier_months.is_none()
            && self.public_body.is_none()
            && self.removed_by_commissioner.is_none()
            && self.non_manufacturer_of_rule_31d_goods.is_none()
    }
}

/// `gstr3b.opening.<GSTIN>.<year>-<month>`, `None` when `period` is not one calendar month.
fn opening_key(gstin: &Gstin, period: Period) -> Option<String> {
    month_text(period).map(|m| format!("gstr3b.opening.{}.{m}", gstin.as_str()))
}

/// `gstr3b.86b.month.<GSTIN>.<year>-<month>`, `None` when `period` is not one calendar month.
fn month_key(gstin: &Gstin, period: Period) -> Option<String> {
    month_text(period).map(|m| format!("gstr3b.86b.month.{}.{m}", gstin.as_str()))
}

/// `gstr3b.86b.year.<GSTIN>.<first calendar year of the financial year>`.
fn year_key(gstin: &Gstin, period: Period) -> String {
    let from = period.from();
    let first = if u8::from(from.month()) >= 4 {
        from.year()
    } else {
        from.year().saturating_sub(1)
    };
    format!("gstr3b.86b.year.{}.{first}", gstin.as_str())
}

/// `2026-11` for a period that is exactly November 2026.
fn month_text(period: Period) -> Option<String> {
    if month_of(period.from()) != Some(period) {
        return None;
    }
    let from = period.from();
    Some(format!("{:04}-{:02}", from.year(), u8::from(from.month())))
}

fn invalid(field: &str, reason: &str) -> ApiError {
    ApiError::from(GstError::Invalid {
        field: field.to_owned(),
        reason: reason.to_owned(),
    })
}

fn not_negative(field: &str, amount: Paise) -> Result<(), ApiError> {
    if amount.is_negative() {
        return Err(invalid(field, "an amount is not negative"));
    }
    Ok(())
}

/// Refuses a negative amount among `answers`.
fn check_amounts(answers: &Gstr3bPaymentAnswers) -> Result<(), ApiError> {
    if let Some(o) = answers.opening_credit {
        not_negative("opening.integrated", o.integrated)?;
        not_negative("opening.central", o.central)?;
        not_negative("opening.state_ut", o.state_ut)?;
        not_negative("opening.cess", o.cess)?;
    }
    if let Some(e) = answers.rule_86b.earlier_months {
        not_negative("earlier_months.cash_paid", e.cash_paid)?;
        not_negative("earlier_months.output_tax", e.output_tax)?;
    }
    Ok(())
}

fn opening_to_stored(o: Gstr3bTaxAmounts) -> OpeningStored {
    OpeningStored {
        integrated: o.integrated.get(),
        central: o.central.get(),
        state_ut: o.state_ut.get(),
        cess: o.cess.get(),
    }
}

fn opening_from_stored(o: OpeningStored) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::new(o.integrated),
        central: Paise::new(o.central),
        state_ut: Paise::new(o.state_ut),
        cess: Paise::new(o.cess),
    }
}

fn year_to_stored(a: &Rule86bAnswers) -> YearStored {
    YearStored {
        income_tax: a.income_tax_over_one_lakh_two_years,
        refund_clause_i: a.refund_over_one_lakh_clause_i,
        refund_clause_ii: a.refund_over_one_lakh_clause_ii,
    }
}

fn month_to_stored(a: &Rule86bAnswers) -> MonthStored {
    MonthStored {
        earlier_months: a.earlier_months.map(|e| EarlierStored {
            cash_paid: e.cash_paid.get(),
            output_tax: e.output_tax.get(),
        }),
        public_body: a.public_body,
        removed_by_commissioner: a.removed_by_commissioner,
        non_manufacturer_of_rule_31d_goods: a.non_manufacturer_of_rule_31d_goods,
    }
}

fn merge(year: YearStored, month: MonthStored) -> Rule86bAnswers {
    Rule86bAnswers {
        income_tax_over_one_lakh_two_years: year.income_tax,
        refund_over_one_lakh_clause_i: year.refund_clause_i,
        refund_over_one_lakh_clause_ii: year.refund_clause_ii,
        earlier_months: month.earlier_months.map(|e| Rule86bEarlierMonths {
            cash_paid: Paise::new(e.cash_paid),
            output_tax: Paise::new(e.output_tax),
        }),
        public_body: month.public_body,
        removed_by_commissioner: month.removed_by_commissioner,
        non_manufacturer_of_rule_31d_goods: month.non_manufacturer_of_rule_31d_goods,
    }
}

impl Api {
    /// The answers stored for `gstin` and the month of `period`: the opening balance and
    /// clauses (d), (e), (f) and the Commissioner's order of that month, with clauses (a), (b)
    /// and (c) of the month's financial year. A period that is not one calendar month has none.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read; [`ApiError::BadSetting`] when a stored
    /// answer cannot be read.
    pub fn gstr3b_payment_answers(
        &self,
        gstin: &Gstin,
        period: Period,
    ) -> Result<Gstr3bPaymentAnswers, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::GstReports,
            crate::security::Action::Display,
        )?;
        let (Some(opening), Some(month)) = (opening_key(gstin, period), month_key(gstin, period))
        else {
            return Ok(Gstr3bPaymentAnswers::default());
        };
        let opening: Option<OpeningStored> = self.read_answer(&opening)?;
        let year: Option<YearStored> = self.read_answer(&year_key(gstin, period))?;
        let month: Option<MonthStored> = self.read_answer(&month)?;
        Ok(Gstr3bPaymentAnswers {
            opening_credit: opening.map(opening_from_stored),
            rule_86b: merge(year.unwrap_or_default(), month.unwrap_or_default()),
        })
    }

    /// What [`Api::gstr3b_payment`] works the payment out with for `gstin` and `period`: the
    /// stored answers as [`PaymentInputs`].
    ///
    /// # Errors
    /// As [`Api::gstr3b_payment_answers`].
    pub fn gstr3b_payment_inputs(
        &self,
        gstin: &Gstin,
        period: Period,
    ) -> Result<PaymentInputs, ApiError> {
        let answers = self.gstr3b_payment_answers(gstin, period)?;
        Ok(PaymentInputs {
            opening_credit: answers.opening_credit,
            rule_86b: answers.rule_86b,
        })
    }

    /// Stores `answers` for `gstin` and the month of `period` (see the module docs for which
    /// answers are kept for the month and which for its financial year). An answer that is `None`
    /// is cleared, so what is stored afterwards is exactly `answers`; another month, another
    /// registration and another financial year are not touched. Clauses (a), (b) and (c) are
    /// shared by the months of one financial year, so saving them for one month replaces them for the
    /// others of that year. A period that is not one
    /// calendar month, and clause (f) answered for a month before February 2026 (when the clause
    /// did not exist), are `Unsupported`.
    ///
    /// # Errors
    /// [`ApiError::Gst`] when an amount is negative; [`ApiError::Store`] when the change cannot
    /// be committed; [`ApiError::BadSetting`] when an answer cannot be written.
    pub fn set_gstr3b_payment_answers(
        &mut self,
        gstin: &Gstin,
        period: Period,
        answers: &Gstr3bPaymentAnswers,
    ) -> Result<Outcome<()>, ApiError> {
        check_amounts(answers)?;
        let (Some(opening), Some(month)) = (opening_key(gstin, period), month_key(gstin, period))
        else {
            return Ok(Outcome::unsupported(
                "GSTR-3B payment answers",
                "answers are kept for one calendar month; choose the month, not a quarter",
            ));
        };
        if answers
            .rule_86b
            .non_manufacturer_of_rule_31d_goods
            .is_some()
            && !rule_86b_clause_f_in_force(period.from())
        {
            return Ok(Outcome::unsupported(
                "GSTR-3B payment answers",
                "clause (f) of Rule 86B applies from 1 February 2026, so it is not answered for an earlier month",
            ));
        }
        let year = year_to_stored(&answers.rule_86b);
        let month_answers = month_to_stored(&answers.rule_86b);
        self.write_answer(
            &opening,
            answers.opening_credit.map(opening_to_stored).as_ref(),
        )?;
        self.write_answer(
            &year_key(gstin, period),
            (!year.is_empty()).then_some(&year),
        )?;
        self.write_answer(
            &month,
            (!month_answers.is_empty()).then_some(&month_answers),
        )?;
        Ok(Outcome::Value(()))
    }

    pub(crate) fn read_answer<T: for<'de> Deserialize<'de>>(
        &self,
        key: &str,
    ) -> Result<Option<T>, ApiError> {
        match self.setting(key)? {
            None => Ok(None),
            Some(v) if v.is_empty() => Ok(None),
            Some(v) => serde_json::from_str(&v)
                .map(Some)
                .map_err(|_| ApiError::BadSetting {
                    key: key.to_owned(),
                    value: v,
                }),
        }
    }

    pub(crate) fn write_answer<T: Serialize>(
        &mut self,
        key: &str,
        value: Option<&T>,
    ) -> Result<(), ApiError> {
        let text = match value {
            None => String::new(),
            Some(v) => serde_json::to_string(v).map_err(|e| ApiError::BadSetting {
                key: key.to_owned(),
                value: e.to_string(),
            })?,
        };
        self.change_setting(key, &text)
    }
}
