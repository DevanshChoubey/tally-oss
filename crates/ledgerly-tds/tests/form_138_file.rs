//! The Form 138 (24Q) salary statement file.
//!
//! Provenance: every expected line is derived by hand from Protean's published file format
//! `Form Number 138-24Q - Q1 to Q3_22072026.xlsx`, sheet `File Format_R`, titled "File Format
//! for Salary TDS File - Form Number 138 (24Q) - Q1 to Q3 (Version 1.1) for Tax Year 2026-27
//! onwards", downloaded from <https://tinpan.proteantech.in/downloads/e-tds/> with the user's
//! approval and read 2026-12-01. Cells are named as the sheet shows them (column B holds the
//! field names, column G the remarks).
//!
//! * FH (B21:B38): 18 fields; field 3 "Value should be "SL1" for FN 138".
//! * BH (B43:B114): 72 fields; field 5 "Value must be 138"; 16 Assessment Yr 202728, 17 Tax
//!   Year 202627; 47 the batch total of deposits "Paisa Field ... must be 00"; 52 "Y" or "N".
//! * CD (B118:B147): 30 fields; 6 NIL challan indicator "N"; 8 tax, 9 interest, 10 fee, 11
//!   penalty, 12 their total, each "integer" written with ".00"; 13 "C" for a bank challan; 15
//!   BSR code; 17 challan number; 19 challan date; 21 and 22 the sums of DD fields 25 and 24; 23
//!   minor head (Annexure 7: 200 "TDS payable by taxpayer"); 24 "Mention value as provided in
//!   field no. 9".
//! * DD (B152:B196): 45 fields; 5 challan reference; 6 "Value should be O"; 8 PAN; 9 name; 15
//!   section code (Annexure 2: 1002 "Payments made to employees other than Govt. employees",
//!   section 392); 18 deposited "Y"; 19 date paid or credited, which "shall fall within the
//!   quarter"; 20 "the Amount paid to Employee"; 24 tax deducted = 25 tax deposited; 27 date of
//!   deduction, "not ... less than the relevant quarter"; 28 "Remarks 11 (for future use)", no
//!   value; 29 date of deposit, "Date to be mentioned in DDMMYYYY format" (its type and size
//!   columns read DECIMAL 7, which a ddmmyyyy date cannot fit; the remark is followed, and the
//!   date is the challan's, "Date of payment of tax to Govt." in CD field 19).
//!
//! Our engine's output is never copied.

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::{Decimal, Outcome, Paise, Rate};
use ledgerly_tds::statement::{
    ResponsiblePerson, RowReason, SALARY_OTHER_THAN_GOVERNMENT, StatementChallan, StatementForm,
    StatementHeader, StatementRow, party_code, tcs_collection_code, tds_section_code,
    write_statement,
};
use ledgerly_tds::{DeducteeType, DeductorStatus, TcsNature, TdsNature};
use time::macros::date;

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

fn header(quarter: u8) -> StatementHeader {
    StatementHeader {
        form: StatementForm::Form138,
        created: date!(2026 - 07 - 20),
        sequence: 1,
        utility: "Ledgerly".into(),
        tan: "MUMA12345B".into(),
        pan: "AAACA1234F".into(),
        year: 2026,
        quarter,
        name: "Asha Traders Pvt Ltd".into(),
        branch: String::new(),
        address: vec!["12 Market Road".into()],
        country: "India".into(),
        state: 19,
        pin: "400001".into(),
        email: "accounts@example.com".into(),
        phone_country: "91".into(),
        phone: "2222222222".into(),
        category: 'K',
        responsible: ResponsiblePerson {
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
        },
        gstin: None,
        earlier_regular: false,
        previous_token: None,
        address_changed: false,
        responsible_address_changed: false,
        government: None,
    }
}

fn salary(d: time::Date) -> StatementRow {
    StatementRow {
        pan: "ABCPI1234F".into(),
        reference: String::new(),
        name: "Meera Iyer".into(),
        party_code: String::new(),
        section_code: SALARY_OTHER_THAN_GOVERNMENT.into(),
        date: d,
        amount: Paise::new(6_000_000),
        tax: Paise::new(250_000),
        tax_date: d,
        // Form 138 has no rate field; whatever is here is not written.
        rate: Rate(Decimal::ZERO),
        reason: RowReason::None,
        certificate: None,
        non_resident: false,
        permanent_establishment: None,
        collected_split: None,
        opted_out: false,
        abroad: None,
    }
}

fn challan(rows: Vec<StatementRow>) -> StatementChallan {
    StatementChallan {
        amount: Paise::new(500_000),
        interest: Paise::ZERO,
        fee: Paise::ZERO,
        bsr_code: "0510308".into(),
        challan_number: "00417".into(),
        date: date!(2026 - 06 - 07),
        split: None,
        rows,
    }
}

fn refused(h: &StatementHeader, c: &[StatementChallan], why: &str) {
    match write_statement(h, c) {
        Ok(Outcome::Unsupported(u)) => {
            assert!(u.reason.contains(why), "expected {why:?} in {:?}", u.reason);
        }
        other => panic!("expected refusal ({why}), got {other:?}"),
    }
}

