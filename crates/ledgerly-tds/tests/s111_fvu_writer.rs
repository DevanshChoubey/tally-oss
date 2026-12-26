//! Round s111: files laid out by the writer, as they were given to Protean's File Validation
//! Utility on 2026-12-26, are written the same today (the evidence is in `fvu/`, with a `README`):
//! rows to non-residents, which the engine refuses for their rate, and one row for every section
//! and collection code.
//!
//! Provenance: `observed` for the layout. Amounts `derived`: other income of a non-resident firm
//! at 30% (Finance Act, First Schedule Part II): on 1,00,000.00, 30,000.00 and cess at 4%
//! 1,200.00, in all 31,200.00, 31.2% of the sum; on 2,00,00,000.00, 60,00,000.00, surcharge at 12%
//! 7,20,000.00 and cess at 4% of 67,20,000.00, 2,68,800.00, in all 69,88,800.00, 34.944%.

#![allow(
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/fvu_kept/mod.rs"]
mod fvu_kept;

use std::collections::BTreeSet;

use fvu_kept::{kept, numbers};

use ledgerly_core::{Date, Decimal, Outcome, Paise, Rate};
use ledgerly_tds::statement::{
    AbroadRow, ChallanSplit, GovernmentCategory, GovernmentHeader, ResponsiblePerson, RowReason,
    StatementChallan, StatementForm, StatementHeader, StatementRow, party_code,
    tcs_collection_code, tds_section_code, write_statement,
};
use ledgerly_tds::{DeducteeType, DeductorStatus, TcsNature, TdsNature};
use time::macros::date;

fn header(form: StatementForm, year: i32) -> StatementHeader {
    StatementHeader {
        form,
        created: date!(2026 - 12 - 20),
        sequence: 1,
        utility: "Ledgerly".into(),
        tan: numbers().tan,
        pan: "AABCF1234E".into(),
        year,
        quarter: 2,
        name: "Fictional Fabricators".into(),
        branch: "Pune works".into(),
        address: vec!["Plot 4, MIDC Bhosari".into()],
        country: "India".into(),
        state: 19,
        pin: "411026".into(),
        email: "accounts@fictional.example".into(),
        phone_country: "91".into(),
        phone: "2027120000".into(),
        category: 'A',
        responsible: ResponsiblePerson {
            name: "Asha Kulkarni".into(),
            designation: "Director".into(),
            pan: "ABCPK1234D".into(),
            address: vec!["7 Lake View".into()],
            state: 19,
            pin: "411001".into(),
            email: "asha@fictional.example".into(),
            country: "India".into(),
            phone_country: "91".into(),
            mobile: "9800000001".into(),
        },
        gstin: None,
        earlier_regular: false,
        previous_token: None,
        address_changed: false,
        responsible_address_changed: false,
        government: Some(GovernmentHeader {
            category: GovernmentCategory::Central,
            state: None,
            ministry: Some("46".into()),
            ministry_other: String::new(),
            pao_code: "PAO0012".into(),
            pao_registration: String::new(),
            ddo_code: "DDO0345".into(),
            ddo_registration: String::new(),
            ain: numbers().ain,
            book_entry: true,
        }),
    }
}

/// The two sums, in rupees: sum, income-tax, surcharge, cess, and the whole tax's percentage.
fn sums() -> [(i64, i64, i64, i64, Decimal); 2] {
    [
        (100_000, 30_000, 0, 1_200, Decimal::new(312, 1)),
        (
            20_000_000,
            6_000_000,
            720_000,
            268_800,
            Decimal::new(34_944, 3),
        ),
    ]
}

fn rs(r: i64) -> Paise {
    Paise::new(r * 100)
}

/// One voucher with both sums; `whole` gives the rate with surcharge and cess in it, else 30%.
fn file(form: StatementForm, whole: bool) -> String {
    let year = if form == StatementForm::Form144 {
        2026
    } else {
        2025
    };
    let day = |m, d| Date::from_calendar_date(year, m, d).unwrap_or_else(|e| panic!("{e}"));
    let paid = day(time::Month::July, 10);
    let thirty = Decimal::from(30);
    let (section, code, remittance) = match form {
        StatementForm::Form144 => ("1057", "7", "99"),
        StatementForm::Form27EQ
        | StatementForm::Form26Q
        | StatementForm::Form140
        | StatementForm::Form143
        | StatementForm::Form27Q
        | StatementForm::Form138 => ("195", "07", "99"),
    };
    let rows: Vec<StatementRow> = sums()
        .into_iter()
        .map(|(sum, tax, surcharge, cess, percent)| {
            let rate = Rate(if whole { percent } else { thirty });
            StatementRow {
                pan: "AAAFB5678K".into(),
                reference: "0000000010".into(),
                name: "Gulf Traders".into(),
                party_code: code.into(),
                section_code: section.into(),
                date: paid,
                amount: rs(sum),
                tax: rs(tax + surcharge + cess),
                tax_date: paid,
                rate,
                reason: RowReason::None,
                certificate: None,
                non_resident: false,
                permanent_establishment: None,
                collected_split: None,
                opted_out: false,
                abroad: Some(AbroadRow {
                    income_tax: rs(tax),
                    surcharge: rs(surcharge),
                    cess: rs(cess),
                    country: "264".into(),
                    remittance: remittance.into(),
                    grossed_up: false,
                    file_rate: Some(rate),
                }),
            }
        })
        .collect();
    let challan = StatementChallan {
        amount: rs(7_020_000),
        interest: Paise::ZERO,
        fee: Paise::ZERO,
        bsr_code: numbers().receipt,
        challan_number: "00061".into(),
        date: day(time::Month::July, 31),
        rows,
        split: Some(ChallanSplit {
            income_tax: rs(6_030_000),
            surcharge: rs(720_000),
            cess: rs(270_000),
        }),
    };
    match write_statement(&header(form, year), &[challan]) {
        Ok(Outcome::Value(text)) => text,
        other => panic!("{other:?}"),
    }
}

