//! The quarterly statement file.
//!
//! Provenance: every expected line is derived by hand from Protean's published file formats,
//! downloaded from <https://tinpan.proteantech.in/downloads/e-tds/> and read 2026-11-30:
//!
//! * F140: `Form Number 140 - 26Q - Q1 to Q4_22072026.xlsx`, "Version 1.1 for Tax Year 2026-27
//!   and onwards", sheet `File Format_R`.
//! * F143: `Form Number 143-27EQ - Q1 to Q4_22072026.xlsx`.
//! * F26Q: `File_Format_26Q_Regular_Q1_to_Q4_Version_7.8_27052025_201011.xls` (version 7.8).
//! * F27EQ: `File_Format_27EQ_Regular_Q1_to_Q4_Version_6.9_ 27052025_201011.xls` (version 6.9).
//! * F27Q: `File_Format_27Q_Regular_Q1_to_Q4_Version_7.5_27052025_201011.xls` (version 7.5),
//!   downloaded from the same page and read 2026-12-01.
//! * F144: `Form Number 144-27Q - Q1 to Q4_22072026.xlsx`, "Version 1.1 for Tax Year 2026-27
//!   and onwards", read 2026-12-01.
//!
//! Each expected record lists its fields by the format's "Sr. No."; the general notes say the
//! file is `^`-delimited with one delimiter fewer than the fields (note 10), each record ends CR
//! LF (note 2), amounts have two decimals and integer amounts end ".00" (note 4), the rate has
//! four decimals (note 5) and dates are ddmmyyyy (note 8). Our engine's output is never copied.
//!
//! The F27Q and F144 tests were written after the writer, so they were break-checked instead of
//! seen failing: with the challan's split ignored, and with DD field 38 left empty, the F27Q
//! layout failed; with the F27Q split check off, the split test failed; with remark J written as
//! I, the remarks test failed.
//!
//! The rate of a row to a non-resident (F27Q DD field 26, F144 DD field 28) is laid out as the
//! test gives it in `AbroadRow::file_rate`; these tests check the layout, not which rate the form
//! means. With no rate given the file is refused: that test was written first and seen failing
//! (the file was written with the income-tax rate) before the refusal was added.
//!
//! Corrected in round s111, after the official validation utility (FVU 9.5 and 1.2, run
//! 2026-12-25) refused what these tests expected: the Form 26Q deductee code is one character
//! ("1" or "2", T-FV-4056), and a party reference number has ten (`T_FV_4325`), so "L17" is
//! written "0000000L17".

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::{Decimal, Outcome, Paise, Rate};
use ledgerly_tds::statement::{
    AbroadRow, ChallanSplit, DeductorKind, ResponsiblePerson, RowReason, StatementChallan,
    StatementForm, StatementHeader, StatementRow, deductor_category, non_resident_section_code,
    party_code, remittance_code, statement_country_code, statement_state_code, tcs_collection_code,
    tds_section_code, write_statement,
};
use ledgerly_tds::{DeducteeType, DeductorStatus, NonResidentIncome, TcsNature, TdsNature};
use time::macros::date;

/// A record of `count` fields with the given (Sr. No., value) pairs and the rest empty.
fn record(count: usize, set: &[(usize, &str)]) -> String {
    let mut f = vec![String::new(); count];
    for (n, v) in set {
        match n.checked_sub(1).and_then(|i| f.get_mut(i)) {
            Some(slot) => *slot = (*v).to_string(),
            None => panic!("field {n} is outside a record of {count}"),
        }
    }
    f.join("^")
}

fn responsible() -> ResponsiblePerson {
    ResponsiblePerson {
        name: "Ravi Kumar".into(),
        designation: "Director".into(),
        pan: "ABCPK1234D".into(),
        address: vec!["4 Hill Lane".into()],
        state: 19,
        pin: "400002".into(),
        email: "ravi@example.com".into(),
        country: "India".into(),
        phone_country: "91".into(),
        mobile: "9876543210".into(),
    }
}

fn header(form: StatementForm, year: i32) -> StatementHeader {
    StatementHeader {
        form,
        created: date!(2026 - 07 - 20),
        sequence: 1,
        utility: "Ledgerly".into(),
        tan: "MUMA12345B".into(),
        pan: "AAACA1234F".into(),
        year,
        quarter: 1,
        name: "Asha Traders Pvt Ltd".into(),
        branch: "Head office".into(),
        address: vec!["12 Market Road".into()],
        country: "India".into(),
        state: 19,
        pin: "400001".into(),
        email: "accounts@example.com".into(),
        phone_country: "91".into(),
        phone: "2222222222".into(),
        category: 'K',
        responsible: responsible(),
        gstin: None,
        earlier_regular: false,
        previous_token: None,
        address_changed: false,
        responsible_address_changed: false,
        government: None,
    }
}

fn row(section: &str, code: &str, d: time::Date) -> StatementRow {
    StatementRow {
        pan: "AAACB5678K".into(),
        reference: "L17".into(),
        name: "Build Co".into(),
        party_code: code.into(),
        section_code: section.into(),
        date: d,
        amount: Paise::new(10_000_000),
        tax: Paise::new(200_000),
        tax_date: d,
        rate: Rate(Decimal::from(2)),
        reason: RowReason::None,
        certificate: None,
        non_resident: false,
        permanent_establishment: None,
        collected_split: None,
        opted_out: false,
        abroad: None,
    }
}

fn challan(rows: Vec<StatementRow>, d: time::Date) -> StatementChallan {
    StatementChallan {
        amount: Paise::new(200_000),
        interest: Paise::ZERO,
        fee: Paise::ZERO,
        bsr_code: "0510308".into(),
        challan_number: "12345".into(),
        date: d,
        rows,
        split: None,
    }
}

fn lines(form: StatementForm, h: &StatementHeader, c: &[StatementChallan]) -> Vec<String> {
    match write_statement(h, c) {
        Ok(Outcome::Value(text)) => {
            assert!(
                text.ends_with("\r\n"),
                "{form:?}: every record ends CR LF (note 2)"
            );
            text.split("\r\n")
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect()
        }
        other => panic!("{form:?}: expected a file, got {other:?}"),
    }
}

