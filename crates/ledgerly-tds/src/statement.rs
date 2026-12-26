//! The quarterly TDS or TCS statement as the text file the validation utility (FVU) reads.
//!
//! Every field position, fixed value and code below is taken from Protean's published file
//! formats (tinpan.proteantech.in/downloads/e-tds/, downloaded and read 2026-11-30):
//!
//! * Form 26Q, Income-tax Act 1961: `File_Format_26Q_Regular_Q1_to_Q4_Version_7.8_27052025_201011.xls`
//!   (version 7.8; version 7.4 of 21-09-2023 has the same fields for the records written here).
//! * Form 27EQ, Income-tax Act 1961: `File_Format_27EQ_Regular_Q1_to_Q4_Version_6.9_ 27052025_201011.xls`
//!   (version 6.9; version 6.7 of 02-11-2023 likewise).
//! * Form 140 (26Q), Income-tax Act 2025: `Form Number 140 - 26Q - Q1 to Q4_22072026.xlsx`
//!   (version 1.1, Tax Year 2026-27 onwards).
//! * Form 143 (27EQ), Income-tax Act 2025: `Form Number 143-27EQ - Q1 to Q4_22072026.xlsx`.
//! * Form 27Q, Income-tax Act 1961: `File_Format_27Q_Regular_Q1_to_Q4_Version_7.5_27052025_201011.xls`
//!   (version 7.5).
//! * Form 144 (27Q), Income-tax Act 2025: `Form Number 144-27Q - Q1 to Q4_22072026.xlsx`
//!   (version 1.1, Tax Year 2026-27 onwards).
//! * Form 138 (24Q, salary), Income-tax Act 2025: `Form Number 138-24Q - Q1 to Q3_22072026.xlsx`
//!   (version 1.1, Tax Year 2026-27 onwards, Q1 to Q3 only; read 2026-12-01). Its DD record has
//!   no rate (field 28 is "Remarks 11") and adds the date of deposit (field 29), whose remark
//!   asks for DDMMYYYY although its type column reads DECIMAL 7; the remark is followed. Its
//!   Annexure 2 note "A Specific Section Code Value can only be given once for an employee in a
//!   file" is not read as one row per employee: the legacy Form 24Q sheet (v6.3) carries the same
//!   note and says, at its PAN reference field, "A deductee may have multiple entries in a
//!   Statement".
//!
//! The file is `^`-delimited, one record per line ending CR LF, with one delimiter fewer than
//! the record's fields (general notes 2, 9 and 10). Amounts carry two decimals and the rate four
//! (notes 4 and 5); dates are `ddmmyyyy` (note 8). Records: one file header (FH), one batch
//! header (BH), a challan detail (CD) per challan and a deductee or collectee detail (DD) per
//! row under its challan.
//!
//! This module only lays out values it is given; [`write_statement`] refuses (`Unsupported`)
//! what a field cannot hold rather than shorten or guess it.

use ledgerly_core::{Date, Outcome, Paise, Rate};

use crate::error::TdsError;
use crate::nature::{DeducteeType, DeductorStatus, TcsNature, TdsNature};
use crate::non_resident::NonResidentIncome;
use crate::pack::{S194A, S393_5II_OTHER, S393_5II_SENIOR, S393_5III};

/// Which statement, and so which file format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatementForm {
    /// TDS other than salary, Income-tax Act 1961.
    Form26Q,
    /// TCS, Income-tax Act 1961.
    Form27EQ,
    /// TDS other than salary to residents, Income-tax Act 2025.
    Form140,
    /// TCS, Income-tax Act 2025.
    Form143,
    /// TDS other than salary to non-residents, Income-tax Act 1961.
    Form27Q,
    /// TDS other than salary to non-residents, Income-tax Act 2025.
    Form144,
    /// TDS on salary, Income-tax Act 2025 (the former Form 24Q).
    Form138,
}

impl StatementForm {
    /// The form number as the batch header writes it (BH field 5).
    #[must_use]
    pub const fn number(self) -> &'static str {
        match self {
            StatementForm::Form26Q => "26Q",
            StatementForm::Form27EQ => "27EQ",
            StatementForm::Form140 => "140",
            StatementForm::Form143 => "143",
            StatementForm::Form27Q => "27Q",
            StatementForm::Form144 => "144",
            StatementForm::Form138 => "138",
        }
    }

    /// Whether the form reports tax collected (Forms 27EQ and 143).
    #[must_use]
    pub const fn is_tcs(self) -> bool {
        match self {
            StatementForm::Form26Q
            | StatementForm::Form140
            | StatementForm::Form27Q
            | StatementForm::Form144
            | StatementForm::Form138 => false,
            StatementForm::Form27EQ | StatementForm::Form143 => true,
        }
    }

    /// Whether the form reports sums to non-residents (Form 27Q, Form 144).
    #[must_use]
    pub const fn is_non_resident(self) -> bool {
        match self {
            StatementForm::Form27Q | StatementForm::Form144 => true,
            StatementForm::Form26Q
            | StatementForm::Form140
            | StatementForm::Form27EQ
            | StatementForm::Form143
            | StatementForm::Form138 => false,
        }
    }

    const fn is_act_2025(self) -> bool {
        match self {
            StatementForm::Form26Q | StatementForm::Form27EQ | StatementForm::Form27Q => false,
            StatementForm::Form140
            | StatementForm::Form143
            | StatementForm::Form144
            | StatementForm::Form138 => true,
        }
    }
}

/// The person responsible for deducting or collecting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponsiblePerson {
    /// Name.
    pub name: String,
    /// Designation.
    pub designation: String,
    /// PAN.
    pub pan: String,
    /// Address lines, one to five.
    pub address: Vec<String>,
    /// State code from the format's Annexure 1 (see [`statement_state_code`]).
    pub state: u8,
    /// PIN code.
    pub pin: String,
    /// E-mail.
    pub email: String,
    /// Country (Form 140 and 143 only).
    pub country: String,
    /// Country calling code (Form 140 and 143 only).
    pub phone_country: String,
    /// Mobile or contact number, digits only.
    pub mobile: String,
}

/// The deductor or collector part of the batch header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementHeader {
    /// The form.
    pub form: StatementForm,
    /// The day the file is made.
    pub created: Date,
    /// File sequence number (FH field 6).
    pub sequence: u32,
    /// Name of the software that prepared the file (FH field 10).
    pub utility: String,
    /// TAN.
    pub tan: String,
    /// PAN of the deductor, or `PANNOTREQD`.
    pub pan: String,
    /// First calendar year of the financial year (1961 Act) or tax year (2025 Act): 2026 for
    /// 2026-27.
    pub year: i32,
    /// Quarter, 1 to 4.
    pub quarter: u8,
    /// Name of the deductor.
    pub name: String,
    /// Branch or division (Form 26Q and 27EQ only).
    pub branch: String,
    /// Address lines, one to five.
    pub address: Vec<String>,
    /// Country (Form 140 and 143 only).
    pub country: String,
    /// State code from the format's Annexure 1.
    pub state: u8,
    /// PIN code.
    pub pin: String,
    /// E-mail.
    pub email: String,
    /// Country calling code (Form 140 and 143 only).
    pub phone_country: String,
    /// Contact number, digits only (Form 140 and 143 only).
    pub phone: String,
    /// Deductor category code from Annexure 4 (see [`deductor_category`]).
    pub category: char,
    /// The person responsible.
    pub responsible: ResponsiblePerson,
    /// GSTIN, if any.
    pub gstin: Option<String>,
    /// A regular statement of this form was filed for an earlier period.
    pub earlier_regular: bool,
    /// Token number of the previous regular statement, when `earlier_regular`.
    pub previous_token: Option<String>,
    /// The deductor's address changed since the last return (Form 26Q and 27EQ only).
    pub address_changed: bool,
    /// The responsible person's address changed since the last return (Form 26Q and 27EQ only).
    pub responsible_address_changed: bool,
    /// An office of the Government: its batch header fields and how it deposits; `None` for any
    /// other deductor. When set, its category is written in place of [`Self::category`].
    pub government: Option<GovernmentHeader>,
}

/// The Annexure 4 category of a Government deductor or collector (the same codes in Forms 26Q,
/// 27Q, 27EQ and 144).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GovernmentCategory {
    /// Central Government (A).
    Central,
    /// State Government (S).
    State,
    /// Statutory body of the Central Government (D).
    StatutoryCentral,
    /// Statutory body of a State Government (E).
    StatutoryState,
    /// Autonomous body of the Central Government (G).
    AutonomousCentral,
    /// Autonomous body of a State Government (H).
    AutonomousState,
    /// Local authority of the Central Government (L).
    LocalCentral,
    /// Local authority of a State Government (N).
    LocalState,
}

impl GovernmentCategory {
    /// Every category, in the order of Annexure 4.
    pub const ALL: [GovernmentCategory; 8] = [
        GovernmentCategory::Central,
        GovernmentCategory::State,
        GovernmentCategory::StatutoryCentral,
        GovernmentCategory::StatutoryState,
        GovernmentCategory::AutonomousCentral,
        GovernmentCategory::AutonomousState,
        GovernmentCategory::LocalCentral,
        GovernmentCategory::LocalState,
    ];

    /// The Annexure 4 code.
    #[must_use]
    pub const fn code(self) -> char {
        match self {
            GovernmentCategory::Central => 'A',
            GovernmentCategory::State => 'S',
            GovernmentCategory::StatutoryCentral => 'D',
            GovernmentCategory::StatutoryState => 'E',
            GovernmentCategory::AutonomousCentral => 'G',
            GovernmentCategory::AutonomousState => 'H',
            GovernmentCategory::LocalCentral => 'L',
            GovernmentCategory::LocalState => 'N',
        }
    }

    /// A category of a State: batch header field 54 (State Name) is mandatory for it and empty
    /// for the others.
    #[must_use]
    pub const fn of_state(self) -> bool {
        match self {
            GovernmentCategory::State
            | GovernmentCategory::StatutoryState
            | GovernmentCategory::AutonomousState
            | GovernmentCategory::LocalState => true,
            GovernmentCategory::Central
            | GovernmentCategory::StatutoryCentral
            | GovernmentCategory::AutonomousCentral
            | GovernmentCategory::LocalCentral => false,
        }
    }

    /// Field 57 (Ministry Name): mandatory for the Central Government and its statutory and
    /// autonomous bodies.
    const fn needs_ministry(self) -> bool {
        match self {
            GovernmentCategory::Central
            | GovernmentCategory::StatutoryCentral
            | GovernmentCategory::AutonomousCentral => true,
            GovernmentCategory::State
            | GovernmentCategory::StatutoryState
            | GovernmentCategory::AutonomousState
            | GovernmentCategory::LocalCentral
            | GovernmentCategory::LocalState => false,
        }
    }

    /// Field 57: "For other deductor type no value should be provided"; the State Government is
    /// the one Government category neither mandatory nor optional.
    const fn takes_ministry(self) -> bool {
        match self {
            GovernmentCategory::State => false,
            GovernmentCategory::Central
            | GovernmentCategory::StatutoryCentral
            | GovernmentCategory::AutonomousCentral
            | GovernmentCategory::StatutoryState
            | GovernmentCategory::AutonomousState
            | GovernmentCategory::LocalCentral
            | GovernmentCategory::LocalState => true,
        }
    }
}

/// The Annexure 3 ministry codes (Forms 26Q, 27Q, 27EQ and 144): 01 to 57, and 99 for Others,
/// whose name goes in field 58.
#[must_use]
pub fn is_ministry_code(code: &str) -> bool {
    code.len() == 2
        && code.bytes().all(|b| b.is_ascii_digit())
        && matches!(code.parse::<u8>(), Ok(1..=57 | 99))
}

