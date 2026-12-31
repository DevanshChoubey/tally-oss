//! Round s113, second part: table headings as an OCR engine really returns them.
//!
//! provenance: derived. The heading words, their boxes and tilts are the shapes met on real
//! photographs; every item, code and figure is invented and drawn under them. An expected value is
//! the cell it was drawn from.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_assist::DraftItem;
use ledgerly_assist::ocr::{OcrLine, OcrOutput, OcrReading, read_bill};
use ledgerly_core::Decimal;
use ledgerly_model::Masters;

/// A text with its box `[x, y, w, h]` and tilt in thousandths.
type Read<'a> = (&'a str, [u32; 4], i32);

fn read(lines: &[Read<'_>]) -> OcrReading {
    let lines = lines
        .iter()
        .map(|(text, bbox, tilt)| OcrLine {
            page: 1,
            text: (*text).to_owned(),
            bbox: *bbox,
            confidence_permille: 0,
            tilt_permille: Some(*tilt),
        })
        .collect();
    let ocr = OcrOutput {
        doc_hash: "ef".repeat(32),
        lines,
    };
    read_bill(&ocr, &Masters::default()).unwrap()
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
fn hsn(i: &DraftItem) -> Option<&str> {
    i.hsn.as_ref().map(|h| h.value.as_str())
}
fn said(r: &OcrReading) -> String {
    r.rejected
        .iter()
        .map(|x| format!("{}: {}", x.field, x.reason))
        .collect::<Vec<_>>()
        .join("\n")
}

fn only(r: &OcrReading) -> &DraftItem {
    let [item] = r.draft.items.as_slice() else {
        panic!("{:?}\n{}", r.draft.items, said(r));
    };
    item
}

/// Two lines, first letters lost, the second line leaning the other way.
const BILL_ONE: &[Read<'_>] = &[
    ("Smo", [224, 817, 120, 35], 6),
    ("tem Name", [423, 822, 258, 42], 6),
    ("HSN:", [948, 843, 132, 35], 6),
    ("MRP", [1176, 850, 115, 32], 6),
    ("Qtv", [1417, 853, 85, 39], 6),
    ("Rate", [1618, 858, 107, 32], 6),
    ("oun Disc %", [1876, 858, 260, 37], 6),
    ("SCH.", [2262, 850, 120, 39], 6),
    ("Amt After SGST", [2553, 843, 392, 40], 6),
    ("SGST", [3017, 839, 144, 37], 6),
    ("CGST", [3228, 838, 146, 37], 6),
    ("CGST", [3440, 834, 144, 39], 6),
    ("NetAMT", [3670, 839, 175, 35], 6),
    ("diSc", [2230, 911, 117, 37], -7),
    ("%", [2388, 909, 20, 34], -7),
    ("Disc", [2682, 907, 102, 35], -7),
    ("%", [2879, 909, 18, 32], -7),
    ("AMT", [3039, 899, 105, 40], -7),
    ("%", [3301, 903, 20, 37], -7),
    ("AMT", [3459, 901, 98, 37], -7),
    ("01", [214, 965, 66, 40], 5),
    ("Almond Hair Oil 200ml", [358, 953, 406, 54], 5),
    ("33059011", [885, 982, 205, 37], 5),
    ("150.00", [1170, 985, 130, 34], 5),
    ("12", [1430, 987, 50, 34], 5),
    ("100.00", [1610, 988, 130, 34], 5),
    ("108.00", [3114, 987, 91, 39], 5),
    ("108.00", [3532, 987, 96, 34], 5),
];

#[test]
fn a_heading_with_letters_lost_and_a_second_line_off_by_its_lean_is_read() {
    let r = read(BILL_ONE);
    let item = only(&r);
    assert_eq!(item.name.value, "Almond Hair Oil 200ml", "{}", said(&r));
    assert_eq!(hsn(item), Some("33059011"), "{}", said(&r));
    assert_eq!(qty(item), Some(12.into()), "{}", said(&r));
    assert_eq!(rate(item), Some(100.into()), "{}", said(&r));
    // No column of this bill is headed as the value before tax.
    assert_eq!(amount(item), None);
    assert_eq!(item.name.confidence_permille, 0);
}

const BILL_TWO_HEAD: &[Read<'_>] = &[
    ("Produu", [586, 722, 788, 34], 6),
    ("HSN", [1286, 746, 88, 25], 9),
    ("Qtv/pcs", [1412, 749, 141, 30], 6),
    ("Rate", [1618, 754, 86, 25], 6),
    ("A/ty", [1798, 754, 105, 34], 6),
    ("MRP", [1992, 756, 93, 30], 6),
    ("Dis", [2177, 736, 57, 25], 6),
    ("Disc", [2312, 736, 79, 25], 6),
    ("Sche", [2436, 734, 90, 30], 6),
    ("Taxable", [2587, 734, 144, 27], 6),
    ("SGST", [2813, 731, 103, 30], 6),
    ("CGST", [3165, 731, 102, 32], 6),
    ("WSP", [3427, 763, 90, 30], 6),
    ("Net Valu", [3558, 765, 166, 30], 6),
    ("o", [2198, 773, 13, 35], 6),
    ("Amt", [2303, 782, 70, 30], 6),
    ("Amt", [2451, 784, 70, 30], 6),
    ("Amt", [2626, 786, 70, 30], 6),
    ("%", [2813, 788, 20, 30], 6),
    ("Amt", [2935, 790, 70, 30], 6),
    ("%", [3148, 791, 20, 30], 6),
    ("Amt", [3247, 793, 70, 30], 6),
];

fn bill_two<'a>(figures: &[Read<'a>]) -> OcrReading
where
    'static: 'a,
{
    let row: &[Read<'_>] = &[
        ("16", [406, 800, 39, 22], 6),
        ("Sandal Talc 100g", [472, 793, 496, 45], 6),
        ("3304", [1278, 827, 90, 28], 6),
    ];
    let mut lines: Vec<Read<'a>> = BILL_TWO_HEAD.to_vec();
    lines.extend_from_slice(row);
    lines.extend_from_slice(figures);
    read(&lines)
}