/// F140, one contractor payment to a company in Q1 of tax year 2026-27.
///
/// Section code 1024 is Annexure 2's "393(1) [Sl. No. 6(i)] Contractor - Others"; deductor
/// category K is Annexure 4's "Company"; state 19 is Annexure 1's Maharashtra; minor head 200 is
/// Annexure 7's "TDS/TCS payable by taxpayer".
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one record per field list, as the format lists them"
)]
fn form_140_lays_out_one_challan_and_one_deductee() {
    let d = date!(2026 - 05 - 10);
    let h = header(StatementForm::Form140, 2026);
    let c = [challan(vec![row("1024", "", d)], date!(2026 - 06 - 05))];
    let got = lines(StatementForm::Form140, &h, &c);
    let fh = record(
        18,
        &[
            (1, "1"),
            (2, "FH"),
            (3, "NS1"), // File Type: NS1 for non-salary TDS
            (4, "R"),   // Upload Type: R regular
            (5, "20072026"),
            (6, "1"),
            (7, "D"), // Uploader Type: D deductor
            (8, "MUMA12345B"),
            (9, "1"), // one batch
            (10, "Ledgerly"),
        ],
    );
    let bh = record(
        72,
        &[
            (1, "2"),
            (2, "BH"),
            (3, "1"),
            (4, "1"),
            (5, "140"),
            (13, "MUMA12345B"),
            (15, "AAACA1234F"),
            (16, "202728"), // Assessment Yr
            (17, "202627"), // Tax Year
            (18, "Q1"),
            (19, "Asha Traders Pvt Ltd"),
            (20, "India"), // Deductor Address 6 (Country/Region)
            (21, "12 Market Road"),
            (26, "19"),
            (27, "400001"),
            (28, "accounts@example.com"),
            (29, "91"),
            (30, "2222222222"),
            (32, "K"),
            (33, "Ravi Kumar"),
            (34, "Director"),
            (35, "4 Hill Lane"),
            (40, "19"),
            (41, "400002"),
            (42, "ravi@example.com"),
            (43, "India"),
            (44, "91"),
            (45, "9876543210"),
            (47, "2000.00"), // batch total of deposits, paise 00
            (52, "N"),       // no regular Form 140 filed for an earlier period
            (59, "ABCPK1234D"),
        ],
    );
    let cd = record(
        30,
        &[
            (1, "3"),
            (2, "CD"),
            (3, "1"),
            (4, "1"),
            (5, "1"),
            (6, "N"),        // NIL Challan Indicator
            (8, "2000.00"),  // Total tax Deducted (B)
            (9, "0.00"),     // Interest (C)
            (10, "0.00"),    // Fee (D)
            (11, "0.00"),    // Penalty/Others (E)
            (12, "2000.00"), // F = B+C+D+E
            (13, "C"),       // by challan
            (15, "0510308"),
            (17, "12345"),
            (19, "05062026"),
            (21, "2000.00"), // sum of DD field 25
            (22, "2000.00"), // sum of DD field 24
            (23, "200"),
            (24, "0.00"), // Interest Allocation = field 9
            (25, "0.00"), // Other Allocation = field 11
        ],
    );
    let dd = record(
        45,
        &[
            (1, "4"),
            (2, "DD"),
            (3, "1"),
            (4, "1"), // Deductee / Party Detail Record No
            (5, "1"), // Challan reference Number
            (6, "O"),
            (8, "AAACB5678K"),
            (9, "Build Co"),
            (15, "1024"),
            (18, "Y"), // deducted tax has been deposited
            (19, "10052026"),
            (20, "100000.00"),
            (24, "2000.00"),
            (25, "2000.00"),
            (27, "10052026"),
            (28, "2.0000"),
        ],
    );
    assert_eq!(got, vec![fh, bh, cd, dd]);
}

/// F26Q, the same payment in Q1 of FY 2025-26 under section 194C (code 94C) to a company
/// (deductee code 01, "01 for Companies / 02 for other than companies").
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one record per field list, as the format lists them"
)]
fn form_26q_lays_out_one_challan_and_one_deductee() {
    let d = date!(2025 - 05 - 10);
    let h = header(StatementForm::Form26Q, 2025);
    let c = [challan(vec![row("94C", "1", d)], date!(2025 - 06 - 05))];
    let got = lines(StatementForm::Form26Q, &h, &c);
    let fh = record(
        18,
        &[
            (1, "1"),
            (2, "FH"),
            (3, "NS1"),
            (4, "R"),
            (5, "20072026"),
            (6, "1"),
            (7, "D"),
            (8, "MUMA12345B"),
            (9, "1"),
            (10, "Ledgerly"),
        ],
    );
    let bh = record(
        72,
        &[
            (1, "2"),
            (2, "BH"),
            (3, "1"),
            (4, "1"),
            (5, "26Q"),
            (13, "MUMA12345B"),
            (15, "AAACA1234F"),
            (16, "202627"), // Assessment Yr
            (17, "202526"), // Financial Yr
            (18, "Q1"),
            (19, "Asha Traders Pvt Ltd"),
            (20, "Head office"), // Branch/ Division
            (21, "12 Market Road"),
            (26, "19"),
            (27, "400001"),
            (28, "accounts@example.com"),
            (31, "N"), // address unchanged since the last return
            (32, "K"),
            (33, "Ravi Kumar"),
            (34, "Director"),
            (35, "4 Hill Lane"),
            (40, "19"),
            (41, "400002"),
            (42, "ravi@example.com"),
            (43, "9876543210"), // Mobile number
            (46, "N"),
            (47, "2000.00"),
            (51, "N"), // AO Approval
            (52, "N"),
            (59, "ABCPK1234D"),
        ],
    );
    let cd = record(
        41,
        &[
            (1, "3"),
            (2, "CD"),
            (3, "1"),
            (4, "1"),
            (5, "1"),
            (6, "N"),
            (12, "12345"), // Bank Challan No
            (16, "0510308"),
            (18, "05062025"),
            (22, "2000.00"), // Oltas income tax
            (23, "0.00"),
            (24, "0.00"),
            (25, "0.00"),
            (26, "0.00"),
            (27, "2000.00"),
            (29, "2000.00"), // sum of DD field 19
            (30, "2000.00"), // sum of DD field 14
            (31, "0.00"),
            (32, "0.00"),
            (33, "2000.00"), // sum of DD field 17
            (34, "0.00"),
            (35, "0.00"),
            (37, "N"),    // bank challan, not book entry
            (39, "0.00"), // Fee: "If not applicable mention 0.00"
            (40, "200"),
        ],
    );
    let dd = record(
        54,
        &[
            (1, "4"),
            (2, "DD"),
            (3, "1"),
            (4, "1"), // Challan-Detail Record Number
            (5, "1"), // Deductee / Party Detail Record No
            (6, "O"),
            (8, "1"),
            (10, "AAACB5678K"),
            (12, "0000000L17"),
            (13, "Build Co"),
            (14, "2000.00"),
            (15, "0.00"),
            (16, "0.00"),
            (17, "2000.00"),
            (19, "2000.00"),
            (22, "100000.00"),
            (23, "10052025"),
            (24, "10052025"),
            (26, "2.0000"),
            (33, "94C"),
        ],
    );
    assert_eq!(got, vec![fh, bh, cd, dd]);
}

