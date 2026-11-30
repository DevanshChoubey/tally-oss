//! The quarterly TDS or TCS statement as the text file the validation utility (FVU) reads.
//!
//! The rows and challans come from [`Api::quarterly_return`]; the layout and every code from
//! [`ledgerly_tds::statement`], which cites Protean's published file formats. The file is
//! refused while the return lists anything to correct, and wherever the books do not record what
//! a mandatory field needs (the deductor's PAN, a collectee's kind, whether a collectee opted out
//! of the new tax regime) rather than filled in with a guess.

use std::collections::BTreeSet;

use ledgerly_core::{LedgerId, Outcome, Paise, VoucherId};
use ledgerly_model::EntityKind;
use ledgerly_tds::statement::{
    DeductorKind, ResponsiblePerson, RowReason, StatementChallan, StatementForm, StatementHeader,
    StatementRow, deductor_category, party_code, statement_state_code, tcs_collection_code,
    tds_section_code, write_statement,
};
use ledgerly_tds::{DeductorOffice, DeductorStatus, RateBasis, Regime};

use super::TaxKind;
use super::reports::{DeducteeRow, RowNature};
use crate::error::ApiError;
use crate::facade::Api;

/// The name written in the file header as the utility that prepared the file.
pub const UTILITY_NAME: &str = "Ledgerly";

/// What the statement file asks that the books do not hold, given when the file is made.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a separate yes/no answer the file format asks for"
)]
pub struct StatementOptions {
    /// File sequence number (1 for the first file of the statement).
    pub sequence: u32,
    /// A regular statement of this form was filed for an earlier period.
    pub earlier_regular: bool,
    /// The 15-digit token number of that previous regular statement.
    pub previous_token: Option<String>,
    /// The deductor's address changed since the last return (Forms 26Q and 27EQ).
    pub address_changed: bool,
    /// The responsible person's address changed since the last return (Forms 26Q and 27EQ).
    pub responsible_address_changed: bool,
    /// TCS: every collectee of the quarter is resident in India, and has not opted out of the
    /// new tax regime unless listed in `opted_out`. Without it a TCS file is refused.
    pub collectees_confirmed: bool,
    /// TCS: the collectees who opted out of the new tax regime (115BAC(1A) of the 1961 Act,
    /// 202(1) of the 2025 Act).
    pub opted_out: BTreeSet<LedgerId>,
}

/// A statement file ready to be validated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementFile {
    /// The form, as [`super::reports::ReturnData::form`] names it.
    pub form: &'static str,
    /// A file name for it (`<TAN>_<form>_Q<n>_<year>.txt`).
    pub file_name: String,
    /// The text, records ending CR LF.
    pub text: String,
}

const WHERE: &str = "The deductor's name, address, PIN code and PAN are in the company details; \
                     the e-mail, phone, branch and the person responsible in the TDS or TCS \
                     details; a party's name and PAN in its ledger.";

fn refused<T>(reason: impl Into<String>) -> Outcome<T> {
    Outcome::unsupported("Statement file", reason)
}

