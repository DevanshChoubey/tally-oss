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
//!
//! Each expected record lists its fields by the format's "Sr. No."; the general notes say the
//! file is `^`-delimited with one delimiter fewer than the fields (note 10), each record ends CR
//! LF (note 2), amounts have two decimals and integer amounts end ".00" (note 4), the rate has
//! four decimals (note 5) and dates are ddmmyyyy (note 8). Our engine's output is never copied.

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::{Decimal, Outcome, Paise, Rate};
use ledgerly_tds::statement::{
    DeductorKind, ResponsiblePerson, RowReason, StatementChallan, StatementForm, StatementHeader,
    StatementRow, deductor_category, party_code, statement_state_code, tcs_collection_code,
    tds_section_code, write_statement,
};
use ledgerly_tds::{DeducteeType, DeductorStatus, TcsNature, TdsNature};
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
        opted_out: false,
    }
}

fn challan(rows: Vec<StatementRow>, d: time::Date) -> StatementChallan {
    StatementChallan {
        amount: Paise::new(200_000),
        bsr_code: "0510308".into(),
        challan_number: "12345".into(),
        date: d,
        rows,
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
    let c = [challan(vec![row("94C", "01", d)], date!(2025 - 06 - 05))];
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
            (8, "01"),
            (10, "AAACB5678K"),
            (12, "L17"),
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
/// the collectee code (F143 field 12, F27EQ field 8), non-resident (F143 11, F27EQ 31) and
/// opting out (F143 14, F27EQ 49) are written; F27EQ field 21 carries the value of purchase.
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
    assert_eq!(
        (f[7], f[20], f[21], f[30], f[32], f[48]),
        ("01", "100000.00", "100000.00", "N", "E", "N"),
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
        ("PANNOTAVBL", "L17", "C", "")
    );
}

/// F26Q field 12: "Mandatory to mention deductee reference number, in case of invalid PAN ...
/// "PANAPPLIED", "PANINVALID" and "PANNOTAVBL"".
#[test]
fn a_row_without_a_pan_needs_its_reference() {
    let d = date!(2025 - 05 - 10);
    let h = header(StatementForm::Form26Q, 2025);
    let mut r = row("94C", "01", d);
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

/// Party codes. F26Q field 8: "01 for Companies / 02 for other than companies". F27EQ Annexure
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
    assert_eq!(v(Form26Q, Company, None), "01");
    assert_eq!(v(Form26Q, Firm, None), "02");
    assert_eq!(v(Form26Q, IndividualHuf, Some("ABCPK1234D")), "02");
    assert_eq!(v(Form26Q, Other, None), "02");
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
