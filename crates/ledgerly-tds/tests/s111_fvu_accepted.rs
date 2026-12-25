//! Statement files the official File Validation Utility passed, but for three numbers (round s111).
//!
//! Provenance: `observed`. Protean's TDS/TCS File Validation Utility (FVU), version 1.2 for Tax
//! Year 2026-27 onwards and version 9.5 for FY 2010-11 to 2025-26, downloaded from
//! <https://tinpan.proteantech.in/downloads/e-tds/eTDS-download-regular.html>, was run on
//! 2026-12-25 on twelve files. It wrote the `.fvu` upload file and the statistics report for each,
//! with no error. A changed section code in one of them was refused, so it does read the rows.
//!
//! **The files under `s111_fvu/` are not themselves the files that were run.** The utility refuses
//! an invented TAN (T-FV-1010), Accounts Office number (T-FV-2226) and Form 24G receipt number
//! (T-FV-3149), so the files run held those of Protean's published sample files there. Here those
//! three fields hold invented numbers (file header field 8 and batch header 13; batch header 68;
//! challan field 16, or 15 under the 2025 Act). A script compared each pair on 2026-12-25: every
//! other byte is the same. The files here would be refused for those three numbers.
//!
//! The utility will not finish a statement with a bank challan without the `.csi` file of a
//! portal sign-in (T-FV-1041), and leaves the rows under bank challans unread. So the deductor
//! here is a State Government office that deposits by book entry, which needs no such file, and
//! rows with no tax are also tried under an ordinary company. An ordinary company's statement with
//! a bank challan was **not** passed end to end.
//!
//! The files stand for the format, not for the figures: the amounts are the inputs of each case,
//! by hand, 2% of 100000 being 2000 and so on. All names and numbers are invented.
#![allow(clippy::panic, reason = "a test fails by panicking")]
#![allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "one coherent table of cases, one row of the statement after another"
)]

