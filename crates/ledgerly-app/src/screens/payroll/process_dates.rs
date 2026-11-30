//! The process tab's From and To (mock `payroll.process` and `payroll.process-dates`): the
//! Autofill of a payroll voucher takes "From (blank for beginning)" and "To (blank for end)"
//! (<https://help.tallysolutions.com/salary-process-tally/>, read 2026-11-30).
//!
//! The typed dates are read here and nothing else: the engine decides whether it can process
//! the period (`Api::payroll_draft` refuses a period that is not one calendar month, with its
//! reason), and the tab shows that refusal. A blank From or To is refused here, since the page
//! does not say which beginning or end a blank stands for (design/PARITY-GAPS.md).

use ledgerly_core::Date;

use crate::i18n::Tr;

/// The From and To of the process tab, as typed (DD-MM-YYYY).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcessDates {
    /// From, as typed.
    pub from: String,
    /// To, as typed.
    pub to: String,
    /// The period the texts were last set from; they are set again when it changes.
    pub(super) shown_for: Option<(Date, Date)>,
}

impl ProcessDates {
    /// Shows `period` in the two fields when it is not the one they were last set from.
    pub(super) fn follow(&mut self, period: (Date, Date)) {
        if self.shown_for != Some(period) {
            self.from = super::employee_form::date_text(period.0);
            self.to = super::employee_form::date_text(period.1);
            self.shown_for = Some(period);
        }
    }

    /// The typed period; the reason, naming the field, when a date is blank or not one.
    pub(super) fn read(&self, tr: &Tr) -> Result<(Date, Date), String> {
        let one = |text: &str, key: &str| {
            let field = tr.t(key);
            if text.trim().is_empty() {
                return Err(tr.tf("payroll.process.blank_date", &[("field", &field)]));
            }
            super::employee_form::parse_date(text, &field, tr).map_err(|_| {
                tr.tf(
                    "payroll.process.bad_date",
                    &[("field", &field), ("text", text)],
                )
            })
        };
        Ok((
            one(&self.from, "payroll.process.from")?,
            one(&self.to, "payroll.process.to")?,
        ))
    }
}
