//! The quarterly TDS or TCS statement as the text file the validation utility (FVU) reads.
//!
//! The rows and challans come from [`Api::quarterly_return`]; the layout and every code from
//! [`ledgerly_tds::statement`], which cites Protean's published file formats. The file is
//! refused while the return lists anything to correct, and wherever the books do not record what
//! a mandatory field needs (the deductor's PAN, a collectee's kind, whether a collectee opted out
//! of the new tax regime) rather than filled in with a guess.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Decimal, LedgerId, Outcome, Paise, Rate, VoucherId};
use ledgerly_model::{Books, EntityKind};
pub use ledgerly_tds::statement::ChallanSplit;
use ledgerly_tds::statement::{
    AbroadRow, DeductorKind, GovernmentHeader, ResponsiblePerson, RowReason, StatementChallan,
    StatementForm, StatementHeader, StatementRow, deductor_category, non_resident_section_code,
    party_code, remittance_code, statement_country_code, statement_state_code, takes_within_limit,
    tcs_collection_code, tds_section_code, write_statement_with_nil,
};
use ledgerly_tds::{DeductorOffice, DeductorStatus, RateBasis, Regime, TcsNature};

use super::deposit::{statement_problem, sums};
use super::masters::DeductorDetails;
use super::payment::Challan;

use super::TaxKind;
use super::reports::{AbroadDetail, DeducteeRow, ReturnData, RowNature};
use super::untaxed::UntaxedReason;
use super::voucher::{Residence, residence, shown_name};
use crate::error::ApiError;
use crate::facade::Api;

/// The name written in the file header as the utility that prepared the file.
pub const UTILITY_NAME: &str = "Ledgerly";

/// What the statement file asks that the books do not hold, given when the file is made.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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
    /// TCS: every collectee of the quarter has not opted out of the new tax regime unless
    /// listed in `opted_out`. Without it a TCS file is refused. Residence is read from the
    /// books, not from this: a collectee whose address is outside India is written as not
    /// resident, with its permanent-establishment answer ([`Api::set_tcs_permanent_establishment`]),
    /// and refused while that is not recorded (rounds s63 and s68).
    pub collectees_confirmed: bool,
    /// The collectees (TCS) or deductees (Form 27Q, Form 144) who opted out of the new tax
    /// regime (115BAC(1A) of the 1961 Act, 202(1) of the 2025 Act).
    pub opted_out: BTreeSet<LedgerId>,
    /// Form 27Q and Form 144: whether each deductee of the quarter opted out of the new tax
    /// regime is confirmed, those who did being listed in `opted_out` (27Q DD field 49, 144 DD
    /// field 14). Without it the file is refused.
    pub deductees_confirmed: bool,
    /// Form 27Q: each challan's income-tax, surcharge and cess as the challan shows them (CD
    /// fields 22 to 24), by its payment voucher.
    pub challan_splits: BTreeMap<VoucherId, ChallanSplit>,
    /// Forms 26Q and 140: also give the quarter's sums within the limit, on which no tax was
    /// deducted, with remark Y. The rules do not ask for them.
    pub within_limit: bool,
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
    /// The sums within the limit asked for ([`StatementOptions::within_limit`]) that the file
    /// cannot hold, each in words with the reason.
    pub left_out: Vec<String>,
}

const WHERE: &str = "The deductor's name, address, PIN code and PAN are in the company details; \
                     the e-mail, phone, branch and the person responsible in the TDS or TCS \
                     details; a party's name and PAN in its ledger.";

fn refused<T>(reason: impl Into<String>) -> Outcome<T> {
    Outcome::unsupported("Statement file", reason)
}

/// The rows with no tax a file gives under its nil challan, and the sums within the limit asked
/// for that cannot be rows, in words.
struct NilRows {
    rows: Vec<StatementRow>,
    left_out: Vec<String>,
}

