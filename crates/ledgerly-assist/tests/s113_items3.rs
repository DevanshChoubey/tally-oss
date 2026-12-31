//! Round s113, third part: what the values of real photographs showed.
//!
//! provenance: derived. The faults are ones met on real photographs; every item, code and figure
//! is invented and drawn here, and the products are worked out beside them.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_assist::DraftItem;
use ledgerly_assist::ocr::{OcrLine, OcrOutput, OcrReading, read_bill};
use ledgerly_core::Decimal;
use ledgerly_model::Masters;

/// Rows of cells `(text, x, width)`, 60 apart, as a picture is read: nothing has a confidence.
fn read(rows: &[&[(&str, u32, u32)]]) -> OcrReading {
    let mut lines = Vec::new();
    for (n, row) in (0_u32..).zip(rows) {
        for (text, x, width) in *row {
            lines.push(OcrLine {
                page: 1,
                text: (*text).to_owned(),
                bbox: [*x, 100 + 60 * n, *width, 30],
                confidence_permille: 0,
                tilt_permille: Some(0),
            });
        }
    }
    let ocr = OcrOutput {
        doc_hash: "3a".repeat(32),
        lines,
    };
    read_bill(&ocr, &Masters::default()).unwrap()
}

const HEAD: &[(&str, u32, u32)] = &[
    ("Sl", 428, 23),
    ("Product Name", 586, 788),
    ("HSN", 1450, 90),
    ("Qty", 1700, 80),
    ("Rate", 1950, 90),
    ("Taxable Value", 2200, 220),
];

fn row<'a>(name: &'a str, qty: &'a str, rate: &'a str, value: &'a str) -> [(&'a str, u32, u32); 5] {
    [
        (name, 600, 300),
        ("3304", 1450, 80),
        (qty, 1700, 80),
        (rate, 1950, 100),
        (value, 2250, 130),
    ]
}

fn qty(i: &DraftItem) -> Option<Decimal> {
    i.qty.as_ref().map(|q| q.value.0)
}
fn rate(i: &DraftItem) -> Option<Decimal> {
    i.rate.as_ref().map(|r| r.value.0)
}
fn amount(i: &DraftItem) -> Option<i64> {
    i.amount.as_ref().map(|a| a.value.get())
}
fn names(r: &OcrReading) -> Vec<&str> {
    r.draft
        .items
        .iter()
        .map(|i| i.name.value.as_str())
        .collect()
}
fn why(r: &OcrReading, n: u32) -> &str {
    let field = format!("item row {n}");
    r.rejected
        .iter()
        .find(|x| x.field == field)
        .map_or("", |x| x.reason.as_str())
}

// --- points lost ----------------------------------------------------------------------------

#[test]
fn a_quantity_that_lost_its_point_is_left_out() {
    // The second row is 3.00 x 24.32 = 72.96.
    let a = row("Coconut Soap", "3.00", "20.00", "60.00");
    let b = row("Sandal Talc", "300", "24.32", "72.96");
    let r = read(&[HEAD, &a, &b]);
    let [a, b] = r.draft.items.as_slice() else {
        panic!("{:?}", r.draft.items);
    };
    assert_eq!(qty(a), Some(3.into()));
    // What is left does not go together, so none of the three is kept, as on any such row.
    assert_eq!(
        (qty(b), rate(b), amount(b)),
        (None, None, None),
        "{:?}",
        r.rejected
    );
    assert!(why(&r, 2).contains("'300'"), "{:?}", r.rejected);
}

#[test]
fn a_mark_after_a_quantity_is_no_unit_and_may_be_a_lost_digit() {
    // `6.00)` may be 6.00 with a stroke of the grid, or a figure whose last digit was misread.
    let a = row("Coconut Soap", "3.00", "20.00", "60.00");
    let b = row("Sandal Talc", "6.00)", "10.00", "60.00");
    let r = read(&[HEAD, &a, &b]);
    let b = &r.draft.items[1];
    assert_eq!((qty(b), b.unit.is_none()), (None, true), "{:?}", b.unit);
    assert!(why(&r, 2).contains("'6.00)'"), "{:?}", r.rejected);
}

#[test]
fn a_quantity_the_sum_shows_stays() {
    // 600 x 10.00 = 6,000.00.
    let a = row("Coconut Soap", "3.00", "20.00", "60.00");
    let b = row("Sandal Talc", "600", "10.00", "6,000.00");
    let r = read(&[HEAD, &a, &b]);
    assert_eq!(qty(&r.draft.items[1]), Some(600.into()), "{:?}", r.rejected);
}

/// 3.00 x 24.32 = 72.96 read as `300`, `2432`, `72.96`; and with the amount's point lost in place
/// of the rate's, 300 x 24.32 makes `7296`. Two lost points can make a sum that holds.
#[test]
fn two_points_lost_show_nothing() {
    let a = row("Coconut Soap", "3.00", "20.00", "60.00");
    let b = row("Sandal Talc", "300", "2432", "72.96");
    let c = row("Neem Paste", "300", "24.32", "7296");
    let r = read(&[HEAD, &a, &b, &c]);
    let [_, b, c] = r.draft.items.as_slice() else {
        panic!("{:?}", r.draft.items);
    };
    assert_eq!((qty(b), rate(b)), (None, None), "{:?}", r.rejected);
    assert_eq!((qty(c), amount(c)), (None, None), "{:?}", r.rejected);
}