/// F143 and F27EQ: TCS on scrap (collection code 1073 in F143, E in F27EQ). File Type TC1;
/// the collectee code (F143 field 12, F27EQ field 8), non-resident (F143 11) and
/// opting out (F143 14, F27EQ 49) are written; F27EQ field 21 carries the value of purchase.
/// F27EQ field 31 is empty beside a PAN: `observed`, File Validation Utility 9.5, 2026-12-25,
/// T-FV-4339 "No value to be provided under this field" (round s111; this test expected N, which
/// the utility rejects).
#[test]
fn tcs_statements_write_the_collectee_fields() {
    let d = date!(2026 - 05 - 10);
    let h = header(StatementForm::Form143, 2026);
    let c = [challan(vec![row("1073", "1", d)], date!(2026 - 06 - 05))];
    let got = lines(StatementForm::Form143, &h, &c);
    assert!(got[0].starts_with("1^FH^TC1^R^"), "{}", got[0]);
    let f: Vec<&str> = got[3].split('^').collect();
    assert_eq!(f.len(), 45);
    assert_eq!(
        (f[10], f[11], f[13], f[14]),
        ("N", "1", "N", "1073"),
        "F143 DD fields 11, 12, 14, 15"
    );

    let d = date!(2025 - 05 - 10);
    let h = header(StatementForm::Form27EQ, 2025);
    let c = [challan(vec![row("E", "01", d)], date!(2025 - 06 - 05))];
    let got = lines(StatementForm::Form27EQ, &h, &c);
    assert!(got[0].starts_with("1^FH^TC1^R^"), "{}", got[0]);
    let f: Vec<&str> = got[3].split('^').collect();
    assert_eq!(f.len(), 54);
    // Field 31 was "N" here until round s111: the utility takes no value in it for a row with a
    // PAN (FVU 9.5, T-FV-4339).
    assert_eq!(
        (f[7], f[20], f[21], f[30], f[32], f[48]),
        ("01", "100000.00", "100000.00", "", "E", "N"),
        "F27EQ DD fields 8, 21, 22, 31, 33, 49"
    );
}

/// F140 note 4 and CD field 8: "No fractional portion is allowed"; BH field 47: "Paisa Field
/// ... must be 00". CD field 12 "should be greater than or equal to" the deductees' deposits.
/// Field sizes: TAN CHAR 10, BSR INTEGER 7, challan number INTEGER 5, e-mail mandatory.
#[test]
fn what_a_field_cannot_hold_is_refused() {
    let d = date!(2026 - 05 - 10);
    let ok = || {
        (
            header(StatementForm::Form140, 2026),
            vec![challan(vec![row("1024", "", d)], date!(2026 - 06 - 05))],
        )
    };
    let refused =
        |h: &StatementHeader, c: &[StatementChallan], why: &str| match write_statement(h, c) {
            Ok(Outcome::Unsupported(u)) => {
                assert!(u.reason.contains(why), "expected {why:?} in {:?}", u.reason);
            }
            other => panic!("expected refusal ({why}), got {other:?}"),
        };

    let (h, mut c) = ok();
    c[0].amount = Paise::new(200_050);
    refused(&h, &c, "paise");

    let (h, mut c) = ok();
    c[0].amount = Paise::new(100_000);
    refused(&h, &c, "must cover the rows");

    let (h, mut c) = ok();
    c[0].bsr_code = "05103081".into();
    refused(&h, &c, "longer than the 7 characters");

    let (h, mut c) = ok();
    c[0].challan_number = String::new();
    refused(&h, &c, "Challan number is needed");

    let (mut h, c) = ok();
    h.email = String::new();
    refused(&h, &c, "E-mail of the deductor is needed");

    let (mut h, c) = ok();
    h.tan = "MUMA12345BX".into();
    refused(&h, &c, "longer than the 10 characters");

    let (h, mut c) = ok();
    c[0].rows[0].reason = RowReason::Certificate;
    refused(&h, &c, "certificate with no number");

    let (mut h, c) = ok();
    h.earlier_regular = true;
    refused(&h, &c, "token number");

    let (h, _) = ok();
    refused(&h, &[], "at least one");
}

/// Annexure 1 lists states by name; GST codes map by the same name. Annexure 4: K company,
/// F firm, Q individual or HUF.
#[test]
fn state_and_category_codes_follow_the_annexures() {
    assert_eq!(statement_state_code(27), Some(19), "Maharashtra");
    assert_eq!(statement_state_code(7), Some(9), "Delhi");
    assert_eq!(statement_state_code(36), Some(36), "Telangana");
    assert_eq!(statement_state_code(37), Some(2), "Andhra Pradesh");
    assert_eq!(statement_state_code(38), Some(37), "Ladakh");
    assert_eq!(statement_state_code(26), Some(7), "DNH and DD");
    assert_eq!(
        statement_state_code(97),
        None,
        "Other Territory has no Annexure 1 row"
    );
    assert_eq!(deductor_category(DeductorKind::Company), 'K');
    assert_eq!(deductor_category(DeductorKind::Firm), 'F');
    assert_eq!(deductor_category(DeductorKind::IndividualHuf), 'Q');
}