/// The rows of the quarter's sums with no tax: those whose particulars the rules ask for, and with
/// `options.within_limit` the sums within the limit.
#[allow(
    clippy::too_many_lines,
    reason = "each reason for no tax, then the row's fields in the order of the file"
)]
fn nil_rows(
    form: StatementForm,
    data: &ReturnData,
    books: &Books,
    deductor: DeductorStatus,
    options: &StatementOptions,
) -> Outcome<NilRows> {
    let mut out = NilRows {
        rows: Vec::new(),
        left_out: Vec::new(),
    };
    for u in &data.untaxed {
        let (reason, certificate) = match &u.reason {
            UntaxedReason::NilCertificate(n) => (RowReason::Certificate, Some(n.clone())),
            UntaxedReason::Transporter => (RowReason::Transporter, None),
            UntaxedReason::ManufacturingDeclaration => (RowReason::Declaration, None),
            UntaxedReason::WithinLimit if options.within_limit && !form.is_tcs() => {
                (RowReason::WithinLimit, None)
            }
            UntaxedReason::WithinLimit => continue,
            UntaxedReason::LimitPassedOn(_) => {
                if options.within_limit {
                    out.left_out.push(u.text());
                }
                continue;
            }
        };
        let named = |x: ledgerly_core::Unsupported| {
            Outcome::unsupported(x.what, format!("{}: {}", u.party_name, x.reason))
        };
        let party = u.party.and_then(|p| books.masters.ledgers.get(&p));
        if let (true, Some(p)) = (form.is_tcs(), u.party)
            && !matches!(residence(books, p), Residence::India)
        {
            return refused(format!(
                "{}: the row of a sale with no TCS to a buyer outside India is not built",
                u.party_name
            ));
        }
        let pan = party
            .and_then(|l| l.party.as_ref())
            .and_then(ledgerly_model::PartyDetails::pan_on_record)
            .map(str::to_owned);
        let section = match (u.nature, u.goods) {
            (Some(nature), _) => tds_section_code(form, nature, u.party_type, deductor, &u.section),
            (None, Some(goods)) => tcs_collection_code(form, goods, u.date),
            (None, None) => continue,
        };
        // Not asked for by the rules, so a sum the file cannot hold is named, not refused.
        if reason == RowReason::WithinLimit {
            let holds = match &section {
                Outcome::Value(code) => takes_within_limit(form, code),
                Outcome::Unsupported(_) => false,
            };
            if !holds || pan.is_none() {
                let why = if holds {
                    "the party has no PAN"
                } else {
                    "the file takes no such row for this section"
                };
                out.left_out
                    .push(format!("{} Not in the file: {why}.", u.text()));
                continue;
            }
        }
        let party_code = match party_code(form, u.party_type, pan.as_deref()) {
            Outcome::Value(c) => c,
            Outcome::Unsupported(x) => return named(x),
        };
        let section_code = match section {
            Outcome::Value(c) => c,
            Outcome::Unsupported(x) => return named(x),
        };
        out.rows.push(StatementRow {
            pan: pan.unwrap_or_else(|| "PANNOTAVBL".to_owned()),
            reference: reference(u.party),
            name: u.party_name.clone(),
            party_code: party_code.to_owned(),
            section_code: section_code.to_owned(),
            date: u.date,
            amount: u.amount,
            tax: Paise::ZERO,
            tax_date: u.date,
            rate: Rate(Decimal::ZERO),
            reason,
            certificate,
            non_resident: false,
            permanent_establishment: None,
            collected_split: None,
            opted_out: u.party.is_some_and(|p| options.opted_out.contains(&p)),
            abroad: None,
        });
    }
    Outcome::Value(out)
}

/// The party's reference number in the file: its ledger's id, in the ten characters the File
/// Validation Utility asks for (see [`StatementRow::reference`]).
fn reference(party: Option<LedgerId>) -> String {
    party.map_or_else(String::new, |p| format!("{:010}", p.0))
}

/// Whether every deduction `challan` pays is a row of this file.
fn all_in_file(challan: &Challan, rows: &[DeducteeRow]) -> bool {
    challan
        .covers
        .iter()
        .all(|c| rows.iter().any(|r| r.voucher == c.voucher))
}