#[test]
fn an_amount_that_lost_its_point_is_left_out_unless_the_sum_shows_it() {
    // 2.00 x 50.00 is 100.00, not 10,000; 10.00 x 30.00 is 300.
    let a = row("Coconut Soap", "2.00", "50.00", "10000");
    let b = row("Sandal Talc", "10.00", "30.00", "300");
    let c = row("Neem Paste", "1.00", "40.00", "40.00");
    let r = read(&[HEAD, &a, &b, &c]);
    assert_eq!(amount(&r.draft.items[0]), None, "{:?}", r.rejected);
    assert_eq!(amount(&r.draft.items[1]), Some(30_000), "{:?}", r.rejected);
}

/// A column of whole pieces prints no point anywhere: it stays as it is.
#[test]
fn whole_pieces_stay() {
    let head: &[(&str, u32, u32)] = &[
        ("Product Name", 586, 788),
        ("Qty", 1700, 80),
        ("Taxable Value", 2200, 220),
    ];
    let r = read(&[
        head,
        &[
            ("Coconut Soap", 600, 300),
            ("300", 1700, 80),
            ("72.96", 2250, 100),
        ],
        &[
            ("Sandal Talc", 600, 300),
            ("12", 1710, 50),
            ("60.00", 2250, 100),
        ],
    ]);
    assert_eq!(qty(&r.draft.items[0]), Some(300.into()), "{:?}", r.rejected);
}

// --- the row number in the name's text ------------------------------------------------------

#[test]
fn a_row_number_read_with_the_name_is_set_apart() {
    let one: &[(&str, u32, u32)] = &[
        ("28 100 GM MASALA 100/.", 397, 523),
        ("(SCH)", 965, 90),
        ("3304", 1450, 80),
        ("6.00", 1700, 80),
        ("24.32", 1950, 100),
        ("145.92", 2250, 130),
    ];
    let two: &[(&str, u32, u32)] = &[
        ("29 SR GARAM 50GM", 397, 380),
        ("3304", 1450, 80),
        ("2.00", 1700, 80),
        ("10.00", 1950, 100),
        ("20.00", 2250, 130),
    ];
    let r = read(&[HEAD, one, two]);
    assert_eq!(
        names(&r),
        ["100 GM MASALA 100/. (SCH)", "SR GARAM 50GM"],
        "{:?}",
        r.rejected
    );
}

/// Under the heading itself, only the number after the row before is a row number.
#[test]
fn a_number_that_follows_the_row_before_is_its_row_number() {
    let a = row("06 Coconut Soap", "1.00", "40.00", "40.00");
    let b = row("07 SR GARAM 50GM", "1.00", "40.00", "40.00");
    let c = row("100 GM MASALA", "1.00", "40.00", "40.00");
    let r = read(&[HEAD, &a, &b, &c]);
    assert_eq!(
        names(&r),
        ["06 Coconut Soap", "SR GARAM 50GM", "100 GM MASALA"],
        "{:?}",
        r.rejected
    );
}

/// A size at the start of a name set left of the heading is no row number.
#[test]
fn a_size_is_not_taken_for_a_row_number() {
    let a: &[(&str, u32, u32)] = &[
        ("100 GM MASALA", 500, 300),
        ("3304", 1450, 80),
        ("1.00", 1700, 80),
        ("40.00", 1950, 100),
        ("40.00", 2250, 130),
    ];
    let r = read(&[HEAD, a]);
    assert_eq!(names(&r), ["100 GM MASALA"], "{:?}", r.rejected);
}

#[test]
fn a_tag_alone_is_no_name() {
    for tag in ["(SCH)", "SCH", "sch"] {
        let a = row(tag, "1.00", "40.00", "40.00");
        let r = read(&[HEAD, &a]);
        assert!(r.draft.items.is_empty(), "{tag}: {:?}", r.draft.items);
        assert!(
            why(&r, 1).contains("no description"),
            "{tag}: {:?}",
            r.rejected
        );
    }
}

#[test]
fn a_weight_with_a_letter_for_a_nought_is_still_refused() {
    let a = row("Coconut Soap", "0300GRM", "40.00", "40.00");
    let r = read(&[HEAD, &a]);
    assert_eq!(qty(&r.draft.items[0]), None, "{:?}", r.rejected);
}

/// With the row number in a text of its own, a figure that opens the name is part of the name.
#[test]
fn a_name_that_opens_with_a_figure_keeps_it_beside_its_row_number() {
    for head in [
        HEAD,
        &[
            ("Product Name", 586, 788),
            ("HSN", 1450, 90),
            ("Qty", 1700, 80),
            ("Rate", 1950, 90),
            ("Taxable Value", 2200, 220),
        ],
    ] {
        let a: &[(&str, u32, u32)] = &[
            ("3", 430, 20),
            ("5 STAR SOAP", 500, 300),
            ("3304", 1450, 80),
            ("1.00", 1700, 80),
            ("40.00", 1950, 100),
            ("40.00", 2250, 130),
        ];
        let r = read(&[head, a]);
        assert_eq!(names(&r), ["5 STAR SOAP"], "{:?}", r.rejected);
    }
}

/// A line of the bill's foot that runs over the first two columns names no item.
#[test]
fn a_footer_line_over_the_first_columns_is_no_item() {
    let a = row("Coconut Soap", "1.00", "40.00", "40.00");
    let foot: &[(&str, u32, u32)] = &[
        ("Amount in words: as above", 397, 500),
        ("2,820.00", 2250, 130),
    ];
    let r = read(&[HEAD, &a, foot]);
    assert_eq!(names(&r), ["Coconut Soap"], "{:?}", r.draft.items);
}
