//! Round s62: the statement file of a Government office.
//!
//! Provenance: every expected field is derived by hand from Protean's published file formats
//! (<https://tinpan.proteantech.in/downloads/e-tds/>), read 2026-12-08: Form 26Q version 7.8,
//! Form 27Q version 7.5, Form 27EQ version 6.9 and Form No. 144 version 1.2, sheet
//! `File Format_R` (`FIleformat_R` for Form 144). Our engine's output is never copied.
//!
//! * Batch header field 32, Annexure 4: A Central Government, S State Government, D/E statutory
//!   body, G/H autonomous body, L/N local authority (of the Centre / of a State).
//! * Field 54 State Name, Annexure 5 (the same codes as Annexure 1): "Mandatory if deductor type
//!   is State Govt. (code S), Statutory body - State Govt. (code E), Autonomous body - State
//!   Govt. code H) and Local Authority - State Govt. (code N). For other deductor category no
//!   value should be provided."
//! * Fields 55 PAO Code and 56 DDO Code: mandatory for Central Government (A), optional for the
//!   other Government categories. Form 144 has fillers there (fields 55, 56, 60 and 61).
//! * Field 57 Ministry Name, Annexure 3 (01 to 57, 99 Others): mandatory for A, D and G;
//!   optional for E, H, L and N; "For other deductor type no value should be provided" (so not
//!   for S). Field 58: the name when the code is 99.
//! * Fields 60 PAO Registration No (INTEGER 7) and 61 DDO Registration No (CHAR 10): optional.
//! * Field 68 AIN (CHAR 7): "Applicable only in case the deductor category is Central Govt. or
//!   State Govt. and mode of deposit of TDS/TCS is through Book Entry".
//! * Challan detail (Forms 26Q, 27Q, 27EQ): field 12 Bank Challan No, "no value is required to
//!   be provided when some value in Transfer Voucher No field is provided"; 14 DDO serial number
//!   of Form No. 24G, "Applicable only in case of a Government deductor/collector where TDS/TCS
//!   has been deposited by Book entry"; 16 "Bank-Branch Code/ Form 24G Receipt Number"; 37 By
//!   Book entry / Cash, "If Transfer Voucher Number is provided this is mandatory and only allowed
//!   value is 'Y'. If Bank Challan Number is provided, then mention value as N"; 40 Minor Head,
//!   "Mandatory ... if the deposit of tax is through challan".
//! * Form 144 challan detail: 13 "Allowed values C or B ... If Transfer Voucher Number is
//!   provided ... only allowed value is 'B'"; 15 "BSR Code/ Form 24G Receipt Number"; 17 "Bank
//!   Challan No/DDO Serial Number"; 23 Minor Head "as marked on challan" (none for a book
//!   adjustment).

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::{Decimal, Outcome, Paise, Rate};
use ledgerly_tds::statement::{
    AbroadRow, GovernmentCategory, GovernmentHeader, ResponsiblePerson, RowReason,
    StatementChallan, StatementForm, StatementHeader, StatementRow, write_statement,
};
use time::macros::date;