/// What a Government deductor's batch header adds (Forms 26Q, 27Q and 27EQ fields 54 to 61 and
/// 68; Forms 140, 143 and 144 fields 54, 57, 58 and 68, their PAO and DDO fields being
/// fillers), and how it deposits the tax.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GovernmentHeader {
    /// Annexure 4 category.
    pub category: GovernmentCategory,
    /// Annexure 5 State code (see [`statement_state_code`]) of a State category; not written for
    /// the others.
    pub state: Option<u8>,
    /// Annexure 3 ministry code (see [`is_ministry_code`]).
    pub ministry: Option<String>,
    /// The ministry's name when its code is 99 (Others).
    pub ministry_other: String,
    /// PAO code (Forms 26Q, 27Q and 27EQ field 55).
    pub pao_code: String,
    /// PAO registration number, digits (field 60).
    pub pao_registration: String,
    /// DDO code (field 56).
    pub ddo_code: String,
    /// DDO registration number (field 61).
    pub ddo_registration: String,
    /// Accounts Office Identification Number of the PAO, TO or CDDO (field 68).
    pub ain: String,
    /// The office deposits by book entry (a transfer voucher) rather than with a challan: each
    /// challan's [`StatementChallan::bsr_code`] then holds the Form 24G receipt number and its
    /// [`StatementChallan::challan_number`] the DDO serial number.
    pub book_entry: bool,
}

/// One challan with the rows it paid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementChallan {
    /// Tax deposited by the challan (whole rupees).
    pub amount: Paise,
    /// Interest deposited by the challan (whole rupees).
    pub interest: Paise,
    /// Fee deposited by the challan (whole rupees).
    pub fee: Paise,
    /// BSR code of the receiving branch.
    pub bsr_code: String,
    /// Challan serial number.
    pub challan_number: String,
    /// Challan date.
    pub date: Date,
    /// The rows paid by it.
    pub rows: Vec<StatementRow>,
    /// How the deposit splits into income-tax, surcharge and cess as the challan shows it
    /// (Form 27Q CD fields 22 to 24); needed for Form 27Q, not read for the other forms.
    pub split: Option<ChallanSplit>,
}

/// The income-tax, surcharge and cess out of a challan's deposit, whole rupees each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChallanSplit {
    /// Income-tax.
    pub income_tax: Paise,
    /// Surcharge.
    pub surcharge: Paise,
    /// Health and Education Cess.
    pub cess: Paise,
}

/// What a row to a non-resident adds (Form 27Q and Form 144).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbroadRow {
    /// Income-tax out of the row's tax.
    pub income_tax: Paise,
    /// Surcharge out of the row's tax.
    pub surcharge: Paise,
    /// Health and Education Cess out of the row's tax.
    pub cess: Paise,
    /// Country code (Form 27Q Annexure 9, Form 144 Annexure 10; see
    /// [`statement_country_code`]).
    pub country: String,
    /// Nature of remittance code (Form 27Q Annexure 8, Form 144 Annexure 9; see
    /// [`remittance_code`]).
    pub remittance: String,
    /// The tax was borne by the payer and the sum grossed up (1961 s.195A; 2025 s.393(10)).
    pub grossed_up: bool,
    /// "Rate at which Tax Deducted" as the form means it (Form 27Q DD field 26, Form 144 DD
    /// field 28); `None` while no source settles whether surcharge and cess are in it, and the
    /// file is then refused.
    pub file_rate: Option<Rate>,
}

/// Why the tax on a row is lower or higher than the normal rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowReason {
    /// The normal rate.
    None,
    /// A lower-deduction or lower-collection certificate (code A).
    Certificate,
    /// The higher rate for want of a PAN (code C).
    NoPan,
    /// The higher rate for a specified person under 1961 s.206AB (26Q remark U) or s.206CCA
    /// (27EQ remark I), to FY 2024-25.
    NonFiler,
    /// No deduction from a transporter whose declaration and PAN are held (code T).
    Transporter,
    /// No collection on goods the buyer declared are for manufacture (code B, Forms 27EQ and 143).
    Declaration,
    /// No deduction, the sums being within the limit (code Y, Forms 26Q and 140; see
    /// [`takes_within_limit`]).
    WithinLimit,
}

/// Whether the form takes remark Y, "threshold", beside `section_code`. Annexure 6 lists the
/// sections; the codes here are those the File Validation Utility took in a nil challan's row on
/// 2026-12-25 (version 9.5 for Form 26Q, 1.2 for Form 140). It answers Y on purchase of goods in
/// Form 26Q (94Q) with `T_FV_6210`, and on rent (1008, 1009) and a director's fees (1028) in Form
/// 140 with `T_FV_6446`.
#[must_use]
pub fn takes_within_limit(form: StatementForm, section_code: &str) -> bool {
    match form {
        StatementForm::Form26Q => matches!(
            section_code,
            "94A" | "94C" | "94H" | "4IA" | "4IB" | "4JA" | "4JB" | "94R" | "94S"
        ),
        StatementForm::Form140 => matches!(
            section_code,
            "1006"
                | "1020"
                | "1021"
                | "1022"
                | "1023"
                | "1024"
                | "1026"
                | "1027"
                | "1031"
                | "1033"
                | "1037"
        ),
        StatementForm::Form27EQ
        | StatementForm::Form143
        | StatementForm::Form27Q
        | StatementForm::Form144
        | StatementForm::Form138 => false,
    }
}

/// One deductee or collectee row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementRow {
    /// PAN, or `PANNOTAVBL`.
    pub pan: String,
    /// Deductee reference number (Form 26Q and 27EQ, needed when there is no PAN): ten
    /// characters, as the File Validation Utility 9.5 takes no shorter one (`T_FV_4325`).
    pub reference: String,
    /// Name.
    pub name: String,
    /// Deductee code (Form 26Q: `1` or `2`) or collectee code (Form 27EQ and 143).
    pub party_code: String,
    /// Section code (TDS) or collection code (TCS) from Annexure 2.
    pub section_code: String,
    /// Date paid or credited (TDS), received or debited (TCS).
    pub date: Date,
    /// Amount paid or credited, received or debited.
    pub amount: Paise,
    /// Tax deducted or collected.
    pub tax: Paise,
    /// Date the tax was deducted or collected.
    pub tax_date: Date,
    /// The rate applied, as a percentage.
    pub rate: Rate,
    /// Why the rate differs, if it does.
    pub reason: RowReason,
    /// The certificate number, with [`RowReason::Certificate`].
    pub certificate: Option<String>,
    /// The collectee is not resident (TCS).
    pub non_resident: bool,
    /// For a collectee who is not resident: whether it has a permanent establishment in India
    /// (Form 27EQ field 32; Form 143 field 13). `None`: not recorded, and the file is refused.
    /// Always `None` for a resident collectee, whose file carries no value there.
    pub permanent_establishment: Option<bool>,
    /// For a TCS row to a collectee who is not resident: the split of `tax` into income-tax,
    /// surcharge and cess (Form 27EQ fields 14 to 16). `None` for a resident, whose tax is all
    /// income-tax. For a non-resident `None` is refused: the working was made before the
    /// surcharge and cess were worked out, and the voucher needs saving again.
    pub collected_split: Option<ChallanSplit>,
    /// The collectee or deductee opted out of the new tax regime (27EQ and 27Q field 49, 143
    /// and 144 field 14).
    pub opted_out: bool,
    /// For a row to a non-resident: its tax split, country and nature of remittance.
    pub abroad: Option<AbroadRow>,
}

/// The Annexure 1 state code (all four formats list the same codes) for a GST state code.
///
/// The formats name states, not GST codes; the match is by name. GST codes with no row in
/// Annexure 1 (the pre-merger and pre-reorganisation codes 25 and 28, 97 and 99) give `None`.
#[must_use]
pub const fn statement_state_code(gst_code: u8) -> Option<u8> {
    match gst_code {
        1 => Some(14),  // Jammu and Kashmir
        2 => Some(13),  // Himachal Pradesh
        3 => Some(26),  // Punjab
        4 => Some(6),   // Chandigarh
        5 => Some(34),  // Uttarakhand
        6 => Some(12),  // Haryana
        7 => Some(9),   // Delhi
        8 => Some(27),  // Rajasthan
        9 => Some(31),  // Uttar Pradesh
        10 => Some(5),  // Bihar
        11 => Some(28), // Sikkim
        12 => Some(3),  // Arunachal Pradesh
        13 => Some(23), // Nagaland
        14 => Some(20), // Manipur
        15 => Some(22), // Mizoram
        16 => Some(30), // Tripura
        17 => Some(21), // Meghalaya
        18 => Some(4),  // Assam
        19 => Some(32), // West Bengal
        20 => Some(35), // Jharkhand
        21 => Some(24), // Odisha
        22 => Some(33), // Chhattisgarh
        23 => Some(18), // Madhya Pradesh
        24 => Some(11), // Gujarat
        26 => Some(7),  // Dadra and Nagar Haveli and Daman and Diu
        27 => Some(19), // Maharashtra
        29 => Some(15), // Karnataka
        30 => Some(10), // Goa
        31 => Some(17), // Lakshadweep
        32 => Some(16), // Kerala
        33 => Some(29), // Tamil Nadu
        34 => Some(25), // Puducherry
        35 => Some(1),  // Andaman and Nicobar Islands
        36 => Some(36), // Telangana
        37 => Some(2),  // Andhra Pradesh
        38 => Some(37), // Ladakh
        _ => None,
    }
}

/// Annexure 2 of Form 138: "Payments made to employees other than Govt. employees" (section 392).
pub const SALARY_OTHER_THAN_GOVERNMENT: &str = "1002";
/// Annexure 2 of Form 138: "Payments made to Govt. employees other than Union Govt. employees"
/// (section 392).
pub const SALARY_STATE_GOVERNMENT: &str = "1001";
/// Annexure 2 of Form 138: "Payments made to Union Govt. employees" (section 392).
pub const SALARY_UNION_GOVERNMENT: &str = "1003";

/// The Form 138 section code of the employees a Government office pays: a Central Government
/// office's are Union Government employees (1003), a State Government office's are Government
/// employees other than those (1001). Annexure 2 does not say which code the employees of a
/// statutory body, an autonomous body or a local authority take, so theirs is unsupported.
///
/// Source: Protean's "File Format for Form Number 138 Q1 to Q3 Version 1.2"
/// (`Form Number 138-24Q - Q1 to Q3_22072026.xlsx`, linked from
/// <https://tinpan.proteantech.in/downloads/e-tds/eTDS-download-regular.html>), Annexure 2,
/// read 2026-12-25.
#[must_use]
pub fn government_salary_section(category: GovernmentCategory) -> Outcome<&'static str> {
    match category {
        GovernmentCategory::Central => Outcome::Value(SALARY_UNION_GOVERNMENT),
        GovernmentCategory::State => Outcome::Value(SALARY_STATE_GOVERNMENT),
        GovernmentCategory::StatutoryCentral
        | GovernmentCategory::StatutoryState
        | GovernmentCategory::AutonomousCentral
        | GovernmentCategory::AutonomousState
        | GovernmentCategory::LocalCentral
        | GovernmentCategory::LocalState => Outcome::unsupported(
            "Form 138",
            "Annexure 2 of the file format has a section code for Union Government employees \
             (1003), for other Government employees (1001) and for employees other than \
             Government employees (1002), and does not say which the employees of a statutory \
             body, an autonomous body or a local authority are",
        ),
    }
}

/// The kind of business the deductor is, for the Annexure 4 category code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeductorKind {
    /// A company.
    Company,
    /// A firm, including a limited liability partnership.
    Firm,
    /// An individual or Hindu undivided family.
    IndividualHuf,
}

/// The Annexure 4 category code (the same in all four formats).
#[must_use]
pub const fn deductor_category(kind: DeductorKind) -> char {
    match kind {
        DeductorKind::Company => 'K',
        DeductorKind::Firm => 'F',
        DeductorKind::IndividualHuf => 'Q',
    }
}

/// One record: a fixed number of fields, set by their serial number in the format.
struct Record {
    fields: Vec<String>,
}

impl Record {
    fn new(count: usize) -> Self {
        Record {
            fields: vec![String::new(); count],
        }
    }

    /// Sets field `n` (1-based, the format's "Sr. No.").
    fn set(&mut self, n: usize, value: impl Into<String>) {
        if let Some(slot) = n.checked_sub(1).and_then(|i| self.fields.get_mut(i)) {
            *slot = value.into();
        }
    }

    fn line(&self) -> String {
        self.fields.join("^")
    }
}

