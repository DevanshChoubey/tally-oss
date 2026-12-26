//! Round s112: item rows and the tax summary of a bill.
//!
//! provenance: derived. Every bill is drawn in this file as cells on a page; an expected value is
//! the cell it was drawn from, and the products are worked out beside them. Names are invented.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_assist::DraftDiscount;
use ledgerly_assist::DraftItem;
use ledgerly_assist::ocr::{ItemRows, OcrLine, OcrOutput, OcrReading, read_bill};
use ledgerly_core::{Decimal, Paise, Rate, StockItemId, UnitId};
use ledgerly_model::{Masters, StockItem, ValuationMethod};

/// Rows of cells `(text, x of the left edge)`, 25 apart from `top`; letters 10 wide, 18 high.
fn page(n: u32, top: u32, rows: &[&[(&str, u32)]]) -> Vec<OcrLine> {
    let mut out = Vec::new();
    for (r, row) in rows.iter().enumerate() {
        for (text, x) in *row {
            out.push(OcrLine {
                page: n,
                text: (*text).to_owned(),
                bbox: [
                    *x,
                    top + 25 * u32::try_from(r).unwrap(),
                    10 * u32::try_from(text.chars().count()).unwrap(),
                    18,
                ],
                confidence_permille: 900,
                tilt_permille: None,
            });
        }
    }
    out
}

fn read_with(lines: Vec<OcrLine>, masters: &Masters) -> OcrReading {
    let ocr = OcrOutput {
        doc_hash: "ab".repeat(32),
        lines,
    };
    read_bill(&ocr, masters).unwrap()
}

fn read(rows: &[&[(&str, u32)]]) -> OcrReading {
    read_with(page(1, 100, rows), &Masters::default())
}

const HEAD: &[(&str, u32)] = &[
    ("Sl", 20),
    ("Description of Goods", 60),
    ("HSN/SAC", 400),
    ("Qty", 520),
    ("Rate", 620),
    ("Disc %", 720),
    ("GST %", 820),
    ("Taxable Value", 920),
];

fn name(i: &DraftItem) -> &str {
    &i.name.value
}

fn amount(i: &DraftItem) -> Option<i64> {
    i.amount.as_ref().map(|a| a.value.get())
}

#[test]
fn a_table_under_known_headings_reads_every_cell() {
    let r = read(&[
        HEAD,
        // 100 x 40.00 = 4,000.00, less 5% = 3,800.00.
        &[
            ("1", 20),
            ("Notebook A5", 60),
            ("4820", 400),
            ("100 Nos", 500),
            ("40.00", 610),
            ("5%", 740),
            ("12%", 830),
            ("3,800.00", 960),
        ],
        // 2.5 x 120.00 = 300.00; the discount cell is blank.
        &[
            ("2", 20),
            ("Binding Glue", 60),
            ("3506", 400),
            ("2.500 kg", 490),
            ("120.00", 600),
            ("18%", 830),
            ("300.00", 980),
        ],
        &[("Total", 60), ("4,100.00", 960)],
    ]);
    assert_eq!(
        r.item_rows,
        Some(ItemRows { seen: 2, read: 2 }),
        "{:?}",
        r.rejected
    );
    let [first, second] = r.draft.items.as_slice() else {
        panic!("{:?}", r.draft.items);
    };
    assert_eq!(name(first), "Notebook A5");
    assert_eq!(first.hsn.as_ref().unwrap().value, "4820");
    assert_eq!(first.qty.as_ref().unwrap().value.0, Decimal::from(100));
    assert_eq!(first.unit.as_ref().unwrap().value, "Nos");
    assert_eq!(first.rate.as_ref().unwrap().value.0, Decimal::from(40));
    assert_eq!(
        first.discount.as_ref().unwrap().value,
        DraftDiscount::Percent(Rate(Decimal::from(5)))
    );
    assert_eq!(first.gst_rate.as_ref().unwrap().value.0, Decimal::from(12));
    assert_eq!(amount(first), Some(380_000));
    assert_eq!(second.qty.as_ref().unwrap().value.0, Decimal::new(25, 1));
    assert_eq!(second.discount, None);
    assert_eq!(amount(second), Some(30_000));
    assert_eq!(r.draft.item_rows_seen, Some(2));
}

