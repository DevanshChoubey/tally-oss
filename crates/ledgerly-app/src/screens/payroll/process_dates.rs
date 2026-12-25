//! The process tab's From and To (mock `payroll.process` and `payroll.process-dates`): the
//! Autofill of a payroll voucher takes "From (blank for beginning)" and "To (blank for end)"
//! (<https://help.tallysolutions.com/salary-process-tally/>, read 2026-11-30).
//!
//! The typed dates are read here and nothing else: the engine decides whether it can process
//! the period (`Api::payroll_draft` refuses a period that is not one calendar month, with its
//! reason), and the tab shows that refusal. A blank From or To is refused here, since the page
//! does not say which beginning or end a blank stands for (design/PARITY-GAPS.md).
//!
//! Beside them are the voucher's date, which opens on the To, and its narration ("Enter the
//! Narration, if any", the same page, read 2026-12-25); a blank narration keeps the engine's
//! (round s111). The date is the date of deduction the tax statements report.

use ledgerly_core::Date;

use super::employee_form::{date_text, parse_date};
use super::fetch::Selection;
use crate::i18n::Tr;

/// The From and To of the process tab, as typed (DD-MM-YYYY).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcessDates {
    /// From, as typed.
    pub from: String,
    /// To, as typed.
    pub to: String,
    /// The voucher date, as typed.
    pub voucher: String,
    /// The narration, as typed.
    pub narration: String,
    /// The period the texts were last set from; they are set again when it changes.
    pub(super) shown_for: Option<(Date, Date)>,
}

impl ProcessDates {
    /// Shows `period` in the two fields when it is not the one they were last set from.
    /// The voucher date and narration typed for another period are not carried over.
    pub(super) fn follow(&mut self, s: &mut Selection) {
        let period = s.process_period;
        if self.shown_for != Some(period) {
            self.from = date_text(period.0);
            self.to = date_text(period.1);
            self.voucher = date_text(period.1);
            self.narration.clear();
            s.process_date = None;
            s.process_narration.clear();
            self.shown_for = Some(period);
        }
    }

    /// Puts the typed period, voucher date and narration into `s`; the reason, naming the field,
    /// when a date is blank or not one, and nothing is changed then. A new period dates the
    /// voucher its To unless another date is typed with it.
    pub(super) fn fill(&mut self, s: &mut Selection, tr: &Tr) -> Result<(), String> {
        let period = self.read(tr)?;
        let voucher = one(&self.voucher, "payroll.process.date", tr)?;
        let kept = s.process_date.unwrap_or(s.process_period.1);
        let date = if period != s.process_period && voucher == kept {
            period.1
        } else {
            voucher
        };
        self.voucher = date_text(date);
        s.process_period = period;
        s.process_date = (date != period.1).then_some(date);
        self.narration.trim().clone_into(&mut s.process_narration);
        self.shown_for = Some(period);
        Ok(())
    }

    /// The typed period; the reason, naming the field, when a date is blank or not one.
    fn read(&self, tr: &Tr) -> Result<(Date, Date), String> {
        Ok((
            one(&self.from, "payroll.process.from", tr)?,
            one(&self.to, "payroll.process.to", tr)?,
        ))
    }
}

/// One typed date; the reason, naming the field, when it is blank or not one.
fn one(text: &str, key: &str, tr: &Tr) -> Result<Date, String> {
    let field = tr.t(key);
    if text.trim().is_empty() {
        return Err(tr.tf("payroll.process.blank_date", &[("field", &field)]));
    }
    parse_date(text, &field, tr).map_err(|_| {
        tr.tf(
            "payroll.process.bad_date",
            &[("field", &field), ("text", text)],
        )
    })
}