/// FH field 3: "NS1" non-salary TDS, "TC1" TCS, "SL1" for Form 138.
const fn file_type(form: StatementForm) -> &'static str {
    match form {
        StatementForm::Form26Q
        | StatementForm::Form140
        | StatementForm::Form27Q
        | StatementForm::Form144 => "NS1",
        StatementForm::Form27EQ | StatementForm::Form143 => "TC1",
        StatementForm::Form138 => "SL1",
    }
}

fn ddmmyyyy(d: Date) -> String {
    format!("{:02}{:02}{:04}", d.day(), u8::from(d.month()), d.year())
}

fn amount(p: Paise) -> String {
    let v = p.get();
    let sign = if v < 0 { "-" } else { "" };
    let a = v.unsigned_abs();
    format!("{sign}{}.{:02}", a / 100, a % 100)
}

fn rate(r: Rate) -> String {
    format!("{:.4}", r.0)
}

fn yn(b: bool) -> &'static str {
    if b { "Y" } else { "N" }
}

/// Checks a text field against its size; `Err` names the field.
fn fits(what: &str, value: &str, size: usize) -> Result<(), Outcome<String>> {
    if value.contains('^') || value.contains('\n') || value.contains('\r') {
        return Err(Outcome::unsupported(
            "Statement file",
            format!("{what} contains a character the file cannot hold (^ or a line break)"),
        ));
    }
    // General note 1: "File should be generated in ASCII Format". The validation utility refuses
    // a name in another script (FVU 1.2, T-FV-2035, round s111).
    if !value.chars().all(|c| c.is_ascii_graphic() || c == ' ') {
        return Err(Outcome::unsupported(
            "Statement file",
            format!(
                "{what} \"{value}\" has a character other than the plain English letters, digits \
                 and signs the file may hold (it is an ASCII file); enter it in English letters"
            ),
        ));
    }
    if value.chars().count() > size {
        return Err(Outcome::unsupported(
            "Statement file",
            format!("{what} \"{value}\" is longer than the {size} characters the file allows"),
        ));
    }
    Ok(())
}

fn need(what: &str, value: &str, size: usize) -> Result<(), Outcome<String>> {
    if value.trim().is_empty() {
        return Err(Outcome::unsupported(
            "Statement file",
            format!("{what} is needed for the statement file"),
        ));
    }
    fits(what, value, size)
}

fn whole_rupees(what: &str, p: Paise) -> Result<(), Outcome<String>> {
    if p.get() % 100 != 0 {
        return Err(Outcome::unsupported(
            "Statement file",
            format!(
                "{what} is {} with paise; a challan deposits whole rupees, so the file cannot \
                 carry it",
                amount(p)
            ),
        ));
    }
    Ok(())
}

/// A row's income-tax, surcharge and cess: a row to a resident is all income-tax; a TCS row to a
/// non-resident carries its own split.
fn parts(r: &StatementRow) -> (Paise, Paise, Paise) {
    match (&r.abroad, r.collected_split) {
        (Some(a), _) => (a.income_tax, a.surcharge, a.cess),
        (None, Some(sp)) => (sp.income_tax, sp.surcharge, sp.cess),
        (None, None) => (r.tax, Paise::ZERO, Paise::ZERO),
    }
}

/// The sums of a challan's rows: tax, income-tax, surcharge, cess.
#[derive(Clone, Copy)]
struct RowSums {
    tax: Paise,
    income_tax: Paise,
    surcharge: Paise,
    cess: Paise,
}

fn row_sums(rows: &[StatementRow]) -> Result<RowSums, TdsError> {
    let mut t = RowSums {
        tax: Paise::ZERO,
        income_tax: Paise::ZERO,
        surcharge: Paise::ZERO,
        cess: Paise::ZERO,
    };
    for r in rows {
        let (i, s, c) = parts(r);
        t.tax = t.tax.checked_add(r.tax)?;
        t.income_tax = t.income_tax.checked_add(i)?;
        t.surcharge = t.surcharge.checked_add(s)?;
        t.cess = t.cess.checked_add(c)?;
    }
    Ok(t)
}

/// CD field 12 (or 27): tax, interest, fee and penalty deposited by the challan.
fn deposit(c: &StatementChallan) -> Result<Paise, TdsError> {
    Ok(c.amount.checked_add(c.interest)?.checked_add(c.fee)?)
}

fn sum(rows: &[StatementRow]) -> Result<Paise, TdsError> {
    let mut total = Paise::ZERO;
    for r in rows {
        total = total.checked_add(r.tax)?;
    }
    Ok(total)
}

/// Writes the statement file.
///
/// # Errors
///
/// [`TdsError::Money`] if a total overflows.
pub fn write_statement(
    header: &StatementHeader,
    challans: &[StatementChallan],
) -> Result<Outcome<String>, TdsError> {
    write_statement_with_nil(header, challans, &[])
}

/// As [`write_statement`], with `nil`, the quarter's rows with no tax, under one nil challan after
/// the others: a certificate, a transporter's declaration or a sum within the limit in Forms 26Q
/// and 140, a certificate or a buyer's declaration in Forms 27EQ and 143.
///
/// The formats (26Q v7.8, 140 v1.1): CD field 6 "NIL Challan Indicator" is "Y" where "no tax has
/// been deposited in bank", its date the "last date of respective quarter", and no value is given
/// for the bank challan number, BSR code, mode and minor head; general note 11, "Nil challans ...
/// need to mandatorily have deductee records with flag 'A', ... 'T'"; DD fields 24 and 26 (27 and
/// 28 in Form 140), no date of deduction and a rate of 0.0000 where the tax is 0.00. Forms 27EQ
/// (v6.9, note 11, flags A and B) and 143 (v1.2, note 10) are laid out the same way. Files with
/// such rows alone, laid out as here, were found valid by the File Validation Utility on
/// 2026-12-25: version 9.5 for Forms 26Q (T, Y) and 27EQ (A, B), 1.2 for 140 (T, Y) and 143 (A, B).
///
/// # Errors
///
/// As [`write_statement`].
pub fn write_statement_with_nil(
    header: &StatementHeader,
    challans: &[StatementChallan],
    nil: &[StatementRow],
) -> Result<Outcome<String>, TdsError> {
    let nil_challan = match nil_challan(header, nil) {
        Ok(c) => c,
        Err(u) => return Ok(u),
    };
    match check(header, challans, nil_challan.as_ref()) {
        Ok(()) => {}
        Err(u) => return Ok(u),
    }
    let mut lines: Vec<String> = Vec::new();
    let mut fh = Record::new(18);
    fh.set(2, "FH");
    fh.set(3, file_type(header.form));
    fh.set(4, "R");
    fh.set(5, ddmmyyyy(header.created));
    fh.set(6, header.sequence.to_string());
    fh.set(7, "D");
    fh.set(8, header.tan.as_str());
    fh.set(9, "1");
    fh.set(10, header.utility.as_str());
    lines.push(fh.line());

    let mut batch_total = Paise::ZERO;
    for c in challans {
        batch_total = batch_total.checked_add(deposit(c)?)?;
    }
    let count = challans.len() + usize::from(nil_challan.is_some());
    lines.push(batch_header(header, count, batch_total).line());

    for (i, c) in challans.iter().enumerate() {
        let serial = i + 1;
        let sums = row_sums(&c.rows)?;
        let book_entry = header.government.as_ref().is_some_and(|g| g.book_entry);
        lines.push(challan_record(header.form, serial, c, sums, deposit(c)?, book_entry).line());
        for (j, r) in c.rows.iter().enumerate() {
            lines.push(row_record(header.form, serial, j + 1, r, c.date).line());
        }
    }
    if let Some(c) = &nil_challan {
        lines.push(nil_challan_record(header.form, count, c)?.line());
        for (j, r) in c.rows.iter().enumerate() {
            lines.push(row_record(header.form, count, j + 1, r, c.date).line());
        }
    }
    let mut out = String::new();
    for (n, l) in lines.iter().enumerate() {
        out.push_str(&(n + 1).to_string());
        out.push('^');
        out.push_str(l.split_once('^').map_or("", |(_, rest)| rest));
        out.push_str("\r\n");
    }
    Ok(Outcome::Value(out))
}

/// The name of the statement file: the form, the quarter and the last two digits of the year it
/// starts in, as `140Q126.txt` for Form 140 of quarter 1 of 2026-27.
///
/// The validation utility takes a name of at most 12 characters with its extension and no special
/// characters, and stops at a longer one: "Invalid Input File Name. Length of Input File Name
/// cannot be more than 12 characters (including extension)" (FVU 1.2, 25 December 2026; its
/// "Read me" says the same).
#[must_use]
pub fn statement_file_name(form: StatementForm, year: i32, quarter: u8) -> String {
    format!("{}Q{quarter}{:02}.txt", form.number(), year.rem_euclid(100))
}

/// The last day of the header's quarter.
#[must_use]
pub fn quarter_end(year: i32, quarter: u8) -> Option<Date> {
    match quarter {
        1..=3 => quarter_start(year, quarter + 1),
        4 => quarter_start(year.checked_add(1)?, 1),
        _ => None,
    }?
    .previous_day()
}

/// The nil challan `rows` go under, dated the last day of the quarter; `None` when there are no
/// rows.
fn nil_challan(
    h: &StatementHeader,
    rows: &[StatementRow],
) -> Result<Option<StatementChallan>, Outcome<String>> {
    if rows.is_empty() {
        return Ok(None);
    }
    let refused = |why: String| Err(Outcome::unsupported("Statement file", why));
    match h.form {
        StatementForm::Form26Q
        | StatementForm::Form140
        | StatementForm::Form27EQ
        | StatementForm::Form143 => {}
        StatementForm::Form27Q | StatementForm::Form144 | StatementForm::Form138 => {
            return refused(format!(
                "rows with no tax are written in Forms 26Q, 140, 27EQ and 143 only, not in Form {}",
                h.form.number()
            ));
        }
    }
    for r in rows {
        match r.reason {
            RowReason::Certificate => {}
            RowReason::Transporter if !h.form.is_tcs() => {}
            RowReason::Declaration if h.form.is_tcs() => {}
            RowReason::WithinLimit if takes_within_limit(h.form, &r.section_code) => {}
            RowReason::Transporter | RowReason::Declaration | RowReason::WithinLimit => {
                return refused(format!(
                    "the row of {} has a reason for no tax that Form {} does not take",
                    r.name,
                    h.form.number()
                ));
            }
            RowReason::None | RowReason::NoPan | RowReason::NonFiler => {
                return refused(format!("the row of {} has no tax and no reason", r.name));
            }
        }
        if r.non_resident {
            return refused(format!(
                "the row of {} has no tax and a buyer outside India; how that row is written was \
                 not read",
                r.name
            ));
        }
        // Annexure 6: "Whether PAN mandatory", Yes for A, T and Y (the utility answers Y without
        // one with T-FV-4295). A buyer's declaration is not valid without its PAN (1961
        // s.206CC(2), in ICAI's text), nor is a certificate issued.
        if matches!(r.pan.as_str(), "PANNOTAVBL" | "PANAPPLIED" | "PANINVALID") {
            return refused(format!(
                "the row of {} has no tax for a reason (a certificate, a declaration, the limit) \
                 for which its PAN is needed",
                r.name
            ));
        }
        if !r.tax.is_zero() {
            return refused(format!("the row of {} has tax under a nil challan", r.name));
        }
    }
    let Some(date) = quarter_end(h.year, h.quarter) else {
        return refused("a quarter is 1 to 4".to_owned());
    };
    Ok(Some(StatementChallan {
        amount: Paise::ZERO,
        interest: Paise::ZERO,
        fee: Paise::ZERO,
        bsr_code: String::new(),
        challan_number: String::new(),
        date,
        rows: rows.to_vec(),
        split: None,
    }))
}

/// The record of a nil challan: a challan's, with no bank details, mode or minor head.
fn nil_challan_record(
    form: StatementForm,
    serial: usize,
    c: &StatementChallan,
) -> Result<Record, TdsError> {
    let mut cd = challan_record(form, serial, c, row_sums(&c.rows)?, deposit(c)?, false);
    cd.set(6, "Y");
    let blank: &[usize] = if form.is_act_2025() {
        &[13, 15, 17, 23]
    } else {
        &[12, 14, 16, 37, 40]
    };
    for field in blank {
        cd.set(*field, "");
    }
    Ok(cd)
}

