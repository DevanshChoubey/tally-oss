//! The process tab's amounts for pay heads As User Defined Value, one field for each employee and
//! pay head: "Enter the value against the pay heads created as user-defined"
//! (<https://help.tallysolutions.com/salary-payment-tally/>, read 2026-12-21).
//!
//! Only what cannot be read as an amount is refused here, naming the pay head and the employee;
//! what the amounts come to, and whether they can be paid or recovered, is the engine's
//! (`Api::payroll_draft`, with them as `user_values`). A field left blank is no value, which the
//! engine works as nil and the tab says before posting.

use std::collections::BTreeMap;

use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{EmployeeGroupId, EmployeeId};
use ledgerly_core::{Date, LedgerId, Paise};

use super::fetch::{PayrollData, Selection};
use crate::i18n::Tr;

/// The amounts as read: by employee and pay head.
pub(super) type Amounts = BTreeMap<EmployeeId, BTreeMap<LedgerId, Paise>>;

/// The process, period and group a voucher is filled for.
type Of = (Process, (Date, Date), Option<EmployeeGroupId>);

/// The amounts typed for the voucher the process tab shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TypedAmounts {
    /// Each field as typed.
    texts: BTreeMap<(EmployeeId, LedgerId), String>,
    /// The voucher they were typed for.
    of: Option<Of>,
}

impl TypedAmounts {
    /// The field of `head` for `employee`, to type in.
    pub fn text_mut(&mut self, employee: EmployeeId, head: LedgerId) -> &mut String {
        self.texts.entry((employee, head)).or_default()
    }

    /// Empties the fields when `s` asks for another process, period or group: an amount typed for
    /// one voucher is not carried to the next.
    pub(super) fn follow(&mut self, s: &mut Selection) {
        let now = (s.process, s.process_period, s.process_group);
        if self.of != Some(now) {
            if self.of.is_some() {
                self.clear(s);
            }
            self.of = Some(now);
        }
    }

    /// Empties the fields.
    pub(super) fn clear(&mut self, s: &mut Selection) {
        self.texts.clear();
        s.user_values.clear();
    }

    /// The amounts of the fields `data` shows; the reason, naming the field, when one cannot be
    /// read.
    pub(super) fn read(&self, data: &PayrollData, tr: &Tr) -> Result<Amounts, String> {
        let mut out = Amounts::new();
        for (employee, head) in &data.typed_heads {
            let text = self
                .texts
                .get(&(*employee, *head))
                .map_or("", String::as_str)
                .trim();
            if text.is_empty() {
                continue;
            }
            let Some(amount) = super::salary_tax::typed_rupees(text) else {
                return Err(tr.tf(
                    "payroll.process.bad_amount",
                    &[
                        ("field", &field_label(data, (*employee, *head), tr)),
                        ("text", text),
                    ],
                ));
            };
            out.entry(*employee).or_default().insert(*head, amount);
        }
        Ok(out)
    }
}

/// A field's label: "Salary Advance, Ravi Patil".
pub(super) fn field_label(
    data: &PayrollData,
    (employee, head): (EmployeeId, LedgerId),
    tr: &Tr,
) -> String {
    let employee = data
        .employees
        .get(&employee)
        .map_or_else(|| employee.0.to_string(), |e| e.name.clone());
    let head = data
        .names
        .get(&head)
        .cloned()
        .unwrap_or_else(|| head.0.to_string());
    tr.tf(
        "payroll.process.typed_label",
        &[("head", &head), ("employee", &employee)],
    )
}
