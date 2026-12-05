//! S25: a cheque printed on a layout the user defines in millimetres.
//!
//! Source, read 2026-11-29: `help.tallysolutions.com/cheque-payments-set-up/`
//! (cheque dimensions are set in millimetres; bank formats are downloaded online, so none is built
//! in here). The field names of the layout are ours (DELIBERATE): the product's own appear only in
//! screenshots. Nothing has a default: every position is given by the user and every printed
//! value comes from the voucher.
//!
//! Provenance: `derived`. Points are 72 per 25.4 mm, rounded to the nearest point: 10 mm is
//! (10 * 720 + 127) / 254 = 28 points; 25 mm is 71; 150 mm is 425; 203 mm is 575; 92 mm is 261;
//! 160 mm is 454; 20 mm is 57; 60 mm is 170; 40 mm is 113; 30 mm is 85.
//!
//! Seen failing (2026-11-29), each against one mutation of `src/cheque.rs` or `src/pdf.rs`, then
//! restored: `points` without the `+ 127` rounding fails the first test (25 mm is 70 points, not
//! 71); `from_toml` without the `x_mm + width_mm` check fails the second (the date at 190 mm is
//! read); `push_text` with its character guard turned off fails the third (a payee no font can draw is
//! printed).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::Paise;
use ledgerly_print::cheque::{ChequeFields, ChequeLayout, render_cheque};
use ledgerly_print::pdf::PageItem;
use ledgerly_print::template::PrintError;
use time::macros::date;

const LAYOUT: &str = r"
width_mm = 203
height_mm = 92
date = { x_mm = 160, y_mm = 10, width_mm = 40 }
payee = { x_mm = 20, y_mm = 25, width_mm = 150 }
amount_words = { x_mm = 20, y_mm = 40, width_mm = 30 }
amount_figures = { x_mm = 160, y_mm = 40, width_mm = 40 }
";

fn texts(items: &[PageItem]) -> Vec<(i32, i32, String)> {
    items
        .iter()
        .map(|i| match i {
            PageItem::Text {
                x, baseline, text, ..
            } => (*x, *baseline, text.clone()),
            other @ (PageItem::Rule { .. } | PageItem::Fill { .. }) => {
                panic!("only text is printed on a cheque: {other:?}")
            }
        })
        .collect()
}

#[test]
fn every_value_is_printed_where_the_layout_puts_it() {
    let layout = ChequeLayout::from_toml(LAYOUT).unwrap();
    let doc = render_cheque(
        &layout,
        &ChequeFields {
            date: date!(2026 - 11 - 20),
            payee: "Kaveri Packaging".to_owned(),
            amount: Paise::new(5_000_000),
        },
    )
    .unwrap();
    assert_eq!(doc.pages.len(), 1);
    assert_eq!((doc.pages[0].width, doc.pages[0].height), (575, 261));
    let t = texts(&doc.pages[0].items);
    // The date at (160 mm, 10 mm), the payee at (20 mm, 25 mm), the figures at (160 mm, 40 mm).
    assert!(t.contains(&(454, 28, "20-11-2026".to_owned())), "{t:?}");
    assert!(
        t.contains(&(57, 71, "Kaveri Packaging".to_owned())),
        "{t:?}"
    );
    assert!(t.contains(&(454, 113, "50,000.00".to_owned())), "{t:?}");
    // The words "Rupees Fifty Thousand Only" wrap inside 30 mm (85 points), line after line
    // from (20 mm, 40 mm) down.
    let words: Vec<&(i32, i32, String)> = t.iter().filter(|(x, _, _)| *x == 57).collect();
    let joined: Vec<&str> = words.iter().skip(1).map(|w| w.2.as_str()).collect();
    assert_eq!(joined.join(" "), "Rupees Fifty Thousand Only");
    assert!(words.len() > 2, "{words:?}");
    assert_eq!(words[1].1, 113);
    assert!(words.windows(2).skip(1).all(|p| p[1].1 > p[0].1));
    // No page number or any other text.
    assert_eq!(t.len(), 3 + joined.len());
}

#[test]
fn a_layout_must_give_every_position_and_keep_it_on_the_cheque() {
    let missing = LAYOUT.replace("payee = { x_mm = 20, y_mm = 25, width_mm = 150 }\n", "");
    assert!(matches!(
        ChequeLayout::from_toml(&missing),
        Err(PrintError::Parse(_))
    ));
    let unknown = format!("{LAYOUT}font = \"Courier\"\n");
    assert!(matches!(
        ChequeLayout::from_toml(&unknown),
        Err(PrintError::Parse(_))
    ));
    let off = LAYOUT.replace("x_mm = 160, y_mm = 10", "x_mm = 190, y_mm = 10");
    match ChequeLayout::from_toml(&off) {
        Err(PrintError::Parse(reason)) => assert!(reason.contains("date"), "{reason}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn text_no_font_can_draw_is_refused_not_replaced() {
    let layout = ChequeLayout::from_toml(LAYOUT).unwrap();
    let out = render_cheque(
        &layout,
        &ChequeFields {
            date: date!(2026 - 11 - 20),
            payee: "\u{674E}".to_owned(),
            amount: Paise::new(100),
        },
    );
    assert!(matches!(out, Err(PrintError::Unsupported { .. })));
}