fn check(
    h: &StatementHeader,
    challans: &[StatementChallan],
    nil: Option<&StatementChallan>,
) -> Result<(), Outcome<String>> {
    let act_2025 = h.form.is_act_2025();
    if !(1..=4).contains(&h.quarter) {
        return Err(Outcome::unsupported(
            "Statement file",
            "a quarter is 1 to 4",
        ));
    }
    need("TAN", &h.tan, 10)?;
    need("PAN of the deductor", &h.pan, 10)?;
    need("Name of the deductor", &h.name, 75)?;
    need("Name of the software", &h.utility, 75)?;
    if act_2025 {
        need("Country of the deductor", &h.country, 25)?;
        need("Contact country code", &h.phone_country, 5)?;
        need("Contact number", &h.phone, 10)?;
    } else {
        need("Branch or division", &h.branch, 75)?;
    }
    address("Address of the deductor", &h.address)?;
    need("PIN code of the deductor", &h.pin, 6)?;
    need("E-mail of the deductor", &h.email, 75)?;
    let p = &h.responsible;
    need("Name of the person responsible", &p.name, 75)?;
    need("Designation of the person responsible", &p.designation, 20)?;
    need("PAN of the person responsible", &p.pan, 10)?;
    address("Address of the person responsible", &p.address)?;
    need("PIN code of the person responsible", &p.pin, 6)?;
    need("E-mail of the person responsible", &p.email, 75)?;
    need("Mobile of the person responsible", &p.mobile, 10)?;
    if act_2025 {
        need("Country of the person responsible", &p.country, 25)?;
        need(
            "Contact country code of the person responsible",
            &p.phone_country,
            5,
        )?;
    }
    if let Some(g) = &h.gstin {
        fits("GSTIN", g, 15)?;
    }
    check_previous_token(h)?;
    if h.form == StatementForm::Form138 {
        check_salary(h, challans)?;
    }
    if let Some(g) = &h.government {
        check_government(h.form, g)?;
    }
    let book_entry = h.government.as_ref().is_some_and(|g| g.book_entry);
    if challans.is_empty() && nil.is_none() {
        return Err(Outcome::unsupported(
            "Statement file",
            "no challan pays a deduction of the quarter; a statement needs at least one \
             deductee row (general note 15)",
        ));
    }
    check_challans(h.form, challans, book_entry)?;
    if book_entry {
        check_voucher_dates(h, challans)?;
    }
    nil.map_or(Ok(()), |c| check_rows(h.form, &c.rows))
}

/// The token number of the earlier regular statement: "valid 15 digit" (FVU 9.5, `T-FV-2232`).
fn check_previous_token(h: &StatementHeader) -> Result<(), Outcome<String>> {
    match (h.earlier_regular, &h.previous_token) {
        (true, Some(t)) if t.len() == 15 && t.bytes().all(|b| b.is_ascii_digit()) => {}
        (true, Some(t)) => {
            return Err(Outcome::unsupported(
                "Statement file",
                format!("the token number of the previous statement is 15 digits, not \"{t}\""),
            ));
        }
        (true, None) => {
            return Err(Outcome::unsupported(
                "Statement file",
                "a regular statement was filed for an earlier period, so its 15-digit token \
                 number is needed",
            ));
        }
        (false, _) => {}
    }
    Ok(())
}

/// A transfer voucher's date in the file, the last day of its month, may not be to come.
fn check_voucher_dates(
    h: &StatementHeader,
    challans: &[StatementChallan],
) -> Result<(), Outcome<String>> {
    // "No date should be a future date" (general note 7 or 8).
    if let Some(c) = challans
        .iter()
        .find(|c| deposit_date(c.date, true) > h.created)
    {
        return Err(Outcome::unsupported(
            "Statement file",
            format!(
                "the transfer voucher {} is dated in the file on the last day of its month, {}, \
                 which has not come yet; make the file after it.",
                c.challan_number,
                deposit_date(c.date, true)
            ),
        ));
    }
    Ok(())
}

/// A Government deductor's batch header fields against its category (Forms 26Q, 27Q and 27EQ
/// version 7.8, 7.5 and 6.9, and Forms 138, 140, 143 and 144 version 1.2: batch header fields 54 to
/// 61 and 68, of which Forms 138, 140, 143 and 144 have fillers for 55, 56, 60 and 61).
fn check_government(form: StatementForm, g: &GovernmentHeader) -> Result<(), Outcome<String>> {
    let pao_ddo = match form {
        StatementForm::Form26Q | StatementForm::Form27Q | StatementForm::Form27EQ => true,
        // Form 138's fields 54 to 61 and 68 are Form 140's (its Q1 to Q3 format, read
        // 2026-12-25): 55, 56, 60 and 61 are fillers.
        StatementForm::Form138
        | StatementForm::Form140
        | StatementForm::Form143
        | StatementForm::Form144 => false,
    };
    if g.category.of_state() && g.state.is_none() {
        return Err(Outcome::unsupported(
            "Statement file",
            "the State of a State Government office is needed (batch header field 54)",
        ));
    }
    if pao_ddo {
        if g.category == GovernmentCategory::Central {
            need("PAO code", &g.pao_code, 20)?;
            need("DDO code", &g.ddo_code, 20)?;
        } else {
            fits("PAO code", &g.pao_code, 20)?;
            fits("DDO code", &g.ddo_code, 20)?;
        }
        fits("PAO registration number", &g.pao_registration, 7)?;
        if !g.pao_registration.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Outcome::unsupported(
                "Statement file",
                "the PAO registration number is digits only (batch header field 60)",
            ));
        }
        fits("DDO registration number", &g.ddo_registration, 10)?;
    }
    match (&g.ministry, g.category.needs_ministry()) {
        (None, true) => {
            return Err(Outcome::unsupported(
                "Statement file",
                "the ministry code of a Central Government office, statutory body or \
                 autonomous body is needed (batch header field 57)",
            ));
        }
        (Some(code), _) if g.category.takes_ministry() => {
            if !is_ministry_code(code) {
                return Err(Outcome::unsupported(
                    "Statement file",
                    format!(
                        "{code} is not a ministry code of the file formats (01 to 57, or 99 \
                         for Others)"
                    ),
                ));
            }
            if code == "99" {
                need("Ministry name (Others)", &g.ministry_other, 150)?;
            }
        }
        (Some(_) | None, _) => {}
    }
    if writes_ain(g) {
        need("AIN of the PAO, TO or CDDO", &g.ain, 7)?;
    }
    Ok(())
}

/// Field 68: "Applicable only in case the deductor category is Central Govt. or State Govt. and
/// mode of deposit of TDS/TCS is through Book Entry".
fn writes_ain(g: &GovernmentHeader) -> bool {
    g.book_entry
        && matches!(
            g.category,
            GovernmentCategory::Central | GovernmentCategory::State
        )
}

/// The date of a deposit as the file writes it: a challan's own; for tax deposited by book entry
/// the last day of the transfer voucher's month. "In case TDS/TCS is deposited through Transfer
/// voucher then, 'Date of deposit of TDS/TCS' must be last date of the month" (the validation
/// utility, FVU 1.2 and 9.5, `T_FV_3157`, round s111).
fn deposit_date(d: Date, book_entry: bool) -> Date {
    if book_entry {
        d.replace_day(d.month().length(d.year())).unwrap_or(d)
    } else {
        d
    }
}

/// The first day of quarter `q` (1 to 4) of the tax year starting in April of `year`.
fn quarter_start(year: i32, q: u8) -> Option<Date> {
    let (y, m) = match q {
        1 => (year, time::Month::April),
        2 => (year, time::Month::July),
        3 => (year, time::Month::October),
        4 => (year + 1, time::Month::January),
        _ => return None,
    };
    Date::from_calendar_date(y, m, 1).ok()
}