/// Q1 of tax year 2026-27: one challan of Rs 5,000 deposited on 7 June 2026 paying the April and
/// May salary tax of one employee, Rs 2,500 each on Rs 60,000. The legacy Form 24Q sheet (v6.3,
/// cell G176) says "A deductee may have multiple entries in a Statement"; Form 138 is silent, so
/// the employee has one row per salary month.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one record per field list, as the format lists them"
)]
fn form_138_lays_out_a_challan_with_two_salary_months() {
    let c = [challan(vec![
        salary(date!(2026 - 04 - 30)),
        salary(date!(2026 - 05 - 31)),
    ])];
    let text = match write_statement(&header(1), &c) {
        Ok(Outcome::Value(t)) => t,
        other => panic!("expected a file, got {other:?}"),
    };
    assert!(text.ends_with("\r\n"), "general note 2: records end 0D 0A");
    let got: Vec<&str> = text.split("\r\n").filter(|l| !l.is_empty()).collect();
    let fh = record(
        18,
        &[
            (1, "1"),
            (2, "FH"),
            (3, "SL1"),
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
            (5, "138"),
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
            (47, "5000.00"),
            // Corrected in round s111: the validation utility (FVU 1.2) refuses an empty count of
            // salary details (T-FV-2127), and Protean\'s sample file 138RQ1.txt has 0.
            (49, "0"),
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
            (5, "2"),
            (6, "N"),
            (8, "5000.00"),
            (9, "0.00"),
            (10, "0.00"),
            (11, "0.00"),
            (12, "5000.00"),
            (13, "C"),
            (15, "0510308"),
            (17, "00417"),
            (19, "07062026"),
            (21, "5000.00"),
            (22, "5000.00"),
            (23, "200"),
            (24, "0.00"),
            (25, "0.00"),
        ],
    );
    let dd = |line: &str, serial: &str, d: &str| {
        record(
            45,
            &[
                (1, line),
                (2, "DD"),
                (3, "1"),
                (4, serial),
                (5, "1"),
                (6, "O"),
                (8, "ABCPI1234F"),
                (9, "Meera Iyer"),
                (15, "1002"),
                (18, "Y"),
                (19, d),
                (20, "60000.00"),
                (24, "2500.00"),
                (25, "2500.00"),
                (27, d),
                (29, "07062026"),
            ],
        )
    };
    let want = vec![
        fh,
        bh,
        cd,
        dd("4", "1", "30042026"),
        dd("5", "2", "31052026"),
    ];
    assert_eq!(got, want);
}

/// CD field 9 interest and field 24 "Mention value as provided in field no. 9"; field 12 is
/// B+C+D+E. Rs 5,000 of tax and Rs 150 of interest deposit Rs 5,150.
#[test]
fn form_138_writes_the_challan_interest() {
    let mut c = challan(vec![
        salary(date!(2026 - 04 - 30)),
        salary(date!(2026 - 05 - 31)),
    ]);
    c.interest = Paise::new(15_000);
    let text = match write_statement(&header(1), &[c]) {
        Ok(Outcome::Value(t)) => t,
        other => panic!("expected a file, got {other:?}"),
    };
    let cd: Vec<&str> = text
        .split("\r\n")
        .find(|l| l.starts_with("3^CD"))
        .map_or_else(Vec::new, |l| l.split('^').collect());
    let f = |n: usize| cd.get(n - 1).copied().unwrap_or("<missing>");
    assert_eq!(f(8), "5000.00");
    assert_eq!(f(9), "150.00");
    assert_eq!(f(12), "5150.00");
    assert_eq!(f(24), "150.00");
    let bh_total = text
        .split("\r\n")
        .find(|l| l.starts_with("2^BH"))
        .and_then(|l| l.split('^').nth(46))
        .unwrap_or("<missing>");
    assert_eq!(bh_total, "5150.00", "BH field 47 totals CD field 12");
}

/// What Form 138 does not settle or does not allow is refused.
#[test]
fn form_138_refuses_what_its_sheet_does_not_allow() {
    let ok = || challan(vec![salary(date!(2026 - 04 - 30))]);
    let mut c = ok();
    c.amount = Paise::new(250_000);

    // DD field 19: the date paid or credited "shall fall within the quarter".
    let mut late = c.clone();
    late.rows[0].date = date!(2026 - 07 - 01);
    late.rows[0].tax_date = date!(2026 - 07 - 01);
    refused(&header(1), &[late], "within the quarter");

    // DD field 27: the date of deduction is not before the quarter.
    let mut early = c.clone();
    early.rows[0].tax_date = date!(2026 - 03 - 31);
    refused(&header(1), &[early], "date of deduction");

    // CD field 25 says both "fees allocation" and "value as provided in field no. 11"
    // (penalty): a fee cannot be placed.
    let mut fee = c.clone();
    fee.fee = Paise::new(20_000);
    refused(&header(1), &[fee], "field 25");

    // CD fields 9: an integer.
    let mut paise = c.clone();
    paise.interest = Paise::new(15_050);
    refused(&header(1), &[paise], "paise");

    // The Q4 layout of Form 138 (with the salary details) is not published.
    refused(&header(4), &[c.clone()], "Q4");

    // Annexure 6 lists codes A and C only.
    let mut non_filer = c;
    non_filer.rows[0].reason = RowReason::NonFiler;
    refused(&header(1), &[non_filer], "Meera Iyer");
}

/// Form 138 carries salary only: no non-salary section code, no collection code, and no
/// deductee code field (DD fields 10 to 14 are "Remarks ... (for future use)").
#[test]
fn form_138_has_no_non_salary_codes() {
    assert!(matches!(
        tds_section_code(
            StatementForm::Form138,
            TdsNature::Contractor,
            DeducteeType::Company,
            DeductorStatus::NotIndividualHuf,
            "",
        ),
        Outcome::Unsupported(_)
    ));
    assert!(matches!(
        tcs_collection_code(
            StatementForm::Form138,
            TcsNature::Scrap,
            date!(2026 - 05 - 01)
        ),
        Outcome::Unsupported(_)
    ));
    assert!(matches!(
        party_code(StatementForm::Form138, DeducteeType::IndividualHuf, None),
        Outcome::Value("")
    ));
    assert_eq!(StatementForm::Form138.number(), "138");
}