/// F27EQ Annexure 6: A "In case of lower collection as per section 206C (9)", C "If
/// collection is at higher rate under section 206CC on account of non-furnishing of PAN". Both
/// stand without a restriction in version 6.7; version 6.9 adds that A also applies to code R and
/// C to codes MA to MJ (where it withdraws a remark it says "will not be applicable"), and DD
/// field 30 states no per-code rule. Field 34: "Mandatory to mention 10 digit alphanumeric value
/// if, "A" is mentioned in field no. 30". Field 12, the collectee reference, is mandatory with
/// `PANNOTAVBL` (as F26Q field 12).
#[test]
fn form_27eq_writes_the_certificate_and_no_pan_remarks() {
    let d = date!(2025 - 05 - 10);
    let h = header(StatementForm::Form27EQ, 2025);
    let mut cert = row("E", "01", d);
    cert.reason = RowReason::Certificate;
    cert.certificate = Some("ABCDE12345".into());
    let mut no_pan = row("E", "01", d);
    no_pan.pan = "PANNOTAVBL".into();
    no_pan.reason = RowReason::NoPan;
    no_pan.tax = Paise::new(500_000);
    let mut c = challan(vec![cert, no_pan], date!(2025 - 06 - 05));
    c.amount = Paise::new(700_000);
    let got = lines(StatementForm::Form27EQ, &h, &[c]);
    let first: Vec<&str> = got[3].split('^').collect();
    let second: Vec<&str> = got[4].split('^').collect();
    assert_eq!(
        (first[29], first[33]),
        ("A", "ABCDE12345"),
        "fields 30 and 34"
    );
    assert_eq!(
        (second[9], second[11], second[29], second[33]),
        ("PANNOTAVBL", "0000000L17", "C", "")
    );
}

/// F26Q field 12: "Mandatory to mention deductee reference number, in case of invalid PAN ...
/// "PANAPPLIED", "PANINVALID" and "PANNOTAVBL"".
#[test]
fn a_row_without_a_pan_needs_its_reference() {
    let d = date!(2025 - 05 - 10);
    let h = header(StatementForm::Form26Q, 2025);
    let mut r = row("94C", "1", d);
    r.pan = "PANNOTAVBL".into();
    r.reason = RowReason::NoPan;
    r.reference = String::new();
    match write_statement(&h, &[challan(vec![r], date!(2025 - 06 - 05))]) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("reference"), "{u:?}"),
        other => panic!("expected refusal, got {other:?}"),
    }
}

/// Section codes. F26Q Annexure 2: "194C" 94C, "194H" 94H, "194J(a) - Fees for Technical
/// Services" 4JA, "194J(b) - Fee for professional service" 4JB. F140 Annexure 2: contractor "if
/// contractor is individual or Hindu undivided family" 393(1) Sl. 6(i).D(a) 1023, "a person other
/// than individual or Hindu undivided family" 6(i).D(b) 1024; "Commission or Brokerage - others"
/// 1(ii) 1006; fees for technical services 6(iii).D(a) 1026; fees for professional services
/// 6(iii).D(b) 1027; "remuneration or fees or commission ... to a director of a company" 1028.
/// F26Q's Annexure 2 names no code for 194J(1)(ba), the director's fees, so it is refused.
#[test]
fn tds_section_codes_follow_annexure_2() {
    use DeducteeType::{Company, Firm, IndividualHuf, Other};
    use StatementForm::{Form26Q, Form140};
    use TdsNature::{
        Commission, Contractor, DirectorRemuneration, ProfessionalFees, TechnicalFees,
    };
    let by = DeductorStatus::NotIndividualHuf;
    let v = |f, n, d| match tds_section_code(f, n, d, by, "") {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => panic!("{f:?} {n:?} {d:?}: {u:?}"),
    };
    assert_eq!(v(Form26Q, Contractor, Company), "94C");
    assert_eq!(v(Form26Q, Contractor, IndividualHuf), "94C");
    assert_eq!(v(Form26Q, Commission, Firm), "94H");
    assert_eq!(v(Form26Q, TechnicalFees, Other), "4JA");
    assert_eq!(v(Form26Q, ProfessionalFees, IndividualHuf), "4JB");
    assert!(matches!(
        tds_section_code(Form26Q, DirectorRemuneration, IndividualHuf, by, ""),
        Outcome::Unsupported(_)
    ));
    assert_eq!(v(Form140, Contractor, IndividualHuf), "1023");
    assert_eq!(v(Form140, Contractor, Company), "1024");
    assert_eq!(v(Form140, Contractor, Firm), "1024");
    assert_eq!(v(Form140, Contractor, Other), "1024");
    assert_eq!(v(Form140, Commission, Company), "1006");
    assert_eq!(v(Form140, TechnicalFees, Company), "1026");
    assert_eq!(v(Form140, ProfessionalFees, Company), "1027");
    assert_eq!(v(Form140, DirectorRemuneration, IndividualHuf), "1028");
    assert!(matches!(
        tds_section_code(StatementForm::Form143, Contractor, Company, by, ""),
        Outcome::Unsupported(_)
    ));
}

/// Collection codes. F27EQ v6.9 Annexure 2: liquor A, "timber or any other forest produce" B,
/// "Timber obtained under any mode other than forest lease" C, "Any other forest product not
/// being timber or tendu leave" D ("not ... applicable for statements pertaining to FY 2025-26
/// Q1 onwards"), Scrap E, Parking Lot F, Toll Plaza G, Mining and Quarrying H, Tendu leaves I,
/// Minerals J. F143 Annexure 2: 1068 liquor, 1069 tendu, 1070 timber under a forest lease, 1071
/// timber otherwise, 1072 other forest produce, 1073 scrap, 1074 minerals, 1090 parking lot,
/// 1091 toll plaza, 1092 mine or quarry.
#[test]
fn tcs_collection_codes_follow_annexure_2() {
    use StatementForm::{Form27EQ, Form143};
    use TcsNature::{
        Liquor, Minerals, MiningQuarrying, OtherForestProduceLease, ParkingLot, Scrap, TenduLeaves,
        TimberForestLease, TimberOther, TollPlaza,
    };
    let early = date!(2024 - 05 - 10);
    let late = date!(2025 - 05 - 10);
    let tax_year = date!(2026 - 05 - 10);
    let v = |f, n, d| match tcs_collection_code(f, n, d) {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => panic!("{f:?} {n:?} {d:?}: {u:?}"),
    };
    let f27 = [
        (Liquor, "A"),
        (TimberForestLease, "B"),
        (TimberOther, "C"),
        (Scrap, "E"),
        (ParkingLot, "F"),
        (TollPlaza, "G"),
        (MiningQuarrying, "H"),
        (TenduLeaves, "I"),
        (Minerals, "J"),
    ];
    for (n, c) in f27 {
        assert_eq!(v(Form27EQ, n, early), c, "{n:?}");
        assert_eq!(v(Form27EQ, n, late), c, "{n:?}");
    }
    assert_eq!(v(Form27EQ, OtherForestProduceLease, early), "D");
    assert_eq!(v(Form27EQ, OtherForestProduceLease, late), "B");
    let f143 = [
        (Liquor, "1068"),
        (TenduLeaves, "1069"),
        (TimberForestLease, "1070"),
        (TimberOther, "1071"),
        (OtherForestProduceLease, "1072"),
        (Scrap, "1073"),
        (Minerals, "1074"),
        (ParkingLot, "1090"),
        (TollPlaza, "1091"),
        (MiningQuarrying, "1092"),
    ];
    for (n, c) in f143 {
        assert_eq!(v(Form143, n, tax_year), c, "{n:?}");
    }
}

