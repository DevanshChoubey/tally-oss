//! Round s68: the non-resident fields of a TCS statement row.
//!
//! Provenance: derived by hand from Protean's published file formats, read 2026-12-18 from the
//! files kept outside the repository (downloaded from <https://tinpan.proteantech.in/downloads/e-tds/>):
//!
//! * Form 27EQ, `File_Format_27EQ_Regular_Q1_to_Q4_Version_6.9`, sheet `File Format_R`, the
//!   collectee detail record (sheet rows 163-216, "Sr. No." counted from 1): field 31 "Whether
//!   resident or non resident (Y/N)": "Mention "Y" for Non-Resident or "N" otherwise"; field 32
//!   "Deductee is having Permanent Establishment in India", O: "Mandatory to mention value 'Y'
//!   or 'N', if value "Y" is mentioned in field no. 31, otherwise no value to be mentioned".
//! * Form 143, `Form Number 143-27EQ` Version 1.2 (tax year 2026-27 onwards), sheet
//!   `FIleformat_R`, deductee detail record: field 11 "Whether non- resident (Y/N)", M; field 13
//!   "Whether collectee has a permanent establishment in India", O: "Mandatory if Collectee is
//!   non-resident (value in field 11 is Y)(No value should be specified if value in field 11 is
//!   N) Value should be Y/N". The format's own sample file has field 11 "Y" and field 13 "N".
//!
//! No other field of either record turns on residence (both records read in full). The sources
//! read do not say how a non-resident without a PAN, a specified person, or a buyer of goods
//! under s.206C(1H) is collected from, so those rows are refused.

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::{Decimal, Outcome, Paise, Rate};
use ledgerly_tds::statement::{
    ResponsiblePerson, RowReason, StatementChallan, StatementForm, StatementHeader, StatementRow,
    write_statement,
};
use time::macros::date;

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

fn challan(rows: Vec<StatementRow>, d: time::Date) -> StatementChallan {
    StatementChallan {
        amount: Paise::new(100_000),
        interest: Paise::ZERO,
        fee: Paise::ZERO,
        bsr_code: "0510308".into(),
        challan_number: "12345".into(),
        date: d,
        rows,
        split: None,
    }
}

fn row(section: &str, code: &str, non_resident: bool, pe: Option<bool>) -> StatementRow {
    let d = date!(2026 - 08 - 10);
    StatementRow {
        pan: "AABPA1234C".into(),
        reference: String::new(),
        name: "Overseas Metals".into(),
        party_code: code.into(),
        section_code: section.into(),
        date: d,
        amount: Paise::new(10_000_000),
        tax: Paise::new(100_000),
        tax_date: d,
        rate: Rate(Decimal::ONE),
        reason: RowReason::None,
        certificate: None,
        non_resident,
        permanent_establishment: pe,
        opted_out: false,
        abroad: None,
    }
}

/// The DD record of the one row, split into its fields (index = Sr. No. - 1).
fn dd(form: StatementForm, year: i32, r: StatementRow) -> Result<Vec<String>, String> {
    let h = header(form, year);
    let c = [challan(vec![r], date!(2026 - 09 - 05))];
    match write_statement(&h, &c) {
        Ok(Outcome::Value(text)) => {
            let line = text
                .split("\r\n")
                .find(|l| l.split('^').nth(1) == Some("DD"))
                .map(str::to_owned)
                .unwrap_or_default();
            Ok(line.split('^').map(str::to_owned).collect())
        }
        Ok(Outcome::Unsupported(u)) => Err(u.reason),
        Err(e) => panic!("{e:?}"),
    }
}

/// 27EQ v6.9 fields 31 and 32: "Y" then the answer, whichever it is.
#[test]
fn form_27eq_writes_the_permanent_establishment_answer_after_a_yes_in_field_31() {
    for (pe, want) in [(true, "Y"), (false, "N")] {
        let f = dd(
            StatementForm::Form27EQ,
            2026,
            row("E", "02", true, Some(pe)),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(f.len(), 54);
        assert_eq!((f[30].as_str(), f[31].as_str()), ("Y", want));
    }
}

/// 143 v1.2 fields 11 and 13, as the format's sample has them (field 11 "Y", field 13 "N").
#[test]
fn form_143_writes_the_permanent_establishment_answer_in_field_13() {
    for (pe, want) in [(true, "Y"), (false, "N")] {
        let f = dd(
            StatementForm::Form143,
            2026,
            row("1073", "02", true, Some(pe)),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(f.len(), 45);
        assert_eq!((f[10].as_str(), f[12].as_str()), ("Y", want));
    }
}

/// With "N" in field 31 (27EQ) or 11 (143) the format says no value is given in 32 or 13: a
/// resident row is as before.
#[test]
fn a_resident_row_has_no_value_in_field_32_or_13() {
    let f = dd(StatementForm::Form27EQ, 2026, row("E", "02", false, None))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((f[30].as_str(), f[31].as_str()), ("N", ""));
    let f = dd(StatementForm::Form143, 2026, row("1073", "02", false, None))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((f[10].as_str(), f[12].as_str()), ("N", ""));
    assert!(
        dd(
            StatementForm::Form27EQ,
            2026,
            row("E", "02", false, Some(true))
        )
        .is_err(),
        "an answer with a resident collectee is refused: the format wants no value"
    );
}

/// Field 32 / 13 is mandatory with "Y": an unanswered non-resident row is refused.
#[test]
fn an_unanswered_non_resident_row_is_refused() {
    for (form, section) in [
        (StatementForm::Form27EQ, "E"),
        (StatementForm::Form143, "1073"),
    ] {
        let e = dd(form, 2026, row(section, "02", true, None)).unwrap_err();
        assert!(e.contains("permanent establishment"), "{e}");
    }
}

/// Rows whose collection from a non-resident the sources read do not settle are refused.
#[test]
fn a_non_resident_without_pan_or_at_a_higher_rate_or_on_goods_is_refused() {
    let mut r = row("E", "02", true, Some(false));
    r.pan = "PANNOTAVBL".into();
    assert!(dd(StatementForm::Form27EQ, 2026, r).is_err());
    let mut r = row("E", "02", true, Some(false));
    r.reason = RowReason::NonFiler;
    assert!(dd(StatementForm::Form27EQ, 2026, r).is_err());
    let r = row("R", "02", true, Some(false));
    assert!(dd(StatementForm::Form27EQ, 2024, r).is_err());
}