use ledgerly_core::{Date, Decimal, Outcome, Paise, Rate};
use ledgerly_tds::statement::{
    AbroadRow, ChallanSplit, GovernmentCategory, GovernmentHeader, ResponsiblePerson, RowReason,
    StatementChallan, StatementForm, StatementHeader, StatementRow, statement_file_name,
    write_statement_with_nil,
};
use time::Month::{April, July, June, May};
use time::macros::date;

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn header(form: StatementForm, year: i32, quarter: u8, created: Date) -> StatementHeader {
    StatementHeader {
        form,
        created,
        sequence: 1,
        utility: "Ledgerly".into(),
        tan: "MUMA12345B".into(),
        pan: "AAACA1234F".into(),
        year,
        quarter,
        name: "Asha Traders Pvt Ltd".into(),
        branch: "Head office".into(),
        address: vec!["12 Market Road".into(), "Fort".into()],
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

/// `amount` and `tax` in rupees, `rate` in ten-thousandths of a percent.
fn row(
    name: &str,
    section: &str,
    code: &str,
    d: Date,
    amount: i64,
    tax: i64,
    rate: i64,
) -> StatementRow {
    StatementRow {
        pan: "AAACB5678K".into(),
        reference: "17".into(),
        name: name.into(),
        party_code: code.into(),
        section_code: section.into(),
        date: d,
        amount: rs(amount),
        tax: rs(tax),
        tax_date: d,
        rate: Rate(Decimal::new(rate, 4)),
        reason: RowReason::None,
        certificate: None,
        non_resident: false,
        permanent_establishment: None,
        collected_split: None,
        opted_out: false,
        abroad: None,
    }
}

fn no_pan(mut r: StatementRow, reference: &str) -> StatementRow {
    r.pan = "PANNOTAVBL".into();
    r.reference = reference.into();
    r.reason = RowReason::NoPan;
    r
}

fn certificate(mut r: StatementRow, number: &str) -> StatementRow {
    r.reason = RowReason::Certificate;
    r.certificate = Some(number.into());
    r
}

fn because(mut r: StatementRow, reason: RowReason) -> StatementRow {
    r.reason = reason;
    r
}

fn person(mut r: StatementRow) -> StatementRow {
    r.pan = "ABCPM4321Q".into();
    r
}

fn challan(
    serial: &str,
    d: Date,
    amount: i64,
    interest: i64,
    fee: i64,
    rows: Vec<StatementRow>,
) -> StatementChallan {
    StatementChallan {
        amount: rs(amount),
        interest: rs(interest),
        fee: rs(fee),
        bsr_code: "0510308".into(),
        challan_number: serial.into(),
        date: d,
        rows,
        split: None,
    }
}

fn abroad(
    mut r: StatementRow,
    it: i64,
    sc: i64,
    cess: i64,
    country: &str,
    nature: &str,
    file_rate: i64,
) -> StatementRow {
    r.abroad = Some(AbroadRow {
        income_tax: rs(it),
        surcharge: rs(sc),
        cess: rs(cess),
        country: country.into(),
        remittance: nature.into(),
        grossed_up: false,
        file_rate: Some(Rate(Decimal::new(file_rate, 4))),
    });
    r
}

/// An invented Form 24G receipt number.
const RECEIPT: &str = "2400118";

fn month_end(d: Date) -> Date {
    match d.replace_day(d.month().length(d.year())) {
        Ok(d) => d,
        Err(e) => panic!("{e}"),
    }
}

type Case = (
    &'static str,
    StatementHeader,
    Vec<StatementChallan>,
    Vec<StatementRow>,
);

/// The resident TDS rows both Form 26Q and Form 140 carry, by section code, then the nil rows.
fn resident_rows(
    c: [&str; 6],
    cert: &str,
    no_tax_cert: &str,
    y: i32,
) -> (Vec<StatementChallan>, Vec<StatementRow>) {
    let day = |m, d| match Date::from_calendar_date(y, m, d) {
        Ok(d) => d,
        Err(e) => panic!("{e}"),
    };
    let first = challan(
        "12345",
        day(May, 6),
        8_000,
        120,
        0,
        vec![
            row(
                "Build Co",
                c[0],
                "1",
                day(April, 10),
                100_000,
                2_000,
                20_000,
            ),
            person(row(
                "Meena Works",
                c[1],
                "2",
                day(April, 12),
                50_000,
                500,
                10_000,
            )),
            no_pan(
                row(
                    "Cash Contractor",
                    c[0],
                    "2",
                    day(April, 15),
                    25_000,
                    5_000,
                    200_000,
                ),
                "19",
            ),
            certificate(
                row(
                    "Lower Rate Ltd",
                    c[0],
                    "1",
                    day(April, 20),
                    50_000,
                    500,
                    10_000,
                ),
                cert,
            ),
        ],
    );
    let second = challan(
        "678",
        day(July, 25),
        15_700,
        471,
        200,
        vec![
            row(
                "Counsel & Co, Advocates",
                c[2],
                "1",
                day(June, 5),
                100_000,
                10_000,
                100_000,
            ),
            row(
                "Fix-It Tech",
                c[3],
                "1",
                day(June, 6),
                100_000,
                2_000,
                20_000,
            ),
            row(
                "Broker's Desk",
                c[4],
                "1",
                day(June, 7),
                100_000,
                2_000,
                20_000,
            ),
            row(
                "Lender Bank",
                c[5],
                "1",
                day(June, 30),
                17_000,
                1_700,
                100_000,
            ),
        ],
    );
    let nil = vec![
        because(
            person(row("Highway Lorry", c[1], "2", day(May, 2), 90_000, 0, 0)),
            RowReason::Transporter,
        ),
        certificate(
            row("Nil Certificate Ltd", c[0], "1", day(May, 3), 70_000, 0, 0),
            no_tax_cert,
        ),
    ];
    (vec![first, second], nil)
}

fn government(category: GovernmentCategory, book_entry: bool) -> GovernmentHeader {
    GovernmentHeader {
        category,
        state: Some(19),
        ministry: None,
        ministry_other: String::new(),
        pao_code: "PAO1".into(),
        pao_registration: String::new(),
        ddo_code: "DDO1".into(),
        ddo_registration: String::new(),
        ain: "1000234".into(),
        book_entry,
    }
}

fn cases() -> Vec<Case> {
    let mut out: Vec<Case> = Vec::new();
    let y25 = date!(2026 - 07 - 20);
    let y26 = date!(2026 - 08 - 20);
    let (c, n) = resident_rows(
        ["94C", "94C", "4JB", "4JA", "94H", "94A"],
        "ABCDE12345",
        "FGHIJ67890",
        2025,
    );
    out.push((
        "26Q",
        header(StatementForm::Form26Q, 2025, 1, y25),
        c.clone(),
        n.clone(),
    ));
    out.push((
        "26Qnil",
        header(StatementForm::Form26Q, 2025, 1, y25),
        vec![],
        n,
    ));
    let mut old = header(StatementForm::Form26Q, 2024, 2, y25);
    old.address_changed = true;
    old.gstin = Some("27AAACA1234F1Z5".into());
    out.push((
        "26QU",
        old,
        vec![challan(
            "1",
            date!(2024 - 08 - 07),
            5_100,
            0,
            0,
            vec![
                because(
                    row(
                        "Late Filer Ltd",
                        "94C",
                        "1",
                        date!(2024 - 07 - 10),
                        100_000,
                        5_000,
                        50_000,
                    ),
                    RowReason::NonFiler,
                ),
                row(
                    "Goods Seller Ltd",
                    "94Q",
                    "1",
                    date!(2024 - 07 - 11),
                    100_000,
                    100,
                    1_000,
                ),
            ],
        )],
        vec![],
    ));
    let (c, n) = resident_rows(
        ["1024", "1023", "1027", "1026", "1006", "1022"],
        "ABCDE1234567890",
        "FGHIJ6789012345",
        2026,
    );
    out.push((
        "140",
        header(StatementForm::Form140, 2026, 1, y26),
        c,
        n.clone(),
    ));
    out.push((
        "140nil",
        header(StatementForm::Form140, 2026, 1, y26),
        vec![],
        n,
    ));
    // Rent, perquisite, goods.
    out.push((
        "140b",
        header(StatementForm::Form140, 2026, 1, y26),
        vec![challan(
            "9",
            date!(2026 - 07 - 07),
            22_100,
            0,
            0,
            vec![
                row(
                    "Landlord Ltd",
                    "1009",
                    "",
                    date!(2026 - 06 - 01),
                    100_000,
                    10_000,
                    100_000,
                ),
                row(
                    "Crane Hire Ltd",
                    "1008",
                    "",
                    date!(2026 - 06 - 01),
                    100_000,
                    2_000,
                    20_000,
                ),
                row(
                    "Dealer Ltd",
                    "1033",
                    "",
                    date!(2026 - 06 - 02),
                    100_000,
                    10_000,
                    100_000,
                ),
                row(
                    "Mill Ltd",
                    "1031",
                    "",
                    date!(2026 - 06 - 03),
                    100_000,
                    100,
                    1_000,
                ),
            ],
        )],
        vec![],
    ));
    // TCS.
    let tcs = |a: &str, b: &str, cert: &str, codes: [&str; 2], y: i32| {
        let d = |m, d| match Date::from_calendar_date(y, m, d) {
            Ok(d) => d,
            Err(e) => panic!("{e}"),
        };
        let mut nr = row(
            "Dubai Scrap FZE",
            a,
            codes[0],
            d(April, 9),
            100_000,
            1_000,
            10_000,
        );
        nr.non_resident = true;
        nr.permanent_establishment = Some(false);
        nr.collected_split = Some(ChallanSplit {
            income_tax: rs(1_000),
            surcharge: Paise::ZERO,
            cess: Paise::ZERO,
        });
        let mut opt = person(row(
            "Meena Works",
            b,
            codes[1],
            d(May, 4),
            100_000,
            2_000,
            20_000,
        ));
        opt.opted_out = true;
        let mut first = challan(
            "33",
            d(June, 7),
            6_000,
            60,
            0,
            vec![
                row(
                    "Third Buyer Ltd",
                    a,
                    codes[0],
                    d(May, 3),
                    100_000,
                    1_000,
                    10_000,
                ),
                row(
                    "Fourth Buyer Ltd",
                    a,
                    codes[0],
                    d(June, 3),
                    100_000,
                    1_000,
                    10_000,
                ),
                row(
                    "Scrap Buyer Ltd",
                    a,
                    codes[0],
                    d(May, 3),
                    100_000,
                    1_000,
                    10_000,
                ),
                opt,
                nr,
            ],
        );
        first.split = Some(ChallanSplit {
            income_tax: rs(6_000),
            surcharge: Paise::ZERO,
            cess: Paise::ZERO,
        });
        vec![
            first,
            challan(
                "34",
                d(June, 8),
                6_000,
                0,
                200,
                vec![
                    no_pan(
                        row(
                            "Unknown Buyer",
                            a,
                            codes[1],
                            d(May, 5),
                            100_000,
                            5_000,
                            50_000,
                        ),
                        "22",
                    ),
                    certificate(
                        row(
                            "Lower Collect Ltd",
                            b,
                            codes[0],
                            d(May, 6),
                            100_000,
                            1_000,
                            10_000,
                        ),
                        cert,
                    ),
                ],
            ),
        ]
    };
    out.push((
        "27EQ",
        header(StatementForm::Form27EQ, 2025, 1, y25),
        tcs("E", "F", "ABCDE12345", ["01", "02"], 2025),
        vec![],
    ));
    out.push((
        "143",
        header(StatementForm::Form143, 2026, 1, y26),
        tcs("1073", "1090", "ABCDE1234567890", ["1", "2"], 2026),
        vec![],
    ));
    // Non-residents.
    let nr = |sec: &str, royalty: &str, code: &str, y: i32| {
        let d = |m, d| match Date::from_calendar_date(y, m, d) {
            Ok(d) => d,
            Err(e) => panic!("{e}"),
        };
        let mut c = challan(
            "44",
            d(May, 7),
            41_600,
            0,
            0,
            vec![
                abroad(
                    row(
                        "Software Inc",
                        sec,
                        code,
                        d(April, 9),
                        100_000,
                        20_800,
                        208_000,
                    ),
                    20_000,
                    0,
                    800,
                    "264",
                    royalty,
                    208_000,
                ),
                abroad(
                    row(
                        "Advice GmbH",
                        sec,
                        code,
                        d(April, 10),
                        100_000,
                        20_800,
                        208_000,
                    ),
                    20_000,
                    0,
                    800,
                    "15",
                    "21",
                    208_000,
                ),
            ],
        );
        c.split = Some(ChallanSplit {
            income_tax: rs(40_000),
            surcharge: Paise::ZERO,
            cess: rs(1_600),
        });
        vec![c]
    };
    out.push((
        "27Q",
        header(StatementForm::Form27Q, 2025, 1, y25),
        nr("195", "49", "01", 2025),
        vec![],
    ));
    out.push((
        "144",
        header(StatementForm::Form144, 2026, 1, y26),
        nr("1057", "49", "1", 2026),
        vec![],
    ));
    // Government offices.
    let mut g = header(StatementForm::Form26Q, 2025, 1, y25);
    g.government = Some(GovernmentHeader {
        ministry: Some("23".into()),
        ..government(GovernmentCategory::Central, true)
    });
    let mut b = challan(
        "00012",
        date!(2025 - 04 - 30),
        2_000,
        0,
        0,
        vec![row(
            "Build Co",
            "94C",
            "1",
            date!(2025 - 04 - 10),
            100_000,
            2_000,
            20_000,
        )],
    );
    b.bsr_code = RECEIPT.into();
    out.push(("26QgovA", g, vec![b], vec![]));
    let mut g = header(StatementForm::Form140, 2026, 1, y26);
    g.government = Some(GovernmentHeader {
        category: GovernmentCategory::Central,
        ministry: Some("23".into()),
        ..government(GovernmentCategory::Central, true)
    });
    let mut b = challan(
        "00012",
        date!(2026 - 04 - 30),
        2_000,
        0,
        0,
        vec![row(
            "Build Co",
            "1024",
            "",
            date!(2026 - 04 - 10),
            100_000,
            2_000,
            20_000,
        )],
    );
    b.bsr_code = RECEIPT.into();
    out.push(("140govA", g, vec![b], vec![]));
    // The same rows deposited by book entry (a State Government office), which the utility reads
    // to the end without a challan file.
    let plain = out.clone();
    for (name, h, c, n) in plain {
        if h.government.is_some() || c.is_empty() {
            continue;
        }
        let mut h = h;
        h.government = Some(government(GovernmentCategory::State, true));
        let c: Vec<StatementChallan> = c
            .into_iter()
            .map(|mut c| {
                c.bsr_code = RECEIPT.into();
                c.challan_number = format!("{:0>5}", c.challan_number);
                c.date = month_end(c.date);
                c
            })
            .collect();
        out.push((name, h, c, n));
    }
    // Only what the utility read to the end (with its sample numbers).
    out.retain(|(_, h, c, _)| c.is_empty() || h.government.as_ref().is_some_and(|g| g.book_entry));
    out
}

fn written(h: &StatementHeader, c: &[StatementChallan], n: &[StatementRow]) -> String {
    match write_statement_with_nil(h, c, n) {
        Ok(Outcome::Value(t)) => t,
        other => panic!("expected a file, got {other:?}"),
    }
}

fn refusal(h: &StatementHeader, c: &[StatementChallan], n: &[StatementRow]) -> String {
    match write_statement_with_nil(h, c, n) {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn case(name: &str) -> Case {
    match cases()
        .into_iter()
        .find(|c| c.0 == name && (c.2.is_empty() || c.1.government.is_some()))
    {
        Some(c) => c,
        None => panic!("no case {name}"),
    }
}

/// The files as the utility passed them but for the TAN, office and receipt numbers, by case.
const PASSED: [(&str, &str); 12] = [
    ("26Q", include_str!("s111_fvu/26Q.txt")),
    ("26Qnil", include_str!("s111_fvu/26Qnil.txt")),
    ("26QU", include_str!("s111_fvu/26QU.txt")),
    ("26QgovA", include_str!("s111_fvu/26QgovA.txt")),
    ("27EQ", include_str!("s111_fvu/27EQ.txt")),
    ("27Q", include_str!("s111_fvu/27Q.txt")),
    ("140", include_str!("s111_fvu/140.txt")),
    ("140nil", include_str!("s111_fvu/140nil.txt")),
    ("140b", include_str!("s111_fvu/140b.txt")),
    ("140govA", include_str!("s111_fvu/140govA.txt")),
    ("143", include_str!("s111_fvu/143.txt")),
    ("144", include_str!("s111_fvu/144.txt")),
];

#[test]
fn the_files_the_utility_passed_but_for_three_numbers_are_still_written() {
    let mut names: Vec<&str> = cases().iter().map(|c| c.0).collect();
    names.sort_unstable();
    let mut listed: Vec<&str> = PASSED.iter().map(|a| a.0).collect();
    listed.sort_unstable();
    assert_eq!(names, listed);
    for (name, passed) in PASSED {
        let (_, h, c, n) = case(name);
        let text = written(&h, &c, &n);
        assert!(text.lines().count() > 3 && text.ends_with("\r\n"), "{name}");
        assert_eq!(
            text.replace("\r\n", "\n"),
            passed.replace("\r\n", "\n"),
            "{name}"
        );
    }
}

/// The utility: "Invalid Input File Name. Length of Input File Name cannot be more than 12
/// characters (including extension)". Its "Read me" allows no special characters.
#[test]
fn the_suggested_name_is_one_the_utility_opens() {
    assert_eq!(
        statement_file_name(StatementForm::Form27EQ, 2025, 4),
        "27EQQ425.txt"
    );
    assert_eq!(
        statement_file_name(StatementForm::Form140, 2026, 1),
        "140Q126.txt"
    );
    for form in [
        StatementForm::Form26Q,
        StatementForm::Form27Q,
        StatementForm::Form27EQ,
        StatementForm::Form138,
        StatementForm::Form140,
        StatementForm::Form143,
        StatementForm::Form144,
    ] {
        let name = statement_file_name(form, 2009, 3);
        assert!(name.len() <= 12, "{name}");
        assert!(
            name.trim_end_matches(".txt")
                .bytes()
                .all(|b| b.is_ascii_alphanumeric()),
            "{name}"
        );
    }
}

/// General note 1, "File should be generated in ASCII Format"; the utility answers a Hindi
/// deductor name with T-FV-2035, "Valid Name of Employer / Deductor / Collector must be provided".
#[test]
fn a_name_in_another_script_or_with_a_control_character_is_refused() {
    let (_, h, c, n) = case("140");
    for bad in [
        "\u{906}\u{936}\u{93e}",
        "Caf\u{e9} Ltd",
        "Asha\tTraders",
        "A^B",
        "A\nB",
    ] {
        let mut h2 = h.clone();
        h2.name = bad.into();
        assert!(
            refusal(&h2, &c, &n).starts_with("Name of the deductor"),
            "{bad:?}"
        );
        let mut c2 = c.clone();
        c2[0].rows[0].name = bad.into();
        assert!(
            refusal(&h, &c2, &n).starts_with("Name of the party"),
            "{bad:?}"
        );
    }
}

/// T-FV-2232: "Please provide valid 15 digit Receipt Number (i.e. 15 digit Token Number)".
#[test]
fn the_previous_token_number_has_fifteen_digits() {
    let (_, mut h, c, n) = case("140");
    h.earlier_regular = true;
    for bad in ["12345678901234", "1234567890123456", "12345678901234A", ""] {
        h.previous_token = Some(bad.into());
        assert!(refusal(&h, &c, &n).contains("15 digits"), "{bad}");
    }
    h.previous_token = Some("123456789012345".into());
    assert!(written(&h, &c, &n).contains("^140^^^^123456789012345^"));
}

/// `T_FV_3157`: a transfer voucher's date "must be last date of the month".
#[test]
fn a_transfer_voucher_is_dated_the_last_day_of_its_month() {
    for (name, at) in [("26Q", 17), ("140", 18)] {
        let (_, h, mut c, n) = case(name);
        let want = written(&h, &c, &n);
        for ch in &mut c {
            ch.date = match ch.date.replace_day(3) {
                Ok(d) => d,
                Err(e) => panic!("{e}"),
            };
        }
        assert_eq!(written(&h, &c, &n), want, "{name}");
        let cd = want.split("\r\n").nth(2).and_then(|l| l.split('^').nth(at));
        assert!(
            cd.is_some_and(|d| d.starts_with("31") || d.starts_with("30")),
            "{cd:?}"
        );
        // "No date should be a future date".
        let mut early = h;
        early.created = c[0].date;
        assert!(
            refusal(&early, &c, &n).contains("has not come yet"),
            "{name}"
        );
    }
}
