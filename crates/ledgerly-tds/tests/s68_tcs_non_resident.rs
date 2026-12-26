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

//!
//! Surcharge and cess on tax collected from a non-resident buyer, read 2026-12-18 on the
//! Income Tax Department's site (wm.incometaxindia.gov.in): Finance Act 2023 s.2(8) and (12)
//! (/w/section-2-132), Finance (No. 2) Act 2024 s.2(8) and (12) (/w/section-2-134), Finance Act
//! 2025 s.2(8) and (12) (/w/section-2-135), Finance Act 2026 s.3(9), (16) and (17)
//! (/web/guest/w/section-3-257). In all four: an individual, HUF, AOP, BOI or juridical person
//! that is a non-resident pays surcharge of 10% of the tax where the amounts collected or likely
//! to be collected and subject to the collection exceed Rs 50 lakh but not Rs 1 crore, 15% over
//! Rs 1 crore up to Rs 2 crore (then 25% and 37%, not built); a firm 12% over Rs 1 crore; a
//! company other than a domestic company 2% over Rs 1 crore up to Rs 10 crore, 5% over Rs 10
//! crore. Cess is 4% of tax and surcharge, left out only for a domestic company or a resident
//! (s.2(12) proviso; 2026 s.3(17)(i)). Every expected figure below is the hand sum of those
//! rates on the scrap rate of 1% (1961 Act s.206C(1)(vi)) and on the Act 2025's 2% for
//! liquor, each amount rounded half up to the paisa.

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::{Decimal, Outcome, Paise, Rate};
use ledgerly_tds::statement::{
    ChallanSplit, ResponsiblePerson, RowReason, StatementChallan, StatementForm, StatementHeader,
    StatementRow, write_statement,
};
use ledgerly_tds::{
    DeducteeType, SurchargeBand, TcsAbroadInput, TcsInput, TcsNature, TcsWorking,
    collect_tcs_abroad,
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

fn challan(rows: Vec<StatementRow>, d: time::Date) -> StatementChallan {
    StatementChallan {
        amount: Paise::new(100_000),
        interest: Paise::ZERO,
        fee: Paise::ZERO,
        bsr_code: "0510308".into(),
        challan_number: "12345".into(),
        date: d,
        rows,
        split: Some(ChallanSplit {
            income_tax: Paise::new(100_000),
            surcharge: Paise::ZERO,
            cess: Paise::ZERO,
        }),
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
        collected_split: non_resident.then_some(ChallanSplit {
            income_tax: Paise::new(100_000),
            surcharge: Paise::ZERO,
            cess: Paise::ZERO,
        }),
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
                .map_or_default(str::to_owned);
            Ok(line.split('^').map(str::to_owned).collect())
        }
        Ok(Outcome::Unsupported(u)) => Err(u.reason),
        Err(e) => panic!("{e:?}"),
    }
}