impl Api {
    /// The statement file for quarter `quarter` (1 to 4) of the year starting in April of
    /// `fy_start_year`.
    ///
    /// # Errors
    /// As [`Api::quarterly_return`].
    pub fn statement_file(
        &self,
        tax: TaxKind,
        fy_start_year: i32,
        quarter: u8,
        options: &StatementOptions,
    ) -> Result<Outcome<StatementFile>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::TdsReports,
            crate::security::Action::Print,
        )?;
        self.statement_for(tax, fy_start_year, quarter, options, false)
    }

    /// The Form 27Q (Form 144 under the 2025 Act) statement file for a quarter: TDS on sums to
    /// non-residents.
    ///
    /// # Errors
    /// As [`Api::non_resident_return`].
    pub fn non_resident_statement_file(
        &self,
        fy_start_year: i32,
        quarter: u8,
        options: &StatementOptions,
    ) -> Result<Outcome<StatementFile>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::TdsReports,
            crate::security::Action::Print,
        )?;
        self.statement_for(TaxKind::Tds, fy_start_year, quarter, options, true)
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the header, then each challan with its rows, in the order of the file"
    )]
    fn statement_for(
        &self,
        tax: TaxKind,
        fy_start_year: i32,
        quarter: u8,
        options: &StatementOptions,
        abroad: bool,
    ) -> Result<Outcome<StatementFile>, ApiError> {
        let data = match self.return_for(tax, fy_start_year, quarter, abroad)? {
            Outcome::Value(d) => d,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if !data.uncertain.is_empty() {
            return Ok(refused(format!(
                "correct these first: {}",
                data.uncertain.join(" ")
            )));
        }
        let form = match (tax, data.regime, abroad) {
            (TaxKind::Tds, Regime::Act1961, false) => StatementForm::Form26Q,
            (TaxKind::Tds, Regime::Act2025, false) => StatementForm::Form140,
            (TaxKind::Tds, Regime::Act1961, true) => StatementForm::Form27Q,
            (TaxKind::Tds, Regime::Act2025, true) => StatementForm::Form144,
            (TaxKind::Tcs, Regime::Act1961, _) => StatementForm::Form27EQ,
            (TaxKind::Tcs, Regime::Act2025, _) => StatementForm::Form143,
        };
        if abroad && !options.deductees_confirmed {
            return Ok(refused(
                "the file asks, for each deductee, whether it opted out of the new tax regime; \
                 confirm it for the quarter's deductees",
            ));
        }
        if tax == TaxKind::Tcs && !options.collectees_confirmed {
            return Ok(refused(
                "the file asks, for each collectee, whether it opted out of the new tax regime; \
                 confirm it for the quarter's collectees",
            ));
        }
        let input = HeaderInput {
            form,
            year: fy_start_year,
            quarter,
            to: data.to,
            sequence: options.sequence,
            earlier_regular: options.earlier_regular,
            previous_token: options.previous_token.clone(),
            address_changed: options.address_changed,
            responsible_address_changed: options.responsible_address_changed,
        };
        let (header, details) = match self.statement_header(tax, &input)? {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };

        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let payments = match self.stat_payments(tax)? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut challans: Vec<(VoucherId, StatementChallan)> = Vec::new();
        for ch in &data.challans {
            let Some(paid) = payments.iter().find(|p| p.payment == ch.payment) else {
                return Ok(refused(format!(
                    "{} is not a TDS or TCS payment",
                    shown_name(&books, ch.payment)
                )));
            };
            let (Some(bsr), Some(number), Some(challan_date)) =
                (&ch.bsr_code, &ch.challan_number, ch.challan_date)
            else {
                let what = if header.government.as_ref().is_some_and(|g| g.book_entry) {
                    "the Form 24G receipt number, DDO serial number and transfer voucher date"
                } else {
                    "the BSR code, challan number and challan date"
                };
                return Ok(refused(format!(
                    "{}: enter {what}",
                    shown_name(&books, ch.payment)
                )));
            };
            let late = self.late_deposit_of(&books, &paid.challan, challan_date)?;
            let label = shown_name(&books, ch.payment);
            if let Some(why) = statement_problem(&label, &paid.challan, late.as_ref())? {
                return Ok(refused(why));
            }
            let deposit = sums(&paid.challan)?;
            let charged = !deposit.interest.is_zero() || !deposit.fee.is_zero();
            if charged && !all_in_file(&paid.challan, &data.deductees) {
                return Ok(refused(format!(
                    "{label} holds interest or a fee and pays deductions that are not all \
                     in this file (of another quarter, or to parties in and outside India), so \
                     each file would claim the whole of it; pay each file's deductions by a \
                     payment of its own"
                )));
            }
            challans.push((
                ch.payment,
                StatementChallan {
                    // The deposit as per the challan (CD field 12 or 27, BH field 47), the whole
                    // payment even when part of it is for another quarter.
                    amount: deposit
                        .tax
                        .checked_add(deposit.rounding)
                        .map_err(ledgerly_tds::TdsError::from)?,
                    interest: deposit.interest,
                    fee: deposit.fee,
                    bsr_code: bsr.clone(),
                    challan_number: number.clone(),
                    date: challan_date,
                    rows: Vec::new(),
                    split: options.challan_splits.get(&ch.payment).copied(),
                },
            ));
        }
        let establishments = if tax == TaxKind::Tcs {
            self.tcs_permanent_establishments()?
        } else {
            BTreeMap::new()
        };
        for r in &data.deductees {
            let nature = match r.nature {
                RowNature::Tds(n) => Some(n),
                RowNature::Tcs(_) => None,
            };
            let covering: Vec<(VoucherId, Paise)> = payments
                .iter()
                .flat_map(|p| {
                    p.challan
                        .covers
                        .iter()
                        .filter(|c| c.voucher == r.voucher && c.pays(nature))
                        .map(|c| (p.payment, c.amount))
                })
                .collect();
            let label = shown_name(&books, r.voucher);
            let [(payment, covered)] = covering.as_slice() else {
                return Ok(refused(format!(
                    "the tax on {label} is paid by {} payments; the file gives a row one \
                     challan",
                    covering.len()
                )));
            };
            if *covered != r.tax {
                return Ok(refused(format!(
                    "{label}: the payment covers {} of tax {}",
                    covered.to_rupees(),
                    r.tax.to_rupees()
                )));
            }
            let non_resident = match collectee_abroad(tax, r, &books) {
                Ok(n) => n,
                Err(reason) => return Ok(refused(reason)),
            };
            let establishment = if non_resident {
                match r.party.and_then(|p| establishments.get(&p)) {
                    Some(answer) => Some(*answer),
                    None => {
                        return Ok(refused(format!(
                            "{} is not resident; whether it has a permanent establishment in \
                             India (field 32 of Form 27EQ, field 13 of Form 143) is not recorded. \
                             Answer it in the buyer's TCS role form (TDS and TCS screen, T, \
                             Company and ledgers tab, Enter on the buyer)",
                            r.party_name
                        )));
                    }
                }
            } else {
                None
            };
            if non_resident && matches!(r.nature, RowNature::Tcs(TcsNature::SaleOfGoods)) {
                return Ok(refused(format!(
                    "{} is not resident; whether s.206C(1H) collects on goods sold to it is not \
                     built, so the row is not filed",
                    r.party_name
                )));
            }
            let row = match statement_row(
                form,
                r,
                options,
                details.status,
                (non_resident, establishment),
            ) {
                Outcome::Value(row) => row,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
            let Some((_, ch)) = challans.iter_mut().find(|(id, _)| id == payment) else {
                return Ok(refused(format!(
                    "{label}: its payment is not among the quarter's challans"
                )));
            };
            ch.rows.push(row);
        }
        let challans: Vec<StatementChallan> = challans.into_iter().map(|(_, c)| c).collect();
        let nil = match nil_rows(form, &data, &books, details.status, options) {
            Outcome::Value(rows) => rows,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        // General note 8: "No date should be a future date".
        let today = header.created;
        let latest = challans
            .iter()
            .flat_map(|c| std::iter::once(c.date).chain(c.rows.iter().map(|r| r.date)))
            // A nil challan is dated the last day of the quarter.
            .chain((!nil.rows.is_empty()).then_some(data.to))
            .max();
        if let Some(latest) = latest.filter(|d| *d > today) {
            return Ok(refused(format!(
                "the file may hold no date after the day it is made ({today}); the quarter has \
                 {latest}"
            )));
        }
        let text = match write_statement_with_nil(&header, &challans, &nil.rows)? {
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
            left_out: nil.left_out,
        }))
    }
}

