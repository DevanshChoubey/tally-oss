//! The company's deductor/collector details and each ledger's TDS/TCS role.
//!
//! Modelled on the product's TDS and TCS master pages (help.tallysolutions.com
//! /tally-prime/india-tds/tds-masters-tally/ and /tally/create-tcs-masters/, read 2026-11-29):
//! company "Tax deduction and collection Account Number (TAN)", "Deductor Type" / "Collector
//! Type" and the person responsible; party ledgers "Is TDS Deductable" with a "Deductee Type"
//! and zero/lower deduction certificates; expense ledgers "Is TDS Applicable" with a "Nature of
//! Payment"; duty ledgers with "Type of duty/tax" TDS; and the TCS equivalents ("Buyer/Lessee
//! Type", "Nature of Goods").

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{LedgerId, Outcome, StateCode};
use ledgerly_model::TaxLedgerKind;
use ledgerly_store::Event;
use ledgerly_tds::{
    DeducteeType, DeductorOffice, DeductorStatus, LowerCertificate, NonResidentAnswers, PayeeAge,
    SurchargeBand, TcsNature, TdsNature, statement::GovernmentCategory,
};
use serde::{Deserialize, Serialize};

use super::TaxKind;
use crate::error::ApiError;
use crate::facade::Api;

/// Setting key of the company's TDS deductor details.
pub const TDS_DEDUCTOR_KEY: &str = "tds.deductor";
/// Setting key of the company's TCS collector details.
pub const TCS_COLLECTOR_KEY: &str = "tcs.collector";
/// What the statement file of a Government office adds to the batch header (Forms 26Q, 27Q and
/// 27EQ fields 54 to 61 and 68, Form 144 fields 54, 57, 58 and 68; tinpan.proteantech.in file
/// formats). Each is as typed; the statement refuses what its category needs and lacks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GovernmentDetails {
    /// Annexure 4 category; `None` while not answered.
    pub category: Option<GovernmentCategory>,
    /// The State of a State Government office, statutory body, autonomous body or local
    /// authority.
    pub state: Option<StateCode>,
    /// Annexure 3 ministry code, such as 46 for Railways; empty when not given.
    pub ministry: String,
    /// The ministry's name for code 99 (Others).
    pub ministry_other: String,
    /// PAO code.
    pub pao_code: String,
    /// PAO registration number.
    pub pao_registration: String,
    /// DDO code.
    pub ddo_code: String,
    /// DDO registration number.
    pub ddo_registration: String,
    /// Accounts Office Identification Number of the PAO, TO or CDDO.
    pub ain: String,
}

/// Prefix of a ledger's TDS role setting (`tds.ledger.<ledger id>`).
pub const TDS_LEDGER_PREFIX: &str = "tds.ledger.";
/// Prefix of a ledger's TCS role setting (`tcs.ledger.<ledger id>`).
pub const TCS_LEDGER_PREFIX: &str = "tcs.ledger.";
/// Prefix of a TCS collectee's permanent-establishment answer (`tcs.permanent_establishment.
/// <ledger id>`), stored as the JSON `true` or `false`; absent: not answered.
pub const TCS_PERMANENT_ESTABLISHMENT_PREFIX: &str = "tcs.permanent_establishment.";
/// Prefix of a TCS buyer's surcharge answers (`tcs.surcharge.<ledger id>`), stored as a JSON
/// object from the financial year's first calendar year to its [`TcsSurchargeAnswer`].
pub const TCS_SURCHARGE_PREFIX: &str = "tcs.surcharge.";

/// Prefix of a deductee's transporter's declaration (`tds.transporter.<ledger id>`): the financial
/// years it is held for. Absent in files saved before it was asked: none held.
pub const TDS_TRANSPORTER_PREFIX: &str = "tds.transporter.";

/// A buyer outside India's answer, for one financial year, to the facts the surcharge on TCS
/// turns on and the books cannot hold: the amounts collected or likely to be collected in the
/// year (Finance Act 2023 s.2(8) and the Finance Acts after it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TcsSurchargeAnswer {
    /// Whether the year's amounts stay within the first threshold (Rs 50 lakh; Rs 1 crore for a
    /// firm or company).
    pub within_surcharge_threshold: bool,
    /// When they do not, the band they fall in.
    #[serde(default)]
    pub past_threshold: Option<SurchargeBand>,
}

