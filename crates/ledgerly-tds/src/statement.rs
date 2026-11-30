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
        }
    }

    const fn is_tcs(self) -> bool {
        match self {
            StatementForm::Form26Q | StatementForm::Form140 => false,
            StatementForm::Form27EQ | StatementForm::Form143 => true,
        }
    }

    const fn is_act_2025(self) -> bool {
        match self {
            StatementForm::Form26Q | StatementForm::Form27EQ => false,
            StatementForm::Form140 | StatementForm::Form143 => true,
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
}

/// One challan with the rows it paid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementChallan {
    /// Tax deposited by the challan (whole rupees).
    pub amount: Paise,
    /// BSR code of the receiving branch.
    pub bsr_code: String,
    /// Challan serial number.
    pub challan_number: String,
    /// Challan date.
    pub date: Date,
    /// The rows paid by it.
    pub rows: Vec<StatementRow>,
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
}

/// One deductee or collectee row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementRow {
    /// PAN, or `PANNOTAVBL`.
    pub pan: String,
    /// Deductee reference number (Form 26Q and 27EQ, needed when there is no PAN).
    pub reference: String,
    /// Name.
    pub name: String,
    /// Deductee code (Form 26Q: `01` or `02`) or collectee code (Form 27EQ and 143).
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
    /// The collectee opted out of the new tax regime (TCS: 27EQ field 49, 143 field 14).
    pub opted_out: bool,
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
    match check(header, challans) {
        Ok(()) => {}
        Err(u) => return Ok(u),
    }
    let mut lines: Vec<String> = Vec::new();
    let mut fh = Record::new(18);
    fh.set(2, "FH");
    fh.set(3, if header.form.is_tcs() { "TC1" } else { "NS1" });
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
        batch_total = batch_total.checked_add(c.amount)?;
    }
    lines.push(batch_header(header, challans.len(), batch_total).line());

    for (i, c) in challans.iter().enumerate() {
        let serial = i + 1;
        let rows_tax = sum(&c.rows)?;
        lines.push(challan_record(header.form, serial, c, rows_tax).line());
        for (j, r) in c.rows.iter().enumerate() {
            lines.push(row_record(header.form, serial, j + 1, r).line());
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

fn check(h: &StatementHeader, challans: &[StatementChallan]) -> Result<(), Outcome<String>> {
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
    match (h.earlier_regular, &h.previous_token) {
        (true, Some(t)) => need("Token number of the previous statement", t, 15)?,
        (true, None) => {
            return Err(Outcome::unsupported(
                "Statement file",
                "a regular statement was filed for an earlier period, so its 15-digit token \
                 number is needed",
            ));
        }
        (false, _) => {}
    }
    check_challans(h.form, challans)
}

/// A row's remark against its form: a certificate needs its number, and the s.206CCA remark
/// (code I) is Form 27EQ's.
fn check_reason(form: StatementForm, r: &StatementRow) -> Result<(), Outcome<String>> {
    let act_2025 = form.is_act_2025();
    match (r.reason, &r.certificate) {
        (RowReason::Certificate, Some(n)) => {
            need("Certificate number", n, if act_2025 { 15 } else { 10 })?;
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
        (RowReason::None | RowReason::NoPan | RowReason::NonFiler, _) => {}
    }
    Ok(())
}

fn check_challans(
    form: StatementForm,
    challans: &[StatementChallan],
) -> Result<(), Outcome<String>> {
    let act_2025 = form.is_act_2025();
    if challans.is_empty() {
        return Err(Outcome::unsupported(
            "Statement file",
            "no challan pays a deduction of the quarter; a statement needs at least one \
             deductee row (general note 15)",
        ));
    }
    for c in challans {
        whole_rupees("The challan amount", c.amount)?;
        need("BSR code", &c.bsr_code, 7)?;
        need("Challan number", &c.challan_number, 5)?;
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
        for r in &c.rows {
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
            if r.non_resident {
                return Err(Outcome::unsupported(
                    "Statement file",
                    format!(
                        "{} is not resident; whether it has a permanent establishment in India \
                         is not recorded",
                        r.name
                    ),
                ));
            }
        }
    }
    Ok(())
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
    bh.set(32, h.category.to_string());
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
    if h.form.is_act_2025() {
        bh.set(20, h.country.as_str());
        bh.set(29, h.phone_country.as_str());
        bh.set(30, h.phone.as_str());
        bh.set(43, p.country.as_str());
        bh.set(44, p.phone_country.as_str());
        bh.set(45, p.mobile.as_str());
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

fn challan_record(form: StatementForm, serial: usize, c: &StatementChallan, rows: Paise) -> Record {
    let zero = amount(Paise::ZERO);
    if form.is_act_2025() {
        let mut cd = Record::new(30);
        cd.set(2, "CD");
        cd.set(3, "1");
        cd.set(4, serial.to_string());
        cd.set(5, c.rows.len().to_string());
        cd.set(6, "N");
        cd.set(8, amount(c.amount));
        cd.set(9, zero.as_str());
        cd.set(10, zero.as_str());
        cd.set(11, zero.as_str());
        cd.set(12, amount(c.amount));
        cd.set(13, "C");
        cd.set(15, c.bsr_code.as_str());
        cd.set(17, c.challan_number.as_str());
        cd.set(19, ddmmyyyy(c.date));
        cd.set(21, amount(rows));
        cd.set(22, amount(rows));
        cd.set(23, "200");
        cd.set(24, zero.as_str());
        cd.set(25, zero.as_str());
        cd
    } else {
        let mut cd = Record::new(41);
        cd.set(2, "CD");
        cd.set(3, "1");
        cd.set(4, serial.to_string());
        cd.set(5, c.rows.len().to_string());
        cd.set(6, "N");
        cd.set(12, c.challan_number.as_str());
        cd.set(16, c.bsr_code.as_str());
        cd.set(18, ddmmyyyy(c.date));
        cd.set(22, amount(c.amount));
        cd.set(23, zero.as_str());
        cd.set(24, zero.as_str());
        cd.set(25, zero.as_str());
        cd.set(26, zero.as_str());
        cd.set(27, amount(c.amount));
        cd.set(29, amount(rows));
        cd.set(30, amount(rows));
        cd.set(31, zero.as_str());
        cd.set(32, zero.as_str());
        cd.set(33, amount(rows));
        cd.set(34, zero.as_str());
        cd.set(35, zero.as_str());
        cd.set(37, "N");
        // Fee under section 234E: "If not applicable mention 0.00".
        cd.set(39, zero.as_str());
        cd.set(40, "200");
        cd
    }
}

/// The row's remark: a non-filer's higher rate is remark U on Form 26Q (s.206AB) and remark I
/// on Form 27EQ (s.206CCA); [`check_reason`] refuses it on the Act 2025 forms.
fn reason_code(form: StatementForm, r: &StatementRow) -> &'static str {
    match (r.reason, form) {
        (RowReason::None, _) => "",
        (RowReason::Certificate, _) => "A",
        (RowReason::NoPan, _) => "C",
        (RowReason::NonFiler, StatementForm::Form26Q) => "U",
        (
            RowReason::NonFiler,
            StatementForm::Form27EQ | StatementForm::Form140 | StatementForm::Form143,
        ) => "I",
    }
}

fn row_record(form: StatementForm, challan: usize, serial: usize, r: &StatementRow) -> Record {
    let zero = amount(Paise::ZERO);
    let certificate = match r.reason {
        RowReason::Certificate => r.certificate.clone().unwrap_or_default(),
        RowReason::None | RowReason::NoPan | RowReason::NonFiler => String::new(),
    };
    match form {
        StatementForm::Form140 | StatementForm::Form143 => {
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
            dd.set(28, rate(r.rate));
            dd.set(32, reason_code(form, r));
            dd.set(33, certificate);
            if form == StatementForm::Form143 {
                dd.set(11, yn(r.non_resident));
                dd.set(12, r.party_code.as_str());
                dd.set(14, yn(r.opted_out));
            }
            dd
        }
        StatementForm::Form26Q | StatementForm::Form27EQ => {
            let mut dd = Record::new(54);
            dd.set(2, "DD");
            dd.set(3, "1");
            dd.set(4, challan.to_string());
            dd.set(5, serial.to_string());
            dd.set(6, "O");
            dd.set(8, r.party_code.as_str());
            dd.set(10, r.pan.as_str());
            dd.set(12, r.reference.as_str());
            dd.set(13, r.name.as_str());
            dd.set(14, amount(r.tax));
            dd.set(15, zero.as_str());
            dd.set(16, zero.as_str());
            dd.set(17, amount(r.tax));
            dd.set(19, amount(r.tax));
            dd.set(22, amount(r.amount));
            dd.set(23, ddmmyyyy(r.date));
            dd.set(24, ddmmyyyy(r.tax_date));
            dd.set(26, rate(r.rate));
            dd.set(30, reason_code(form, r));
            dd.set(33, r.section_code.as_str());
            dd.set(34, certificate);
            if form == StatementForm::Form27EQ {
                dd.set(21, amount(r.amount));
                dd.set(31, yn(r.non_resident));
                dd.set(49, yn(r.opted_out));
            }
            dd
        }
    }
}

/// The section code of a TDS row (Annexure 2 of F26Q and F140).
#[must_use]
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
        (StatementForm::Form27EQ | StatementForm::Form143, _) => {
            return Outcome::unsupported("Section code", "a TCS statement has no TDS rows");
        }
    };
    Outcome::Value(code)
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
        StatementForm::Form26Q | StatementForm::Form140 => {
            return Outcome::unsupported("Collection code", "a TDS statement has no TCS rows");
        }
    };
    Outcome::Value(code)
}

/// The deductee code (F26Q field 8) or collectee code (F27EQ field 8, F143 field 12) of a
/// party; empty for F140, which has no such field.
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
    let tcs = |company, individual, huf, firm| -> Outcome<&'static str> {
        match (kind, fourth) {
            (DeducteeType::Company, _) => Outcome::Value(company),
            (DeducteeType::Firm, _) => Outcome::Value(firm),
            (DeducteeType::IndividualHuf, Some('P')) => Outcome::Value(individual),
            (DeducteeType::IndividualHuf, Some('H')) => Outcome::Value(huf),
            (DeducteeType::IndividualHuf, _) => Outcome::unsupported(
                "Collectee code",
                "the collectee is an individual or HUF without a PAN that says which; enter \
                 the PAN",
            ),
            (DeducteeType::Other, _) => Outcome::unsupported(
                "Collectee code",
                "the collectee's kind is Other, which could be any of six collectee codes; the \
                 books do not record which",
            ),
        }
    };
    match form {
        StatementForm::Form26Q => Outcome::Value(match kind {
            DeducteeType::Company => "01",
            DeducteeType::IndividualHuf | DeducteeType::Firm | DeducteeType::Other => "02",
        }),
        StatementForm::Form140 => Outcome::Value(""),
        // F27EQ Annexure 8 labels 01 "Company, other than domestic company" but its validation
        // column ties 01 to the PAN's fourth character C, the character of every company's PAN,
        // and lists no other company code.
        StatementForm::Form27EQ => tcs("01", "02", "03", "07"),
        StatementForm::Form143 => tcs("1", "2", "3", "7"),
    }
}