/// Party codes. F26Q field 8, one character: 1 for a company, 2 for any other (`observed`, File
/// Validation Utility 9.5, 2026-12-25: it takes 1 and answers the sheet's 01 with T-FV-4056; this
/// test expected 01 and 02 before round s111). F27EQ Annexure
/// 8 (code by the PAN's fourth character): C company 01, P individual 02, H HUF 03, F firm 07.
/// F143 Annexure 8: company 1, individual 2, HUF 3, firm 7. Without a PAN an individual and a
/// HUF cannot be told apart, and "Other" could be any of codes 4, 5, 6, 8, 9 and 10: refused.
#[test]
fn party_codes_follow_the_formats() {
    use DeducteeType::{Company, Firm, IndividualHuf, Other};
    use StatementForm::{Form26Q, Form27EQ, Form140, Form143};
    let v = |f, k, p| match party_code(f, k, p) {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => panic!("{f:?} {k:?} {p:?}: {u:?}"),
    };
    let refused = |f, k, p| matches!(party_code(f, k, p), Outcome::Unsupported(_));
    assert_eq!(v(Form26Q, Company, None), "1");
    assert_eq!(v(Form26Q, Firm, None), "2");
    assert_eq!(v(Form26Q, IndividualHuf, Some("ABCPK1234D")), "2");
    assert_eq!(v(Form26Q, Other, None), "2");
    assert_eq!(v(Form140, Company, None), "");
    assert_eq!(v(Form27EQ, Company, Some("AAACB5678K")), "01");
    assert_eq!(v(Form27EQ, IndividualHuf, Some("ABCPK1234D")), "02");
    assert_eq!(v(Form27EQ, IndividualHuf, Some("ABCHK1234D")), "03");
    assert_eq!(v(Form27EQ, Firm, Some("ABCFK1234D")), "07");
    assert_eq!(v(Form143, Company, None), "1");
    assert_eq!(v(Form143, IndividualHuf, Some("ABCPK1234D")), "2");
    assert_eq!(v(Form143, IndividualHuf, Some("ABCHK1234D")), "3");
    assert_eq!(v(Form143, Firm, None), "7");
    assert!(refused(Form27EQ, IndividualHuf, None));
    assert!(refused(Form143, IndividualHuf, None));
    assert!(refused(Form143, IndividualHuf, Some("AAACB5678K")));
    assert!(refused(Form27EQ, Other, Some("AAAAB5678K")));
    assert!(refused(Form143, Other, None));
}

/// A sum of 1,00,000.00 to a firm in the United Arab Emirates (PAN fourth character F) at the
/// Part II rate for "the whole of the other income", 30%: income-tax 30,000.00, surcharge nil
/// within the first threshold, cess 4% of 30,000.00 = 1,200.00, tax 31,200.00 (derived in
/// `s27_non_resident.rs`). The writer lays out the rate it is given.
fn abroad_row(form: StatementForm, d: time::Date) -> StatementRow {
    // Form 27Q: section 195, deductee code 07; Form 144: section 1057, status 7.
    let (section, code) = if form == StatementForm::Form27Q {
        ("195", "07")
    } else {
        ("1057", "7")
    };
    StatementRow {
        pan: "AAAFB5678K".into(),
        party_code: code.into(),
        tax: Paise::new(3_120_000),
        rate: Rate(Decimal::from(30)),
        abroad: Some(AbroadRow {
            income_tax: Paise::new(3_000_000),
            surcharge: Paise::ZERO,
            cess: Paise::new(120_000),
            country: "264".into(),
            remittance: "99".into(),
            grossed_up: false,
            // The writer lays out the rate it is given; which rate the form means is the
            // caller's (see `a_row_to_a_non_resident_needs_the_rate_as_the_form_means_it`).
            file_rate: Some(Rate(Decimal::from(30))),
        }),
        ..row(section, "", d)
    }
}

fn abroad_challan(
    rows: Vec<StatementRow>,
    d: time::Date,
    split: Option<ChallanSplit>,
) -> StatementChallan {
    StatementChallan {
        amount: Paise::new(3_120_000),
        split,
        ..challan(rows, d)
    }
}

const SPLIT: ChallanSplit = ChallanSplit {
    income_tax: Paise::new(3_000_000),
    surcharge: Paise::ZERO,
    cess: Paise::new(120_000),
};