/// What Form 138's Q1 to Q3 sheet asks beyond the other forms.
fn check_salary(h: &StatementHeader, challans: &[StatementChallan]) -> Result<(), Outcome<String>> {
    if h.quarter == 4 {
        return Err(Outcome::unsupported(
            "Statement file",
            "the Q4 file of Form 138 also carries each employee's salary details, and its \
             layout is not published (the format read is \"Form Number 138 (24Q) - Q1 to Q3\")",
        ));
    }
    let (Some(start), Some(next)) = (
        quarter_start(h.year, h.quarter),
        quarter_start(h.year, h.quarter + 1),
    ) else {
        return Err(Outcome::unsupported(
            "Statement file",
            "a quarter is 1 to 4",
        ));
    };
    for c in challans {
        if c.fee.get() != 0 {
            return Err(Outcome::unsupported(
                "Statement file",
                format!(
                    "challan {} deposits a fee; Form 138's CD field 25 reads both \"fees \
                     allocation\" and \"value as provided in field no. 11\" (the penalty), so \
                     the fee cannot be placed",
                    c.challan_number
                ),
            ));
        }
        whole_rupees("The challan interest", c.interest)?;
        for r in &c.rows {
            // DD field 19: "shall fall within the quarter and financial year".
            if r.date < start || r.date >= next {
                return Err(Outcome::unsupported(
                    "Statement file",
                    format!(
                        "the salary of {} paid or credited on {} is not within the quarter \
                         (DD field 19)",
                        r.name, r.date
                    ),
                ));
            }
            // DD field 27: "this date should not be less than the relevant quarter".
            if r.tax_date < start {
                return Err(Outcome::unsupported(
                    "Statement file",
                    format!(
                        "the date of deduction {} for {} is before the quarter (DD field 27)",
                        r.tax_date, r.name
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// The certificate number's length and characters, beside remark A. The 1961 Act formats ask for
/// "10 digit alphanumeric value" (26Q v7.8 and 27EQ v6.9, DD field 34). The 2025 Act
/// formats say "10 or 15 digit", but the validation utility takes 15 only and answers a number of
/// 10 with `T_FV_6455` (help.tallysolutions.com/tally-prime/india-tds/tds-faq-tally/, read
/// 2026-12-20), so a file with one could not be filed.
fn check_certificate_number(
    form: StatementForm,
    name: &str,
    number: &str,
) -> Result<(), Outcome<String>> {
    let length = if form.is_act_2025() { 15 } else { 10 };
    if number.chars().count() == length && number.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Ok(());
    }
    Err(Outcome::unsupported(
        "Statement file",
        format!(
            "the certificate number {number} of {name} must be {length} letters and digits in \
             Form {}; correct it in the party's TDS or TCS details",
            form.number()
        ),
    ))
}

/// A row's remark against its form: a certificate needs its number, and the s.206CCA remark
/// (code I) is Form 27EQ's.
fn check_reason(form: StatementForm, r: &StatementRow) -> Result<(), Outcome<String>> {
    let act_2025 = form.is_act_2025();
    match (r.reason, &r.certificate) {
        (RowReason::Certificate, Some(n)) => {
            need("Certificate number", n, if act_2025 { 15 } else { 10 })?;
            check_certificate_number(form, &r.name, n)?;
        }
        (RowReason::Certificate, None) => {
            return Err(Outcome::unsupported(
                "Statement file",
                format!("the row of {} uses a certificate with no number", r.name),
            ));
        }
        (RowReason::NonFiler, _) if act_2025 => {
            return Err(Outcome::unsupported(
                "Statement file",
                format!(
                    "the row of {} takes the s.206AB or s.206CCA rate, which only Forms 26Q \
                     (remark U) and 27EQ (remark I) record",
                    r.name
                ),
            ));
        }
        (RowReason::NoPan, _) if form.is_non_resident() => {
            // Form 27Q fields 39 to 42 and Form 144 fields 37 to 41 (the payee's address,
            // e-mail, phone and tax identification number abroad) become mandatory with remark
            // C; they are not recorded.
            return Err(Outcome::unsupported(
                "Statement file",
                format!(
                    "the row of {} takes the rate for a missing PAN, for which the file needs \
                     the payee's address, e-mail, phone and tax number abroad; they are not \
                     recorded",
                    r.name
                ),
            ));
        }
        (
            RowReason::None
            | RowReason::NoPan
            | RowReason::NonFiler
            | RowReason::Transporter
            | RowReason::Declaration
            | RowReason::WithinLimit,
            _,
        ) => {}
    }
    Ok(())
}

/// A row against its form: a row to a non-resident goes only in Form 27Q or Form 144, with its
/// tax split adding up to its tax.
fn check_abroad(form: StatementForm, r: &StatementRow) -> Result<(), Outcome<String>> {
    match (&r.abroad, form.is_non_resident()) {
        (None, false) => Ok(()),
        (Some(_), false) => Err(Outcome::unsupported(
            "Statement file",
            format!(
                "the row of {} is a sum to a non-resident, reported in Form 27Q or Form 144, \
                 not in Form {}",
                r.name,
                form.number()
            ),
        )),
        (None, true) => Err(Outcome::unsupported(
            "Statement file",
            format!(
                "the row of {} is not a sum to a non-resident; Form {} holds only those",
                r.name,
                form.number()
            ),
        )),
        (Some(a), true) => {
            let split = a
                .income_tax
                .checked_add(a.surcharge)
                .and_then(|t| t.checked_add(a.cess));
            if split.ok() != Some(r.tax) {
                return Err(Outcome::unsupported(
                    "Statement file",
                    format!(
                        "the row of {}: income-tax {}, surcharge {} and cess {} do not add up \
                         to its tax {}",
                        r.name,
                        amount(a.income_tax),
                        amount(a.surcharge),
                        amount(a.cess),
                        amount(r.tax)
                    ),
                ));
            }
            if a.file_rate.is_none() {
                return Err(Outcome::unsupported(
                    "Statement file",
                    format!(
                        "the row of {}: Form {} asks the \"Rate at which Tax Deducted\", and no \
                         source read says whether surcharge and cess are in it; the file is not \
                         written rather than written with a guessed rate",
                        r.name,
                        form.number()
                    ),
                ));
            }
            need("Country code of the party", &a.country, 3)?;
            need(
                "Nature of remittance",
                &a.remittance,
                if form.is_act_2025() { 2 } else { 3 },
            )
        }
    }
}

/// Whether the challan states the split of its deposit: always in Form 27Q; in Form 27EQ when a
/// row to a non-resident collectee carries surcharge and cess (CD fields 22 to 24, as in 27Q).
/// Form 143 has no such fields.
fn split_needed(form: StatementForm, c: &StatementChallan) -> bool {
    match form {
        StatementForm::Form27Q => true,
        StatementForm::Form27EQ => c.rows.iter().any(|r| r.non_resident),
        StatementForm::Form26Q
        | StatementForm::Form140
        | StatementForm::Form143
        | StatementForm::Form144
        | StatementForm::Form138 => false,
    }
}

/// A challan's split of its deposit (Form 27Q, and Form 27EQ with a non-resident row): whole
/// rupees each, adding up to the deposit.
fn check_split(form: StatementForm, c: &StatementChallan) -> Result<(), Outcome<String>> {
    if !split_needed(form, c) {
        return Ok(());
    }
    let Some(sp) = c.split else {
        return Err(Outcome::unsupported(
            "Statement file",
            format!(
                "challan {}: Form {} needs the income-tax, surcharge and cess out of the \
                 deposit as the challan shows them (CD fields 22 to 24)",
                c.challan_number,
                form.number()
            ),
        ));
    };
    whole_rupees("The challan's income-tax", sp.income_tax)?;
    whole_rupees("The challan's surcharge", sp.surcharge)?;
    whole_rupees("The challan's cess", sp.cess)?;
    let total = sp
        .income_tax
        .checked_add(sp.surcharge)
        .and_then(|t| t.checked_add(sp.cess));
    if total.ok() != Some(c.amount) {
        return Err(Outcome::unsupported(
            "Statement file",
            format!(
                "challan {}: income-tax {}, surcharge {} and cess {} do not add up to the \
                 deposit {} (CD field 27)",
                c.challan_number,
                amount(sp.income_tax),
                amount(sp.surcharge),
                amount(sp.cess),
                amount(c.amount)
            ),
        ));
    }
    Ok(())
}

fn check_challans(
    form: StatementForm,
    challans: &[StatementChallan],
    book_entry: bool,
) -> Result<(), Outcome<String>> {
    for c in challans {
        whole_rupees("The challan amount", c.amount)?;
        whole_rupees("The challan interest", c.interest)?;
        whole_rupees("The challan fee", c.fee)?;
        check_split(form, c)?;
        if book_entry {
            need("Form 24G receipt number", &c.bsr_code, 7)?;
            need("DDO serial number", &c.challan_number, 5)?;
        } else {
            need("BSR code", &c.bsr_code, 7)?;
            need("Challan number", &c.challan_number, 5)?;
        }
        let rows_tax = sum(&c.rows).map_err(|e| {
            Outcome::unsupported("Statement file", format!("the rows of a challan: {e}"))
        })?;
        if rows_tax > c.amount {
            return Err(Outcome::unsupported(
                "Statement file",
                format!(
                    "challan {} deposits {} but its rows of the quarter deducted {}; the deposit \
                     must cover the rows (CD field 12 or 27)",
                    c.challan_number,
                    amount(c.amount),
                    amount(rows_tax)
                ),
            ));
        }
        if c.rows.is_empty() {
            return Err(Outcome::unsupported(
                "Statement file",
                format!("challan {} pays no row of the quarter", c.challan_number),
            ));
        }
        check_rows(form, &c.rows)?;
    }
    Ok(())
}

/// Every row's fields against the form.
fn check_rows(form: StatementForm, rows: &[StatementRow]) -> Result<(), Outcome<String>> {
    let act_2025 = form.is_act_2025();
    for r in rows {
        need("PAN of the party", &r.pan, 10)?;
        need("Name of the party", &r.name, 75)?;
        let no_pan = matches!(r.pan.as_str(), "PANNOTAVBL" | "PANAPPLIED" | "PANINVALID");
        if no_pan && !act_2025 {
            // F26Q and F27EQ field 12: mandatory with PANAPPLIED, PANINVALID or PANNOTAVBL.
            need(
                "Deductee reference number of a party without a PAN",
                &r.reference,
                10,
            )?;
        } else {
            fits("Party reference", &r.reference, 10)?;
        }
        check_reason(form, r)?;
        check_abroad(form, r)?;
        check_collectee_residence(form, r)?;
    }
    Ok(())
}

/// A TCS row's residence fields: Form 27EQ v6.9 fields 31 and 32, Form 143 v1.2 fields 11 and 13.
///
/// The permanent-establishment answer is mandatory with a non-resident collectee and has no value
/// with a resident one. A non-resident collectee without a PAN, at the higher rate of a specified
/// person, or buying goods under s.206C(1H) is refused: the sources read do not settle how those
/// are collected from a non-resident.
fn check_collectee_residence(form: StatementForm, r: &StatementRow) -> Result<(), Outcome<String>> {
    if !r.non_resident {
        return if r.permanent_establishment.is_some() || r.collected_split.is_some() {
            Err(Outcome::unsupported(
                "Statement file",
                format!(
                    "{} is resident, but its voucher was worked as for a buyer outside India (or an \
                     answer was given for it); save the voucher again",
                    r.name
                ),
            ))
        } else {
            Ok(())
        };
    }
    if !form.is_tcs() {
        return Err(Outcome::unsupported(
            "Statement file",
            format!(
                "{} is not resident; only a TCS statement holds that field",
                r.name
            ),
        ));
    }
    if r.permanent_establishment.is_none() {
        return Err(Outcome::unsupported(
            "Statement file",
            format!(
                "{} is not resident; whether it has a permanent establishment in India is not \
                 recorded. Answer it in the buyer's TCS role form (TDS and TCS screen, T, Company \
                 and ledgers tab, Enter on the buyer)",
                r.name
            ),
        ));
    }
    let no_pan = matches!(r.pan.as_str(), "PANNOTAVBL" | "PANAPPLIED" | "PANINVALID")
        || r.reason == RowReason::NoPan;
    if no_pan || r.reason == RowReason::NonFiler {
        return Err(Outcome::unsupported(
            "Statement file",
            format!(
                "{} is not resident and is collected from without a PAN or at a specified \
                 person's rate; how the Act collects from a non-resident then is not built",
                r.name
            ),
        ));
    }
    if form == StatementForm::Form27EQ && r.section_code == "R" {
        return Err(Outcome::unsupported(
            "Statement file",
            format!(
                "{} is not resident; whether s.206C(1H) collects on goods sold to it is not built",
                r.name
            ),
        ));
    }
    check_collected_split(r)
}

/// A non-resident TCS row's split must exist and add up to its tax.
fn check_collected_split(r: &StatementRow) -> Result<(), Outcome<String>> {
    let Some(sp) = r.collected_split else {
        return Err(Outcome::unsupported(
            "Statement file",
            format!(
                "the tax on {} was worked out before the surcharge and cess on a buyer outside \
                 India were built; save its voucher again so the tax is worked out afresh",
                r.name
            ),
        ));
    };
    let total = sp
        .income_tax
        .checked_add(sp.surcharge)
        .and_then(|t| t.checked_add(sp.cess));
    if total.ok() != Some(r.tax) {
        return Err(Outcome::unsupported(
            "Statement file",
            format!(
                "the row of {}: income-tax {}, surcharge {} and cess {} do not add up to its tax {}",
                r.name,
                amount(sp.income_tax),
                amount(sp.surcharge),
                amount(sp.cess),
                amount(r.tax)
            ),
        ));
    }
    // Field 26 of Form 27EQ and field 28 of Form 143 are "Rate at which Tax ... Collected"; no
    // source read says whether surcharge and cess are in it (the same open question as Form 27Q
    // field 26), so a row that carries either is refused rather than given a guessed rate.
    if sp.surcharge.is_zero() && sp.cess.is_zero() {
        Ok(())
    } else {
        Err(Outcome::unsupported(
            "Statement file",
            format!(
                "the row of {} carries surcharge or cess; whether the rate field (27EQ field 26, \
                 143 field 28) holds the section's rate or the rate with them is not settled by \
                 the formats, so the file is not written",
                r.name
            ),
        ))
    }
}

fn address(what: &str, lines: &[String]) -> Result<(), Outcome<String>> {
    let first = lines.first().map_or("", String::as_str);
    need(what, first, 25)?;
    if lines.len() > 5 {
        return Err(Outcome::unsupported(
            "Statement file",
            format!("{what} has more than the five lines the file allows"),
        ));
    }
    for l in lines {
        fits(what, l, 25)?;
    }
    Ok(())
}

fn set_address(rec: &mut Record, first: usize, lines: &[String]) {
    for (i, l) in lines.iter().take(5).enumerate() {
        rec.set(first + i, l.as_str());
    }
}

fn batch_header(h: &StatementHeader, challans: usize, total: Paise) -> Record {
    let p = &h.responsible;
    let mut bh = Record::new(72);
    bh.set(2, "BH");
    bh.set(3, "1");
    bh.set(4, challans.to_string());
    bh.set(5, h.form.number());
    if let (true, Some(t)) = (h.earlier_regular, &h.previous_token) {
        bh.set(9, t.as_str());
    }
    bh.set(13, h.tan.as_str());
    bh.set(15, h.pan.as_str());
    // Assessment year (16) and financial or tax year (17), e.g. 202728 and 202627.
    let yy = |y: i32| format!("{y}{:02}", (y + 1).rem_euclid(100));
    bh.set(16, yy(h.year + 1));
    bh.set(17, yy(h.year));
    bh.set(18, format!("Q{}", h.quarter));
    bh.set(19, h.name.as_str());
    set_address(&mut bh, 21, &h.address);
    bh.set(26, format!("{:02}", h.state));
    bh.set(27, h.pin.as_str());
    bh.set(28, h.email.as_str());
    bh.set(
        32,
        h.government
            .as_ref()
            .map_or(h.category, |g| g.category.code())
            .to_string(),
    );
    bh.set(33, p.name.as_str());
    bh.set(34, p.designation.as_str());
    set_address(&mut bh, 35, &p.address);
    bh.set(40, format!("{:02}", p.state));
    bh.set(41, p.pin.as_str());
    bh.set(42, p.email.as_str());
    bh.set(47, amount(total));
    bh.set(52, yn(h.earlier_regular));
    bh.set(59, p.pan.as_str());
    if let Some(g) = &h.gstin {
        bh.set(69, g.as_str());
    }
    if let Some(g) = &h.government {
        if let (true, Some(state)) = (g.category.of_state(), g.state) {
            bh.set(54, format!("{state:02}"));
        }
        if let (true, Some(code)) = (g.category.takes_ministry(), &g.ministry) {
            bh.set(57, code.as_str());
            if code == "99" {
                bh.set(58, g.ministry_other.as_str());
            }
        }
        if !h.form.is_act_2025() {
            bh.set(55, g.pao_code.as_str());
            bh.set(56, g.ddo_code.as_str());
            bh.set(60, g.pao_registration.as_str());
            bh.set(61, g.ddo_registration.as_str());
        }
        if writes_ain(g) {
            bh.set(68, g.ain.as_str());
        }
    }
    if h.form.is_act_2025() {
        bh.set(20, h.country.as_str());
        bh.set(29, h.phone_country.as_str());
        bh.set(30, h.phone.as_str());
        bh.set(43, p.country.as_str());
        bh.set(44, p.phone_country.as_str());
        bh.set(45, p.mobile.as_str());
        if h.form == StatementForm::Form138 {
            // Count of Salary Details Records: the format's remark is "No value should be
            // specified", but its published sample file (138RQ1.txt) has 0 and the validation
            // utility refuses an empty field (FVU 1.2, T-FV-2127, round s111).
            bh.set(49, "0");
        }
    } else {
        bh.set(20, h.branch.as_str());
        bh.set(31, yn(h.address_changed));
        bh.set(43, p.mobile.as_str());
        bh.set(46, yn(h.responsible_address_changed));
        // AO approval: "Value should be N".
        bh.set(51, "N");
    }
    bh
}

fn challan_record(
    form: StatementForm,
    serial: usize,
    c: &StatementChallan,
    sums: RowSums,
    total: Paise,
    book_entry: bool,
) -> Record {
    let zero = amount(Paise::ZERO);
    let rows = sums.tax;
    if form.is_act_2025() {
        let mut cd = Record::new(30);
        cd.set(2, "CD");
        cd.set(3, "1");
        cd.set(4, serial.to_string());
        cd.set(5, c.rows.len().to_string());
        cd.set(6, "N");
        cd.set(8, amount(c.amount));
        cd.set(9, amount(c.interest));
        cd.set(10, amount(c.fee));
        cd.set(11, zero.as_str());
        cd.set(12, amount(total));
        // Field 13: B for a book adjustment (field 15 then the Form 24G receipt number and 17
        // the DDO serial number), C for a challan. Field 23 (minor head) is "as marked on
        // challan": a book adjustment has none.
        cd.set(13, if book_entry { "B" } else { "C" });
        cd.set(15, c.bsr_code.as_str());
        cd.set(17, c.challan_number.as_str());
        cd.set(19, ddmmyyyy(deposit_date(c.date, book_entry)));
        cd.set(21, amount(rows));
        cd.set(22, amount(rows));
        if !book_entry {
            cd.set(23, "200");
        }
        // Interest allocation: "Mention value as provided in field no. 9".
        cd.set(24, amount(c.interest));
        cd.set(25, zero.as_str());
        cd
    } else {
        let mut cd = Record::new(41);
        cd.set(2, "CD");
        cd.set(3, "1");
        cd.set(4, serial.to_string());
        cd.set(5, c.rows.len().to_string());
        cd.set(6, "N");
        // A transfer voucher (book entry): no bank challan number (field 12), the DDO serial
        // number of Form 24G (14) and its receipt number (16).
        if book_entry {
            cd.set(14, c.challan_number.as_str());
        } else {
            cd.set(12, c.challan_number.as_str());
        }
        cd.set(16, c.bsr_code.as_str());
        cd.set(18, ddmmyyyy(deposit_date(c.date, book_entry)));
        // Form 27Q: the challan's own split (CD 22 to 24); the other forms deposit TDS on
        // residents, which carries no surcharge or cess.
        // A Form 27Q challan without its split is refused by `check_challans`.
        let all_tax = (c.amount, Paise::ZERO, Paise::ZERO);
        let (it, sc, ce) = match form {
            StatementForm::Form27Q | StatementForm::Form27EQ => c
                .split
                .filter(|_| split_needed(form, c))
                .map_or(all_tax, |sp| (sp.income_tax, sp.surcharge, sp.cess)),
            StatementForm::Form26Q
            | StatementForm::Form140
            | StatementForm::Form143
            | StatementForm::Form144
            | StatementForm::Form138 => all_tax,
        };
        cd.set(22, amount(it));
        cd.set(23, amount(sc));
        cd.set(24, amount(ce));
        cd.set(25, amount(c.interest));
        cd.set(26, zero.as_str());
        // "Income Tax + Surcharge + Cess + Interest + Fee + Others".
        cd.set(27, amount(total));
        cd.set(29, amount(rows));
        cd.set(30, amount(sums.income_tax));
        cd.set(31, amount(sums.surcharge));
        cd.set(32, amount(sums.cess));
        cd.set(33, amount(rows));
        // "Mention value as provided in field no. 25".
        cd.set(34, amount(c.interest));
        cd.set(35, zero.as_str());
        // Field 37: Y for a transfer voucher, N for a bank challan. Field 40 (minor head) is
        // mandatory "if the deposit of tax is through challan"; a transfer voucher has none.
        cd.set(37, if book_entry { "Y" } else { "N" });
        // Fee under section 234E: "If not applicable mention 0.00".
        cd.set(39, amount(c.fee));
        if !book_entry {
            cd.set(40, "200");
        }
        cd
    }
}

/// The row's remark: a non-filer's higher rate is remark U on Form 26Q (s.206AB), remark J on
/// Form 27Q (s.206AB, a non-resident with a permanent establishment in India; Annexure 6) and
/// remark I on Form 27EQ (s.206CCA); [`check_reason`] refuses it on the Act 2025 forms.
fn reason_code(form: StatementForm, r: &StatementRow) -> &'static str {
    match (r.reason, form) {
        (RowReason::None, _) => "",
        (RowReason::Certificate, _) => "A",
        (RowReason::Transporter, _) => "T",
        (RowReason::Declaration, _) => "B",
        (RowReason::WithinLimit, _) => "Y",
        (RowReason::NoPan, _) => "C",
        (RowReason::NonFiler, StatementForm::Form26Q) => "U",
        (RowReason::NonFiler, StatementForm::Form27Q) => "J",
        (
            RowReason::NonFiler,
            StatementForm::Form27EQ
            | StatementForm::Form140
            | StatementForm::Form143
            | StatementForm::Form144
            | StatementForm::Form138,
        ) => "I",
    }
}

/// The date of deduction: none where no tax was deducted (26Q DD field 24, 140 DD field 27).
fn tax_date(r: &StatementRow) -> String {
    if r.tax.is_zero() {
        String::new()
    } else {
        ddmmyyyy(r.tax_date)
    }
}

/// The party's reference number, ten characters: the validation utility refuses a shorter one
/// (FVU 9.5, `T_FV_4325`; it took `0000000017` and refused `19` and `REF19`, round s111), so zeros
/// are put before it.
fn reference(r: &StatementRow) -> String {
    if r.reference.is_empty() {
        String::new()
    } else {
        format!("{:0>10}", r.reference)
    }
}

/// The rate the row's record carries: a row to a non-resident carries the rate as its form
/// means it, which [`check_abroad`] has required; any other row the rate applied.
fn file_rate(r: &StatementRow) -> Rate {
    r.abroad
        .as_ref()
        .and_then(|a| a.file_rate)
        .unwrap_or(r.rate)
}

/// A Form 138 deductee record: no rate (field 28 is "Remarks 11 (for future use)") and the date
/// of deposit in field 29.
fn salary_row_record(
    challan: usize,
    serial: usize,
    r: &StatementRow,
    deposited: Date,
    certificate: &str,
) -> Record {
    let mut dd = Record::new(45);
    dd.set(2, "DD");
    dd.set(3, "1");
    dd.set(4, serial.to_string());
    dd.set(5, challan.to_string());
    dd.set(6, "O");
    dd.set(8, r.pan.as_str());
    dd.set(9, r.name.as_str());
    dd.set(15, r.section_code.as_str());
    dd.set(18, "Y");
    dd.set(19, ddmmyyyy(r.date));
    dd.set(20, amount(r.amount));
    dd.set(24, amount(r.tax));
    dd.set(25, amount(r.tax));
    dd.set(27, ddmmyyyy(r.tax_date));
    // Field 28 is "Remarks 11 (for future use)"; field 29 the date of deposit, "in
    // DDMMYYYY format" by its remark (its type column reads DECIMAL 7): the challan's
    // date, CD field 19's "Date of payment of tax to Govt.".
    dd.set(29, ddmmyyyy(deposited));
    dd.set(32, reason_code(StatementForm::Form138, r));
    dd.set(33, certificate);
    dd
}

fn row_record(
    form: StatementForm,
    challan: usize,
    serial: usize,
    r: &StatementRow,
    deposited: Date,
) -> Record {
    let certificate = r
        .certificate
        .clone()
        .filter(|_| r.reason == RowReason::Certificate)
        .unwrap_or_default();
    let (income_tax, surcharge, cess) = parts(r);
    match form {
        StatementForm::Form138 => salary_row_record(challan, serial, r, deposited, &certificate),
        StatementForm::Form140 | StatementForm::Form143 | StatementForm::Form144 => {
            let mut dd = Record::new(45);
            dd.set(2, "DD");
            dd.set(3, "1");
            dd.set(4, serial.to_string());
            dd.set(5, challan.to_string());
            dd.set(6, "O");
            dd.set(8, r.pan.as_str());
            dd.set(9, r.name.as_str());
            dd.set(15, r.section_code.as_str());
            dd.set(18, "Y");
            dd.set(19, ddmmyyyy(r.date));
            dd.set(20, amount(r.amount));
            dd.set(24, amount(r.tax));
            dd.set(25, amount(r.tax));
            dd.set(27, tax_date(r));
            dd.set(28, rate(file_rate(r)));
            dd.set(32, reason_code(form, r));
            dd.set(33, certificate);
            if form == StatementForm::Form143 {
                dd.set(11, yn(r.non_resident));
                dd.set(12, r.party_code.as_str());
                dd.set(13, r.permanent_establishment.map_or("", yn));
                dd.set(14, yn(r.opted_out));
            }
            if let (StatementForm::Form144, Some(a)) = (form, &r.abroad) {
                dd.set(12, r.party_code.as_str());
                dd.set(14, yn(r.opted_out));
                dd.set(16, a.remittance.as_str());
                dd.set(17, a.country.as_str());
                dd.set(21, yn(a.grossed_up));
                // Rates are those of the Act: the engine refuses a treaty rate (Annexure 10 "A").
                dd.set(30, "A");
            }
            dd
        }
        StatementForm::Form26Q | StatementForm::Form27EQ | StatementForm::Form27Q => {
            let mut dd = Record::new(54);
            dd.set(2, "DD");
            dd.set(3, "1");
            dd.set(4, challan.to_string());
            dd.set(5, serial.to_string());
            dd.set(6, "O");
            dd.set(8, r.party_code.as_str());
            dd.set(10, r.pan.as_str());
            dd.set(12, reference(r));
            dd.set(13, r.name.as_str());
            dd.set(14, amount(income_tax));
            dd.set(15, amount(surcharge));
            dd.set(16, amount(cess));
            dd.set(17, amount(r.tax));
            dd.set(19, amount(r.tax));
            dd.set(22, amount(r.amount));
            dd.set(23, ddmmyyyy(r.date));
            dd.set(24, tax_date(r));
            dd.set(26, rate(file_rate(r)));
            dd.set(30, reason_code(form, r));
            dd.set(33, r.section_code.as_str());
            dd.set(34, certificate);
            if form == StatementForm::Form27EQ {
                set_27eq_fields(&mut dd, r);
            }
            if let (StatementForm::Form27Q, Some(a)) = (form, &r.abroad) {
                dd.set(27, yn(a.grossed_up));
                // Rates are those of the Act: the engine refuses a treaty rate (Annexure 10 "A").
                dd.set(35, "A");
                dd.set(36, a.remittance.as_str());
                dd.set(38, a.country.as_str());
                dd.set(49, yn(r.opted_out));
            }
            dd
        }
    }
}

/// The fields only Form 27EQ's collectee record has: the total value of purchase (21) and the
/// opt-out of the new regime (49); and, with remark C alone (no PAN), whether the collectee is
/// not resident (31) and has a permanent establishment in India (32).
///
/// The format marks field 31 optional and does not say when it is left out. The validation utility
/// (FVU 9.5, round s111) asks Y or N there with remark C (T-FV-4351) and refuses any value with no
/// remark, A or I (T-FV-4339, "No value to be provided under this field"); so for field 32.
fn set_27eq_fields(dd: &mut Record, r: &StatementRow) {
    dd.set(21, amount(r.amount));
    if r.reason == RowReason::NoPan {
        dd.set(31, yn(r.non_resident));
        dd.set(32, r.permanent_establishment.map_or("", yn));
    }
    dd.set(49, yn(r.opted_out));
}

const SALARY_ONLY: &str = "Form 138 carries salary only; its section codes are in Annexure 2 \
                           of its own format (see SALARY_OTHER_THAN_GOVERNMENT)";

/// The section code of a TDS row (Annexure 2 of F26Q and F140).
#[must_use]
#[allow(
    clippy::too_many_lines,
    reason = "one arm for each code of the two lists"
)]
pub fn tds_section_code(
    form: StatementForm,
    nature: TdsNature,
    deductee: DeducteeType,
    deductor: DeductorStatus,
    section: &str,
) -> Outcome<&'static str> {
    let code = match (form, nature) {
        (StatementForm::Form26Q, TdsNature::Contractor) => "94C",
        (StatementForm::Form26Q, TdsNature::Commission) => "94H",
        (StatementForm::Form26Q, TdsNature::TechnicalFees) => "4JA",
        (StatementForm::Form26Q, TdsNature::ProfessionalFees) => "4JB",
        (StatementForm::Form26Q, TdsNature::DirectorRemuneration) => {
            return Outcome::unsupported(
                "Section code",
                "Form 26Q's list of section codes names none for section 194J(1)(ba), fees to a \
                 director; enter the statement for this row by hand",
            );
        }
        (StatementForm::Form140, TdsNature::Contractor) => match deductee {
            DeducteeType::IndividualHuf => "1023",
            DeducteeType::Company | DeducteeType::Firm | DeducteeType::Other => "1024",
        },
        (StatementForm::Form140, TdsNature::Commission) => "1006",
        (StatementForm::Form140, TdsNature::TechnicalFees) => "1026",
        (StatementForm::Form140, TdsNature::ProfessionalFees) => "1027",
        (StatementForm::Form140, TdsNature::DirectorRemuneration) => "1028",
        (StatementForm::Form26Q, TdsNature::Perquisite) => "94R",
        (StatementForm::Form140, TdsNature::Perquisite) => "1033",
        (StatementForm::Form26Q, TdsNature::VirtualDigitalAsset) => match deductor {
            DeductorStatus::NotIndividualHuf | DeductorStatus::IndividualHufAboveLimit => "94S",
            DeductorStatus::IndividualHufWithinLimit => {
                return Outcome::unsupported(
                    "Section code",
                    "Form 26Q's code 94S is for payers other than specified persons; an \
                     individual or HUF within the turnover limit does not report section 194S \
                     in Form 26Q",
                );
            }
        },
        (StatementForm::Form140, TdsNature::VirtualDigitalAsset) => match deductor {
            DeductorStatus::NotIndividualHuf => "1037",
            DeductorStatus::IndividualHufAboveLimit | DeductorStatus::IndividualHufWithinLimit => {
                return Outcome::unsupported(
                    "Section code",
                    "Form 140's code 1037 is for a virtual digital asset paid for by other than an \
                     individual or HUF, and its list names none for an individual or HUF",
                );
            }
        },
        (StatementForm::Form26Q, TdsNature::PurchaseOfGoods) => "94Q",
        (StatementForm::Form140, TdsNature::PurchaseOfGoods) => "1031",
        (StatementForm::Form26Q, TdsNature::Interest) => match section {
            S194A => "94A",
            other => {
                return Outcome::unsupported(
                    "Section code",
                    format!("Form 26Q takes 94A for section 194A, not for {other}"),
                );
            }
        },
        (StatementForm::Form140, TdsNature::Interest) => match section {
            S393_5II_SENIOR => "1020",
            S393_5II_OTHER => "1021",
            S393_5III => "1022",
            other => {
                return Outcome::unsupported(
                    "Section code",
                    format!("Form 140 names no interest code for {other}"),
                );
            }
        },
        // Annexure 2 of the 26Q sheet, version 7.8 (read again 2026-12-25): "194I (a)" 4IA and
        // "194I (b)" 4IB, from FY 2013-14.
        (StatementForm::Form26Q, TdsNature::RentMachinery) => "4IA",
        (StatementForm::Form26Q, TdsNature::RentLandBuilding) => "4IB",
        // Annexure 2 of Form 140: Sl. 2(ii).D(a) and Sl. 2(ii).D(b).
        (StatementForm::Form140, TdsNature::RentMachinery) => "1008",
        (StatementForm::Form140, TdsNature::RentLandBuilding) => "1009",
        (StatementForm::Form138, _) => return Outcome::unsupported("Section code", SALARY_ONLY),
        (StatementForm::Form27EQ | StatementForm::Form143, _) => {
            return Outcome::unsupported("Section code", "a TCS statement has no TDS rows");
        }
        (StatementForm::Form27Q | StatementForm::Form144, _) => {
            return Outcome::unsupported(
                "Section code",
                "a sum to a non-resident is coded by its kind of income, not by the nature of \
                 the expense",
            );
        }
    };
    Outcome::Value(code)
}

/// The section code of a row to a non-resident, whatever its kind of income: Form 27Q Annexure 2
/// "195" for s.195, Form 144 Annexure 2 "1057" for s.393(2) [Table: Sl. No. 17] ("any interest ... or any other sum
/// chargeable ... not being income chargeable under the head Salaries").
#[must_use]
pub fn non_resident_section_code(
    form: StatementForm,
    income: NonResidentIncome,
) -> Outcome<&'static str> {
    match (form, income) {
        (StatementForm::Form27Q, _) => Outcome::Value("195"),
        (StatementForm::Form144, _) => Outcome::Value("1057"),
        (
            StatementForm::Form26Q
            | StatementForm::Form27EQ
            | StatementForm::Form140
            | StatementForm::Form143
            | StatementForm::Form138,
            _,
        ) => Outcome::unsupported(
            "Section code",
            "a sum to a non-resident is reported in Form 27Q or Form 144",
        ),
    }
}

/// The nature of remittance code of a row to a non-resident: Form 27Q Annexure 8 and Form 144
/// Annexure 9 (under section code 1057) both give "99", "Other income". Round s58, from the
/// file formats (Form 27Q version 7.5, sheet `File Format_R`, Annexure 8 rows 437-449; Form No.
/// 144 version 1.1, sheet `FIleformat_R`, Annexure 9 rows 546-559; tinpan.proteantech.in,
/// downloaded 2026-12-08): interest 27; royalty 49 (Form 144: 75 under an agreement of before
/// 1 April 1976); fees for technical services 21 (Form 144: 74 likewise); dividend 16 (Form 144:
/// 16 for s.207(1) Table Sl. No. 2, the dividend under the proviso, from a unit in an
/// International Financial Services Centre; 73 for Sl. No. 1, any other dividend, row 547);
/// investment income 28 (27Q Annexure 8 row 440; Form 144 Annexure 9 row 549). The
/// serials are those of the 2025 Act s.207(1) Table as amended by the Finance Act 2026
/// (incometaxindia.gov.in, read 2026-12-08).
#[must_use]
pub fn remittance_code(form: StatementForm, income: NonResidentIncome) -> Outcome<&'static str> {
    match (form, income) {
        (StatementForm::Form27Q | StatementForm::Form144, NonResidentIncome::OtherIncome) => {
            Outcome::Value("99")
        }
        (
            StatementForm::Form27Q | StatementForm::Form144,
            NonResidentIncome::ForeignCurrencyInterest,
        ) => Outcome::Value("27"),
        (StatementForm::Form27Q | StatementForm::Form144, NonResidentIncome::Royalty)
        | (StatementForm::Form27Q, NonResidentIncome::RoyaltyAgreementBefore1976) => {
            Outcome::Value("49")
        }
        (StatementForm::Form144, NonResidentIncome::RoyaltyAgreementBefore1976) => {
            Outcome::Value("75")
        }
        (StatementForm::Form27Q | StatementForm::Form144, NonResidentIncome::TechnicalServices)
        | (StatementForm::Form27Q, NonResidentIncome::TechnicalServicesAgreementBefore1976) => {
            Outcome::Value("21")
        }
        (StatementForm::Form144, NonResidentIncome::TechnicalServicesAgreementBefore1976) => {
            Outcome::Value("74")
        }
        (StatementForm::Form27Q | StatementForm::Form144, NonResidentIncome::DividendProviso)
        | (StatementForm::Form27Q, NonResidentIncome::OtherDividend) => Outcome::Value("16"),
        (StatementForm::Form144, NonResidentIncome::OtherDividend) => Outcome::Value("73"),
        (StatementForm::Form27Q | StatementForm::Form144, NonResidentIncome::InvestmentIncome) => {
            Outcome::Value("28")
        }
        (
            StatementForm::Form26Q
            | StatementForm::Form27EQ
            | StatementForm::Form140
            | StatementForm::Form143
            | StatementForm::Form138,
            _,
        ) => Outcome::unsupported(
            "Nature of remittance",
            "only Form 27Q and Form 144 carry a nature of remittance",
        ),
    }
}