/// One row for each section or collection code the form's natures take, under one voucher: a sum of
/// 1,00,000.00 and 1,000.00 of tax, 1%.
fn codes(form: StatementForm) -> String {
    let year = match form {
        StatementForm::Form140 | StatementForm::Form143 => 2026,
        StatementForm::Form26Q
        | StatementForm::Form27EQ
        | StatementForm::Form27Q
        | StatementForm::Form144
        | StatementForm::Form138 => 2025,
    };
    let day = |m, d| Date::from_calendar_date(year, m, d).unwrap_or_else(|e| panic!("{e}"));
    let paid = day(time::Month::July, 10);
    let mut found = BTreeSet::new();
    if form.is_tcs() {
        for nature in TcsNature::ALL {
            if let Outcome::Value(code) = tcs_collection_code(form, nature, paid) {
                found.insert(code);
            }
        }
    } else {
        for nature in TdsNature::ALL {
            for kind in [DeducteeType::Company, DeducteeType::IndividualHuf] {
                for section in [
                    "194A",
                    "393(1) Sl. 5(ii) D(a)",
                    "393(1) Sl. 5(ii) D(b)",
                    "393(1) Sl. 5(iii)",
                ] {
                    let status = DeductorStatus::NotIndividualHuf;
                    if let Outcome::Value(code) =
                        tds_section_code(form, nature, kind, status, section)
                    {
                        found.insert(code);
                    }
                }
            }
        }
    }
    let party_code = match party_code(form, DeducteeType::Company, Some("AAACB5678K")) {
        Outcome::Value(code) => code,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let rows: Vec<StatementRow> = found
        .iter()
        .map(|code| StatementRow {
            pan: "AAACB5678K".into(),
            reference: "0000000010".into(),
            name: "Build Co".into(),
            party_code: party_code.into(),
            section_code: (*code).into(),
            date: paid,
            amount: rs(100_000),
            tax: rs(1_000),
            tax_date: paid,
            rate: Rate(Decimal::ONE),
            reason: RowReason::None,
            certificate: None,
            non_resident: false,
            permanent_establishment: None,
            collected_split: None,
            opted_out: false,
            abroad: None,
        })
        .collect();
    let challan = StatementChallan {
        amount: rows
            .iter()
            .try_fold(Paise::ZERO, |t, r| t.checked_add(r.tax))
            .unwrap_or_else(|e| panic!("{e}")),
        interest: Paise::ZERO,
        fee: Paise::ZERO,
        bsr_code: numbers().receipt,
        challan_number: "00061".into(),
        date: day(time::Month::July, 31),
        rows,
        split: None,
    };
    match write_statement(&header(form, year), &[challan]) {
        Ok(Outcome::Value(text)) => text,
        other => panic!("{other:?}"),
    }
}

/// The utility takes both rates, and any other that does not make more tax than the row holds (it
/// answered 45% with T-FV-4278), so it does not say which one the field means: the engine goes on
/// refusing these files (`s27_non_resident_statement`), and only the layout is settled.
#[test]
fn rows_to_non_residents_with_either_rate() {
    kept("27q-2025-whole-rate", &file(StatementForm::Form27Q, true));
    kept("27q-2025-act-rate", &file(StatementForm::Form27Q, false));
    kept("144-2026-whole-rate", &file(StatementForm::Form144, true));
    kept("144-2026-act-rate", &file(StatementForm::Form144, false));
}

#[test]
fn every_section_and_collection_code() {
    kept("26q-2025-codes", &codes(StatementForm::Form26Q));
    kept("27eq-2025-codes", &codes(StatementForm::Form27EQ));
    kept("140-2026-codes", &codes(StatementForm::Form140));
    kept("143-2026-codes", &codes(StatementForm::Form143));
}