#[test]
fn a_rate_that_lost_its_point_is_left_out_unless_the_sum_shows_it() {
    let r = bill_two(&[
        ("7039", [1621, 834, 90, 30], 6),
        ("1.000 PCS", [1773, 838, 187, 34], 6),
        ("70.39", [2600, 842, 110, 30], 6),
        ("0.00 0.00", [2669, 843, 190, 35], 6),
    ]);
    let item = only(&r);
    assert_eq!(item.name.value, "Sandal Talc 100g", "{}", said(&r));
    assert_eq!(hsn(item), Some("3304"), "{}", said(&r));
    assert_eq!(qty(item), Some(1.into()), "{}", said(&r));
    assert_eq!(rate(item), None, "{}", said(&r));
    assert!(said(&r).contains("'7039'"), "{}", said(&r));
}

#[test]
fn a_rate_with_no_point_that_the_sum_shows_stays() {
    // 2 x 450 = 900.00.
    let r = bill_two(&[
        ("450", [1621, 834, 90, 30], 6),
        ("2 PCS", [1773, 838, 100, 34], 6),
        ("900.00", [2600, 842, 130, 30], 6),
    ]);
    let item = only(&r);
    assert_eq!(rate(item), Some(450.into()), "{}", said(&r));
    assert_eq!(amount(item), Some(90_000), "{}", said(&r));
}

// --- one line returned twice ----------------------------------------------------------------

const TWICE_HEAD: &[Read<'_>] = &[
    ("Description of Goods", [100, 300, 420, 30], 5),
    ("Qty", [1000, 300, 70, 30], 5),
    ("Rate", [1300, 300, 90, 30], 5),
    ("Taxable", [2531, 295, 173, 30], 5),
    ("axable", [2555, 304, 149, 22], -3),
    ("Sch", [2199, 306, 76, 23], 5),
    ("Sch", [2201, 310, 75, 23], 5),
];

fn twice<'a>(figures: &[Read<'a>]) -> OcrReading
where
    'static: 'a,
{
    let mut lines: Vec<Read<'a>> = TWICE_HEAD.to_vec();
    lines.extend_from_slice(figures);
    read(&lines)
}

#[test]
fn a_text_returned_twice_is_one_text() {
    let r = twice(&[
        ("Coconut Soap", [100, 400, 260, 30], 5),
        ("oconut Soap", [122, 406, 238, 24], -3),
        ("10", [1010, 400, 40, 30], 5),
        ("45.00", [1300, 400, 100, 30], 5),
        ("450.00", [2560, 400, 120, 30], 5),
        ("450.00", [2562, 406, 118, 26], -3),
    ]);
    let item = only(&r);
    assert_eq!(item.name.value, "Coconut Soap", "{}", said(&r));
    assert_eq!(qty(item), Some(10.into()), "{}", said(&r));
    assert_eq!(amount(item), Some(45_000), "{}", said(&r));
    assert_eq!(r.draft.item_rows_seen, Some(1), "{}", said(&r));
}

