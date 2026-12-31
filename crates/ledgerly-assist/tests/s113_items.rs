//! Round s113: the item tables of distributor bills, in the four shapes met on real photographs.
//!
//! provenance: derived. Every bill is drawn in this file as cells on a page; an expected value is
//! the cell it was drawn from, and the products are worked out beside them. The shapes are of real
//! bills; every item, code and figure is invented. An HSN printed in groups is the same code with
//! the gaps closed (`3304 99 30` is 33049930).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_assist::ocr::{ItemRows, OcrLine, OcrOutput, OcrReading, read_bill};
use ledgerly_assist::{DraftDiscount, DraftItem};
use ledgerly_core::{Decimal, Rate};
use ledgerly_model::Masters;

/// A line of print: its height on the page and its cells `(text, x of the left edge)`.
type Line<'a> = (u32, &'a [(&'a str, u32)]);

/// The bill as a photograph leaning by `lean` thousandths: letters 10 wide and 18 high, a box
/// higher by its width's share of the lean. Read by OCR, so nothing has a confidence.
fn read_leaning(lines: &[Line<'_>], lean: u32) -> OcrReading {
    let mut out = Vec::new();
    for (y, cells) in lines {
        for (text, x) in *cells {
            let width = 10 * u32::try_from(text.chars().count()).unwrap();
            out.push(OcrLine {
                page: 1,
                text: (*text).to_owned(),
                bbox: [*x, y + x * lean / 1000, width, 18 + width * lean / 1000],
                confidence_permille: 0,
                tilt_permille: (lean > 0).then(|| i32::try_from(lean).unwrap()),
            });
        }
    }
    let ocr = OcrOutput {
        doc_hash: "cd".repeat(32),
        lines: out,
    };
    read_bill(&ocr, &Masters::default()).unwrap()
}

fn read(lines: &[Line<'_>]) -> OcrReading {
    read_leaning(lines, 0)
}

fn name(i: &DraftItem) -> &str {
    &i.name.value
}
fn hsn(i: &DraftItem) -> Option<&str> {
    i.hsn.as_ref().map(|h| h.value.as_str())
}
fn gst(i: &DraftItem) -> Option<Decimal> {
    i.gst_rate.as_ref().map(|r| r.value.0)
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

/// Every value read from a picture waits for the person.
fn all_wait(r: &OcrReading) {
    for i in &r.draft.items {
        let kept = [
            Some(i.name.confidence_permille),
            i.hsn.as_ref().map(|c| c.confidence_permille),
            i.qty.as_ref().map(|c| c.confidence_permille),
            i.unit.as_ref().map(|c| c.confidence_permille),
            i.rate.as_ref().map(|c| c.confidence_permille),
            i.gst_rate.as_ref().map(|c| c.confidence_permille),
            i.discount.as_ref().map(|c| c.confidence_permille),
            i.amount.as_ref().map(|c| c.confidence_permille),
        ];
        assert!(kept.into_iter().flatten().all(|c| c == 0), "{i:?}");
    }
}

fn why(r: &OcrReading, row: u32) -> &str {
    let field = format!("item row {row}");
    r.rejected
        .iter()
        .find(|x| x.field == field)
        .map_or("", |x| x.reason.as_str())
}

// --- cases and pieces -----------------------------------------------------------------------

const CASES_TOP: &[(&str, u32)] = &[
    ("HSN", 70),
    ("Product", 180),
    ("Base", 700),
    ("Sch", 790),
    ("RS", 870),
    ("Taxable", 960),
    ("GST", 1060),
    ("CGST", 1150),
    ("S/UTGST", 1240),
    ("Net", 1350),
];
const CASES_LOW: &[(&str, u32)] = &[
    ("Sl", 20),
    ("NO", 80),
    ("Name", 190),
    ("UPC", 420),
    ("MRP", 500),
    ("Cs", 570),
    ("Pcs", 630),
    ("Rate", 700),
    ("Disc", 790),
    ("Disc", 870),
    ("Amt", 970),
    ("%", 1070),
    ("Amt", 1160),
    ("Amt", 1250),
    ("Amt", 1360),
];
const CASES_ONE: &[(&str, u32)] = &[
    ("1", 20),
    ("19053100", 70),
    ("Marigold Biscuit", 180),
    ("48", 430),
    ("10.00", 490),
    ("2", 570),
    ("0", 640),
    ("8.00", 710),
    ("0.00", 800),
    ("0.00", 880),
    ("768.00", 970),
    ("18.00", 1060),
    ("69.12", 1150),
    ("69.12", 1250),
    ("906.24", 1350),
];
const CASES_TWO: &[(&str, u32)] = &[
    ("2", 20),
    ("34011110", 70),
    ("Lime Bathing Soap", 180),
    ("72", 430),
    ("35.00", 490),
    ("0", 570),
    ("24", 640),
    ("28.00", 700),
    ("12.00", 790),
    ("0.00", 880),
    ("660.00", 970),
    ("18.00", 1060),
    ("59.40", 1150),
    ("59.40", 1250),
    ("778.80", 1350),
];

fn cases_bill<'a>(top: &'a [(&'a str, u32)], one: &'a [(&'a str, u32)]) -> Vec<Line<'a>> {
    vec![
        (100, top),
        (122, CASES_LOW),
        (160, one),
        (182, &[("Family Pack 250g", 180)]),
        (215, CASES_TWO),
        (237, &[("Pack of 4", 180)]),
        (259, &[("Green", 180)]),
        (
            300,
            &[("Total", 180), ("1,428.00", 960), ("1,685.04", 1340)],
        ),
    ]
}

#[test]
fn cases_and_pieces_give_no_quantity_and_the_rest_of_the_row() {
    for lean in [0, 12] {
        let r = read_leaning(&cases_bill(CASES_TOP, CASES_ONE), lean);
        let what = format!("lean {lean}: {:?}", r.rejected);
        let names: Vec<&str> = r.draft.items.iter().map(name).collect();
        assert_eq!(
            names,
            [
                "Marigold Biscuit Family Pack 250g",
                "Lime Bathing Soap Pack of 4 Green"
            ],
            "{what}"
        );
        let [a, b] = r.draft.items.as_slice() else {
            panic!("{what}");
        };
        assert_eq!((hsn(a), hsn(b)), (Some("19053100"), Some("34011110")));
        assert_eq!(
            (gst(a), gst(b)),
            (Some(18.into()), Some(18.into())),
            "{what}"
        );
        // The taxable amount, never the MRP or the net amount.
        assert_eq!((amount(a), amount(b)), (Some(76_800), Some(66_000)));
        assert_eq!((qty(a), qty(b), rate(a), rate(b)), (None, None, None, None));
        assert!(a.unit.is_none());
        assert_eq!(r.item_rows, Some(ItemRows { seen: 2, read: 0 }), "{what}");
        assert!(why(&r, 1).contains("split"), "{what}");
        all_wait(&r);
    }
}

/// `Cs` lost by the engine: a column of units per case still says the pieces are not the whole
/// quantity.
#[test]
fn a_lost_case_heading_does_not_make_the_pieces_the_quantity() {
    let low: Vec<(&str, u32)> = CASES_LOW
        .iter()
        .copied()
        .filter(|(t, _)| *t != "Cs")
        .collect();
    let one: Vec<(&str, u32)> = CASES_ONE
        .iter()
        .copied()
        .filter(|(_, x)| *x != 570)
        .collect();
    let r = read(&[(100, CASES_TOP), (122, &low), (160, &one)]);
    let item = r.draft.items.first().unwrap();
    assert_eq!((qty(item), rate(item)), (None, None), "{:?}", r.rejected);
}

// --- batches, free quantity, two scheme discounts -------------------------------------------

const BATCH_TOP: &[(&str, u32)] = &[
    ("Product Full", 80),
    ("HSN", 320),
    ("Batch", 440),
    ("Batch", 530),
    ("Old", 620),
    ("New", 700),
    ("Inv", 780),
    ("Free", 850),
    ("Taxable", 1120),
];
const BATCH_LOW: &[(&str, u32)] = &[
    ("S.N", 20),
    ("Name", 100),
    ("Code", 320),
    ("Code", 440),
    ("Exp.", 530),
    ("MRP", 620),
    ("MRP", 700),
    ("Qty", 780),
    ("Qty", 850),
    ("Rate", 920),
    ("SCH%", 990),
    ("SPL%", 1050),
    ("Amt", 1120),
    ("SGST%", 1220),
    ("CGST%", 1300),
    ("Total", 1380),
];

/// `free`, `sch` and `spl` as printed, and the taxable amount and total that go with them.
fn batch_row<'a>(
    free: &'a str,
    sch: &'a str,
    spl: &'a str,
    value: &'a str,
) -> [(&'a str, u32); 16] {
    [
        ("1", 20),
        ("Herbal Face Wash", 80),
        ("3304 99 30", 310),
        ("HF221", 440),
        ("11/27", 530),
        ("90.00", 620),
        ("99.00", 700),
        ("10", 790),
        (free, 860),
        ("70.00", 920),
        (sch, 1000),
        (spl, 1060),
        (value, 1120),
        ("9.00", 1230),
        ("9.00", 1310),
        ("800.00", 1380),
    ]
}

fn batch_bill<'a>(row: &'a [(&'a str, u32)]) -> Vec<Line<'a>> {
    vec![(100, BATCH_TOP), (122, BATCH_LOW), (160, row)]
}

#[test]
fn a_grouped_hsn_and_one_discount_of_two_are_read() {
    // 10 x 70.00 = 700.00, less 5% = 665.00.
    let row = batch_row("0", "5.00", "0.00", "665.00");
    for lean in [0, 12] {
        let r = read_leaning(&batch_bill(&row), lean);
        let what = format!("lean {lean}: {:?}", r.rejected);
        let item = r.draft.items.first().unwrap();
        assert_eq!(name(item), "Herbal Face Wash", "{what}");
        assert_eq!(hsn(item), Some("33049930"), "{what}");
        assert_eq!(qty(item), Some(10.into()), "{what}");
        assert_eq!(rate(item), Some(70.into()), "{what}");
        assert_eq!(amount(item), Some(66_500), "{what}");
        assert_eq!(
            item.discount.as_ref().unwrap().value,
            DraftDiscount::Percent(Rate(5.into()))
        );
        assert_eq!(gst(item), None, "{what}");
        assert!(
            why(&r, 1).starts_with("the row prints its GST rate only"),
            "{what}"
        );
        assert_eq!(r.item_rows, Some(ItemRows { seen: 1, read: 0 }), "{what}");
        all_wait(&r);
    }
}

#[test]
fn a_free_quantity_is_said_and_not_added() {
    let row = batch_row("2", "5.00", "0.00", "665.00");
    let r = read(&batch_bill(&row));
    let item = r.draft.items.first().unwrap();
    assert_eq!(qty(item), Some(10.into()));
    assert!(why(&r, 1).contains("free"), "{:?}", r.rejected);
    assert_eq!(r.item_rows, Some(ItemRows { seen: 1, read: 0 }));
}

#[test]
fn two_discounts_are_not_made_one() {
    // 700.00 less 5% is 665.00, less 2% of that is 651.70.
    let row = batch_row("0", "5.00", "2.00", "651.70");
    let r = read(&batch_bill(&row));
    let item = r.draft.items.first().unwrap();
    assert_eq!(item.discount, None, "{:?}", r.rejected);
    assert!(why(&r, 1).contains("discount"), "{:?}", r.rejected);
    assert_eq!(amount(item), Some(65_170));
    assert_eq!(hsn(item), Some("33049930"));
    all_wait(&r);
}

/// The word `Free` over `Qty` lost: two columns headed as a quantity, and neither is taken.
#[test]
fn two_columns_headed_as_a_quantity_give_none() {
    let top: Vec<(&str, u32)> = BATCH_TOP
        .iter()
        .copied()
        .filter(|(t, _)| *t != "Free")
        .collect();
    let row = batch_row("2", "0.00", "0.00", "700.00");
    let r = read(&[(100, &top), (122, BATCH_LOW), (160, &row)]);
    let item = r.draft.items.first().unwrap();
    assert_eq!(qty(item), None, "{:?}", r.rejected);
    assert_eq!(amount(item), Some(70_000));
}

/// The HSN's groups cut apart by the engine are one code.
#[test]
fn hsn_groups_apart_are_one_code() {
    let mut row: Vec<(&str, u32)> = batch_row("0", "0.00", "0.00", "700.00").to_vec();
    row.retain(|(_, x)| *x != 310);
    row.extend([("3304", 300), ("99", 350), ("30", 380)]);
    let r = read(&batch_bill(&row));
    assert_eq!(hsn(r.draft.items.first().unwrap()), Some("33049930"));
}

// --- rates per dozen, and rows that head a group --------------------------------------------

const DOZEN_TOP: &[(&str, u32)] = &[
    ("Sr.", 20),
    ("SKU", 90),
    ("Free", 700),
    ("Gross", 780),
    ("Sch.", 880),
    ("Stk.", 960),
    ("Taxable", 1040),
    ("CGST", 1140),
    ("CGST", 1220),
    ("SGST/UTGST", 1320),
    ("SGST/UTGST", 1440),
    ("Net", 1560),
];
const DOZEN_LOW: &[(&str, u32)] = &[
    ("No.", 20),
    ("Description", 90),
    ("MRP", 340),
    ("Rate/Doz", 420),
    ("CS", 520),
    ("Doz", 560),
    ("EA/IP", 620),
    ("Qty", 700),
    ("Value", 780),
    ("Disc.", 880),
    ("Disc.", 960),
    ("Value", 1040),
    ("%", 1150),
    ("Amount", 1220),
    ("%", 1350),
    ("Amount", 1450),
    ("Amount", 1560),
];
const DOZEN_ONE: &[(&str, u32)] = &[
    ("1", 20),
    ("Neem Toothpaste 100g", 90),
    ("60.00", 340),
    ("540.00", 420),
    ("1", 525),
    ("2", 570),
    ("0", 630),
    ("0", 710),
    ("1,620.00", 780),
    ("0.00", 880),
    ("0.00", 960),
    ("1,620.00", 1040),
    ("9.00", 1150),
    ("145.80", 1220),
    ("9.00", 1350),
    ("145.80", 1450),
    ("1,911.60", 1560),
];
const DOZEN_TWO: &[(&str, u32)] = &[
    ("2", 20),
    ("Clove Toothpowder", 90),
    ("45.00", 340),
    ("420.00", 420),
    ("0", 525),
    ("1", 570),
    ("6", 630),
    ("0", 710),
    ("630.00", 790),
    ("0.00", 880),
    ("0.00", 960),
    ("630.00", 1050),
    ("9.00", 1150),
    ("56.70", 1220),
    ("9.00", 1350),
    ("56.70", 1450),
    ("743.40", 1560),
];

#[test]
fn a_row_heading_a_group_gives_its_code_and_is_no_item() {
    for lean in [0, 12] {
        let r = read_leaning(
            &[
                (100, DOZEN_TOP),
                (122, DOZEN_LOW),
                (160, &[("HSN: 3306.10.20", 90)]),
                (185, DOZEN_ONE),
                (210, &[("HSN: 3306.10.10", 90)]),
                (235, DOZEN_TWO),
            ],
            lean,
        );
        let what = format!("lean {lean}: {:?}", r.rejected);
        let names: Vec<&str> = r.draft.items.iter().map(name).collect();
        assert_eq!(
            names,
            ["Neem Toothpaste 100g", "Clove Toothpowder"],
            "{what}"
        );
        let [a, b] = r.draft.items.as_slice() else {
            panic!("{what}");
        };
        assert_eq!((hsn(a), hsn(b)), (Some("33061020"), Some("33061010")));
        assert_eq!((amount(a), amount(b)), (Some(162_000), Some(63_000)));
        assert_eq!((qty(a), qty(b), rate(a), rate(b)), (None, None, None, None));
        assert_eq!(r.item_rows, Some(ItemRows { seen: 2, read: 0 }), "{what}");
        all_wait(&r);
    }
}

/// A group row misread gives no code, and the last group's code is not carried into it.
#[test]
fn a_misread_group_row_carries_no_code_over() {
    let r = read(&[
        (100, DOZEN_TOP),
        (122, DOZEN_LOW),
        (160, &[("HSN: 3306.10.20", 90)]),
        (185, DOZEN_ONE),
        (210, &[("H5M: 3306.1O.10", 90)]),
        (235, DOZEN_TWO),
    ]);
    let names: Vec<&str> = r.draft.items.iter().map(name).collect();
    assert_eq!(names, ["Neem Toothpaste 100g", "Clove Toothpowder"]);
    assert_eq!(hsn(&r.draft.items[1]), None, "{:?}", r.rejected);
    assert!(why(&r, 2).contains("HSN"), "{:?}", r.rejected);
}

// --- a rate with tax and a rate without -----------------------------------------------------

const BOTH_TOP: &[(&str, u32)] = &[
    ("Description of", 40),
    ("Rate", 420),
    ("Rate", 710),
    ("Discount", 900),
    ("Discount", 1000),
    ("Net", 1110),
];
const BOTH_MIDDLE: &[(&str, u32)] = &[("(Including", 420), ("(Excl.", 710)];
const BOTH_LOW: &[(&str, u32)] = &[
    ("goods", 40),
    ("HSN/SAC", 300),
    ("GST)", 420),
    ("Quantity", 530),
    ("Per", 640),
    ("GST)", 710),
    ("GST", 820),
    ("@", 900),
    ("Amount", 1000),
    ("Amount", 1110),
];
const BOTH_ROW: &[(&str, u32)] = &[
    ("Steel Water Bottle", 40),
    ("7323", 310),
    ("118.00", 420),
    ("10", 550),
    ("Nos", 640),
    ("100.00", 710),
    ("18%", 820),
    ("5%", 910),
    ("50.00", 1010),
    ("950.00", 1110),
];

#[test]
fn the_rate_without_tax_is_the_rate() {
    // 10 x 100.00 = 1,000.00, 5% of it is 50.00, so 950.00 is before tax (with 18% it is 1,121.00).
    for lean in [0, 12] {
        let r = read_leaning(
            &[
                (100, BOTH_TOP),
                (122, BOTH_MIDDLE),
                (144, BOTH_LOW),
                (185, BOTH_ROW),
            ],
            lean,
        );
        let what = format!("lean {lean}: {:?}", r.rejected);
        let item = r.draft.items.first().unwrap();
        assert_eq!(name(item), "Steel Water Bottle", "{what}");
        assert_eq!(hsn(item), Some("7323"), "{what}");
        assert_eq!(gst(item), Some(18.into()), "{what}");
        assert_eq!(qty(item), Some(10.into()), "{what}");
        assert_eq!(rate(item), Some(100.into()), "{what}");
        assert_eq!(amount(item), Some(95_000), "{what}");
        assert_eq!(
            item.discount.as_ref().unwrap().value,
            DraftDiscount::Percent(Rate(5.into()))
        );
        assert_eq!(r.item_rows, Some(ItemRows { seen: 1, read: 1 }), "{what}");
        all_wait(&r);
    }
}

/// A net amount that the quantity and the rate do not make is not the taxable value.
#[test]
fn a_net_amount_with_tax_is_never_the_taxable_value() {
    // 950.00 and 18% of it, 171.00, make 1,121.00.
    let row: Vec<(&str, u32)> = BOTH_ROW
        .iter()
        .map(|(t, x)| {
            if *x == 1110 {
                ("1,121.00", *x)
            } else {
                (*t, *x)
            }
        })
        .collect();
    let r = read(&[
        (100, BOTH_TOP),
        (122, BOTH_MIDDLE),
        (144, BOTH_LOW),
        (185, &row),
    ]);
    let item = r.draft.items.first().unwrap();
    assert_eq!(amount(item), None, "{:?}", r.rejected);
    assert_eq!(gst(item), Some(18.into()));
    assert_eq!(r.item_rows, Some(ItemRows { seen: 1, read: 0 }));
}

/// `Including` lost: two columns headed as a rate, and the one that says it is before tax is taken.
#[test]
fn of_two_rates_the_one_said_to_be_before_tax_is_taken() {
    let middle: &[(&str, u32)] = &[("(Excl.", 710)];
    let low: Vec<(&str, u32)> = BOTH_LOW
        .iter()
        .copied()
        .filter(|(t, x)| !(*t == "GST)" && *x == 420))
        .collect();
    let r = read(&[(100, BOTH_TOP), (122, middle), (144, &low), (185, BOTH_ROW)]);
    let item = r.draft.items.first().unwrap();
    assert_eq!(rate(item), Some(100.into()), "{:?}", r.rejected);
    // Neither rate says: neither is taken.
    let r = read(&[(100, BOTH_TOP), (122, &low), (160, BOTH_ROW)]);
    let item = r.draft.items.first().unwrap();
    assert_eq!(rate(item), None, "{:?}", r.rejected);
    assert_eq!(amount(item), None);
}

/// Under a bare `GST` a figure with no sign may be the tax in rupees.
#[test]
fn a_bare_gst_figure_with_no_sign_is_not_a_rate() {
    let row: Vec<(&str, u32)> = BOTH_ROW
        .iter()
        .map(|(t, x)| if *x == 820 { ("45.00", *x) } else { (*t, *x) })
        .collect();
    let r = read(&[
        (100, BOTH_TOP),
        (122, BOTH_MIDDLE),
        (144, BOTH_LOW),
        (185, &row),
    ]);
    assert_eq!(gst(r.draft.items.first().unwrap()), None);
}

/// A wrapped description that begins with `Sac` (a sack) heads no group.
#[test]
fn a_line_of_a_description_is_not_a_group_row() {
    let r = read(&[
        (100, DOZEN_TOP),
        (122, DOZEN_LOW),
        (160, DOZEN_ONE),
        (182, &[("Sac 25 kg", 90)]),
    ]);
    let item = r.draft.items.first().unwrap();
    assert_eq!(
        name(item),
        "Neem Toothpaste 100g Sac 25 kg",
        "{:?}",
        r.rejected
    );
}

/// Text with a confidence of its own, as a PDF's: a figure under no heading puts the whole row in
/// doubt, the discount with it.
#[test]
fn a_row_with_a_stray_figure_keeps_no_discount_without_confirmation() {
    let head: &[(&str, u32)] = &[
        ("Description of Goods", 60),
        ("Qty", 400),
        ("Rate", 500),
        ("Disc %", 620),
        ("Taxable Value", 760),
    ];
    // 10 x 100.00 less 5% is 950.00; 77.00 stands under no heading.
    let row: &[(&str, u32)] = &[
        ("Steel Water Bottle", 60),
        ("10", 400),
        ("100.00", 500),
        ("5%", 640),
        ("950.00", 800),
        ("77.00", 1100),
    ];
    let mut lines = Vec::new();
    for (y, cells) in [(100, head), (125, row)] {
        for (text, x) in cells {
            lines.push(OcrLine {
                page: 1,
                text: (*text).to_owned(),
                bbox: [*x, y, 10 * u32::try_from(text.len()).unwrap(), 18],
                confidence_permille: 900,
                tilt_permille: None,
            });
        }
    }
    let ocr = OcrOutput {
        doc_hash: "cd".repeat(32),
        lines,
    };
    let r = read_bill(&ocr, &Masters::default()).unwrap();
    let item = r.draft.items.first().unwrap();
    assert_eq!(item.discount.as_ref().unwrap().confidence_permille, 0);
}

/// An item table whose description heading is not known is no tax summary, which would swallow
/// its rows without a word: its row is counted as not read.
#[test]
fn an_item_table_without_a_known_description_is_counted_not_summed() {
    let r = read(&[
        (
            100,
            &[
                ("Sundries", 60),
                ("HSN", 300),
                ("MRP", 400),
                ("Qty", 500),
                ("Free", 580),
                ("Taxable", 700),
                ("CGST", 840),
                ("SGST", 960),
            ],
        ),
        (
            125,
            &[
                ("Pain Balm", 60),
                ("3004", 300),
                ("48.00", 400),
                ("25", 500),
                ("2", 590),
                ("800.00", 700),
                ("48.00", 840),
                ("48.00", 960),
            ],
        ),
    ]);
    assert!(
        r.draft.item_rows_seen >= Some(1),
        "{:?} {:?}",
        r.draft.item_rows_seen,
        r.rejected
    );
}

/// `RS Disc` names a scheme, not rupees: a bare figure under it may be a per cent.
#[test]
fn a_figure_under_rs_disc_is_not_taken_as_rupees() {
    let row: Vec<(&str, u32)> = CASES_ONE
        .iter()
        .map(|(t, x)| if *x == 880 { ("5.00", *x) } else { (*t, *x) })
        .collect();
    let r = read(&[(100, CASES_TOP), (122, CASES_LOW), (160, &row)]);
    let item = r.draft.items.first().unwrap();
    assert_eq!(item.discount, None, "{:?}", r.rejected);
    assert!(why(&r, 1).contains("percentage or an amount"));
}

// --- a rupee sign as a text of its own ------------------------------------------------------

const MARKED_HEAD: &[(&str, u32)] = &[
    ("Description of Goods", 60),
    ("Qty", 400),
    ("Rate", 520),
    ("Taxable Value", 700),
];

/// 10 x 45.00 = 450.00, each figure with `mark` set apart at its left.
fn marked<'a>(mark: &'a str) -> [(&'a str, u32); 6] {
    [
        ("Steel Water Bottle", 60),
        ("10", 400),
        (mark, 490),
        ("45.00", 520),
        (mark, 730),
        ("450.00", 770),
    ]
}

#[test]
fn a_currency_mark_on_its_own_puts_no_row_in_doubt() {
    for mark in ["\u{20b9}", "Rs", "Rs.", "INR", "?"] {
        let row = marked(mark);
        let r = read(&[(100, MARKED_HEAD), (125, &row)]);
        let item = r.draft.items.first().unwrap();
        assert_eq!(name(item), "Steel Water Bottle", "{mark}");
        assert_eq!(rate(item), Some(45.into()), "{mark}: {:?}", r.rejected);
        assert_eq!(amount(item), Some(45_000), "{mark}");
        assert_eq!(
            r.item_rows,
            Some(ItemRows { seen: 1, read: 1 }),
            "{mark}: {:?}",
            r.rejected
        );
    }
}

/// Any other stray text is still said, and so is a `?` with no amount after it.
#[test]
fn other_stray_text_is_still_said() {
    for stray in ["#", "7"] {
        let row = marked(stray);
        let r = read(&[(100, MARKED_HEAD), (125, &row)]);
        assert_eq!(
            r.item_rows,
            Some(ItemRows { seen: 1, read: 0 }),
            "{stray}: {:?}",
            r.rejected
        );
    }
    let row: &[(&str, u32)] = &[
        ("Steel Water Bottle", 60),
        ("?", 410),
        ("45.00", 520),
        ("450.00", 770),
    ];
    let r = read(&[(100, MARKED_HEAD), (125, row)]);
    assert_eq!(
        r.item_rows,
        Some(ItemRows { seen: 1, read: 0 }),
        "{:?}",
        r.rejected
    );
}