/// Form 27Q Annexure 9 and Form 144 Annexure 10 country codes (the two lists are the same), by
/// the two-letter code of the e-invoice country list a party's address names. A country is
/// listed only where its name on that list is the annexure's name, ignoring case; the other 53
/// names (for instance "United Kingdom of Great Britain and Northern Ireland", which the
/// annexure spells "UNITED KINGDOM") are left out rather than matched by judgement.
const STATEMENT_COUNTRIES: [(&str, &str); 197] = [
    ("AD", "06"),  // Andorra
    ("AE", "264"), // United Arab Emirates
    ("AF", "01"),  // Afghanistan
    ("AG", "10"),  // Antigua and Barbuda
    ("AI", "08"),  // Anguilla
    ("AL", "03"),  // Albania
    ("AM", "12"),  // Armenia
    ("AO", "07"),  // Angola
    ("AQ", "09"),  // Antarctica
    ("AR", "11"),  // Argentina
    ("AS", "05"),  // American Samoa
    ("AT", "16"),  // Austria
    ("AU", "15"),  // Australia
    ("AW", "13"),  // Aruba
    ("AZ", "17"),  // Azerbaijan
    ("BB", "23"),  // Barbados
    ("BD", "22"),  // Bangladesh
    ("BE", "25"),  // Belgium
    ("BF", "38"),  // Burkina Faso
    ("BG", "37"),  // Bulgaria
    ("BH", "18"),  // Bahrain
    ("BI", "39"),  // Burundi
    ("BM", "28"),  // Bermuda
    ("BR", "34"),  // Brazil
    ("BT", "29"),  // Bhutan
    ("BV", "33"),  // Bouvet Island
    ("BW", "32"),  // Botswana
    ("BY", "24"),  // Belarus
    ("BZ", "26"),  // Belize
    ("CA", "42"),  // Canada
    ("CC", "51"),  // Cocos (Keeling) Islands
    ("CF", "45"),  // Central African Republic
    ("CG", "283"), // Congo
    ("CH", "237"), // Switzerland
    ("CK", "58"),  // Cook Islands
    ("CL", "47"),  // Chile
    ("CM", "41"),  // Cameroon
    ("CN", "48"),  // China
    ("CO", "52"),  // Colombia
    ("CR", "61"),  // Costa Rica
    ("CU", "64"),  // Cuba
    ("CX", "49"),  // Christmas Island
    ("CY", "65"),  // Cyprus
    ("DE", "91"),  // Germany
    ("DJ", "70"),  // Djibouti
    ("DK", "67"),  // Denmark
    ("DM", "71"),  // Dominica
    ("DO", "72"),  // Dominican Republic
    ("DZ", "04"),  // Algeria
    ("EC", "74"),  // Ecuador
    ("EE", "79"),  // Estonia
    ("EG", "75"),  // Egypt
    ("EH", "278"), // Western Sahara
    ("ER", "78"),  // Eritrea
    ("ES", "229"), // Spain
    ("ET", "80"),  // Ethiopia
    ("FI", "84"),  // Finland
    ("FJ", "83"),  // Fiji
    ("FO", "82"),  // Faroe Islands
    ("FR", "85"),  // France
    ("GA", "89"),  // Gabon
    ("GD", "97"),  // Grenada
    ("GE", "90"),  // Georgia
    ("GF", "86"),  // French Guiana
    ("GG", "102"), // Guernsey
    ("GH", "93"),  // Ghana
    ("GI", "94"),  // Gibraltar
    ("GL", "96"),  // Greenland
    ("GN", "103"), // Guinea
    ("GP", "98"),  // Guadeloupe
    ("GQ", "77"),  // Equatorial Guinea
    ("GR", "95"),  // Greece
    ("GT", "101"), // Guatemala
    ("GU", "100"), // Guam
    ("GY", "105"), // Guyana
    ("HK", "109"), // Hong Kong
    ("HM", "107"), // Heard Island and McDonald Islands
    ("HN", "108"), // Honduras
    ("HR", "63"),  // Croatia
    ("HT", "106"), // Haiti
    ("HU", "111"), // Hungary
    ("ID", "114"), // Indonesia
    ("IE", "117"), // Ireland
    ("IL", "119"), // Israel
    ("IM", "118"), // Isle of Man
    ("IN", "113"), // India
    ("IO", "35"),  // British Indian Ocean Territory
    ("IQ", "116"), // Iraq
    ("IS", "112"), // Iceland
    ("IT", "120"), // Italy
    ("JE", "125"), // Jersey
    ("JM", "121"), // Jamaica
    ("JO", "127"), // Jordan
    ("JP", "123"), // Japan
    ("KE", "129"), // Kenya
    ("KG", "136"), // Kyrgyzstan
    ("KH", "40"),  // Cambodia
    ("KI", "131"), // Kiribati
    ("KM", "55"),  // Comoros
    ("KN", "208"), // Saint Kitts and Nevis
    ("KW", "135"), // Kuwait
    ("KY", "44"),  // Cayman Islands
    ("KZ", "128"), // Kazakhstan
    ("LB", "139"), // Lebanon
    ("LC", "209"), // Saint Lucia
    ("LI", "143"), // Liechtenstein
    ("LK", "230"), // Sri Lanka
    ("LR", "141"), // Liberia
    ("LS", "140"), // Lesotho
    ("LT", "144"), // Lithuania
    ("LU", "145"), // Luxembourg
    ("LV", "138"), // Latvia
    ("LY", "142"), // Libya
    ("MA", "168"), // Morocco
    ("MC", "164"), // Monaco
    ("ME", "166"), // Montenegro
    ("MG", "148"), // Madagascar
    ("ML", "153"), // Mali
    ("MN", "165"), // Mongolia
    ("MP", "184"), // Northern Mariana Islands
    ("MQ", "156"), // Martinique
    ("MR", "157"), // Mauritania
    ("MS", "167"), // Montserrat
    ("MT", "154"), // Malta
    ("MU", "158"), // Mauritius
    ("MV", "152"), // Maldives
    ("MW", "149"), // Malawi
    ("MY", "150"), // Malaysia
    ("MZ", "169"), // Mozambique
    ("NA", "171"), // Namibia
    ("NC", "177"), // New Caledonia
    ("NE", "180"), // Niger
    ("NF", "183"), // Norfolk Island
    ("NG", "181"), // Nigeria
    ("NI", "179"), // Nicaragua
    ("NL", "175"), // Netherlands
    ("NO", "185"), // Norway
    ("NP", "174"), // Nepal
    ("NR", "172"), // Nauru
    ("NU", "182"), // Niue
    ("OM", "186"), // Oman
    ("PA", "190"), // Panama
    ("PE", "194"), // Peru
    ("PF", "87"),  // French Polynesia
    ("PG", "191"), // Papua New Guinea
    ("PH", "195"), // Philippines
    ("PK", "187"), // Pakistan
    ("PL", "198"), // Poland
    ("PM", "211"), // Saint Pierre and Miquelon
    ("PR", "200"), // Puerto Rico
    ("PT", "199"), // Portugal
    ("PW", "188"), // Palau
    ("PY", "193"), // Paraguay
    ("QA", "201"), // Qatar
    ("RO", "203"), // Romania
    ("RS", "218"), // Serbia
    ("RW", "205"), // Rwanda
    ("SA", "216"), // Saudi Arabia
    ("SB", "224"), // Solomon Islands
    ("SC", "219"), // Seychelles
    ("SD", "232"), // Sudan
    ("SE", "236"), // Sweden
    ("SG", "221"), // Singapore
    ("SI", "223"), // Slovenia
    ("SK", "222"), // Slovakia
    ("SL", "220"), // Sierra Leone
    ("SN", "217"), // Senegal
    ("SO", "225"), // Somalia
    ("SR", "233"), // Suriname
    ("ST", "215"), // Sao Tome and Principe
    ("TC", "260"), // Turks and Caicos Islands
    ("TD", "46"),  // Chad
    ("TG", "253"), // Togo
    ("TH", "250"), // Thailand
    ("TJ", "240"), // Tajikistan
    ("TK", "254"), // Tokelau
    ("TM", "259"), // Turkmenistan
    ("TN", "257"), // Tunisia
    ("TO", "255"), // Tonga
    ("TR", "258"), // Turkey
    ("TT", "256"), // Trinidad and Tobago
    ("TV", "261"), // Tuvalu
    ("UA", "263"), // Ukraine
    ("UG", "262"), // Uganda
    ("US", "267"), // United States of America
    ("UY", "268"), // Uruguay
    ("UZ", "269"), // Uzbekistan
    ("VC", "212"), // Saint Vincent and the Grenadines
    ("VU", "270"), // Vanuatu
    ("WF", "277"), // Wallis and Futuna
    ("WS", "213"), // Samoa
    ("YE", "279"), // Yemen
    ("YT", "159"), // Mayotte
    ("ZA", "226"), // South Africa
    ("ZM", "280"), // Zambia
    ("ZW", "281"), // Zimbabwe
    ("XK", "134"), // KOSOVO
];