#[test]
fn two_readings_of_one_figure_that_differ_give_neither() {
    let r = twice(&[
        ("Coconut Soap", [100, 400, 260, 30], 5),
        ("10", [1010, 400, 40, 30], 5),
        ("45.00", [1300, 400, 100, 30], 5),
        ("450.00", [2560, 400, 120, 30], 5),
        ("430.00", [2562, 406, 118, 26], -3),
    ]);
    let item = only(&r);
    assert_eq!(amount(item), None, "{}", said(&r));
    assert!(said(&r).contains("430.00"), "{}", said(&r));
    assert_eq!(r.draft.item_rows_seen, Some(1), "{}", said(&r));
}

// --- a misread word, and only where it is safe ----------------------------------------------

/// `xGST Amt` is as near `CGST Amt` as `SGST Amt`: it is left unknown.
#[test]
fn a_word_near_two_known_ones_is_neither() {
    let r = read(&[
        ("Description of Goods", [100, 100, 420, 30], 0),
        ("Qty", [700, 100, 70, 30], 0),
        ("Rate", [900, 100, 90, 30], 0),
        ("Taxable Value", [1100, 100, 220, 30], 0),
        ("xGST Amt", [1500, 100, 160, 30], 0),
        ("Coconut Soap", [100, 160, 260, 30], 0),
        ("10", [710, 160, 40, 30], 0),
        ("45.00", [900, 160, 100, 30], 0),
        ("450.00", [1150, 160, 120, 30], 0),
        ("40.50", [1530, 160, 100, 30], 0),
    ]);
    assert!(
        r.draft.lines.iter().all(|l| l.ledger_name.value != "CGST"),
        "{:?}",
        r.draft.lines
    );
    assert_eq!(amount(only(&r)), Some(45_000), "{}", said(&r));
}

// --- headings run into one text -------------------------------------------------------------

/// The columns cannot be told apart: the table is seen and its rows counted, none read.
#[test]
fn headings_run_into_one_text_are_seen_and_not_read() {
    let r = read(&[
        ("SLDESCRIPTION OF GOODS", [100, 500, 520, 34], 0),
        (
            "RATEQUANTITY PER RATE GSTDISCOUNT DISCOUNT",
            [900, 500, 1100, 34],
            0,
        ),
        ("NET", [2200, 545, 80, 30], 0),
        ("AMOUNT AMOUNT", [2050, 590, 330, 30], 0),
        ("1 Coconut Soap", [100, 660, 340, 34], 0),
        ("118.00 10 Nos 100.00", [900, 660, 520, 34], 0),
        ("950.00", [2200, 660, 130, 34], 0),
        ("2 Sandal Talc", [100, 720, 320, 34], 0),
        ("59.00 4 Nos 50.00", [900, 720, 440, 34], 0),
        ("200.00", [2200, 720, 130, 34], 0),
    ]);
    assert!(r.draft.items.is_empty(), "{:?}", r.draft.items);
    assert!(
        r.draft.item_rows_seen >= Some(2),
        "{:?}\n{}",
        r.draft.item_rows_seen,
        said(&r)
    );
}

/// A second line's word wholly under a wider one is under it, not beside the line: a heading set on
/// three heights, centred.
#[test]
fn a_narrow_word_under_a_wide_one_joins_it() {
    let r = read(&[
        ("Product", [60, 242, 78, 20], 0),
        ("Taxable", [648, 242, 75, 20], 0),
        ("HSN", [157, 254, 43, 20], 0),
        ("Qty", [447, 254, 34, 20], 0),
        ("Rate", [508, 254, 44, 20], 0),
        ("CGST%", [746, 254, 75, 20], 0),
        ("CGST", [843, 254, 57, 20], 0),
        ("Name", [71, 266, 56, 20], 0),
        ("Amt", [665, 266, 40, 20], 0),
        ("Urea", [60, 308, 50, 20], 0),
        ("3102", [156, 308, 45, 20], 0),
        ("40", [458, 308, 22, 20], 0),
        ("240.00", [499, 308, 63, 20], 0),
        ("9600.00", [654, 308, 74, 20], 0),
    ]);
    let item = only(&r);
    assert_eq!(item.name.value, "Urea", "{}", said(&r));
    assert_eq!(qty(item), Some(40.into()), "{}", said(&r));
    assert_eq!(amount(item), Some(960_000), "{}", said(&r));
}