#[test]
fn a_wrapped_description_is_one_row_and_a_sub_total_is_none() {
    let r = read(&[
        HEAD,
        &[
            ("1", 20),
            ("Office Chair with", 60),
            ("9401", 400),
            ("2 Nos", 510),
            ("2,500.00", 590),
            ("5,000.00", 960),
        ],
        &[("arm rest, black", 60)],
        &[("Sub Total", 60), ("5,000.00", 960)],
        &[
            ("2", 20),
            ("Desk Lamp", 60),
            ("9405", 400),
            ("1 Nos", 510),
            ("800.00", 610),
            ("800.00", 980),
        ],
        &[("Total", 60), ("5,800.00", 960)],
    ]);
    let names: Vec<&str> = r.draft.items.iter().map(name).collect();
    assert_eq!(names, ["Office Chair with arm rest, black", "Desk Lamp"]);
    assert_eq!(r.item_rows, Some(ItemRows { seen: 2, read: 2 }));
}

#[test]
fn a_cell_that_cannot_be_read_is_said_and_the_row_kept() {
    // `1OO` has two letters for noughts.
    let r = read(&[
        HEAD,
        &[
            ("1", 20),
            ("Notebook A5", 60),
            ("4820", 400),
            ("1OO", 520),
            ("40.00", 610),
            ("4,000.00", 960),
        ],
        &[
            ("2", 20),
            ("Pencil Box", 60),
            ("4202", 400),
            ("10", 520),
            ("30.00", 610),
            ("300.00", 980),
        ],
    ]);
    assert_eq!(r.item_rows, Some(ItemRows { seen: 2, read: 1 }));
    assert_eq!(r.draft.items.first().unwrap().qty, None);
    let said: Vec<&str> = r.rejected.iter().map(|x| x.field.as_str()).collect();
    assert_eq!(said, ["item row 1", "items"]);
    assert_eq!(r.rejected[1].reason, "2 item rows seen, 1 read whole");
}

#[test]
fn a_row_with_no_description_is_counted_not_dropped() {
    let r = read(&[
        HEAD,
        &[
            ("1", 20),
            ("4820", 400),
            ("10", 520),
            ("40.00", 610),
            ("400.00", 980),
        ],
    ]);
    assert_eq!(r.item_rows, Some(ItemRows { seen: 1, read: 0 }));
    assert_eq!(r.draft.items, []);
    assert_eq!(r.draft.item_rows_seen, Some(1));
}

#[test]
fn figures_that_do_not_go_together_wait_for_the_person() {
    // 100 x 40.00 is 4,000.00, not 7,000.00.
    let r = read(&[
        HEAD,
        &[
            ("1", 20),
            ("Notebook A5", 60),
            ("4820", 400),
            ("100", 520),
            ("40.00", 610),
            ("7,000.00", 960),
        ],
    ]);
    let item = r.draft.items.first().unwrap();
    assert_eq!(amount(item), Some(700_000), "as printed");
    assert_eq!(item.amount.as_ref().unwrap().confidence_permille, 0);
    assert_eq!(item.qty.as_ref().unwrap().confidence_permille, 0);
}

#[test]
fn an_amount_beside_printed_tax_is_not_taken_as_before_tax() {
    let r = read(&[
        &[
            ("Particulars", 60),
            ("Qty", 400),
            ("Rate", 500),
            ("IGST", 620),
            ("Amount", 760),
        ],
        &[
            ("Notebook A5", 60),
            ("10", 400),
            ("40.00", 500),
            ("72.00", 620),
            ("472.00", 760),
        ],
    ]);
    assert_eq!(amount(r.draft.items.first().unwrap()), None);
    assert_eq!(r.item_rows, Some(ItemRows { seen: 1, read: 0 }));
}

#[test]
fn a_heading_in_two_rows_gives_each_head_its_columns() {
    let r = read(&[
        &[
            ("Description", 60),
            ("Taxable", 400),
            ("CGST", 560),
            ("SGST", 760),
        ],
        &[
            ("Value", 410),
            ("Rate", 520),
            ("Amount", 600),
            ("Rate", 720),
            ("Amount", 800),
        ],
        // 1,000.00 at 9% is 90.00 for each head.
        &[
            ("Pencil Box", 60),
            ("1,000.00", 400),
            ("9%", 530),
            ("90.00", 610),
            ("9%", 730),
            ("90.00", 810),
        ],
        &[
            ("Total", 60),
            ("1,000.00", 400),
            ("90.00", 610),
            ("90.00", 810),
        ],
    ]);
    let item = r.draft.items.first().unwrap();
    assert_eq!(amount(item), Some(100_000));
    // The two rates are of two heads. The reader does not add them.
    assert_eq!(item.gst_rate, None);
    let lines: Vec<(&str, i64)> = r
        .draft
        .lines
        .iter()
        .map(|l| (l.ledger_name.value.as_str(), l.amount.value.get()))
        .collect();
    assert_eq!(
        lines,
        [("Taxable Value", 100_000), ("CGST", 9_000), ("SGST", 9_000)]
    );
}

