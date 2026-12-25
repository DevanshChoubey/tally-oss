//! The previous employment section of the employee form (round s111): what an employee who joined
//! during the tax year declares of the employers before (Income-tax Act 2025 s.392(4)): the tax
//! year, the salary and the tax deducted. The help
//! (<https://help.tallysolutions.com/previous-employer-details-tally/>, read 2026-12-25) keeps
//! them on two screens of their own, with an income and an exemption for each income tax
//! component; its text settles no layout for the tax screen. This is a plain form section for
//! the fields the engine holds.

use egui::Ui;
use ledgerly_api::payroll::rules::masters::PreviousEmployment;
use ledgerly_core::Paise;

use super::masters_draw::text;
use super::salary_tax::typed_rupees;
use super::settings_draw::heading;
use crate::i18n::Tr;

/// One previous employer's row, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PreviousDraft {
    /// The tax year, as "2026-27".
    pub tax_year: String,
    /// The gross taxable salary, in rupees.
    pub salary: String,
    /// The tax deducted, in rupees.
    pub tax_deducted: String,
}

/// "2026-27" for the tax year that starts in 2026.
fn year_text(year: i32) -> String {
    format!("{year}-{:02}", (year + 1).rem_euclid(100))
}

/// The starting year of a typed "2026-27"; `None` when it is not one.
fn read_year(typed: &str) -> Option<i32> {
    let typed = typed.trim();
    let year: i32 = typed.get(..4)?.parse().ok()?;
    (1900..=2999)
        .contains(&year)
        .then(|| year_text(year))
        .filter(|t| t == typed)
        .map(|_| year)
}

impl PreviousDraft {
    pub(super) fn of(p: &PreviousEmployment) -> Self {
        let rupees = |a: Paise| a.to_rupees().to_string();
        Self {
            tax_year: year_text(p.tax_year),
            salary: rupees(p.salary),
            tax_deducted: rupees(p.tax_deducted),
        }
    }

    fn is_blank(&self) -> bool {
        [&self.tax_year, &self.salary, &self.tax_deducted]
            .iter()
            .all(|t| t.trim().is_empty())
    }

    fn read(&self, tr: &Tr) -> Result<PreviousEmployment, String> {
        let tax_year = read_year(&self.tax_year).ok_or_else(|| {
            tr.tf(
                "payroll.employee.previous.bad_year",
                &[("text", &self.tax_year)],
            )
        })?;
        let money = |typed: &str, key: &str| {
            typed_rupees(typed).ok_or_else(|| {
                tr.tf(
                    "payroll.employee.previous.bad_amount",
                    &[("field", &tr.t(key)), ("text", typed)],
                )
            })
        };
        Ok(PreviousEmployment {
            tax_year,
            salary: money(&self.salary, "payroll.employee.previous.salary")?,
            tax_deducted: money(&self.tax_deducted, "payroll.employee.previous.tax")?,
        })
    }
}

/// The previous employments the rows give, the blank ones left out.
pub(super) fn read_all(rows: &[PreviousDraft], tr: &Tr) -> Result<Vec<PreviousEmployment>, String> {
    rows.iter()
        .filter(|r| !r.is_blank())
        .map(|r| r.read(tr))
        .collect()
}

/// Draws the section: a row for each previous employer and a blank one after the last.
pub(super) fn section(ui: &mut Ui, rows: &mut Vec<PreviousDraft>, tr: &Tr, focus: &mut bool) {
    if rows.last().is_none_or(|r| !r.is_blank()) {
        rows.push(PreviousDraft::default());
    }
    heading(ui, &tr.t("payroll.employee.sec.previous"));
    for (i, row) in rows.iter_mut().enumerate() {
        let n = (i + 1).to_string();
        let mut field = |ui: &mut Ui, span: u8, key: &str, value: &mut String| {
            let label = tr.tf(
                "payroll.employee.previous.row",
                &[("n", &n), ("field", &tr.t(key))],
            );
            text(ui, span, &label, value, focus);
        };
        field(ui, 1, "payroll.employee.previous.year", &mut row.tax_year);
        field(ui, 1, "payroll.employee.previous.salary", &mut row.salary);
        field(
            ui,
            1,
            "payroll.employee.previous.tax",
            &mut row.tax_deducted,
        );
    }
}