/// The company as a deductor (TDS) or collector (TCS).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeductorDetails {
    /// Tax deduction and collection account number.
    pub tan: String,
    /// The company's standing for the duty to deduct.
    pub status: DeductorStatus,
    /// Government office or other, for the deposit rule.
    pub office: DeductorOffice,
    /// Name of the person responsible for deducting or collecting.
    pub responsible_name: String,
    /// That person's designation.
    pub responsible_designation: String,
    /// What the quarterly statement file needs beyond the above (empty in details saved before
    /// it was asked for).
    #[serde(default)]
    pub statement: Box<StatementContact>,
    /// For each financial year, by its first calendar year, whether the company is a buyer for
    /// TDS on the purchase of goods: its turnover from business exceeded ten crore rupees in the
    /// preceding year and it is not a person the Central Government has notified (1961 s.194Q
    /// Explanation; 2025 s.402(6)). A year not listed is not answered.
    #[serde(default)]
    pub buyer_years: BTreeMap<i32, bool>,
    /// The company is a banking company, a co-operative society engaged in banking or a post
    /// office, which has its own limits for TDS on interest (1961 s.194A(3)(i)(a); 2025
    /// s.393(1) Table Sl. 5(ii)). Absent in details saved before it was asked: not a bank.
    #[serde(default)]
    pub bank: bool,
    /// An office of the Government: whether it deposits the tax with an income-tax challan
    /// (`Some(true)`) or without one, by book entry (`Some(false)`), which sets the due date
    /// (Income-tax Rules 1962 r.30(1) and r.37CA(1); Rules 2026 r.218(1)). `None` while not
    /// answered, and in details saved before it was asked; not read for other offices.
    #[serde(default)]
    pub government_challan: Option<bool>,
    /// An office of the Government: what its quarterly statement file adds (empty in details
    /// saved before it was asked, and not read for other offices).
    #[serde(default)]
    pub government: GovernmentDetails,
    /// For each financial year, by its first calendar year, whether the company is a seller for
    /// TCS on the sale of goods: its turnover from business exceeded ten crore rupees in the
    /// preceding year (1961 s.206C(1H) Explanation (b)). A year not listed is not answered.
    #[serde(default)]
    pub seller_years: BTreeMap<i32, bool>,
    /// The deductor's other income tax details (empty in details saved before they were
    /// asked for).
    #[serde(default)]
    pub income_tax: DeductorIncomeTax,
}

/// The income tax details the help's payroll statutory settings list
/// (<https://help.tallysolutions.com/enabling-payroll-in-tallyprime-tally/>, read 2026-11-30)
/// that are neither the fields above nor the statement file's: [`StatementContact`] holds the
/// deductor branch/division and the person responsible's PAN. None of them changes a figure,
/// and none is in a statement file Ledgerly writes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeductorIncomeTax {
    /// "TAN registration number".
    pub tan_registration: String,
    /// "Income tax circle/ward".
    pub circle_ward: String,
    /// The person responsible's "Son/daughter of".
    pub responsible_parent: String,
}

/// The deductor's and the responsible person's contact details the statement file asks for
/// (the batch header of Protean's file formats for Forms 26Q, 27EQ, 140 and 143). The company's
/// name, address, PIN code, state and PAN come from the company itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatementContact {
    /// Branch or division (Forms 26Q and 27EQ).
    pub branch: String,
    /// The deductor's e-mail.
    pub email: String,
    /// The deductor's country calling code, such as 91 (Forms 140 and 143).
    pub phone_country: String,
    /// The deductor's contact number (Forms 140 and 143).
    pub phone: String,
    /// The responsible person's PAN.
    pub responsible_pan: String,
    /// The responsible person's address lines, one to five.
    pub responsible_address: Vec<String>,
    /// The responsible person's state.
    pub responsible_state: Option<StateCode>,
    /// The responsible person's PIN code.
    pub responsible_pin: String,
    /// The responsible person's e-mail.
    pub responsible_email: String,
    /// The responsible person's country; empty means India (Forms 140 and 143).
    pub responsible_country: String,
    /// The responsible person's country calling code (Forms 140 and 143).
    pub responsible_phone_country: String,
    /// The responsible person's mobile number.
    pub responsible_mobile: String,
}

/// A lower-deduction certificate for one nature of payment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NatureCertificate {
    /// The nature it is for.
    pub nature: TdsNature,
    /// The certificate.
    pub certificate: LowerCertificate,
}

/// A lower-collection certificate for one nature of goods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoodsCertificate {
    /// The nature it is for.
    pub nature: TcsNature,
    /// The certificate.
    pub certificate: LowerCertificate,
}

