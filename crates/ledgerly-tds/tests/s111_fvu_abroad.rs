//! Round s111: what Protean's File Validation Utility takes as the rate of a row to a non-resident,
//! which carries surcharge and cess.
//!
//! Provenance: `derived` amounts. Other income of a non-resident firm at 30% (Finance Act, First
//! Schedule Part II): on 1,00,000.00, 30,000.00 and cess at 4% 1,200.00, in all 31,200.00, 31.2%
//! of the sum; on 2,00,00,000.00, 60,00,000.00, surcharge at 12% 7,20,000.00 and cess at 4% of
//! 67,20,000.00, 2,68,800.00, in all 69,88,800.00, 34.944%.

#![allow(
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Date, Decimal, Outcome, Paise, Rate};
use ledgerly_tds::statement::{
    AbroadRow, ChallanSplit, GovernmentCategory, GovernmentHeader, ResponsiblePerson, RowReason,
    StatementChallan, StatementForm, StatementHeader, StatementRow, write_statement,
};
use time::macros::date;

fn header(form: StatementForm, year: i32) -> StatementHeader {
    StatementHeader {
        form,
        created: date!(2026 - 12 - 20),
        sequence: 1,
        utility: "Ledgerly".into(),
        tan: "BLRF02329F".into(),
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
            ain: "1060872".into(),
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
        StatementForm::Form27EQ => ("E", "07", ""),
        StatementForm::Form26Q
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
        bsr_code: "3000012".into(),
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

#[test]
fn write_all() {
    for (form, name) in [
        (StatementForm::Form27Q, "27q-2025"),
        (StatementForm::Form144, "144-2026"),
    ] {
        for (whole, rate) in [(true, "whole-rate"), (false, "act-rate")] {
            let folder = std::env::var("LEDGERLY_FVU_OUT").unwrap_or_default();
            std::fs::write(format!("{folder}/{name}-{rate}.txt"), file(form, whole))
                .unwrap_or_else(|e| panic!("{e}"));
        }
    }
}