#[test]
fn the_tax_summary_gives_its_total_row_and_never_a_sum() {
    let head: &[(&str, u32)] = &[
        ("HSN/SAC", 60),
        ("Taxable Value", 300),
        ("IGST Rate", 500),
        ("IGST Amount", 650),
        ("Total Tax Amount", 850),
    ];
    let a: &[(&str, u32)] = &[
        ("4820", 60),
        ("1,000.00", 300),
        ("12%", 500),
        ("120.00", 650),
        ("120.00", 850),
    ];
    let b: &[(&str, u32)] = &[
        ("9405", 60),
        ("500.00", 320),
        ("18%", 500),
        ("90.00", 660),
        ("90.00", 860),
    ];
    let total: &[(&str, u32)] = &[
        ("Total", 60),
        ("1,500.00", 300),
        ("210.00", 650),
        ("210.00", 850),
    ];
    let r = read(&[head, a, b, total]);
    let igst = r
        .draft
        .lines
        .iter()
        .find(|l| l.ledger_name.value == "IGST")
        .unwrap();
    assert_eq!(igst.amount.value, Paise::new(21_000));
    assert_eq!(
        r.draft.document_tax.as_ref().unwrap().value,
        Paise::new(21_000)
    );
    // Without its total row there is a figure per rate and none for the head.
    let r = read(&[head, a, b]);
    assert!(r.draft.lines.iter().all(|l| l.ledger_name.value != "IGST"));
    assert_eq!(r.draft.document_tax, None);
    assert_eq!(r.draft.items, []);
}

#[test]
fn a_table_goes_on_over_the_page_with_or_without_its_heading() {
    let row1: &[(&str, u32)] = &[
        ("1", 20),
        ("Notebook A5", 60),
        ("4820", 400),
        ("10", 520),
        ("40.00", 610),
        ("400.00", 980),
    ];
    let row2: &[(&str, u32)] = &[
        ("2", 20),
        ("Pencil Box", 60),
        ("4202", 400),
        ("10", 520),
        ("30.00", 610),
        ("300.00", 980),
    ];
    let total: &[(&str, u32)] = &[("Total", 60), ("700.00", 980)];
    for repeated in [true, false] {
        let mut lines = page(
            1,
            100,
            &[HEAD, row1, &[("Carried forward", 60), ("400.00", 980)]],
        );
        lines.extend(if repeated {
            page(2, 60, &[HEAD, row2, total])
        } else {
            page(2, 60, &[row2, total])
        });
        let r = read_with(lines, &Masters::default());
        let names: Vec<&str> = r.draft.items.iter().map(name).collect();
        assert_eq!(names, ["Notebook A5", "Pencil Box"], "{repeated}");
        // A description is known by its column alone, so it waits. The amount is borne out by
        // 10 x 30.00 = 300.00, but with no heading on its page what a column holds is not
        // printed there.
        let second = &r.draft.items[1];
        assert_eq!(second.name.confidence_permille, 0);
        let kept = second.amount.as_ref().unwrap().confidence_permille;
        assert_eq!(kept, if repeated { 900 } else { 0 });
    }
}

#[test]
fn a_heading_read_as_one_text_counts_its_rows_and_reads_none() {
    let r = read(&[
        &[("Item Qty Rate Amount", 40)],
        &[("Notebook A5 100 150.00 15,000.00", 40)],
        &[("Pencil Box 10 30.00 300.00", 40)],
        &[("Total 15,300.00", 40)],
    ]);
    assert_eq!(r.draft.items, []);
    assert_eq!(r.item_rows, Some(ItemRows { seen: 2, read: 0 }));
    assert_eq!(r.draft.item_rows_seen, Some(2));
}

fn stock(id: u64, name: &str, alias: &str) -> (StockItemId, StockItem) {
    let item = serde_json::json!({
        "id": id, "name": name, "aliases": [alias], "group": null, "unit": UnitId(1),
        "alt_unit": null, "hsn": null, "gst_history": [],
        "valuation": ValuationMethod::AverageCost, "batches_enabled": false, "opening": [],
        "standard_costs": [], "tally": null,
    });
    (StockItemId(id), serde_json::from_value(item).unwrap())
}