/// What a ledger is for TDS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum TdsLedgerRole {
    /// A party TDS is deducted from ("Is TDS Deductable").
    Deductee {
        /// The deductee kind.
        deductee: DeducteeType,
        /// Lower-deduction certificates.
        certificates: Vec<NatureCertificate>,
        /// What the books record of the party's age, for the senior-citizen limit on interest
        /// paid by a bank. Absent in roles saved before it was asked: not recorded.
        #[serde(default)]
        age: PayeeAge,
        /// Per financial year (by its starting year), whether the deductee is a specified person
        /// under 1961 s.206AB(3), so it is deducted at the s.206AB rate (to 31-3-2025). Absent in
        /// roles saved before it was asked: no year answered. Stored as `[year, answer]` pairs.
        #[serde(default, with = "year_pairs")]
        non_filer_years: BTreeMap<i32, bool>,
        /// Answers for a party outside India, whose sums are taxed under 1961 s.195 (2025
        /// s.393(2) Sl. 17): the kind of income, a treaty claim, and the surcharge threshold.
        /// Absent in roles saved before they were asked: nothing answered.
        #[serde(default)]
        non_resident: NonResidentAnswers,
    },
    /// An expense ledger TDS applies to ("Is TDS Applicable").
    Expense {
        /// Its nature of payment.
        nature: TdsNature,
    },
    /// A TDS duty ledger; `None` takes any nature.
    Duty {
        /// The nature it is for.
        nature: Option<TdsNature>,
    },
}

/// What a ledger is for TCS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum TcsLedgerRole {
    /// A buyer or lessee TCS is collected from.
    Buyer {
        /// The buyer kind.
        buyer: DeducteeType,
        /// The buyer declared the goods are for manufacturing, processing or producing articles.
        manufacturing_declaration: bool,
        /// Lower-collection certificates.
        certificates: Vec<GoodsCertificate>,
        /// Whether its receipts for goods sold collect TCS (1961 s.206C(1H)). Absent in roles
        /// saved before it was asked: not applicable.
        #[serde(default)]
        sale_of_goods: ReceiptCollection,
        /// Per financial year (by its starting year), whether the buyer is a specified person
        /// under 1961 s.206CCA(3), so its receipts collect at the s.206CCA rate. Absent in roles
        /// saved before it was asked: no year answered. Stored as `[year, answer]` pairs: the
        /// role is an internally tagged enum, through which serde cannot read integer map keys.
        #[serde(default, with = "year_pairs")]
        non_filer_years: BTreeMap<i32, bool>,
    },
    /// A sales or income ledger TCS applies to ("Is TCS Applicable").
    Goods {
        /// Its nature of goods.
        nature: TcsNature,
    },
    /// A TCS duty ledger; `None` takes any nature.
    Duty {
        /// The nature it is for.
        nature: Option<TcsNature>,
    },
}

/// Whether a buyer's receipts collect TCS on the sale of goods (1961 s.206C(1H), to
/// 31-3-2025).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptCollection {
    /// The buyer's receipts collect nothing on the sale of goods.
    #[default]
    NotApplicable,
    /// The buyer's receipts collect TCS on the consideration above the year's limit.
    Collect,
    /// The buyer deducts TDS on its purchases (the second proviso to s.206C(1H)): nothing is
    /// collected.
    BuyerDeductsTds,
}

/// A TDS role as the ledger's role form chooses it. What the form does not show (a deductee's
/// lower-deduction certificates) is kept by [`Api::alter_tds_ledger_role`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TdsRoleChoice {
    /// No TDS role.
    NotApplicable,
    /// A party TDS is deducted from, of this kind.
    Deductee(DeducteeType),
    /// An expense ledger of this nature of payment.
    Expense(TdsNature),
    /// A duty ledger for this nature, or `None` for any.
    Duty(Option<TdsNature>),
}

/// A TCS role as the ledger's role form chooses it. What the form does not show (a buyer's
/// declaration and lower-collection certificates) is kept by [`Api::alter_tcs_ledger_role`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TcsRoleChoice {
    /// No TCS role.
    NotApplicable,
    /// A buyer or lessee TCS is collected from, of this kind.
    Buyer(DeducteeType),
    /// A sales or income ledger of this nature of goods.
    Goods(TcsNature),
    /// A duty ledger for this nature, or `None` for any.
    Duty(Option<TcsNature>),
}

/// Why a TAN is refused, or `None` when it has the shape of one: ten letters and digits.
#[must_use]
pub fn tan_problem(tan: &str) -> Option<&'static str> {
    if tan.len() != 10 {
        return Some("a TAN has ten characters");
    }
    if !tan
        .chars()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    {
        return Some("a TAN has only capital letters and digits");
    }
    None
}