/// What the batch header needs beyond the books and the deductor details.
#[derive(Debug, Clone)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a separate yes/no answer the file format asks for"
)]
pub(crate) struct HeaderInput {
    pub(crate) form: StatementForm,
    pub(crate) year: i32,
    pub(crate) quarter: u8,
    /// Last day of the quarter (the GSTIN in force then is written).
    pub(crate) to: ledgerly_core::Date,
    pub(crate) sequence: u32,
    pub(crate) earlier_regular: bool,
    pub(crate) previous_token: Option<String>,
    pub(crate) address_changed: bool,
    pub(crate) responsible_address_changed: bool,
}

impl Api {
    /// The batch header from the company, the deductor details of `tax` and `input`; refused
    /// where a mandatory field is not recorded.
    #[allow(
        clippy::too_many_lines,
        reason = "each batch header field from where the books keep it, in the order of the file"
    )]
    pub(crate) fn statement_header(
        &self,
        tax: TaxKind,
        input: &HeaderInput,
    ) -> Result<Outcome<(StatementHeader, DeductorDetails)>, ApiError> {
        let Some(details) = self.deductor_details(tax)? else {
            return Ok(refused(format!("{} is not enabled", tax.label())));
        };
        let government = match details.office {
            DeductorOffice::Other => None,
            DeductorOffice::Government => match government_header(&details) {
                Ok(g) => Some(g),
                Err(why) => return Ok(refused(why)),
            },
        };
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
        // A Government office's category is its own (Annexure 4 A to N), whatever its legal form.
        let category = match (&government, company.entity_kind) {
            (Some(g), _) => g.category.code(),
            (None, EntityKind::Company) => deductor_category(DeductorKind::Company),
            (None, EntityKind::Llp | EntityKind::Partnership) => {
                deductor_category(DeductorKind::Firm)
            }
            (None, EntityKind::Proprietorship) => deductor_category(DeductorKind::IndividualHuf),
            (None, EntityKind::Other) => {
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
        // The field is optional; with several GSTINs none is picked for the deductor (round s110).
        let gstin = match company.registrations.as_slice() {
            [only] if only.effective_from <= input.to => Some(only.gstin.as_str().to_owned()),
            [] | [_] | [_, _, ..] => None,
        };
        let header = StatementHeader {
            form: input.form,
            created: self.clock_date(),
            sequence: input.sequence,
            utility: UTILITY_NAME.to_owned(),
            tan: details.tan.clone(),
            pan,
            year: input.year,
            quarter: input.quarter,
            name: company.name.clone(),
            branch: c.branch.trim().to_owned(),
            address: company.address.lines.clone(),
            country: india(&company.address.country),
            state,
            pin: company.address.pincode.clone().unwrap_or_default(),
            email: c.email.trim().to_owned(),
            phone_country: c.phone_country.trim().to_owned(),
            phone: c.phone.trim().to_owned(),
            category,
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
            earlier_regular: input.earlier_regular,
            previous_token: input.previous_token.clone(),
            address_changed: input.address_changed,
            responsible_address_changed: input.responsible_address_changed,
            government,
        };
        Ok(Outcome::Value((header, details)))
    }
}

/// A Government office's batch header fields from its details (round s62), refused while the
/// category or the way it deposits is not answered, or a State one's State has no code in the
/// formats' State list. What its category needs beyond that is refused by the file writer.
fn government_header(details: &DeductorDetails) -> Result<GovernmentHeader, String> {
    let g = &details.government;
    let Some(category) = g.category else {
        return Err(
            "the category of the Government office is needed (batch header field \
                    32); choose it in the TDS or TCS details"
                .to_owned(),
        );
    };
    let Some(challan) = details.government_challan else {
        return Err(
            "whether the Government office deposits with an income-tax challan or by \
                    book entry is needed; answer it in the TDS or TCS details"
                .to_owned(),
        );
    };
    let state = match (category.of_state(), g.state) {
        (true, Some(state)) => match statement_state_code(state.get()) {
            Some(code) => Some(code),
            None => {
                return Err(format!(
                    "the Government office's State {} has no code in the file format's State \
                     list",
                    state.name()
                ));
            }
        },
        (true, None) | (false, _) => None,
    };
    let ministry = g.ministry.trim();
    Ok(GovernmentHeader {
        category,
        state,
        ministry: (!ministry.is_empty()).then(|| ministry.to_owned()),
        ministry_other: g.ministry_other.trim().to_owned(),
        pao_code: g.pao_code.trim().to_owned(),
        pao_registration: g.pao_registration.trim().to_owned(),
        ddo_code: g.ddo_code.trim().to_owned(),
        ddo_registration: g.ddo_registration.trim().to_owned(),
        ain: g.ain.trim().to_owned(),
        book_entry: !challan,
    })
}

/// Whether a TCS row's collectee is not resident (27EQ field 31, 143 field 11), from where the
/// buyer's address puts it as the file is made: the TCS working keeps no residence. A collectee
/// outside India is `true`, which the file writer refuses while whether it has a permanent
/// establishment in India (27EQ field 32) is not recorded; a country not on the list is refused
/// here. Never "resident" for a party the books place outside India (round s63). TDS rows are
/// `false`: a sum to a non-resident is in Form 27Q or 144, with its own fields.
fn collectee_abroad(tax: TaxKind, r: &DeducteeRow, books: &Books) -> Result<bool, String> {
    match tax {
        TaxKind::Tds => Ok(false),
        TaxKind::Tcs => {
            let Some(party) = r.party else {
                return Err(format!(
                    "{}: the TCS line names no buyer, so whether the collectee is \
                     resident (field 31) cannot be told",
                    shown_name(books, r.voucher)
                ));
            };
            match residence(books, party) {
                Residence::India => Ok(false),
                Residence::Outside => Ok(true),
                Residence::Unlisted(name) => Err(format!(
                    "{}: the address names \"{name}\", which is not on the country list, so \
                     whether the collectee is resident (field 31) cannot be told; choose the \
                     country from the list in the party's address",
                    r.party_name
                )),
            }
        }
    }
}

fn statement_row(
    form: StatementForm,
    r: &DeducteeRow,
    options: &StatementOptions,
    deductor: DeductorStatus,
    (non_resident, permanent_establishment): (bool, Option<bool>),
) -> Outcome<StatementRow> {
    let pan = (r.pan != "PANNOTAVBL").then_some(r.pan.as_str());
    let party_code = match party_code(form, r.party_type, pan) {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => {
            return Outcome::unsupported(u.what, format!("{}: {}", r.party_name, u.reason));
        }
    };
    let section = match (&r.abroad, r.nature) {
        (Some(a), RowNature::Tds(_)) => non_resident_section_code(form, a.income),
        (None, RowNature::Tds(n)) => tds_section_code(form, n, r.party_type, deductor, &r.section),
        (_, RowNature::Tcs(n)) => tcs_collection_code(form, n, r.date),
    };
    let section_code = match section {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => {
            return Outcome::unsupported(u.what, format!("{}: {}", r.party_name, u.reason));
        }
    };
    let abroad = match &r.abroad {
        None => None,
        Some(a) => match abroad_row(form, a) {
            Outcome::Value(row) => Some(row),
            Outcome::Unsupported(u) => {
                return Outcome::unsupported(u.what, format!("{}: {}", r.party_name, u.reason));
            }
        },
    };
    let reason = match r.rate_basis {
        RateBasis::Normal => RowReason::None,
        RateBasis::NoPan => RowReason::NoPan,
        RateBasis::NonFiler => RowReason::NonFiler,
        RateBasis::LowerCertificate => RowReason::Certificate,
    };
    Outcome::Value(StatementRow {
        pan: r.pan.clone(),
        reference: reference(r.party),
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
        non_resident,
        permanent_establishment,
        collected_split: r.tcs_abroad.as_ref().map(|a| ChallanSplit {
            income_tax: a.income_tax,
            surcharge: a.surcharge,
            cess: a.cess,
        }),
        opted_out: r.party.is_some_and(|p| options.opted_out.contains(&p)),
        abroad,
    })
}

/// The Form 27Q or Form 144 part of a row to a non-resident.
fn abroad_row(form: StatementForm, a: &AbroadDetail) -> Outcome<AbroadRow> {
    let remittance = match remittance_code(form, a.income) {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => return Outcome::Unsupported(u),
    };
    let Some(iso) = ledgerly_model::country::country_code(&a.country) else {
        return Outcome::unsupported(
            "Country of residence",
            format!(
                "the address names \"{}\", which is not on the country list; choose the \
                 country from the list",
                a.country
            ),
        );
    };
    if iso == "IN" {
        return Outcome::unsupported(
            "Country of residence",
            "the sum was deducted under s.195 for a party outside India, but the party's address \
             now names India; correct the address, or the voucher if the party is resident",
        );
    }
    let Some(country) = statement_country_code(iso) else {
        return Outcome::unsupported(
            "Country of residence",
            format!(
                "the file's country list has no country named \"{}\"; enter this row by hand",
                a.country
            ),
        );
    };
    Outcome::Value(AbroadRow {
        income_tax: a.income_tax,
        surcharge: a.surcharge,
        cess: a.cess,
        country: country.to_owned(),
        remittance: remittance.to_owned(),
        // The voucher credits the party with the sum less the tax, so the tax is deducted from
        // the sum, not borne by the payer and grossed up (1961 s.195A; 2025 s.393(10)).
        grossed_up: false,
        // No source read says whether the rate includes surcharge and cess (PARITY-GAPS,
        // DELIBERATE), so no value is given and the writer refuses the file.
        file_rate: None,
    })
}