/// The Form 27Q or Form 144 country code for a party in the country with two-letter code `iso`;
/// `None` where the annexure's list has no country of the same name.
#[must_use]
pub fn statement_country_code(iso: &str) -> Option<&'static str> {
    STATEMENT_COUNTRIES
        .iter()
        .find(|(c, _)| *c == iso)
        .map(|(_, code)| *code)
}

/// The first day F27EQ no longer takes collection code D ("not ... applicable for statements
/// pertaining to FY 2025-26 Q1 onwards"), when B reads "timber or any other forest produce".
const FY_2025_26: (i32, u8) = (2025, 4);

/// The collection code of a TCS row (Annexure 2 of F27EQ and F143), for a row dated `date`.
#[must_use]
pub fn tcs_collection_code(
    form: StatementForm,
    nature: TcsNature,
    date: Date,
) -> Outcome<&'static str> {
    let from_fy_2025_26 = (date.year(), u8::from(date.month())) >= FY_2025_26;
    let code = match form {
        StatementForm::Form27EQ => match nature {
            TcsNature::Liquor => "A",
            TcsNature::TimberForestLease => "B",
            TcsNature::OtherForestProduceLease => {
                if from_fy_2025_26 {
                    "B"
                } else {
                    "D"
                }
            }
            TcsNature::TimberOther => "C",
            TcsNature::Scrap => "E",
            TcsNature::ParkingLot => "F",
            TcsNature::TollPlaza => "G",
            TcsNature::MiningQuarrying => "H",
            TcsNature::TenduLeaves => "I",
            TcsNature::Minerals => "J",
            // "Collection at source on sale of goods", not for FY 2025-26 Q1 onwards; s.206C(1H)
            // does not apply from 1-4-2025.
            TcsNature::SaleOfGoods => "R",
        },
        StatementForm::Form143 => match nature {
            TcsNature::Liquor => "1068",
            TcsNature::TenduLeaves => "1069",
            TcsNature::TimberForestLease => "1070",
            TcsNature::TimberOther => "1071",
            TcsNature::OtherForestProduceLease => "1072",
            TcsNature::Scrap => "1073",
            TcsNature::Minerals => "1074",
            TcsNature::ParkingLot => "1090",
            TcsNature::TollPlaza => "1091",
            TcsNature::MiningQuarrying => "1092",
            TcsNature::SaleOfGoods => {
                return Outcome::unsupported(
                    "Collection code",
                    "s.206C(1H) does not apply from 1-4-2025, before Form 143's first tax year",
                );
            }
        },
        StatementForm::Form26Q
        | StatementForm::Form140
        | StatementForm::Form27Q
        | StatementForm::Form144
        | StatementForm::Form138 => {
            return Outcome::unsupported("Collection code", "a TDS statement has no TCS rows");
        }
    };
    Outcome::Value(code)
}