fn deductor_key(kind: TaxKind) -> &'static str {
    match kind {
        TaxKind::Tds => TDS_DEDUCTOR_KEY,
        TaxKind::Tcs => TCS_COLLECTOR_KEY,
    }
}

fn parse<T: for<'de> Deserialize<'de>>(key: &str, value: &str) -> Result<T, ApiError> {
    serde_json::from_str(value).map_err(|_| ApiError::BadSetting {
        key: key.to_owned(),
        value: value.to_owned(),
    })
}

fn to_json<T: Serialize>(key: &str, value: &T) -> Result<String, ApiError> {
    serde_json::to_string(value).map_err(|e| ApiError::BadSetting {
        key: key.to_owned(),
        value: e.to_string(),
    })
}

impl Api {
    /// The company's TDS deductor (`TaxKind::Tds`) or TCS collector details; `None` while the
    /// tax is not enabled.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read; [`ApiError::BadSetting`] when the stored
    /// details cannot be read.
    pub fn deductor_details(&self, kind: TaxKind) -> Result<Option<DeductorDetails>, ApiError> {
        let key = deductor_key(kind);
        match self.setting(key)? {
            None => Ok(None),
            Some(v) if v.is_empty() => Ok(None),
            Some(v) => parse(key, &v).map(Some),
        }
    }