/// F27Q: the batch header as F26Q's but form "27Q" (BH 5 "Value should be 27Q"); the challan's
/// own split in CD 22 to 24 and the rows' in 30 to 32; DD 14 to 16 the row's split, 27 grossing
/// up "N", 33 section code "195" (Annexure 2), 35 "A" rate as per the Act (Annexure 10), 36 "99"
/// other income (Annexure 8), 38 "264" UNITED ARAB EMIRATES (Annexure 9), 49 opting out "N", 8
/// "07" firm (Annexure 11).
#[test]
#[allow(clippy::too_many_lines, reason = "one record per field list")]
fn form_27q_lays_out_the_split_country_and_nature_of_remittance() {
    let d = date!(2025 - 05 - 10);
    let h = header(StatementForm::Form27Q, 2025);
    let c = [abroad_challan(
        vec![abroad_row(StatementForm::Form27Q, d)],
        date!(2025 - 06 - 05),
        Some(SPLIT),
    )];
    let got = lines(StatementForm::Form27Q, &h, &c);
    let fh = record(
        18,
        &[
            (1, "1"),
            (2, "FH"),
            (3, "NS1"),
            (4, "R"),
            (5, "20072026"),
            (6, "1"),
            (7, "D"),
            (8, "MUMA12345B"),
            (9, "1"),
            (10, "Ledgerly"),
        ],
    );
    let bh = record(
        72,
        &[
            (1, "2"),
            (2, "BH"),
            (3, "1"),
            (4, "1"),
            (5, "27Q"),
            (13, "MUMA12345B"),
            (15, "AAACA1234F"),
            (16, "202627"),
            (17, "202526"),
            (18, "Q1"),
            (19, "Asha Traders Pvt Ltd"),
            (20, "Head office"),
            (21, "12 Market Road"),
            (26, "19"),
            (27, "400001"),
            (28, "accounts@example.com"),
            (31, "N"),
            (32, "K"),
            (33, "Ravi Kumar"),
            (34, "Director"),
            (35, "4 Hill Lane"),
            (40, "19"),
            (41, "400002"),
            (42, "ravi@example.com"),
            (43, "9876543210"),
            (46, "N"),
            (47, "31200.00"),
            (51, "N"),
            (52, "N"),
            (59, "ABCPK1234D"),
        ],
    );
    let cd = record(
        41,
        &[
            (1, "3"),
            (2, "CD"),
            (3, "1"),
            (4, "1"),
            (5, "1"),
            (6, "N"),
            (12, "12345"),
            (16, "0510308"),
            (18, "05062025"),
            (22, "30000.00"), // Oltas income tax, as the challan shows
            (23, "0.00"),     // Oltas surcharge
            (24, "1200.00"),  // Oltas cess
            (25, "0.00"),
            (26, "0.00"),
            (27, "31200.00"), // 22 + 23 + 24 + 25 + 39 + 26
            (29, "31200.00"), // sum of DD field 19
            (30, "30000.00"), // sum of DD field 14
            (31, "0.00"),     // sum of DD field 15
            (32, "1200.00"),  // sum of DD field 16
            (33, "31200.00"), // sum of DD field 17
            (34, "0.00"),
            (35, "0.00"),
            (37, "N"),
            (39, "0.00"),
            (40, "200"),
        ],
    );
    let dd = record(
        54,
        &[
            (1, "4"),
            (2, "DD"),
            (3, "1"),
            (4, "1"),
            (5, "1"),
            (6, "O"),
            (8, "07"),
            (10, "AAAFB5678K"),
            (12, "0000000L17"),
            (13, "Build Co"),
            (14, "30000.00"),
            (15, "0.00"),
            (16, "1200.00"),
            (17, "31200.00"),
            (19, "31200.00"),
            (22, "100000.00"),
            (23, "10052025"),
            (24, "10052025"),
            (26, "30.0000"),
            (27, "N"),
            (33, "195"),
            (35, "A"),
            (36, "99"),
            (38, "264"),
            (49, "N"),
        ],
    );
    assert_eq!(got, vec![fh, bh, cd, dd]);
}

/// F144: laid out as F140 with form "144" (BH 5 "Value must be 144"); DD 12 status "7" firm
/// (Annexure 8), 14 opting out "N", 15 section code "1057" (Annexure 2, s.393(2) Sl. No. 17),
/// 16 "99" other income (Annexure 9 under 1057), 17 "264" (Annexure 10), 21 grossed up "N", 30
/// "A" (rate as per the Act). The challan carries no split (CD 8 is the total tax deducted).
#[test]
#[allow(clippy::too_many_lines, reason = "one record per field list")]
fn form_144_lays_out_status_country_and_nature_of_remittance() {
    let d = date!(2026 - 05 - 10);
    let h = header(StatementForm::Form144, 2026);
    let c = [abroad_challan(
        vec![abroad_row(StatementForm::Form144, d)],
        date!(2026 - 06 - 05),
        None,
    )];
    let got = lines(StatementForm::Form144, &h, &c);
    let bh = record(
        72,
        &[
            (1, "2"),
            (2, "BH"),
            (3, "1"),
            (4, "1"),
            (5, "144"),
            (13, "MUMA12345B"),
            (15, "AAACA1234F"),
            (16, "202728"),
            (17, "202627"),
            (18, "Q1"),
            (19, "Asha Traders Pvt Ltd"),
            (20, "India"),
            (21, "12 Market Road"),
            (26, "19"),
            (27, "400001"),
            (28, "accounts@example.com"),
            (29, "91"),
            (30, "2222222222"),
            (32, "K"),
            (33, "Ravi Kumar"),
            (34, "Director"),
            (35, "4 Hill Lane"),
            (40, "19"),
            (41, "400002"),
            (42, "ravi@example.com"),
            (43, "India"),
            (44, "91"),
            (45, "9876543210"),
            (47, "31200.00"),
            (52, "N"),
            (59, "ABCPK1234D"),
        ],
    );
    let cd = record(
        30,
        &[
            (1, "3"),
            (2, "CD"),
            (3, "1"),
            (4, "1"),
            (5, "1"),
            (6, "N"),
            (8, "31200.00"),
            (9, "0.00"),
            (10, "0.00"),
            (11, "0.00"),
            (12, "31200.00"),
            (13, "C"),
            (15, "0510308"),
            (17, "12345"),
            (19, "05062026"),
            (21, "31200.00"),
            (22, "31200.00"),
            (23, "200"),
            (24, "0.00"),
            (25, "0.00"),
        ],
    );
    let dd = record(
        45,
        &[
            (1, "4"),
            (2, "DD"),
            (3, "1"),
            (4, "1"),
            (5, "1"),
            (6, "O"),
            (8, "AAAFB5678K"),
            (9, "Build Co"),
            (12, "7"),
            (14, "N"),
            (15, "1057"),
            (16, "99"),
            (17, "264"),
            (18, "Y"),
            (19, "10052026"),
            (20, "100000.00"),
            (21, "N"),
            (24, "31200.00"),
            (25, "31200.00"),
            (27, "10052026"),
            (28, "30.0000"),
            (30, "A"),
        ],
    );
    assert_eq!(got.get(1..), Some(&[bh, cd, dd][..]));
}