/// 27EQ v6.9 fields 31 and 32 are optional. Corrected in round s111 (they were "Y" and the
/// answer): the validation utility (FVU 9.5, run 2026-12-25) refuses any value in them with no
/// remark, A or I (T-FV-4339, "No value to be provided under this field"), and asks field 31 only
/// with remark C, no PAN, which a non-resident row does not reach here.
#[test]
fn form_27eq_leaves_residence_out_of_a_row_with_a_pan() {
    for pe in [true, false] {
        let f = dd(
            StatementForm::Form27EQ,
            2026,
            row("E", "02", true, Some(pe)),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(f.len(), 54);
        assert_eq!((f[30].as_str(), f[31].as_str()), ("", ""));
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

/// With "N" in field 11 (143) the format says no value is given in 13; 27EQ takes none in 31 or
/// 32 for a row with a PAN (corrected in round s111, FVU 9.5, T-FV-4339; it was "N").
#[test]
fn a_resident_row_has_no_value_in_field_32_or_13() {
    let f = dd(StatementForm::Form27EQ, 2026, row("E", "02", false, None))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((f[30].as_str(), f[31].as_str()), ("", ""));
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

fn rs(n: i64) -> Paise {
    Paise::new(n * 100)
}

fn input(on: time::Date, nature: TcsNature, buyer: DeducteeType, amount: Paise) -> TcsInput {
    TcsInput {
        date: on,
        nature,
        buyer,
        pan_furnished: true,
        manufacturing_declaration: false,
        certificate: None,
        amount,
        non_filer: Some(false),
    }
}

fn abroad(so_far: Paise, within: Option<bool>, band: Option<SurchargeBand>) -> TcsAbroadInput {
    TcsAbroadInput {
        year_so_far: so_far,
        within_surcharge_threshold: within,
        past_threshold: band,
    }
}

/// The split (tax, surcharge, cess, total) in paise, or the refusal's reason.
fn worked(i: &TcsInput, a: &TcsAbroadInput) -> Result<(i64, i64, i64, i64), String> {
    match collect_tcs_abroad(i, a) {
        Ok(Outcome::Value(w)) => {
            let TcsWorking { tax, abroad, .. } = w;
            let ab = abroad.unwrap_or_else(|| panic!("no split on a collected working"));
            Ok((
                ab.income_tax.get(),
                ab.surcharge.get(),
                ab.cess.get(),
                tax.get(),
            ))
        }
        Ok(Outcome::Unsupported(u)) => Err(u.reason),
        Err(e) => panic!("{e:?}"),
    }
}

const SCRAP_DAY: time::Date = date!(2025 - 08 - 01);

/// Below the first band only the cess is added: 1% of Rs 1,00,000 is Rs 1,000.00; surcharge nil;
/// cess 4% of 1,000.00 = 40.00; total 1,040.00. Rs 50,00,000 in all (49 lakh before, 1 lakh now)
/// does not exceed Rs 50 lakh, so the same holds at the edge.
#[test]
fn cess_alone_up_to_fifty_lakh() {
    let i = input(
        SCRAP_DAY,
        TcsNature::Scrap,
        DeducteeType::IndividualHuf,
        rs(100_000),
    );
    assert_eq!(
        worked(&i, &abroad(Paise::ZERO, Some(true), None)),
        Ok((100_000, 0, 4_000, 104_000))
    );
    assert_eq!(
        worked(&i, &abroad(rs(4_900_000), Some(true), None)),
        Ok((100_000, 0, 4_000, 104_000))
    );
}

/// Rs 50,00,001 in all exceeds Rs 50 lakh: an answer of "within" is contradicted by the books.
#[test]
fn one_rupee_over_fifty_lakh_contradicts_a_within_answer() {
    let i = input(
        SCRAP_DAY,
        TcsNature::Scrap,
        DeducteeType::IndividualHuf,
        rs(100_001),
    );
    assert!(worked(&i, &abroad(rs(4_900_000), Some(true), None)).is_err());
}

/// An individual over Rs 50 lakh: 1% of Rs 51,00,000 = 51,000.00; surcharge 10% = 5,100.00; cess
/// 4% of 56,100.00 = 2,244.00; total 58,344.00. At Rs 1 crore exactly the band is still 10%:
/// 1,00,000.00 + 10,000.00 + cess 4,400.00 = 1,14,400.00.
#[test]
fn an_individual_in_the_first_band() {
    let band = Some(SurchargeBand::Over50LakhTo1Crore);
    let i = input(
        SCRAP_DAY,
        TcsNature::Scrap,
        DeducteeType::IndividualHuf,
        rs(5_100_000),
    );
    assert_eq!(
        worked(&i, &abroad(Paise::ZERO, Some(false), band)),
        Ok((5_100_000, 510_000, 224_400, 5_834_400))
    );
    let i = input(
        SCRAP_DAY,
        TcsNature::Scrap,
        DeducteeType::IndividualHuf,
        rs(10_000_000),
    );
    assert_eq!(
        worked(&i, &abroad(Paise::ZERO, Some(false), band)),
        Ok((10_000_000, 1_000_000, 440_000, 11_440_000))
    );
}

/// Rs 1,00,00,001 is past the first band: refused as "10%" and worked as "15%": tax 1,00,000.01;
/// surcharge 15% = 15,000.0015, rounded to 15,000.00; cess 4% of 1,15,000.01 = 4,600.0004,
/// rounded to 4,600.00; total 1,19,600.01.
#[test]
fn an_individual_just_over_one_crore() {
    let i = input(
        SCRAP_DAY,
        TcsNature::Scrap,
        DeducteeType::IndividualHuf,
        Paise::new(10_000_000 * 100 + 100),
    );
    assert!(
        worked(
            &i,
            &abroad(
                Paise::ZERO,
                Some(false),
                Some(SurchargeBand::Over50LakhTo1Crore)
            )
        )
        .is_err()
    );
    assert_eq!(
        worked(
            &i,
            &abroad(
                Paise::ZERO,
                Some(false),
                Some(SurchargeBand::Over1CroreTo2Crore)
            )
        ),
        Ok((10_000_001, 1_500_000, 460_000, 11_960_001))
    );
}

/// A company (a foreign one, being the buyer outside India) pays no surcharge up to Rs 1 crore:
/// tax 1,00,000.00, cess 4,000.00, total 1,04,000.00. Just over, in the 2% band: tax 1,00,000.01,
/// surcharge 2,000.0002 rounded to 2,000.00, cess 4% of 1,02,000.01 = 4,080.0004 rounded to
/// 4,080.00, total 1,06,080.01. Over Rs 10 crore (Rs 10,00,00,001): tax 10,00,000.01, surcharge 5%
/// = 50,000.0005 rounded to 50,000.00, cess 4% of 10,50,000.01 = 42,000.0004 rounded to 42,000.00,
/// total 10,92,000.01.
#[test]
fn a_company_has_its_own_bands() {
    let c = DeducteeType::Company;
    let at = input(SCRAP_DAY, TcsNature::Scrap, c, rs(10_000_000));
    assert_eq!(
        worked(&at, &abroad(Paise::ZERO, Some(true), None)),
        Ok((10_000_000, 0, 400_000, 10_400_000))
    );
    let over = input(
        SCRAP_DAY,
        TcsNature::Scrap,
        c,
        Paise::new(10_000_000 * 100 + 100),
    );
    assert_eq!(
        worked(
            &over,
            &abroad(
                Paise::ZERO,
                Some(false),
                Some(SurchargeBand::Over1CroreTo2Crore)
            )
        ),
        Ok((10_000_001, 200_000, 408_000, 10_608_001))
    );
    let big = input(
        SCRAP_DAY,
        TcsNature::Scrap,
        c,
        Paise::new(100_000_000 * 100 + 100),
    );
    assert_eq!(
        worked(
            &big,
            &abroad(Paise::ZERO, Some(false), Some(SurchargeBand::Over10Crore))
        ),
        Ok((100_000_001, 5_000_000, 4_200_000, 109_200_001))
    );
}

/// A firm over Rs 1 crore: Rs 2,00,00,000 at 1% = 2,00,000.00; surcharge 12% = 24,000.00; cess 4%
/// of 2,24,000.00 = 8,960.00; total 2,32,960.00.
#[test]
fn a_firm_over_one_crore_pays_twelve_percent() {
    let i = input(
        SCRAP_DAY,
        TcsNature::Scrap,
        DeducteeType::Firm,
        rs(20_000_000),
    );
    assert_eq!(
        worked(
            &i,
            &abroad(
                Paise::ZERO,
                Some(false),
                Some(SurchargeBand::Over1CroreTo2Crore)
            )
        ),
        Ok((20_000_000, 2_400_000, 896_000, 23_296_000))
    );
}

/// The Act 2025 (tax year 2026-27, Finance Act 2026 s.3(9) and (16)): liquor 2% of Rs 1,00,000 =
/// 2,000.00, cess 80.00, total 2,080.00.
#[test]
fn the_act_2025_year_adds_the_cess_too() {
    let i = input(
        date!(2026 - 06 - 01),
        TcsNature::Liquor,
        DeducteeType::IndividualHuf,
        rs(100_000),
    );
    assert_eq!(
        worked(&i, &abroad(Paise::ZERO, Some(true), None)),
        Ok((200_000, 0, 8_000, 208_000))
    );
}

/// What is not worked out is refused: an individual past Rs 2 crore (25% or 37% by regime), an
/// unanswered threshold, a buyer without a PAN, goods, and a year no Finance Act was read for.
#[test]
fn what_is_not_worked_out_is_refused() {
    let big = input(
        SCRAP_DAY,
        TcsNature::Scrap,
        DeducteeType::IndividualHuf,
        rs(30_000_000),
    );
    assert!(
        worked(
            &big,
            &abroad(
                Paise::ZERO,
                Some(false),
                Some(SurchargeBand::Over2CroreTo10Crore)
            )
        )
        .is_err()
    );
    let i = input(
        SCRAP_DAY,
        TcsNature::Scrap,
        DeducteeType::IndividualHuf,
        rs(100_000),
    );
    assert!(worked(&i, &abroad(Paise::ZERO, None, None)).is_err());
    let mut no_pan = i.clone();
    no_pan.pan_furnished = false;
    assert!(worked(&no_pan, &abroad(Paise::ZERO, Some(true), None)).is_err());
    let goods = input(
        date!(2024 - 08 - 01),
        TcsNature::SaleOfGoods,
        DeducteeType::IndividualHuf,
        rs(100_000),
    );
    assert!(worked(&goods, &abroad(Paise::ZERO, Some(true), None)).is_err());
    let late = input(
        date!(2027 - 04 - 01),
        TcsNature::Liquor,
        DeducteeType::IndividualHuf,
        rs(100_000),
    );
    assert!(worked(&late, &abroad(Paise::ZERO, Some(true), None)).is_err());
}

/// 2023-24 (Finance Act 2023 s.2(8)) is read too: scrap on 1-8-2023, the same figures as above.
#[test]
fn the_year_2023_24_is_worked() {
    let i = input(
        date!(2023 - 08 - 01),
        TcsNature::Scrap,
        DeducteeType::IndividualHuf,
        rs(100_000),
    );
    assert_eq!(
        worked(&i, &abroad(Paise::ZERO, Some(true), None)),
        Ok((100_000, 0, 4_000, 104_000))
    );
}

/// The statement refuses a working made before the split existed (no split on the row) and says
/// the voucher needs saving again; and a row that carries cess is refused for the rate field.
#[test]
fn a_stale_working_and_a_row_with_cess_are_refused() {
    let mut r = row("E", "02", true, Some(false));
    r.collected_split = None;
    let e = dd(StatementForm::Form27EQ, 2026, r).unwrap_err();
    assert!(e.contains("save its voucher again"), "{e}");
    let mut r = row("E", "02", true, Some(false));
    r.tax = Paise::new(104_000);
    let split = ChallanSplit {
        income_tax: Paise::new(100_000),
        surcharge: Paise::ZERO,
        cess: Paise::new(4_000),
    };
    r.collected_split = Some(split);
    let mut c = challan(vec![r], date!(2026 - 09 - 05));
    c.amount = Paise::new(104_000);
    c.split = Some(split);
    match write_statement(&header(StatementForm::Form27EQ, 2026), &[c]) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("rate field"), "{u:?}"),
        other => panic!("expected a refusal, got {other:?}"),
    }
}