    /// Enables the tax with `details`, or (with `None`) disables it. A TAN that is not ten
    /// capital letters and digits, an empty person responsible, or a responsible person's PAN
    /// (when given) that is not shaped like a PAN, is refused.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the change cannot be committed.
    pub fn set_deductor_details(
        &mut self,
        kind: TaxKind,
        details: Option<&DeductorDetails>,
    ) -> Result<Outcome<()>, ApiError> {
        let key = deductor_key(kind);
        let value = match details {
            None => String::new(),
            Some(d) => {
                if let Some(problem) = tan_problem(&d.tan) {
                    return Ok(Outcome::unsupported("TAN", problem));
                }
                if d.responsible_name.trim().is_empty() {
                    return Ok(Outcome::unsupported(
                        "Person responsible",
                        "enter the name of the person responsible for deducting or collecting",
                    ));
                }
                let pan = &d.statement.responsible_pan;
                if !pan.trim().is_empty()
                    && let Err(e) = ledgerly_core::Pan::parse(pan)
                {
                    return Ok(Outcome::unsupported(
                        "Responsible person's PAN",
                        e.to_string(),
                    ));
                }
                to_json(key, d)?
            }
        };
        self.change_setting(key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// Every ledger's TDS role.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read; [`ApiError::BadSetting`] for a role this
    /// build cannot read.
    pub fn tds_ledger_roles(&self) -> Result<BTreeMap<LedgerId, TdsLedgerRole>, ApiError> {
        self.roles(TDS_LEDGER_PREFIX)
    }

    /// Every ledger's TCS role.
    ///
    /// # Errors
    /// As [`Api::tds_ledger_roles`].
    pub fn tcs_ledger_roles(&self) -> Result<BTreeMap<LedgerId, TcsLedgerRole>, ApiError> {
        self.roles(TCS_LEDGER_PREFIX)
    }

    /// Every TCS collectee's answer to "has a permanent establishment in India" (Form 27EQ
    /// field 32; Form 143 field 13), by ledger. A ledger with no entry has not been answered.
    ///
    /// # Errors
    /// As [`Api::tds_ledger_roles`].
    pub fn tcs_permanent_establishments(&self) -> Result<BTreeMap<LedgerId, bool>, ApiError> {
        self.roles(TCS_PERMANENT_ESTABLISHMENT_PREFIX)
    }

    /// Records (or with `None` clears) whether a TCS collectee has a permanent establishment in
    /// India. The statement file asks it only of a collectee whose address is outside India.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the change cannot be committed; [`ApiError::Stale`] when the
    /// company file changed since it was read.
    pub fn set_tcs_permanent_establishment(
        &mut self,
        ledger: LedgerId,
        answer: Option<bool>,
    ) -> Result<Outcome<()>, ApiError> {
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if !books.masters.ledgers.contains_key(&ledger) {
            return Ok(Outcome::unsupported(
                "Permanent establishment in India",
                format!("there is no ledger with id {}", ledger.0),
            ));
        }
        let key = format!("{TCS_PERMANENT_ESTABLISHMENT_PREFIX}{}", ledger.0);
        let value = match answer {
            None => String::new(),
            Some(a) => to_json(&key, &a)?,
        };
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// The contractors whose transporter's declaration is held, with the financial years (each by
    /// its first calendar year) it is held for.
    ///
    /// # Errors
    /// As [`Api::tds_ledger_roles`].
    pub fn tds_transporters(&self) -> Result<BTreeMap<LedgerId, BTreeSet<i32>>, ApiError> {
        self.roles(TDS_TRANSPORTER_PREFIX)
    }

    /// Records (`held`) or clears that a deductee has declared, for the financial year starting in
    /// `year`, that it is a contractor in the business of plying, hiring or leasing goods
    /// carriages who owns ten or fewer of them at any time in the year (1961 s.194C(6); 2025
    /// s.393(4) Table Sl. 8). Its sums as a contractor are then paid with no tax. Refused for a
    /// ledger that is not a deductee, and without its PAN, which the declaration must carry.
    ///
    /// # Errors
    /// As [`Api::set_tds_ledger_role`].
    pub fn set_tds_transporter(
        &mut self,
        ledger: LedgerId,
        year: i32,
        held: bool,
    ) -> Result<Outcome<()>, ApiError> {
        const WHAT: &str = "Transporter's declaration";
        let key = format!("{TDS_TRANSPORTER_PREFIX}{}", ledger.0);
        let mut years = self.tds_transporters()?.remove(&ledger).unwrap_or_default();
        if held {
            if !matches!(
                self.tds_ledger_roles()?.get(&ledger),
                Some(TdsLedgerRole::Deductee { .. })
            ) {
                return Ok(Outcome::unsupported(
                    WHAT,
                    "The ledger is not a TDS deductee; make it one first.",
                ));
            }
            let books = match self.books()? {
                Outcome::Value(b) => b,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
            if !super::voucher::party_has_pan(&books, ledger) {
                return Ok(Outcome::unsupported(
                    WHAT,
                    "The declaration counts only with the contractor's PAN; enter it in the \
                     party's ledger first.",
                ));
            }
        }
        let changed = if held {
            years.insert(year)
        } else {
            years.remove(&year)
        };
        if !changed {
            return Ok(Outcome::Value(()));
        }
        let value = if years.is_empty() {
            String::new()
        } else {
            to_json(&key, &years)?
        };
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// Every TCS buyer's surcharge answers, by ledger and then by financial year (its first
    /// calendar year).
    ///
    /// # Errors
    /// As [`Api::tds_ledger_roles`].
    pub fn tcs_surcharge_answers(
        &self,
    ) -> Result<BTreeMap<LedgerId, BTreeMap<i32, TcsSurchargeAnswer>>, ApiError> {
        self.roles(TCS_SURCHARGE_PREFIX)
    }

    /// Records (or with `None` clears) a TCS buyer's surcharge answer for the financial year
    /// starting in `year`. The working reads it only for a buyer whose address is outside India.
    ///
    /// # Errors
    /// As [`Api::set_tcs_permanent_establishment`].
    pub fn set_tcs_surcharge_answer(
        &mut self,
        ledger: LedgerId,
        year: i32,
        answer: Option<TcsSurchargeAnswer>,
    ) -> Result<Outcome<()>, ApiError> {
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if !books.masters.ledgers.contains_key(&ledger) {
            return Ok(Outcome::unsupported(
                "Surcharge on TCS",
                format!("there is no ledger with id {}", ledger.0),
            ));
        }
        if answer.is_some_and(|a| a.within_surcharge_threshold && a.past_threshold.is_some()) {
            return Ok(Outcome::unsupported(
                "Surcharge on TCS",
                "A band is for a year past the first threshold; clear it, or answer that the \
                 year is not within the threshold.",
            ));
        }
        let key = format!("{TCS_SURCHARGE_PREFIX}{}", ledger.0);
        let mut years = self
            .tcs_surcharge_answers()?
            .remove(&ledger)
            .unwrap_or_default();
        match answer {
            Some(a) => years.insert(year, a),
            None => years.remove(&year),
        };
        let value = if years.is_empty() {
            String::new()
        } else {
            to_json(&key, &years)?
        };
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// The last stored value of every setting named `<prefix><ledger id>`, with its key, in ledger
    /// order. A cleared setting is listed with an empty value.
    pub(crate) fn ledger_settings(
        &self,
        prefix: &str,
    ) -> Result<Vec<(LedgerId, String, String)>, ApiError> {
        let mut latest: BTreeMap<u64, (String, String)> = BTreeMap::new();
        for record in self.journal()?.into_owned() {
            match record.event {
                Event::SettingChanged { key, after, .. } => {
                    if let Some(id) = key.strip_prefix(prefix).and_then(|s| s.parse::<u64>().ok()) {
                        latest.insert(id, (key, after));
                    }
                }
                Event::MasterCreated(_)
                | Event::MasterAltered { .. }
                | Event::MasterDeleted(_)
                | Event::VoucherPosted(_)
                | Event::VoucherAltered { .. }
                | Event::VoucherCancelled { .. }
                | Event::VoucherDeleted { .. }
                | Event::PeriodLocked { .. }
                | Event::StatementImported(_)
                | Event::MatchConfirmed(_)
                | Event::MatchRemoved(_)
                | Event::AiProposalRecorded(_)
                | Event::BankStatementStored { .. }
                | Event::Gstr2bImported { .. }
                | Event::ImsActionRecorded { .. }
                | Event::Gstr3bFiled { .. }
                | Event::DuplicateDismissed { .. }
                | Event::AiActivityRecorded(_)
                | Event::EDocRecorded(_) => {}
            }
        }
        Ok(latest
            .into_iter()
            .map(|(id, (key, value))| (LedgerId(id), key, value))
            .collect())
    }

    fn roles<T: for<'de> Deserialize<'de>>(
        &self,
        prefix: &str,
    ) -> Result<BTreeMap<LedgerId, T>, ApiError> {
        let mut out = BTreeMap::new();
        for (ledger, key, value) in self.ledger_settings(prefix)? {
            if !value.is_empty() {
                out.insert(ledger, parse(&key, &value)?);
            }
        }
        Ok(out)
    }

    /// Sets (or with `None` clears) a ledger's TDS role. A duty role needs the ledger's type of
    /// duty to be TDS.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the change cannot be committed; [`ApiError::Stale`] when the
    /// books are not loaded.
    pub fn set_tds_ledger_role(
        &mut self,
        ledger: LedgerId,
        role: Option<&TdsLedgerRole>,
    ) -> Result<Outcome<()>, ApiError> {
        let duty = matches!(role, Some(TdsLedgerRole::Duty { .. }));
        self.set_role(
            TDS_LEDGER_PREFIX,
            ledger,
            role,
            duty.then_some(TaxLedgerKind::Tds),
        )
    }

    /// Sets (or with `None` clears) a ledger's TCS role. A duty role needs the ledger's type of
    /// duty to be TCS.
    ///
    /// # Errors
    /// As [`Api::set_tds_ledger_role`].
    pub fn set_tcs_ledger_role(
        &mut self,
        ledger: LedgerId,
        role: Option<&TcsLedgerRole>,
    ) -> Result<Outcome<()>, ApiError> {
        let duty = matches!(role, Some(TcsLedgerRole::Duty { .. }));
        self.set_role(
            TCS_LEDGER_PREFIX,
            ledger,
            role,
            duty.then_some(TaxLedgerKind::Tcs),
        )
    }

    fn set_role<T: Serialize>(
        &mut self,
        prefix: &str,
        ledger: LedgerId,
        role: Option<&T>,
        duty_kind: Option<TaxLedgerKind>,
    ) -> Result<Outcome<()>, ApiError> {
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(found) = books.masters.ledgers.get(&ledger) else {
            return Ok(Outcome::unsupported(
                "TDS/TCS ledger details",
                format!("there is no ledger with id {}", ledger.0),
            ));
        };
        if let Some(kind) = duty_kind
            && found.tax.as_ref().map(|t| t.kind) != Some(kind)
        {
            return Ok(Outcome::unsupported(
                "Duty ledger",
                format!(
                    "set the type of duty/tax of {} to {} first",
                    found.name,
                    match kind {
                        TaxLedgerKind::Tcs => "TCS",
                        TaxLedgerKind::Tds
                        | TaxLedgerKind::Cgst
                        | TaxLedgerKind::Sgst
                        | TaxLedgerKind::Utgst
                        | TaxLedgerKind::Igst
                        | TaxLedgerKind::Cess
                        | TaxLedgerKind::Other => "TDS",
                    }
                ),
            ));
        }
        let key = format!("{prefix}{}", ledger.0);
        let value = match role {
            None => String::new(),
            Some(r) => to_json(&key, r)?,
        };
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// Alters a ledger's TDS role to `choice`, keeping a deductee's certificates when the
    /// ledger stays a deductee.
    ///
    /// # Errors
    /// As [`Api::set_tds_ledger_role`].
    pub fn alter_tds_ledger_role(
        &mut self,
        ledger: LedgerId,
        choice: TdsRoleChoice,
    ) -> Result<Outcome<()>, ApiError> {
        let (kept, age, non_filer_years, non_resident) =
            match self.tds_ledger_roles()?.remove(&ledger) {
                Some(TdsLedgerRole::Deductee {
                    certificates,
                    age,
                    non_filer_years,
                    non_resident,
                    ..
                }) => (certificates, age, non_filer_years, non_resident),
                Some(TdsLedgerRole::Expense { .. } | TdsLedgerRole::Duty { .. }) | None => (
                    Vec::new(),
                    PayeeAge::NotRecorded,
                    BTreeMap::new(),
                    NonResidentAnswers::default(),
                ),
            };
        let role = match choice {
            TdsRoleChoice::NotApplicable => None,
            TdsRoleChoice::Deductee(deductee) => Some(TdsLedgerRole::Deductee {
                deductee,
                certificates: kept,
                age,
                non_filer_years,
                non_resident,
            }),
            TdsRoleChoice::Expense(nature) => Some(TdsLedgerRole::Expense { nature }),
            TdsRoleChoice::Duty(nature) => Some(TdsLedgerRole::Duty { nature }),
        };
        self.set_tds_ledger_role(ledger, role.as_ref())
    }

    /// Records a deductee's age, keeping its type and certificates; a ledger that is not a
    /// deductee is refused.
    ///
    /// # Errors
    /// As [`Api::set_tds_ledger_role`].
    pub fn set_tds_payee_age(
        &mut self,
        ledger: LedgerId,
        age: PayeeAge,
    ) -> Result<Outcome<()>, ApiError> {
        match self.tds_ledger_roles()?.remove(&ledger) {
            Some(TdsLedgerRole::Deductee {
                deductee,
                certificates,
                non_filer_years,
                non_resident,
                ..
            }) => self.set_tds_ledger_role(
                ledger,
                Some(&TdsLedgerRole::Deductee {
                    deductee,
                    certificates,
                    age,
                    non_filer_years,
                    non_resident,
                }),
            ),
            Some(TdsLedgerRole::Expense { .. } | TdsLedgerRole::Duty { .. }) | None => {
                Ok(Outcome::unsupported(
                    "Age of a deductee",
                    "The ledger is not a TDS deductee; make it one first.",
                ))
            }
        }
    }

    /// Records, for the financial year starting in `year`, whether a deductee is a specified
    /// person under 1961 s.206AB(3) (`None` clears the answer), keeping the rest of its role; a
    /// ledger that is not a deductee is refused.
    ///
    /// # Errors
    /// As [`Api::set_tds_ledger_role`].
    pub fn set_tds_non_filer(
        &mut self,
        ledger: LedgerId,
        year: i32,
        answer: Option<bool>,
    ) -> Result<Outcome<()>, ApiError> {
        match self.tds_ledger_roles()?.remove(&ledger) {
            Some(TdsLedgerRole::Deductee {
                deductee,
                certificates,
                age,
                mut non_filer_years,
                non_resident,
            }) => {
                match answer {
                    Some(a) => non_filer_years.insert(year, a),
                    None => non_filer_years.remove(&year),
                };
                self.set_tds_ledger_role(
                    ledger,
                    Some(&TdsLedgerRole::Deductee {
                        deductee,
                        certificates,
                        age,
                        non_filer_years,
                        non_resident,
                    }),
                )
            }
            Some(TdsLedgerRole::Expense { .. } | TdsLedgerRole::Duty { .. }) | None => {
                Ok(Outcome::unsupported(
                    "Specified person (s.206AB)",
                    "The ledger is not a TDS deductee; make it one first.",
                ))
            }
        }
    }

    /// Records the answers for a deductee outside India (1961 s.195; 2025 s.393(2) Sl. 17),
    /// keeping the rest of its role; a ledger that is not a deductee is refused.
    ///
    /// # Errors
    /// As [`Api::set_tds_ledger_role`].
    pub fn set_tds_non_resident(
        &mut self,
        ledger: LedgerId,
        answers: NonResidentAnswers,
    ) -> Result<Outcome<()>, ApiError> {
        match self.tds_ledger_roles()?.remove(&ledger) {
            Some(TdsLedgerRole::Deductee {
                deductee,
                certificates,
                age,
                non_filer_years,
                ..
            }) => self.set_tds_ledger_role(
                ledger,
                Some(&TdsLedgerRole::Deductee {
                    deductee,
                    certificates,
                    age,
                    non_filer_years,
                    non_resident: answers,
                }),
            ),
            Some(TdsLedgerRole::Expense { .. } | TdsLedgerRole::Duty { .. }) | None => {
                Ok(Outcome::unsupported(
                    "Answers for a party outside India",
                    "The ledger is not a TDS deductee; make it one first.",
                ))
            }
        }
    }

    /// Alters a ledger's TCS role to `choice`, keeping a buyer's declaration and certificates
    /// when the ledger stays a buyer.
    ///
    /// # Errors
    /// As [`Api::set_tcs_ledger_role`].
    pub fn alter_tcs_ledger_role(
        &mut self,
        ledger: LedgerId,
        choice: TcsRoleChoice,
    ) -> Result<Outcome<()>, ApiError> {
        let (declared, kept, sale_of_goods, non_filer_years) =
            match self.tcs_ledger_roles()?.remove(&ledger) {
                Some(TcsLedgerRole::Buyer {
                    manufacturing_declaration,
                    certificates,
                    sale_of_goods,
                    non_filer_years,
                    ..
                }) => (
                    manufacturing_declaration,
                    certificates,
                    sale_of_goods,
                    non_filer_years,
                ),
                Some(TcsLedgerRole::Goods { .. } | TcsLedgerRole::Duty { .. }) | None => (
                    false,
                    Vec::new(),
                    ReceiptCollection::NotApplicable,
                    BTreeMap::new(),
                ),
            };
        let role = match choice {
            TcsRoleChoice::NotApplicable => None,
            TcsRoleChoice::Buyer(buyer) => Some(TcsLedgerRole::Buyer {
                buyer,
                manufacturing_declaration: declared,
                certificates: kept,
                sale_of_goods,
                non_filer_years,
            }),
            TcsRoleChoice::Goods(nature) => Some(TcsLedgerRole::Goods { nature }),
            TcsRoleChoice::Duty(nature) => Some(TcsLedgerRole::Duty { nature }),
        };
        self.set_tcs_ledger_role(ledger, role.as_ref())
    }

    /// Records whether a buyer's receipts collect TCS on the sale of goods, keeping the rest of
    /// its role; a ledger that is not a TCS buyer is refused.
    ///
    /// # Errors
    /// As [`Api::set_tcs_ledger_role`].
    pub fn set_tcs_receipt_collection(
        &mut self,
        ledger: LedgerId,
        collection: ReceiptCollection,
    ) -> Result<Outcome<()>, ApiError> {
        match self.tcs_ledger_roles()?.remove(&ledger) {
            Some(TcsLedgerRole::Buyer {
                buyer,
                manufacturing_declaration,
                certificates,
                non_filer_years,
                ..
            }) => self.set_tcs_ledger_role(
                ledger,
                Some(&TcsLedgerRole::Buyer {
                    buyer,
                    manufacturing_declaration,
                    certificates,
                    sale_of_goods: collection,
                    non_filer_years,
                }),
            ),
            Some(TcsLedgerRole::Goods { .. } | TcsLedgerRole::Duty { .. }) | None => {
                Ok(Outcome::unsupported(
                    "TCS on the sale of goods",
                    "The ledger is not a TCS buyer; make it one first.",
                ))
            }
        }
    }

    /// Records, for the financial year starting in `year`, whether a buyer is a specified person
    /// under 1961 s.206CCA(3) (`None` clears the answer), keeping the rest of its role; a ledger
    /// that is not a TCS buyer is refused.
    ///
    /// # Errors
    /// As [`Api::set_tcs_ledger_role`].
    pub fn set_tcs_non_filer(
        &mut self,
        ledger: LedgerId,
        year: i32,
        answer: Option<bool>,
    ) -> Result<Outcome<()>, ApiError> {
        match self.tcs_ledger_roles()?.remove(&ledger) {
            Some(TcsLedgerRole::Buyer {
                buyer,
                manufacturing_declaration,
                certificates,
                sale_of_goods,
                mut non_filer_years,
            }) => {
                match answer {
                    Some(a) => non_filer_years.insert(year, a),
                    None => non_filer_years.remove(&year),
                };
                self.set_tcs_ledger_role(
                    ledger,
                    Some(&TcsLedgerRole::Buyer {
                        buyer,
                        manufacturing_declaration,
                        certificates,
                        sale_of_goods,
                        non_filer_years,
                    }),
                )
            }
            Some(TcsLedgerRole::Goods { .. } | TcsLedgerRole::Duty { .. }) | None => {
                Ok(Outcome::unsupported(
                    "Specified person (s.206CCA)",
                    "The ledger is not a TCS buyer; make it one first.",
                ))
            }
        }
    }
}

/// A per-year map stored as `[year, answer]` pairs.
mod year_pairs {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(super) fn serialize<S: Serializer>(
        map: &BTreeMap<i32, bool>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        map.iter()
            .map(|(year, answer)| (*year, *answer))
            .collect::<Vec<_>>()
            .serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<i32, bool>, D::Error> {
        Ok(Vec::<(i32, bool)>::deserialize(deserializer)?
            .into_iter()
            .collect())
    }
}