fn refusal(h: &StatementHeader, c: &[StatementChallan]) -> String {
    match write_statement(h, c) {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// Form 27Q DD field 26 and Form 144 DD field 28, "Rate at which Tax Deducted": the format's
/// rule text gives only the precision, not whether surcharge and cess are in the rate. With no
/// rate given for the form, the file is refused rather than written with a guess.
#[test]
fn a_row_to_a_non_resident_needs_the_rate_as_the_form_means_it() {
    for (form, fy, ch, split) in [
        (
            StatementForm::Form27Q,
            2025,
            date!(2025 - 06 - 05),
            Some(SPLIT),
        ),
        (StatementForm::Form144, 2026, date!(2026 - 06 - 05), None),
    ] {
        let d = ch
            .replace_day(10)
            .unwrap()
            .replace_month(time::Month::May)
            .unwrap();
        let mut r = abroad_row(form, d);
        if let Some(a) = r.abroad.as_mut() {
            a.file_rate = None;
        }
        let got = refusal(&header(form, fy), &[abroad_challan(vec![r], ch, split)]);
        assert!(
            got.contains("Rate at which Tax Deducted"),
            "{form:?}: {got}"
        );
    }
}

#[test]
fn rows_to_non_residents_go_only_in_27q_or_144_and_must_add_up() {
    let d = date!(2025 - 05 - 10);
    let ch = date!(2025 - 06 - 05);
    // A s.195 row in Form 26Q.
    let c = [abroad_challan(
        vec![abroad_row(StatementForm::Form27Q, d)],
        ch,
        Some(SPLIT),
    )];
    let r = refusal(&header(StatementForm::Form26Q, 2025), &c);
    assert!(r.contains("Form 27Q or Form 144"), "{r}");
    // A resident's row in Form 27Q.
    let c = [StatementChallan {
        split: Some(ChallanSplit {
            income_tax: Paise::new(200_000),
            surcharge: Paise::ZERO,
            cess: Paise::ZERO,
        }),
        ..challan(vec![row("94C", "1", d)], ch)
    }];
    let r = refusal(&header(StatementForm::Form27Q, 2025), &c);
    assert!(r.contains("not a sum to a non-resident"), "{r}");
    // A split that does not add up to the row's tax.
    let mut bad = abroad_row(StatementForm::Form27Q, d);
    if let Some(a) = bad.abroad.as_mut() {
        a.cess = Paise::new(119_900);
    }
    let r = refusal(
        &header(StatementForm::Form27Q, 2025),
        &[abroad_challan(vec![bad], ch, Some(SPLIT))],
    );
    assert!(r.contains("do not add up to its tax"), "{r}");
}

#[test]
fn a_27q_challan_needs_its_split_in_whole_rupees_adding_up_to_the_deposit() {
    let d = date!(2025 - 05 - 10);
    let ch = date!(2025 - 06 - 05);
    let h = header(StatementForm::Form27Q, 2025);
    let rows = || vec![abroad_row(StatementForm::Form27Q, d)];
    let r = refusal(&h, &[abroad_challan(rows(), ch, None)]);
    assert!(r.contains("CD fields 22 to 24"), "{r}");
    let off = ChallanSplit {
        cess: Paise::new(110_000),
        ..SPLIT
    };
    let r = refusal(&h, &[abroad_challan(rows(), ch, Some(off))]);
    assert!(r.contains("do not add up to the deposit"), "{r}");
    let paise = ChallanSplit {
        income_tax: Paise::new(3_000_050),
        cess: Paise::new(119_950),
        ..SPLIT
    };
    let r = refusal(&h, &[abroad_challan(rows(), ch, Some(paise))]);
    assert!(r.contains("whole rupees"), "{r}");
}

#[test]
fn remarks_on_rows_to_non_residents() {
    let d = date!(2025 - 05 - 10);
    let ch = date!(2025 - 06 - 05);
    // Annexure 6 remark J: s.206AB on a non-resident with a permanent establishment in India.
    let mut j = abroad_row(StatementForm::Form27Q, d);
    j.reason = RowReason::NonFiler;
    let got = lines(
        StatementForm::Form27Q,
        &header(StatementForm::Form27Q, 2025),
        &[abroad_challan(vec![j], ch, Some(SPLIT))],
    );
    let dd = got.get(3).cloned().unwrap_or_default();
    assert_eq!(dd.split('^').nth(29), Some("J"), "{dd}");
    // Remark C needs the payee's details abroad, which are not recorded.
    let mut c = abroad_row(StatementForm::Form27Q, d);
    c.reason = RowReason::NoPan;
    let r = refusal(
        &header(StatementForm::Form27Q, 2025),
        &[abroad_challan(vec![c], ch, Some(SPLIT))],
    );
    assert!(r.contains("missing PAN"), "{r}");
}

#[test]
fn non_resident_codes_follow_the_annexures() {
    let other = NonResidentIncome::OtherIncome;
    assert_eq!(
        non_resident_section_code(StatementForm::Form27Q, other),
        Outcome::Value("195")
    );
    assert_eq!(
        non_resident_section_code(StatementForm::Form144, other),
        Outcome::Value("1057")
    );
    assert!(matches!(
        non_resident_section_code(StatementForm::Form26Q, other),
        Outcome::Unsupported(_)
    ));
    assert_eq!(
        remittance_code(StatementForm::Form27Q, other),
        Outcome::Value("99")
    );
    assert_eq!(
        remittance_code(StatementForm::Form144, other),
        Outcome::Value("99")
    );
    assert!(matches!(
        tds_section_code(
            StatementForm::Form27Q,
            TdsNature::Contractor,
            DeducteeType::Firm,
            DeductorStatus::NotIndividualHuf,
            "195"
        ),
        Outcome::Unsupported(_)
    ));
    // Annexure 9 / 10: AFGHANISTAN 01, UNITED ARAB EMIRATES 264, UNITED STATES OF AMERICA 267.
    assert_eq!(statement_country_code("AF"), Some("01"));
    assert_eq!(statement_country_code("AE"), Some("264"));
    assert_eq!(statement_country_code("US"), Some("267"));
    // The list's "United Kingdom of Great Britain and Northern Ireland" is not the annexure's
    // "UNITED KINGDOM": not matched by judgement.
    assert_eq!(statement_country_code("GB"), None);
    // Annexure 11 (27Q) and Annexure 8 (144): a firm 07 and 7, a company 01 and 1.
    assert_eq!(
        party_code(
            StatementForm::Form27Q,
            DeducteeType::Firm,
            Some("AAAFB5678K")
        ),
        Outcome::Value("07")
    );
    assert_eq!(
        party_code(
            StatementForm::Form144,
            DeducteeType::Company,
            Some("AAACB5678K")
        ),
        Outcome::Value("1")
    );
}

/// S110: interest and fee on a Form 26Q challan. F26Q version 7.8, CD fields: 25 interest, 27
/// "Income Tax + Surcharge + Cess + Interest + Fee + Others", 34 "Mention value as provided in
/// field no. 25", 39 the fee under s.234E; none may hold a fraction (tinpan.proteantech.in, read
/// 2026-12-21). derived: 2,000 of tax, 60 of interest and 100 of fee are a deposit of 2,160, which
/// BH field 47 repeats.
#[test]
fn a_26q_challan_carries_its_interest_and_fee() {
    let d = date!(2025 - 05 - 10);
    let h = header(StatementForm::Form26Q, 2025);
    let mut c = challan(vec![row("94C", "1", d)], date!(2025 - 08 - 05));
    c.interest = Paise::new(6_000);
    c.fee = Paise::new(10_000);
    let got = lines(StatementForm::Form26Q, &h, &[c.clone()]);
    let field = |line: usize, n: usize| got[line].split('^').nth(n - 1).unwrap().to_string();
    assert_eq!(
        [22, 25, 26, 27, 34, 35, 39].map(|n| field(2, n)),
        [
            "2000.00", "60.00", "0.00", "2160.00", "60.00", "0.00", "100.00"
        ]
    );
    assert_eq!(field(1, 47), "2160.00");
    c.interest = Paise::new(6_050);
    assert!(matches!(
        write_statement(&h, &[c]),
        Ok(Outcome::Unsupported(_))
    ));
}

/// The certificate number beside remark A: "10 digit alphanumeric value" in Form 26Q (v7.8, DD
/// field 34), and 15 characters in Form 140, where the validation utility answers one of 10 with
/// `T_FV_6455` (help.tallysolutions.com/tally-prime/india-tds/tds-faq-tally/, read 2026-12-20).
#[test]
fn a_certificate_number_has_the_length_its_form_takes() {
    let short = "12345";
    let ten = "1234AB567C";
    let fifteen = "1234AB567C89D01";
    for (form, year, section, code, good, bad) in [
        (
            StatementForm::Form26Q,
            2025,
            "94C",
            "02",
            ten,
            [short, "1234-B567C"],
        ),
        (
            StatementForm::Form140,
            2026,
            "1024",
            "",
            fifteen,
            [short, ten],
        ),
    ] {
        let d = time::Date::from_calendar_date(year, time::Month::May, 10);
        let on = time::Date::from_calendar_date(year, time::Month::June, 5);
        let (Ok(d), Ok(on)) = (d, on) else {
            panic!("dates")
        };
        let with = |number: &str| {
            let mut r = row(section, code, d);
            r.reason = RowReason::Certificate;
            r.certificate = Some(number.to_owned());
            write_statement(&header(form, year), &[challan(vec![r], on)])
        };
        for number in bad {
            match with(number) {
                Ok(Outcome::Unsupported(u)) => {
                    assert!(u.reason.contains("letters and digits"), "{}", u.reason);
                }
                other => panic!("{number}: {other:?}"),
            }
        }
        match with(good) {
            Ok(Outcome::Value(text)) => assert!(text.contains(good), "{text}"),
            other => panic!("{good}: {other:?}"),
        }
    }
}

/// A nil challan with a transporter's row, after a challan with tax. F26Q v7.8: CD field 6 "Y"
/// where no tax was deposited; no value in 12, 14, 16, 37 and 40; 18 the last day of the quarter
/// (Q1 of 2025-26: 30-6-2025). DD: tax 0.00 (14 to 17, 19), 24 no date, 26 rate 0.0000, 30 "T"
/// (Annexure 6). F140 v1.1 in the same way: CD 13, 15, 17 and 23 blank, 19 the date; DD 24 and 25
/// 0.00, 27 no date, 28 0.0000, 32 "T". The batch header counts both challans (4) and its total
/// (47) is the first's 2,000.00.
#[test]
fn a_row_with_no_tax_stands_under_a_nil_challan() {
    use ledgerly_tds::statement::write_statement_with_nil;
    for (form, year, section, code) in [
        (StatementForm::Form26Q, 2025, "94C", "2"),
        (StatementForm::Form140, 2026, "1024", ""),
    ] {
        let day = |m, d| match time::Date::from_calendar_date(year, m, d) {
            Ok(d) => d,
            Err(e) => panic!("{e}"),
        };
        let paid = challan(
            vec![row(section, code, day(time::Month::May, 10))],
            day(time::Month::June, 5),
        );
        let mut carried = row(section, code, day(time::Month::May, 20));
        carried.tax = Paise::ZERO;
        carried.rate = Rate(Decimal::ZERO);
        carried.reason = RowReason::Transporter;
        let h = header(form, year);
        let text = match write_statement_with_nil(&h, &[paid], std::slice::from_ref(&carried)) {
            Ok(Outcome::Value(t)) => t,
            other => panic!("{other:?}"),
        };
        let records: Vec<Vec<&str>> = text.lines().map(|l| l.split('^').collect()).collect();
        let at = |record: usize, field: usize| {
            records
                .get(record)
                .and_then(|r| r.get(field - 1))
                .copied()
                .unwrap_or("missing")
        };
        assert_eq!(records.len(), 6, "FH, BH, CD, DD, CD, DD");
        assert_eq!((at(1, 4), at(1, 47)), ("2", "2000.00"));
        assert_eq!((at(2, 6), at(4, 6)), ("N", "Y"));
        assert_eq!((at(4, 4), at(4, 5)), ("2", "1"));
        let last = format!("3006{year}");
        let (blank, date, sums, dd): (&[usize], _, &[usize], _) = match form {
            StatementForm::Form26Q => (
                &[12, 14, 16, 37, 40][..],
                18,
                &[22, 27, 29, 33][..],
                [17, 24, 26, 30],
            ),
            StatementForm::Form140
            | StatementForm::Form27Q
            | StatementForm::Form27EQ
            | StatementForm::Form143
            | StatementForm::Form144
            | StatementForm::Form138 => (
                &[13, 15, 17, 23][..],
                19,
                &[8, 12, 21, 22][..],
                [24, 27, 28, 32],
            ),
        };
        for f in blank {
            assert_eq!(at(4, *f), "", "{form:?} CD {f}");
        }
        for f in sums {
            assert_eq!(at(4, *f), "0.00", "{form:?} CD {f}");
        }
        assert_eq!(at(4, date), last);
        assert_eq!(
            dd.map(|f| at(5, f)),
            ["0.00", "", "0.0000", "T"],
            "{form:?}"
        );

        // Without the PAN the row is refused: Annexure 6 makes it mandatory with T.
        carried.pan = "PANNOTAVBL".to_owned();
        match write_statement_with_nil(&h, &[], &[carried]) {
            Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("PAN"), "{}", u.reason),
            other => panic!("{other:?}"),
        }
    }
}
