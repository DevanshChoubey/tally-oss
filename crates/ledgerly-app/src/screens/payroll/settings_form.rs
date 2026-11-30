//! The company's payroll settings as the Masters tab shows and edits them (mock
//! `payroll.settings-view`, `payroll.settings` and `payroll.settings-new`).
//!
//! The sections follow the help's statutory settings,
//! <https://help.tallysolutions.com/enabling-payroll-in-tallyprime-tally/> (read 2026-11-30):
//! Provident Fund (company code, company account group code, company security code), Employee
//! State Insurance (company code, name of the ESI branch office) and National Pension Scheme
//! (corporate registration number, corporate branch office number). The PF rate and the
//! professional tax registration are Ledgerly's own settings (the rate is 10% or 12%, which the
//! API checks). The income tax section of the help is the company's TDS details (TAN, deductor
//! type, person responsible), recorded on the TDS and TCS screen: they are shown, not edited,
//! here.

use ledgerly_api::payroll::masters::{PayrollConfig, PayrollRegistrations};
use ledgerly_api::tds::masters::DeductorDetails;
use ledgerly_api::tds::rules::DeductorOffice;
use ledgerly_core::{Decimal, Rate};

use crate::i18n::Tr;

/// The payroll settings as the form edits them: every field of [`PayrollConfig`], as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsDraft {
    /// Whether settings are recorded (the form alters them); `false` on a company without any.
    pub alters: bool,
    /// The PF rate in percent, as typed.
    pub pf_rate: String,
    /// Provident Fund: company code.
    pub pf_code: String,
    /// Provident Fund: company account group code.
    pub pf_account_group: String,
    /// Provident Fund: company security code.
    pub pf_security: String,
    /// Employee State Insurance: company code.
    pub esi_code: String,
    /// Employee State Insurance: name of the ESI branch office.
    pub esi_branch: String,
    /// National Pension Scheme: corporate registration number.
    pub nps_registration: String,
    /// National Pension Scheme: corporate branch office number.
    pub nps_branch: String,
    /// The professional tax registration number.
    pub pt_registration: String,
}

impl SettingsDraft {
    /// The empty form of a company with no payroll settings.
    #[must_use]
    pub fn blank() -> Self {
        Self {
            alters: false,
            pf_rate: String::new(),
            pf_code: String::new(),
            pf_account_group: String::new(),
            pf_security: String::new(),
            esi_code: String::new(),
            esi_branch: String::new(),
            nps_registration: String::new(),
            nps_branch: String::new(),
            pt_registration: String::new(),
        }
    }

    /// The alter form of the recorded settings, holding every field.
    #[must_use]
    pub fn of(c: &PayrollConfig) -> Self {
        let r = &c.registrations;
        Self {
            alters: true,
            pf_rate: rate_text(c.pf_rate),
            pf_code: c.pf_establishment.clone(),
            pf_account_group: r.pf_account_group_code.clone(),
            pf_security: r.pf_security_code.clone(),
            esi_code: c.esi_employer_code.clone(),
            esi_branch: r.esi_branch_office.clone(),
            nps_registration: r.nps_registration.clone(),
            nps_branch: r.nps_branch_office.clone(),
            pt_registration: c.pt_registration.clone(),
        }
    }

    /// The settings the form gives. Only a rate that cannot be read as a number is refused here;
    /// which rates are allowed is the API's rule.
    pub(super) fn build(&self, tr: &Tr) -> Result<PayrollConfig, String> {
        let typed = self.pf_rate.trim().trim_end_matches('%').trim();
        let Ok(rate) = typed.parse::<Decimal>() else {
            return Err(tr.t("payroll.settings.bad_rate"));
        };
        Ok(PayrollConfig {
            pf_rate: Rate(rate),
            pf_establishment: self.pf_code.clone(),
            esi_employer_code: self.esi_code.clone(),
            pt_registration: self.pt_registration.clone(),
            registrations: PayrollRegistrations {
                pf_account_group_code: self.pf_account_group.clone(),
                pf_security_code: self.pf_security.clone(),
                esi_branch_office: self.esi_branch.clone(),
                nps_registration: self.nps_registration.clone(),
                nps_branch_office: self.nps_branch.clone(),
            },
        })
    }
}

/// A rate as the form shows it: `12`, not `12.00`.
fn rate_text(rate: Rate) -> String {
    rate.0.normalize().to_string()
}

/// The deductor type the help names: Government or Others.
pub(super) fn office_label(office: DeductorOffice, tr: &Tr) -> String {
    match office {
        DeductorOffice::Government => tr.t("payroll.settings.government"),
        DeductorOffice::Other => tr.t("payroll.settings.others"),
    }
}

/// The recorded settings as the Masters tab lists them: a label and a value per line.
pub(super) fn view_lines(c: &PayrollConfig, tr: &Tr) -> Vec<(String, String)> {
    let r = &c.registrations;
    [
        (
            "payroll.settings.view.pf_rate",
            tr.tf(
                "payroll.settings.percent",
                &[("rate", &rate_text(c.pf_rate))],
            ),
        ),
        ("payroll.settings.view.pf_code", c.pf_establishment.clone()),
        (
            "payroll.settings.view.pf_account_group",
            r.pf_account_group_code.clone(),
        ),
        (
            "payroll.settings.view.pf_security",
            r.pf_security_code.clone(),
        ),
        (
            "payroll.settings.view.esi_code",
            c.esi_employer_code.clone(),
        ),
        (
            "payroll.settings.view.esi_branch",
            r.esi_branch_office.clone(),
        ),
        (
            "payroll.settings.view.nps_registration",
            r.nps_registration.clone(),
        ),
        (
            "payroll.settings.view.nps_branch",
            r.nps_branch_office.clone(),
        ),
        ("payroll.settings.view.pt", c.pt_registration.clone()),
    ]
    .into_iter()
    .map(|(key, value)| (tr.t(key), value))
    .collect()
}

/// The income tax line under the list and in the form: the company's TDS details, or that none
/// are recorded and where they are.
pub(super) fn income_tax_text(deductor: Option<&DeductorDetails>, tr: &Tr) -> String {
    match deductor {
        None => tr.t("payroll.settings.tds_none"),
        Some(d) => {
            let line = tr.tf(
                "payroll.settings.tds_line",
                &[
                    ("tan", &d.tan),
                    ("office", &office_label(d.office, tr)),
                    ("person", &d.responsible_name),
                    ("designation", &d.responsible_designation),
                ],
            );
            let (it, c) = (&d.income_tax, &d.statement);
            // The help's order: TAN registration number, circle/ward, branch/division, then the
            // person responsible's son/daughter of and PAN. Each is named, recorded or not.
            let empty = tr.t("payroll.settings.tds_empty");
            let fields: Vec<String> = [
                ("tds.details.tan_registration", &it.tan_registration),
                ("tds.details.circle_ward", &it.circle_ward),
                ("tds.details.branch", &c.branch),
                ("tds.details.parent", &it.responsible_parent),
                ("tds.details.responsible_pan", &c.responsible_pan),
            ]
            .into_iter()
            .map(|(key, value)| {
                let value = if value.is_empty() { &empty } else { value };
                format!("{} {value}", tr.t(key))
            })
            .collect();
            let fields = fields.join(" · ");
            format!(
                "{line} {}",
                tr.tf("payroll.settings.tds_also", &[("fields", &fields)])
            )
        }
    }
}