#[test]
fn an_item_is_matched_by_its_whole_name_or_alias_and_only_once() {
    let rows: &[&[(&str, u32)]] = &[
        HEAD,
        &[
            ("1", 20),
            ("NOTEBOOK  a5", 60),
            ("4820", 400),
            ("10", 520),
            ("40.00", 610),
            ("400.00", 980),
        ],
        &[
            ("2", 20),
            ("Notebook", 60),
            ("4820", 400),
            ("10", 520),
            ("40.00", 610),
            ("400.00", 980),
        ],
    ];
    let mut m = Masters::default();
    m.stock_items.extend([stock(7, "Notebook A5", "NB5")]);
    let matched = |m: &Masters| -> Vec<Option<StockItemId>> {
        read_with(page(1, 100, rows), m)
            .draft
            .items
            .iter()
            .map(|i| i.stock_item)
            .collect()
    };
    assert_eq!(matched(&m), [Some(StockItemId(7)), None]);
    // Another item with the name as its alias: two fit, so none is taken.
    m.stock_items
        .extend([stock(8, "Ruled book", "notebook a5")]);
    assert_eq!(matched(&m), [None, None]);
}

/// `Amount` in a table that prints tax is taken when the row shows that it is before tax: 18% of
/// 1,000.00 is 180.00, while 180.00 is not the tax inside a 1,000.00 that holds it (152.54).
#[test]
fn an_amount_the_printed_tax_is_the_rate_on_is_before_tax() {
    let head: &[(&str, u32)] = &[
        ("Particulars", 60),
        ("Rate", 400),
        ("GST %", 500),
        ("IGST", 620),
        ("Amount", 760),
    ];
    let r = read(&[
        head,
        &[
            ("Desk Lamp", 60),
            ("1,000.00", 400),
            ("18%", 500),
            ("180.00", 620),
            ("1,000.00", 760),
        ],
    ]);
    assert_eq!(
        amount(r.draft.items.first().unwrap()),
        Some(100_000),
        "{:?}",
        r.rejected
    );
    let r = read(&[
        head,
        &[
            ("Desk Lamp", 60),
            ("1,000.00", 400),
            ("18%", 500),
            ("152.54", 620),
            ("1,000.00", 760),
        ],
    ]);
    assert_eq!(amount(r.draft.items.first().unwrap()), None);
}

/// A quantity over its unit, half a line up and down from the row's other figures.
#[test]
fn a_cell_of_two_lines_is_one_row() {
    let mut lines = page(
        1,
        100,
        &[&[
            ("Item", 60),
            ("HSN", 300),
            ("Qty", 400),
            ("Rate", 500),
            ("Amount", 600),
        ]],
    );
    lines.extend(page(1, 130, &[&[("Coir mat", 60), ("30.00", 400)]]));
    lines.extend(page(
        1,
        141,
        &[&[("5702", 300), ("150.00", 500), ("4,500.00", 600)]],
    ));
    lines.extend(page(1, 152, &[&[("Natural", 60), ("pcs", 400)]]));
    let r = read_with(lines, &Masters::default());
    assert_eq!(
        r.item_rows,
        Some(ItemRows { seen: 1, read: 1 }),
        "{:?}",
        r.rejected
    );
    let item = r.draft.items.first().unwrap();
    assert_eq!(name(item), "Coir mat Natural");
    assert_eq!(item.unit.as_ref().unwrap().value, "pcs");
    assert_eq!(item.qty.as_ref().unwrap().value.0, Decimal::from(30));
}

/// 100 x 60.00 = 6,000.00 is on the bill, so a total of 2,020.00 is misread (12,020.00).
#[test]
fn a_total_less_than_one_of_its_rows_is_misread() {
    let bill = |total: &'static str| {
        let row: &[(&str, u32)] = &[
            ("1", 20),
            ("Toor dal", 60),
            ("0713", 400),
            ("100", 520),
            ("60.00", 610),
            ("6,000.00", 960),
        ];
        let mut lines = page(1, 100, &[HEAD, row, &[("Grand Total", 700), (total, 960)]]);
        for l in &mut lines {
            l.confidence_permille = 0;
        }
        read_with(lines, &Masters::default())
    };
    let r = bill("2,020.00");
    assert_eq!(r.draft.document_total, None);
    assert!(r.rejected.iter().any(|x| x.field == "document_total"));
    assert!(bill("12,020.00").draft.document_total.is_some());
}