fn header(form: StatementForm, year: i32, government: GovernmentHeader) -> StatementHeader {
    StatementHeader {
        form,
        created: date!(2026 - 07 - 20),
        sequence: 1,
        utility: "Ledgerly".into(),
        tan: "MUMA12345B".into(),
        pan: "AAAGA1234F".into(),
        year,
        quarter: 1,
        name: "Divisional Railway Office".into(),
        branch: "Accounts".into(),
        address: vec!["Station Road".into()],
        country: "India".into(),
        state: 19,
        pin: "400001".into(),
        email: "accounts@example.com".into(),
        phone_country: "91".into(),
        phone: "2222222222".into(),
        category: 'K',
        responsible: ResponsiblePerson {
            name: "Ravi Kumar".into(),
            designation: "Accounts Officer".into(),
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
        government: Some(government),
    }
}

/// A Central Government office under the Ministry of Railways (Annexure 3 code 46) that
/// deposits by book entry.
fn central_book_entry() -> GovernmentHeader {
    GovernmentHeader {
        category: GovernmentCategory::Central,
        state: None,
        ministry: Some("46".into()),
        ministry_other: String::new(),
        pao_code: "PAO0012".into(),
        pao_registration: "1234567".into(),
        ddo_code: "DDO0345".into(),
        ddo_registration: "DDOREG0001".into(),
        ain: "1000234".into(),
        book_entry: true,
    }
}

fn row(section: &str, d: time::Date) -> StatementRow {
    StatementRow {
        pan: "AAACB5678K".into(),
        reference: "L17".into(),
        name: "Build Co".into(),
        party_code: "01".into(),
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

/// A transfer voucher (book entry: `bsr_code` holds the Form 24G receipt number 2400118 and
/// `challan_number` the DDO serial number 00061) or a challan, as the header says.
fn challan(rows: Vec<StatementRow>, amount: i64, d: time::Date) -> StatementChallan {
    StatementChallan {
        amount: Paise::new(amount),
        interest: Paise::ZERO,
        fee: Paise::ZERO,
        bsr_code: "2400118".into(),
        challan_number: "00061".into(),
        date: d,
        rows,
        split: None,
    }
}

fn lines(h: &StatementHeader, c: &[StatementChallan]) -> Vec<String> {
    match write_statement(h, c) {
        Ok(Outcome::Value(text)) => text
            .split("\r\n")
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect(),
        other => panic!("expected a file, got {other:?}"),
    }
}

fn refusal(h: &StatementHeader, c: &[StatementChallan]) -> String {
    match write_statement(h, c) {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// Field `n` (the format's Sr. No.) of a record line.
fn field(line: &str, n: usize) -> &str {
    line.split('^')
        .nth(n - 1)
        .unwrap_or_else(|| panic!("no field {n} in {line}"))
}

/// The fields `ns` of a record line, in order.
fn fields<'a>(line: &'a str, ns: &[usize]) -> Vec<&'a str> {
    ns.iter().map(|n| field(line, *n)).collect()
}

#[test]
fn a_central_government_office_by_book_entry_writes_its_header_and_transfer_voucher() {
    let d = date!(2025 - 05 - 10);
    for form in [StatementForm::Form26Q, StatementForm::Form27EQ] {
        let section = if form == StatementForm::Form26Q {
            "94C"
        } else {
            "E"
        };
        let h = header(form, 2025, central_book_entry());
        let got = lines(&h, &[challan(vec![row(section, d)], 200_000, d)]);
        let (bh, cd) = (&got[1], &got[2]);
        assert_eq!(
            fields(bh, &[32, 54, 55, 56, 57, 58, 60, 61, 68]),
            [
                "A",
                "",
                "PAO0012",
                "DDO0345",
                "46",
                "",
                "1234567",
                "DDOREG0001",
                "1000234"
            ],
            "{form:?}"
        );
        assert_eq!(
            fields(cd, &[12, 14, 16, 18, 37, 40]),
            // The last day of the month (corrected in round s111; FVU 1.2 and 9.5, T_FV_3157).
            ["", "00061", "2400118", "31052025", "Y", ""],
            "{form:?}"
        );
    }
}

#[test]
fn a_state_government_office_with_a_challan_names_its_state_and_no_ministry_or_ain() {
    let d = date!(2025 - 05 - 10);
    let g = GovernmentHeader {
        category: GovernmentCategory::State,
        state: Some(19),
        // Given, but field 57 takes no value for a State Government.
        ministry: Some("11".into()),
        pao_code: String::new(),
        ddo_code: String::new(),
        book_entry: false,
        ..central_book_entry()
    };
    let h = header(StatementForm::Form26Q, 2025, g);
    let got = lines(&h, &[challan(vec![row("94C", d)], 200_000, d)]);
    let (bh, cd) = (&got[1], &got[2]);
    assert_eq!(
        fields(bh, &[32, 54, 55, 56, 57, 68]),
        ["S", "19", "", "", "", ""]
    );
    assert_eq!(
        fields(cd, &[12, 14, 16, 37, 40]),
        ["00061", "", "2400118", "N", "200"]
    );
}

#[test]
fn a_statutory_body_of_a_state_writes_its_ministry_when_given_and_ministry_99_its_name() {
    let d = date!(2025 - 05 - 10);
    let g = GovernmentHeader {
        category: GovernmentCategory::StatutoryState,
        state: Some(19),
        ministry: Some("99".into()),
        ministry_other: "Urban Transport".into(),
        book_entry: true,
        ..central_book_entry()
    };
    let h = header(StatementForm::Form26Q, 2025, g);
    let got = lines(&h, &[challan(vec![row("94C", d)], 200_000, d)]);
    // E; State 19; ministry 99 and its name; no AIN, as E is neither A nor S.
    assert_eq!(
        fields(&got[1], &[32, 54, 57, 58, 68]),
        ["E", "19", "99", "Urban Transport", ""]
    );
}

#[test]
fn a_government_office_missing_a_field_its_category_needs_is_refused() {
    let d = date!(2025 - 05 - 10);
    let c = [challan(vec![row("94C", d)], 200_000, d)];
    let form = StatementForm::Form26Q;
    let cases: [(GovernmentHeader, &str); 7] = [
        (
            GovernmentHeader {
                ministry: None,
                ..central_book_entry()
            },
            "field 57",
        ),
        (
            GovernmentHeader {
                ain: String::new(),
                ..central_book_entry()
            },
            "AIN",
        ),
        (
            GovernmentHeader {
                pao_code: String::new(),
                ..central_book_entry()
            },
            "PAO code",
        ),
        (
            GovernmentHeader {
                category: GovernmentCategory::LocalState,
                state: None,
                ..central_book_entry()
            },
            "field 54",
        ),
        (
            GovernmentHeader {
                ministry: Some("58".into()),
                ..central_book_entry()
            },
            "not a ministry code",
        ),
        (
            GovernmentHeader {
                ministry: Some("99".into()),
                ..central_book_entry()
            },
            "Ministry name",
        ),
        (
            GovernmentHeader {
                pao_registration: "12A".into(),
                ..central_book_entry()
            },
            "digits only",
        ),
    ];
    for (g, why) in cases {
        let reason = refusal(&header(form, 2025, g), &c);
        assert!(reason.contains(why), "{why}: {reason}");
    }
}

#[test]
fn a_government_office_by_book_entry_needs_the_receipt_and_serial_numbers() {
    let d = date!(2025 - 05 - 10);
    let h = header(StatementForm::Form26Q, 2025, central_book_entry());
    let mut c = challan(vec![row("94C", d)], 200_000, d);
    c.bsr_code = String::new();
    assert!(refusal(&h, &[c.clone()]).contains("Form 24G receipt number"));
    c.bsr_code = "2400118".into();
    c.challan_number = String::new();
    assert!(refusal(&h, &[c]).contains("DDO serial number"));
}

#[test]
fn form_138_by_book_entry_writes_the_government_fields() {
    // Round s111: Form 138's Q1 to Q3 format (version 1.2, read 2026-12-25) was read, so the
    // refusal this test held is now the record. Batch header 32 Annexure 4 A; 54 no State for A;
    // 55, 56, 60, 61 fillers; 57 ministry 46; 68 the AIN. Challan 13 B, 23 no minor head.
    let d = date!(2026 - 05 - 10);
    let h = header(StatementForm::Form138, 2026, central_book_entry());
    let got = lines(&h, &[challan(vec![row("1003", d)], 200_000, d)]);
    assert_eq!(
        fields(&got[1], &[5, 32, 54, 55, 56, 57, 60, 61, 68]),
        ["138", "A", "", "", "", "46", "", "", "1000234"]
    );
    assert_eq!(fields(&got[2], &[13, 23]), ["B", ""]);
    assert_eq!(fields(&got[3], &[15]), ["1003"]);
}

#[test]
fn form_144_by_book_adjustment_writes_mode_b_and_no_pao_or_ddo_fields() {
    let d = date!(2026 - 05 - 10);
    let h = header(StatementForm::Form144, 2026, central_book_entry());
    let r = StatementRow {
        pan: "AAAFB5678K".into(),
        party_code: "7".into(),
        tax: Paise::new(3_120_000),
        rate: Rate(Decimal::from(30)),
        abroad: Some(AbroadRow {
            income_tax: Paise::new(3_000_000),
            surcharge: Paise::ZERO,
            cess: Paise::new(120_000),
            country: "264".into(),
            remittance: "99".into(),
            grossed_up: false,
            file_rate: Some(Rate(Decimal::from(30))),
        }),
        ..row("1057", d)
    };
    let got = lines(&h, &[challan(vec![r], 3_120_000, d)]);
    let (bh, cd) = (&got[1], &got[2]);
    assert_eq!(
        fields(bh, &[32, 54, 55, 56, 57, 60, 61, 68]),
        ["A", "", "", "", "46", "", "", "1000234"]
    );
    assert_eq!(
        fields(cd, &[13, 15, 17, 19, 23]),
        // The last day of the month (corrected in round s111; FVU 1.2 and 9.5, T_FV_3157).
        ["B", "2400118", "00061", "31052026", ""]
    );
}
