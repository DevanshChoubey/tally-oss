//! What an employee claims against the tax on salary, on the employee form (round s111): the
//! year's deductions and house property loss, and the rent paid. They count in the regular tax
//! regime only.
//!
//! The help keeps them on the Income Tax Declarations screens
//! (<https://help.tallysolutions.com/income-tax-declarations-tally/>, read 2026-12-25): rent from
//! an Effective From date with the monthly rent and the place, investments, other deductions
//! with whether a senior citizen is covered, and the income from house property. This is one
//! form section with the amounts the employer accepts (the help's "Proof/Eligible Amount");
//! the engine keeps each within the Act's limit (`ledgerly_payroll::tax_claims`).

use egui::Ui;
use ledgerly_api::payroll::rules::tax_claims::{RentCity, RentPaid, TaxClaims, TaxDeclaration};
use ledgerly_core::Paise;

use super::employee_form::{EmpPick, date_text, parse_date};
use super::employee_previous::{read_year, year_text};
use super::masters_draw::text;
use super::salary_tax::typed_rupees;
use super::settings_draw::{across, heading};
use crate::i18n::Tr;
use crate::theme::TEXT_META;
use crate::ui::{para, tokens};

/// A tax year's declaration, as typed; an empty amount is none declared.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeclarationDraft {
    /// The tax year, as "2026-27".
    pub tax_year: String,
    /// Investments under section 123.
    pub investments: String,
    /// The employee's own NPS contribution.
    pub own_nps: String,
    /// Health insurance of the family.
    pub health_family: String,
    /// A senior citizen is in the family insured.
    pub family_senior: bool,
    /// Health insurance of the parents.
    pub health_parents: String,
    /// A parent is a senior citizen.
    pub parents_senior: bool,
    /// Interest on an education loan.
    pub education_loan: String,
    /// The loss from house property.
    pub house_loss: String,
}

/// A rent, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RentDraft {
    /// Effective From, DD-MM-YYYY.
    pub from: String,
    /// The monthly rent, in rupees; 0 ends an earlier rent.
    pub monthly: String,
    /// Where the home is; `None` until picked.
    pub city: Option<RentCity>,
}

/// Every claim, as typed; blank rows are left out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClaimsDraft {
    /// One for each tax year.
    pub years: Vec<DeclarationDraft>,
    /// The rents.
    pub rents: Vec<RentDraft>,
}

/// The cities Rule 279 names, then any other place.
pub(super) const CITIES: [(RentCity, &str); 9] = [
    (RentCity::Mumbai, "payroll.employee.city.mumbai"),
    (RentCity::Kolkata, "payroll.employee.city.kolkata"),
    (RentCity::Delhi, "payroll.employee.city.delhi"),
    (RentCity::Chennai, "payroll.employee.city.chennai"),
    (RentCity::Hyderabad, "payroll.employee.city.hyderabad"),
    (RentCity::Pune, "payroll.employee.city.pune"),
    (RentCity::Ahmedabad, "payroll.employee.city.ahmedabad"),
    (RentCity::Bengaluru, "payroll.employee.city.bengaluru"),
    (RentCity::Other, "payroll.employee.city.other"),
];

/// An amount as the form shows it: empty when none is declared.
fn shown(a: Paise) -> String {
    if a.is_zero() {
        String::new()
    } else {
        a.to_rupees().to_string()
    }
}

/// A typed amount in rupees.
fn money(typed: &str, key: &str, tr: &Tr) -> Result<Paise, String> {
    typed_rupees(typed).ok_or_else(|| {
        tr.tf(
            "payroll.employee.previous.bad_amount",
            &[("field", &tr.t(key)), ("text", typed)],
        )
    })
}

impl DeclarationDraft {
    fn of(d: &TaxDeclaration) -> Self {
        Self {
            tax_year: year_text(d.tax_year),
            investments: shown(d.investments),
            own_nps: shown(d.own_nps),
            health_family: shown(d.health_family),
            family_senior: d.family_senior,
            health_parents: shown(d.health_parents),
            parents_senior: d.parents_senior,
            education_loan: shown(d.education_loan),
            house_loss: shown(d.house_property_loss),
        }
    }

    fn is_blank(&self) -> bool {
        *self == Self::default()
    }

    fn read(&self, tr: &Tr) -> Result<TaxDeclaration, String> {
        let tax_year = read_year(&self.tax_year).ok_or_else(|| {
            tr.tf(
                "payroll.employee.claims.bad_year",
                &[("text", &self.tax_year)],
            )
        })?;
        let declared = |typed: &str, key: &str| {
            if typed.trim().is_empty() {
                Ok(Paise::ZERO)
            } else {
                money(typed, key, tr)
            }
        };
        Ok(TaxDeclaration {
            tax_year,
            investments: declared(&self.investments, "payroll.employee.claims.investments")?,
            own_nps: declared(&self.own_nps, "payroll.employee.claims.own_nps")?,
            health_family: declared(&self.health_family, "payroll.employee.claims.health_family")?,
            family_senior: self.family_senior,
            health_parents: declared(
                &self.health_parents,
                "payroll.employee.claims.health_parents",
            )?,
            parents_senior: self.parents_senior,
            education_loan: declared(
                &self.education_loan,
                "payroll.employee.claims.education_loan",
            )?,
            house_property_loss: declared(&self.house_loss, "payroll.employee.claims.house_loss")?,
        })
    }
}

