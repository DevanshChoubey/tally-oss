//! Round s66: the statement file of a Government office in Forms 140 and 143 (tax year 2026-27
//! on).
//!
//! Provenance: every expected field is derived by hand from Protean's published file formats,
//! linked from <https://tinpan.proteantech.in/downloads/e-tds/eTDS-download-regular.html> (read
//! 2026-12-09) as "File Format for Form Number 140 Q1 to Q4 Version 1.2" and "... 143 ...
//! Version 1.2" (`Form Number 140 - 26Q - Q1 to Q4_22072026.xlsx`, `Form Number 143-27EQ - Q1
//! to Q4_22072026.xlsx`; their sheets' titles still say "Version 1.1"), sheets `File Format_R`
//! and `FIleformat_R`. Our engine's output is never copied.
//!
//! * Batch header field 32, Annexure 4: A Central Government, S State Government, D/E statutory
//!   body, G/H autonomous body, L/N local authority (the same codes as Forms 26Q and 144).
//! * Field 54 State Name, Annexure 5: "Mandatory if deductor type is State Govt. (code S),
//!   Statutory body - State Govt. (code E), Autonomous body - State Govt. code H) and Local
//!   Authority - State Govt. (code N). For other deductor category no value should be provided."
//! * Fields 55, 56, 60 and 61 are "Filler 5" to "Filler 8": "No value should be specified". The
//!   PAO and DDO codes and registration numbers of Forms 26Q and 27EQ have no field here.
//! * Field 57 Ministry Name, Annexure 3 (01 to 57, 99 Others): mandatory for A, D and G;
//!   optional for E, H, L and N; "For other deductor type no value should be provided". Field
//!   58: the name when the code is 99.
//! * Field 68 AIN (CHAR 7): "Mandatory to mention value only in case the deductor category is
//!   Central Govt. or State Govt. and mode of deposit of TDS/TCS is through 'Book Entry'". The
//!   remark goes on "i.e., value in the field no. 37 of challan/ transfer voucher details is
//!   Y", words kept from Form 26Q: in these forms the challan record has 30 fields and the mode
//!   is field 13, B for a book adjustment.
//! * Challan detail: 13 "Allowed values C or B. If Transfer Voucher Number is provided this is
//!   mandatory and only allowed value is 'B'. If Bank Challan Number is provided, then mention
//!   value as C"; 15 "BSR Code/ Form 24G Receipt Number ... Book Adjustment: Quote seven digit
//!   receipt number provided by AO"; 17 "Bank Challan No/DDO Serial Number ... DDO Serial Number
//!   if value in column G is B"; 23 Minor Head "as marked on challan" (none for a book
//!   adjustment).
//!
//! Observed: Protean's sample files for the two forms (`140RQ1.txt` and `143.txt`, linked from
//! the same page, read 2026-12-09) are each a State Government (field 32 `S`) of State code
//! `04` in field 54, depositing by book adjustment (challan field 13 `B`, a seven-digit receipt
//! number in field 15, no minor head in 23), in records of 72 (batch header) and 30 (challan)
//! fields; the Form 140 sample's AIN is in field 68. Its other values are illustrations and are
//! not used here.

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::{Decimal, Outcome, Paise, Rate};
use ledgerly_tds::statement::{
    GovernmentCategory, GovernmentHeader, ResponsiblePerson, RowReason, StatementChallan,
    StatementForm, StatementHeader, StatementRow, write_statement,
};
use time::macros::date;