/// `word` with its first letter in capitals.
fn capital(word: &str) -> String {
    let mut c = word.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// The deductee code (F26Q and F27Q field 8), status (F144 field 12) or collectee code (F27EQ
/// field 8, F143 field 12) of a party; empty for F140, which has no such field.
///
/// An individual and a Hindu undivided family share one deductee kind; the PAN's fourth
/// character (P or H, the validation column of F27EQ Annexure 8) tells them apart. "Other"
/// could be an association of persons, a co-operative society, a body of individuals, an
/// artificial juridical person or others, which the books do not record.
#[must_use]
pub fn party_code(
    form: StatementForm,
    kind: DeducteeType,
    pan: Option<&str>,
) -> Outcome<&'static str> {
    let fourth = pan.and_then(|p| p.chars().nth(3));
    // The party is a collectee on the TCS forms and a deductee on Forms 27Q and 144.
    let who = if form.is_tcs() {
        "collectee"
    } else {
        "deductee"
    };
    let tcs = |company, individual, huf, firm| -> Outcome<&'static str> {
        match (kind, fourth) {
            (DeducteeType::Company, _) => Outcome::Value(company),
            (DeducteeType::Firm, _) => Outcome::Value(firm),
            (DeducteeType::IndividualHuf, Some('P')) => Outcome::Value(individual),
            (DeducteeType::IndividualHuf, Some('H')) => Outcome::Value(huf),
            (DeducteeType::IndividualHuf, _) => Outcome::unsupported(
                format!("{} code", capital(who)),
                format!(
                    "the {who} is an individual or HUF without a PAN that says which; enter the \
                     PAN"
                ),
            ),
            (DeducteeType::Other, _) => Outcome::unsupported(
                format!("{} code", capital(who)),
                format!(
                    "the {who}'s kind is Other, which could be any of six {who} codes; the books \
                     do not record which"
                ),
            ),
        }
    };
    match form {
        StatementForm::Form26Q => Outcome::Value(match kind {
            // One character: the format's column says CHAR 1, its remark "01 for Companies / 02
            // for other than companies", its published sample file has "2", and the validation
            // utility refuses "01" and "02" (FVU 9.5, T-FV-4056, round s111).
            DeducteeType::Company => "1",
            DeducteeType::IndividualHuf | DeducteeType::Firm | DeducteeType::Other => "2",
        }),
        StatementForm::Form140 | StatementForm::Form138 => Outcome::Value(""),
        // F27EQ Annexure 8 labels 01 "Company, other than domestic company" but its validation
        // column ties 01 to the PAN's fourth character C, the character of every company's PAN,
        // and lists no other company code.
        // F27Q Annexure 11 lists the same codes and PAN characters as F27EQ Annexure 8, and
        // F144 Annexure 8 ("Status") the same as F143.
        StatementForm::Form27EQ | StatementForm::Form27Q => tcs("01", "02", "03", "07"),
        StatementForm::Form143 | StatementForm::Form144 => tcs("1", "2", "3", "7"),
    }
}