impl RentDraft {
    fn of(r: &RentPaid) -> Self {
        Self {
            from: date_text(r.from),
            monthly: r.monthly.to_rupees().to_string(),
            city: Some(r.city),
        }
    }

    fn is_blank(&self) -> bool {
        *self == Self::default()
    }

    fn read(&self, tr: &Tr) -> Result<RentPaid, String> {
        Ok(RentPaid {
            from: parse_date(&self.from, &tr.t("payroll.employee.claims.rent_from"), tr)?,
            monthly: money(&self.monthly, "payroll.employee.claims.rent", tr)?,
            city: self.city.ok_or_else(|| {
                tr.tf(
                    "payroll.employee.choose",
                    &[("field", &tr.t("payroll.employee.claims.city"))],
                )
            })?,
        })
    }
}

impl ClaimsDraft {
    pub(super) fn of(c: &TaxClaims) -> Self {
        Self {
            years: c.declarations.iter().map(DeclarationDraft::of).collect(),
            rents: c.rents.iter().map(RentDraft::of).collect(),
        }
    }

    pub(super) fn read(&self, tr: &Tr) -> Result<TaxClaims, String> {
        Ok(TaxClaims {
            declarations: self
                .years
                .iter()
                .filter(|d| !d.is_blank())
                .map(|d| d.read(tr))
                .collect::<Result<_, _>>()?,
            rents: self
                .rents
                .iter()
                .filter(|r| !r.is_blank())
                .map(|r| r.read(tr))
                .collect::<Result<_, _>>()?,
        })
    }
}

/// Draws the section: the declarations, then the rents, each with a blank one after the last.
pub(super) fn section(
    ui: &mut Ui,
    d: &mut ClaimsDraft,
    tr: &Tr,
    focus: &mut bool,
    picks: &mut dyn FnMut(&mut Ui, EmpPick, &str),
) {
    if d.years.last().is_none_or(|y| !y.is_blank()) {
        d.years.push(DeclarationDraft::default());
    }
    if d.rents.last().is_none_or(|r| !r.is_blank()) {
        d.rents.push(RentDraft::default());
    }
    let mut field = |ui: &mut Ui, n: usize, key: &str, value: &mut String| {
        text(ui, 1, &row_label(n, key, tr), value, focus);
    };
    heading(ui, &tr.t("payroll.employee.sec.claims"));
    for (n, y) in d.years.iter_mut().enumerate() {
        field(ui, n, "payroll.employee.claims.year", &mut y.tax_year);
        field(
            ui,
            n,
            "payroll.employee.claims.investments",
            &mut y.investments,
        );
        field(ui, n, "payroll.employee.claims.own_nps", &mut y.own_nps);
        field(
            ui,
            n,
            "payroll.employee.claims.health_family",
            &mut y.health_family,
        );
        picks(
            ui,
            EmpPick::FamilySenior(n),
            "payroll.employee.claims.family_senior",
        );
        field(
            ui,
            n,
            "payroll.employee.claims.health_parents",
            &mut y.health_parents,
        );
        picks(
            ui,
            EmpPick::ParentsSenior(n),
            "payroll.employee.claims.parents_senior",
        );
        // The Rs 5,000 for preventive check-ups is inside each of the two limits (2025 Act
        // s.126(3)); the form takes one sum, so the engine cannot check it.
        across(ui, |ui| {
            let ink = tokens(ui).text_2;
            para(
                ui,
                &tr.t("payroll.employee.claims.checkup_hint"),
                TEXT_META,
                ink,
            );
        });
        field(
            ui,
            n,
            "payroll.employee.claims.education_loan",
            &mut y.education_loan,
        );
        field(
            ui,
            n,
            "payroll.employee.claims.house_loss",
            &mut y.house_loss,
        );
    }
    heading(ui, &tr.t("payroll.employee.sec.rent"));
    for (n, r) in d.rents.iter_mut().enumerate() {
        field(ui, n, "payroll.employee.claims.rent_from", &mut r.from);
        field(ui, n, "payroll.employee.claims.rent", &mut r.monthly);
        picks(ui, EmpPick::RentCity(n), "payroll.employee.claims.city");
    }
}

/// The label of a field of row `n` (from 0), so that each box has a name of its own.
pub(super) fn row_label(n: usize, key: &str, tr: &Tr) -> String {
    tr.tf(
        "payroll.employee.previous.row",
        &[("n", &(n + 1).to_string()), ("field", &tr.t(key))],
    )
}