/// A small level picture, 560 wide, its boxes 11 to 14 high as letters with and without tails are:
/// found by the voucher session to lose its item rows without a word.
fn small_picture() -> Vec<OcrLine> {
    let mut out = Vec::new();
    let rows: [&[(&str, u32)]; 7] = [
        &[("Item", 30), ("Qty", 440), ("Amount", 484)],
        &[("Notebook A5", 30), ("10", 446), ("400.00", 484)],
        &[("Pencil Box", 30), ("10", 446), ("300.00", 484)],
        &[("Taxable Value", 30), ("700.00", 484)],
        &[("CGST @ 9%", 30), ("63.00", 488)],
        &[("SGST @ 9%", 30), ("63.00", 488)],
        &[("Grand Total", 30), ("826.00", 484)],
    ];
    for (r, row) in rows.iter().enumerate() {
        for (n, (text, x)) in row.iter().enumerate() {
            let high = 11 + u32::try_from((r + n) % 4).unwrap();
            out.push(OcrLine {
                page: 1,
                text: (*text).to_owned(),
                bbox: [
                    *x,
                    100 + 22 * u32::try_from(r).unwrap(),
                    6 * u32::try_from(text.len()).unwrap(),
                    high,
                ],
                confidence_permille: 0,
                tilt_permille: None,
            });
        }
    }
    out
}

/// Whatever the tilt check decides, the draft never looks complete when rows were not read.
#[test]
fn a_page_whose_rows_cannot_be_told_says_what_was_not_read() {
    for scale in [1, 3] {
        for lean in [0_u32, 40] {
            let mut lines = small_picture();
            for l in &mut lines {
                l.bbox = l.bbox.map(|v| v * scale);
                l.bbox[1] += l.bbox[0] * lean / 1000;
            }
            let r = read_with(lines, &Masters::default());
            let read = r.draft.items.iter().filter(|i| i.amount.is_some()).count();
            let what = format!("scale {scale}, lean {lean}: {:?}", r.rejected);
            assert!(r.draft.item_rows_seen >= Some(2), "{what}");
            assert!(read == 2 || !r.rejected.is_empty(), "{what}");
            let total = r.draft.document_total.is_some();
            assert!(
                total || r.rejected.iter().any(|x| x.field.starts_with("page")),
                "{what}"
            );
        }
    }
}

/// With the engine's own word on the lean the same small picture is read, whatever one line says.
#[test]
fn the_lean_the_engine_gives_is_used() {
    for lean in [0_u32, 25, 40] {
        let mut lines = small_picture();
        for (n, l) in lines.iter_mut().enumerate() {
            l.bbox[1] += l.bbox[0] * lean / 1000;
            // Only lines long enough to tell have one, and one of them is misjudged.
            let wide = l.text.chars().count() > 8;
            let said = if n == 0 {
                300
            } else {
                i32::try_from(lean).unwrap() + 3
            };
            l.tilt_permille = (wide || n == 0).then_some(said);
        }
        let r = read_with(lines, &Masters::default());
        let amounts: Vec<Option<i64>> = r.draft.items.iter().map(amount).collect();
        assert_eq!(
            amounts,
            [Some(40_000), Some(30_000)],
            "lean {lean}: {:?}",
            r.rejected
        );
        assert_eq!(r.draft.document_total.unwrap().value.get(), 82_600);
    }
}

/// A line written before the lean was recorded reads as one with none, and is written the same.
#[test]
fn a_line_with_no_lean_is_written_as_before() {
    let old = r#"{"page":1,"text":"Qty","bbox":[1,2,3,4],"confidence_permille":0}"#;
    let line: OcrLine = serde_json::from_str(old).unwrap();
    assert_eq!(line.tilt_permille, None);
    assert_eq!(serde_json::to_string(&line).unwrap(), old);
}

/// Headings the reader knows some of, but not as a table: the rows are counted, not passed over.
#[test]
fn a_table_whose_heading_is_not_known_is_counted() {
    let r = read(&[
        &[
            ("Shade", 60),
            ("HSN", 300),
            ("Thaan", 420),
            ("Rate", 520),
            ("Amount", 640),
        ],
        &[
            ("Poplin white", 60),
            ("5208", 300),
            ("600", 420),
            ("74.50", 520),
            ("44,700.00", 640),
        ],
        &[
            ("Cambric dyed", 60),
            ("5208", 300),
            ("250", 420),
            ("88.00", 520),
            ("22,000.00", 640),
        ],
    ]);
    assert_eq!(r.draft.items, []);
    assert!(
        r.draft.item_rows_seen >= Some(2),
        "{:?}",
        r.draft.item_rows_seen
    );
    assert!(
        r.rejected.iter().any(|x| x.field == "items"),
        "{:?}",
        r.rejected
    );
}