fn header(form: StatementForm, government: GovernmentHeader) -> StatementHeader {
    StatementHeader {
        form,
        created: date!(2026 - 07 - 20),
        sequence: 1,
        utility: "Ledgerly".into(),
        tan: "MUMA12345B".into(),
        pan: "AAAGA1234F".into(),
        year: 2026,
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
/// deposits by book entry. Its PAO and DDO details are given but have no field in these forms.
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

/// A State Government office of Assam (Annexure 5 code 04, as in Protean's samples) that
/// deposits by book entry.
fn assam_book_entry() -> GovernmentHeader {
    GovernmentHeader {
        category: GovernmentCategory::State,
        state: Some(4),
        ministry: None,
        pao_code: String::new(),
        pao_registration: String::new(),
        ddo_code: String::new(),
        ddo_registration: String::new(),
        ..central_book_entry()
    }
}

/// A Form 140 row (section code 1024) or a Form 143 row (1073), as the statement tests of
/// rounds s62 and s63 use them.
fn row(form: StatementForm, d: time::Date) -> StatementRow {
    StatementRow {
        pan: "AAACB5678K".into(),
        reference: "L17".into(),
        name: "Build Co".into(),
        party_code: "01".into(),
        section_code: if form == StatementForm::Form143 {
            "1073".into()
        } else {
            "1024".into()
        },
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
fn challan(form: StatementForm, d: time::Date) -> StatementChallan {
    StatementChallan {
        amount: Paise::new(200_000),
        interest: Paise::ZERO,
        fee: Paise::ZERO,
        bsr_code: "2400118".into(),
        challan_number: "00061".into(),
        date: d,
        rows: vec![row(form, d)],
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

const FORMS: [StatementForm; 2] = [StatementForm::Form140, StatementForm::Form143];

#[test]
fn a_central_government_office_by_book_entry_writes_its_header_and_book_adjustment() {
    let d = date!(2026 - 05 - 10);
    for form in FORMS {
        let h = header(form, central_book_entry());
        let got = lines(&h, &[challan(form, d)]);
        let (bh, cd) = (&got[1], &got[2]);
        assert_eq!(bh.split('^').count(), 72, "{form:?}");
        assert_eq!(cd.split('^').count(), 30, "{form:?}");
        // 32 category A; 54 no State; 55, 56, 60, 61 fillers; 57 ministry 46; 58 none; 68 AIN.
        assert_eq!(
            fields(bh, &[5, 32, 54, 55, 56, 57, 58, 60, 61, 68]),
            [form.number(), "A", "", "", "", "46", "", "", "", "1000234"],
            "{form:?}"
        );
        // 13 mode B; 15 Form 24G receipt number; 17 DDO serial number; 19 date; 23 no minor head.
        assert_eq!(
            fields(cd, &[13, 15, 17, 19, 23]),
            // The last day of the month (corrected in round s111; FVU 1.2 and 9.5, T_FV_3157).
            ["B", "2400118", "00061", "31052026", ""],
            "{form:?}"
        );
    }
}

#[test]
fn a_state_government_office_by_book_entry_writes_its_state_code_as_in_protean_samples() {
    let d = date!(2026 - 05 - 10);
    for form in FORMS {
        let h = header(form, assam_book_entry());
        let got = lines(&h, &[challan(form, d)]);
        let (bh, cd) = (&got[1], &got[2]);
        assert_eq!(
            fields(bh, &[32, 54, 57, 58, 68]),
            ["S", "04", "", "", "1000234"],
            "{form:?}"
        );
        assert_eq!(fields(cd, &[13, 15, 23]), ["B", "2400118", ""], "{form:?}");
    }
}

#[test]
fn a_state_government_office_with_a_challan_writes_mode_c_its_minor_head_and_no_ain() {
    let d = date!(2026 - 05 - 10);
    for form in FORMS {
        let g = GovernmentHeader {
            book_entry: false,
            // Given, but field 57 takes no value for a State Government.
            ministry: Some("11".into()),
            ..assam_book_entry()
        };
        let h = header(form, g);
        let got = lines(&h, &[challan(form, d)]);
        let (bh, cd) = (&got[1], &got[2]);
        assert_eq!(
            fields(bh, &[32, 54, 57, 68]),
            ["S", "04", "", ""],
            "{form:?}"
        );
        assert_eq!(
            fields(cd, &[13, 15, 17, 23]),
            ["C", "2400118", "00061", "200"],
            "{form:?}"
        );
    }
}

#[test]
fn a_central_government_office_without_pao_or_ddo_codes_is_written() {
    // Forms 26Q, 27Q and 27EQ refuse a Central Government office without them (round s62);
    // these forms have no field for them.
    let d = date!(2026 - 05 - 10);
    for form in FORMS {
        let g = GovernmentHeader {
            pao_code: String::new(),
            ddo_code: String::new(),
            ..central_book_entry()
        };
        let got = lines(&header(form, g), &[challan(form, d)]);
        assert_eq!(fields(&got[1], &[55, 56]), ["", ""], "{form:?}");
    }
}

#[test]
fn a_government_office_missing_a_field_its_category_needs_is_refused() {
    let d = date!(2026 - 05 - 10);
    for form in FORMS {
        let cases = [
            (
                GovernmentHeader {
                    ministry: None,
                    ..central_book_entry()
                },
                "ministry code",
            ),
            (
                GovernmentHeader {
                    state: None,
                    ..assam_book_entry()
                },
                "State of a State Government office",
            ),
            (
                GovernmentHeader {
                    ain: String::new(),
                    ..assam_book_entry()
                },
                "AIN",
            ),
            (
                GovernmentHeader {
                    ministry: Some("99".into()),
                    ..central_book_entry()
                },
                "Ministry name (Others)",
            ),
        ];
        for (g, why) in cases {
            let reason = refusal(&header(form, g), &[challan(form, d)]);
            assert!(reason.contains(why), "{form:?} {why}: {reason}");
        }
        let mut c = challan(form, d);
        c.bsr_code = String::new();
        let reason = refusal(&header(form, central_book_entry()), &[c]);
        assert!(reason.contains("Form 24G receipt number"), "{reason}");
    }
}

#[test]
fn a_book_adjustment_without_its_ddo_serial_number_is_refused() {
    // Challan field 17 is marked optional, and Protean's two samples leave it empty, but its
    // remark reads "DDO Serial Number if value in column G is B. Applicable to both Govt and
    // Non Govt, Non-Nil statements": the number the Accounts Officer gives with the Form 24G
    // receipt is asked, as for Form 144 (round s62), never left out.
    let d = date!(2026 - 05 - 10);
    for form in FORMS {
        let mut c = challan(form, d);
        c.challan_number = String::new();
        let reason = refusal(&header(form, central_book_entry()), &[c]);
        assert!(reason.contains("DDO serial number"), "{form:?}: {reason}");
    }
}