impl Api {
    /// The statement file for quarter `quarter` (1 to 4) of the year starting in April of
    /// `fy_start_year`.
    ///
    /// # Errors
    /// As [`Api::quarterly_return`].
    #[allow(
        clippy::too_many_lines,
        reason = "the header, then each challan with its rows, in the order of the file"
    )]
    pub fn statement_file(
        &self,
        tax: TaxKind,
        fy_start_year: i32,
        quarter: u8,
        options: &StatementOptions,
    ) -> Result<Outcome<StatementFile>, ApiError> {
        let data = match self.quarterly_return(tax, fy_start_year, quarter)? {
            Outcome::Value(d) => d,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if !data.uncertain.is_empty() {
            return Ok(refused(format!(
                "correct these first: {}",
                data.uncertain.join(" ")
            )));
        }
        let form = match (tax, data.regime) {
            (TaxKind::Tds, Regime::Act1961) => StatementForm::Form26Q,
            (TaxKind::Tds, Regime::Act2025) => StatementForm::Form140,
            (TaxKind::Tcs, Regime::Act1961) => StatementForm::Form27EQ,
            (TaxKind::Tcs, Regime::Act2025) => StatementForm::Form143,
        };
        if tax == TaxKind::Tcs && !options.collectees_confirmed {
            return Ok(refused(
                "the file asks, for each collectee, whether it is resident and whether it opted \
                 out of the new tax regime; confirm both for the quarter's collectees",
            ));
        }
        let Some(details) = self.deductor_details(tax)? else {
            return Ok(refused(format!("{} is not enabled", tax.label())));
        };
        match details.office {
            DeductorOffice::Other => {}
            DeductorOffice::Government => {
                return Ok(refused(
                    "a government office's statement needs its AIN, ministry and book-entry \
                     details, which are not recorded",
                ));
            }
        }
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let company = &books.company;
        let Some(pan) = company.pan.as_ref().map(|p| p.as_str().to_owned()) else {
            return Ok(refused(
                "the company's PAN is needed (batch header field 15); enter it in the company \
                 details",
            ));
        };
        // Annexure 4: K company, F firm (a limited liability partnership is a firm under the
        // Act), Q individual or HUF.
        let kind = match company.entity_kind {
            EntityKind::Company => DeductorKind::Company,
            EntityKind::Llp | EntityKind::Partnership => DeductorKind::Firm,
            EntityKind::Proprietorship => DeductorKind::IndividualHuf,
            EntityKind::Other => {
                return Ok(refused(
                    "the company's legal form is Other; the file needs its deductor category \
                     (trust, AOP, body of individuals, HUF and so on), which is not recorded",
                ));
            }
        };
        let state = company.address.state.unwrap_or(company.state);
        let Some(state) = statement_state_code(state.get()) else {
            return Ok(refused(format!(
                "the company's state {} has no code in the file format's state list",
                state.name()
            )));
        };
        let c = &details.statement;
        let Some(responsible_state) = c.responsible_state else {
            return Ok(refused(
                "the responsible person's state is needed; enter it in the TDS or TCS details",
            ));
        };
        let Some(responsible_state) = statement_state_code(responsible_state.get()) else {
            return Ok(refused(format!(
                "the responsible person's state {} has no code in the file format's state list",
                responsible_state.name()
            )));
        };
        let india = |s: &str| {
            if s.trim().is_empty() {
                "India".to_owned()
            } else {
                s.trim().to_owned()
            }
        };
        let gstin = company
            .registrations
            .iter()
            .filter(|r| r.effective_from <= data.to)
            .max_by_key(|r| r.effective_from)
            .map(|r| r.gstin.as_str().to_owned());
        let header = StatementHeader {
            form,
            created: self.clock_date(),
            sequence: options.sequence,
            utility: UTILITY_NAME.to_owned(),
            tan: details.tan.clone(),
            pan,
            year: fy_start_year,
            quarter,
            name: company.name.clone(),
            branch: c.branch.trim().to_owned(),
            address: company.address.lines.clone(),
            country: india(&company.address.country),
            state,
            pin: company.address.pincode.clone().unwrap_or_default(),
            email: c.email.trim().to_owned(),
            phone_country: c.phone_country.trim().to_owned(),
            phone: c.phone.trim().to_owned(),
            category: deductor_category(kind),
            responsible: ResponsiblePerson {
                name: details.responsible_name.clone(),
                designation: details.responsible_designation.clone(),
                pan: c.responsible_pan.trim().to_owned(),
                address: c.responsible_address.clone(),
                state: responsible_state,
                pin: c.responsible_pin.trim().to_owned(),
                email: c.responsible_email.trim().to_owned(),
                country: india(&c.responsible_country),
                phone_country: c.responsible_phone_country.trim().to_owned(),
                mobile: c.responsible_mobile.trim().to_owned(),
            },
            gstin,
            earlier_regular: options.earlier_regular,
            previous_token: options.previous_token.clone(),
            address_changed: options.address_changed,
            responsible_address_changed: options.responsible_address_changed,
        };

        let payments = match self.stat_payments(tax)? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut challans: Vec<(VoucherId, StatementChallan)> = Vec::new();
        for ch in &data.challans {
            let Some(paid) = payments.iter().find(|p| p.payment == ch.payment) else {
                return Ok(refused(format!(
                    "payment {} is not a TDS or TCS payment",
                    ch.payment.0
                )));
            };
            let (Some(bsr), Some(number), Some(challan_date)) =
                (&ch.bsr_code, &ch.challan_number, ch.challan_date)
            else {
                return Ok(refused(format!(
                    "payment {}: enter the BSR code, challan number and challan date",
                    ch.payment.0
                )));
            };
            challans.push((
                ch.payment,
                StatementChallan {
                    // The deposit as per the challan (CD field 12 or 27, BH field 47), the whole
                    // payment even when part of it is for another quarter.
                    amount: paid.amount,
                    bsr_code: bsr.clone(),
                    challan_number: number.clone(),
                    date: challan_date,
                    rows: Vec::new(),
                },
            ));
        }
        for r in &data.deductees {
            let covering: Vec<(VoucherId, Paise)> = payments
                .iter()
                .flat_map(|p| {
                    p.challan
                        .covers
                        .iter()
                        .filter(|c| c.voucher == r.voucher)
                        .map(|c| (p.payment, c.amount))
                })
                .collect();
            let label = r.voucher.0;
            let [(payment, covered)] = covering.as_slice() else {
                return Ok(refused(format!(
                    "the tax on voucher {label} is paid by {} payments; the file gives a row one \
                     challan",
                    covering.len()
                )));
            };
            if *covered != r.tax {
                return Ok(refused(format!(
                    "voucher {label}: the payment covers {} of tax {}",
                    covered.to_rupees(),
                    r.tax.to_rupees()
                )));
            }
            let row = match statement_row(form, r, options, details.status) {
                Outcome::Value(row) => row,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
            let Some((_, ch)) = challans.iter_mut().find(|(id, _)| id == payment) else {
                return Ok(refused(format!(
                    "voucher {label}: its payment is not among the quarter's challans"
                )));
            };
            ch.rows.push(row);
        }
        let challans: Vec<StatementChallan> = challans.into_iter().map(|(_, c)| c).collect();
        // General note 8: "No date should be a future date".
        let today = header.created;
        let latest = challans
            .iter()
            .flat_map(|c| std::iter::once(c.date).chain(c.rows.iter().map(|r| r.date)))
            .max();
        if let Some(latest) = latest.filter(|d| *d > today) {
            return Ok(refused(format!(
                "the file may hold no date after the day it is made ({today}); the quarter has \
                 {latest}"
            )));
        }
        let text = match write_statement(&header, &challans)? {
            Outcome::Value(t) => t,
            Outcome::Unsupported(u) => {
                return Ok(Outcome::unsupported(
                    u.what,
                    format!("{} {WHERE}", u.reason),
                ));
            }
        };
        let next = (fy_start_year + 1).rem_euclid(100);
        Ok(Outcome::Value(StatementFile {
            form: data.form,
            file_name: format!(
                "{}_{}_Q{quarter}_{fy_start_year}-{next:02}.txt",
                details.tan,
                form.number()
            ),
            text,
        }))
    }
}

fn statement_row(
    form: StatementForm,
    r: &DeducteeRow,
    options: &StatementOptions,
    deductor: DeductorStatus,
) -> Outcome<StatementRow> {
    let pan = (r.pan != "PANNOTAVBL").then_some(r.pan.as_str());
    let party_code = match party_code(form, r.party_type, pan) {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => {
            return Outcome::unsupported(u.what, format!("{}: {}", r.party_name, u.reason));
        }
    };
    let section = match r.nature {
        RowNature::Tds(n) => tds_section_code(form, n, r.party_type, deductor, &r.section),
        RowNature::Tcs(n) => tcs_collection_code(form, n, r.date),
    };
    let section_code = match section {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => {
            return Outcome::unsupported(u.what, format!("{}: {}", r.party_name, u.reason));
        }
    };
    let reason = match r.rate_basis {
        RateBasis::Normal => RowReason::None,
        RateBasis::NoPan => RowReason::NoPan,
        RateBasis::NonFiler => RowReason::NonFiler,
        RateBasis::LowerCertificate => RowReason::Certificate,
    };
    Outcome::Value(StatementRow {
        pan: r.pan.clone(),
        reference: r.party.map_or_else(String::new, |p| p.0.to_string()),
        name: r.party_name.clone(),
        party_code: party_code.to_owned(),
        section_code: section_code.to_owned(),
        date: r.date,
        amount: r.amount,
        tax: r.tax,
        // The tax is deducted or collected when the bill is entered.
        tax_date: r.date,
        rate: r.rate,
        reason,
        certificate: r.certificate.clone(),
        non_resident: false,
        opted_out: r.party.is_some_and(|p| options.opted_out.contains(&p)),
    })
}
