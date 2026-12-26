//! Round s112: rules that hold for any bill, not for one design: dates, the words around a value,
//! headings that name a unit, and which line of a letterhead is the supplier.
//!
//! provenance: derived. Every bill here is invented; what each line says is read by hand from the
//! line as it is written in the test.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap"
)]

use ledgerly_assist::DraftDiscount;
use ledgerly_assist::ocr::{OcrLine, OcrOutput, OcrReading, read_bill_for, read_bill_on};
use ledgerly_core::{Gstin, Paise};
use ledgerly_model::Masters;
use time::macros::date;

const OWN: &str = "29ZZZZZ2222Z1ZA";

fn rupees(n: i64) -> i64 {
    n * 100
}

/// One row: each text with the place its left edge stands at.
type Line<'a> = &'a [(&'a str, u32)];

fn page(rows: &[Line<'_>]) -> OcrOutput {
    let mut lines = Vec::new();
    for (y, row) in (0_u32..).zip(rows) {
        for (text, x) in *row {
            lines.push(OcrLine {
                page: 1,
                text: (*text).to_owned(),
                bbox: [
                    *x,
                    60 + y * 26,
                    7 * u32::try_from(text.chars().count()).unwrap(),
                    12,
                ],
                confidence_permille: 900,
                tilt_permille: None,
            });
        }
    }
    OcrOutput {
        doc_hash: "ab".repeat(32),
        lines,
    }
}

fn read(rows: &[Line<'_>]) -> OcrReading {
    let own = [Gstin::parse(OWN).unwrap()];
    read_bill_on(
        &page(rows),
        &Masters::default(),
        &own,
        Some(date!(2026 - 12 - 26)),
    )
    .unwrap()
}

fn date_of(texts: &[&str]) -> Option<(time::Date, u16)> {
    let rows: Vec<Vec<(&str, u32)>> = texts.iter().map(|t| vec![(*t, 60)]).collect();
    let rows: Vec<Line<'_>> = rows.iter().map(Vec::as_slice).collect();
    read(&rows)
        .draft
        .date
        .map(|d| (d.value, d.confidence_permille))
}

#[test]
fn a_two_digit_year_is_read_for_the_person_when_only_one_year_fits() {
    let march = date!(2026 - 03 - 15);
    assert_eq!(date_of(&["Invoice Date: 15-03-26"]), Some((march, 0)));
    // After today, and before GST.
    assert_eq!(date_of(&["Invoice Date: 15-03-27"]), None);
    assert_eq!(date_of(&["Invoice Date: 15-03-16"]), None);
    // Without today's date it is refused as before.
    let ocr = page(&[&[("Invoice Date: 15-03-26", 60)]]);
    let r = read_bill_for(&ocr, &Masters::default(), &[]).unwrap();
    assert_eq!(r.draft.date, None);
    assert_eq!(r.rejected.len(), 1);
}

#[test]
fn a_day_and_month_that_could_change_places_wait_unless_another_date_settles_it() {
    let day_first = date!(2026 - 09 - 05);
    assert_eq!(date_of(&["Invoice Date: 05/09/2026"]), Some((day_first, 0)));
    assert_eq!(
        date_of(&["Invoice Date: 05/09/2026", "Due Date: 20/09/2026"]),
        Some((day_first, 900))
    );
    assert_eq!(
        date_of(&["Invoice Date: 05/09/2026", "Due Date: 09/20/2026"]),
        None
    );
    // The same either way, and a month in letters.
    let same = date!(2026 - 09 - 09);
    assert_eq!(date_of(&["Invoice Date: 09/09/2026"]), Some((same, 900)));
    assert_eq!(
        date_of(&["Invoice Date: 05-Sep-2026"]),
        Some((day_first, 900))
    );
}

#[test]
fn a_date_after_today_is_kept_for_the_person_and_said() {
    let r = read(&[&[("Invoice Date: 28/12/2026", 60)]]);
    let read = r.draft.date.unwrap();
    assert_eq!(
        (read.value, read.confidence_permille),
        (date!(2026 - 12 - 28), 0)
    );
    assert!(r.rejected.iter().any(|x| x.field == "date"));
}

#[test]
fn a_date_is_read_under_its_short_names() {
    let day = date!(2026 - 09 - 15);
    for text in [
        "Dt.: 15/09/2026",
        "Inv.Dt : 15-Sep-2026",
        "Invoice Dt. 15/09/2026",
    ] {
        assert_eq!(date_of(&[text]), Some((day, 900)), "{text}");
    }
}

#[test]
fn the_number_is_read_with_a_hash_or_beside_another_label() {
    let number = |rows: &[Line<'_>]| {
        read(rows)
            .draft
            .invoice_number
            .map(|n| (n.value, n.confidence_permille))
    };
    let is = |n: &str, sure: u16| Some((n.to_owned(), sure));
    assert_eq!(number(&[&[("Invoice # KS/42", 60)]]), is("KS/42", 900));
    assert_eq!(number(&[&[("Inv.No : KS/42", 60)]]), is("KS/42", 900));
    // `Table: 12` is a label and its value, not the rest of the number.
    assert_eq!(
        number(&[&[("Bill No: 7741", 60), ("Table: 12", 166)]]),
        is("7741", 900)
    );
    // `No.` alone names no document, so the person looks; two of them are not chosen between.
    assert_eq!(number(&[&[("No. 2216", 60)]]), is("2216", 0));
    assert_eq!(number(&[&[("No. 2216", 60)], &[("No. 17", 60)]]), None);
    assert_eq!(
        number(&[&[("No. 17", 60)], &[("Bill No: 7741", 60)]]),
        is("7741", 900)
    );
}

#[test]
fn a_gstin_is_read_with_words_after_it_and_under_other_names() {
    for text in [
        "GSTIN 27ZZZZZ1111Z1ZK | State Code 27",
        "GSTIN: 27ZZZZZ1111Z1ZK, Gat Road, Pune 411001",
        "GST: 27ZZZZZ1111Z1ZK",
        "Our GST No. 27ZZZZZ1111Z1ZK",
    ] {
        let r = read(&[&[(text, 60)]]);
        let read = r.draft.supplier_gstin.map(|g| g.value);
        assert_eq!(read.as_deref(), Some("27ZZZZZ1111Z1ZK"), "{text}");
    }
    // One letter wrong: the check digit does not fit, whatever follows.
    let r = read(&[&[("GSTIN 27ZZZZZ1112Z1ZK, Pune", 60)]]);
    assert_eq!(r.draft.supplier_gstin, None);
    assert_ne!(r.rejected, []);
}

/// 40,000 at 18% is 7,200.
#[test]
fn totals_are_read_under_other_ordinary_names() {
    let r = read(&[
        &[("Taxable", 60), ("40,000.00", 400)],
        &[("IGST at 18%: Rs. 7,200.00", 60)],
        &[("R/O", 60), ("0.00", 435)],
        &[("Total Bill Amount", 60), ("47,200.00", 400)],
    ]);
    let amount =
        |t: &Option<ledgerly_assist::Transcribed<Paise>>| t.as_ref().map(|t| t.value.get());
    assert_eq!(amount(&r.draft.document_total), Some(rupees(47_200)));
    assert_eq!(amount(&r.draft.round_off), Some(0));
    let lines: Vec<i64> = r.draft.lines.iter().map(|l| l.amount.value.get()).collect();
    assert!(
        lines.contains(&rupees(40_000)) && lines.contains(&rupees(7_200)),
        "{lines:?}"
    );
}

/// 200 kg at 92 is 18,400; 50 kg at 10 is 500. The heading names the unit.
#[test]
fn a_heading_that_names_a_unit_is_the_quantity() {
    for (quantity, rate) in [
        ("Quantity (Kgs)", "Rate per Kg (Rs.)"),
        ("Wt (Kgs)", "Rate/Kg"),
        ("Kgs", "Rate"),
    ] {
        let r = read(&[
            &[
                ("Particulars of Goods", 60),
                ("HSN", 250),
                (quantity, 320),
                (rate, 440),
                ("Value (Rs.)", 580),
            ],
            &[
                ("Weight block", 60),
                ("7325", 250),
                ("200", 340),
                ("92.00", 470),
                ("18,400.00", 590),
            ],
            &[
                ("Base plate", 60),
                ("7325", 250),
                ("50", 344),
                ("10.00", 470),
                ("500.00", 605),
            ],
        ]);
        let what = format!("{quantity}: {:?}", r.rejected);
        assert_eq!(r.draft.items.len(), 2, "{what}");
        let first = &r.draft.items[0];
        assert_eq!(first.name.value, "Weight block", "{what}");
        let qty = first.qty.as_ref().map(|q| q.value.0.to_string());
        assert_eq!(qty.as_deref(), Some("200"), "{what}");
        let unit = first.unit.as_ref().map(|u| u.value.as_str());
        assert_eq!(unit, Some("Kgs"), "{what}");
        let amount = first.amount.as_ref().map(|a| a.value.get());
        assert_eq!(amount, Some(rupees(18_400)), "{what}");
    }
}

/// Two known headings stand half a row lower than the others, beside one that is not known.
#[test]
fn a_heading_set_in_uneven_rows_is_one_heading() {
    let mut ocr = page(&[
        &[
            ("Quantity", 420),
            ("Rate per", 510),
            ("Discount", 600),
            ("Taxable Value", 690),
        ],
        &[
            ("Description of Goods / Part No.", 60),
            ("HSN Code", 300),
            ("Pkgs", 370),
        ],
        &[
            ("(Kgs)", 430),
            ("Kg (Rs.)", 510),
            ("(Rs.)", 610),
            ("(Rs.)", 720),
        ],
        // 200 x 92 - 400 = 18,000.
        &[
            ("Weight block", 60),
            ("7325", 310),
            ("10", 375),
            ("200", 430),
            ("92.00", 520),
            ("400.00", 610),
            ("18,000.00", 710),
        ],
    ]);
    // Taller letters, so that the rows of the heading stand close.
    for l in &mut ocr.lines {
        l.bbox[3] = 18;
    }
    let r = read_bill_for(&ocr, &Masters::default(), &[]).unwrap();
    assert_eq!(r.draft.items.len(), 1, "{:?}", r.rejected);
    let amount = r.draft.items[0].amount.as_ref().map(|a| a.value.get());
    assert_eq!(amount, Some(rupees(18_000)));
    assert_eq!(
        r.draft.items[0].discount.as_ref().map(|d| d.value),
        Some(DraftDiscount::Amount(Paise::new(rupees(400))))
    );
    assert_eq!(r.draft.items[0].hsn.as_ref().unwrap().value, "7325");
}

/// Pieces and metres both have a column: which of them the rate is for is not said.
#[test]
fn two_columns_of_units_give_no_quantity() {
    let r = read(&[
        &[
            ("Quality", 60),
            ("Pcs", 250),
            ("Mtrs", 330),
            ("Rate", 430),
            ("Amount", 560),
        ],
        &[
            ("Poplin white", 60),
            ("12", 250),
            ("600", 330),
            ("74.50", 430),
            ("44,700.00", 550),
        ],
        &[
            ("Cambric dyed", 60),
            ("5", 250),
            ("250", 330),
            ("88.00", 430),
            ("22,000.00", 550),
        ],
    ]);
    assert_eq!(r.draft.items.len(), 2, "{:?}", r.rejected);
    assert!(r.draft.items.iter().all(|i| i.qty.is_none()));
    let amount = r.draft.items[0].amount.as_ref().map(|a| a.value.get());
    assert_eq!(amount, Some(rupees(44_700)));
    assert!(r.rejected.iter().any(|x| x.field.starts_with("item row")));
}

/// A rate for a thousand is no rate for one.
#[test]
fn a_rate_for_many_is_not_the_rate() {
    let r = read(&[
        &[
            ("Particulars", 60),
            ("Qty", 250),
            ("Rate per 1000", 330),
            ("Amount", 560),
        ],
        &[
            ("Handbills", 60),
            ("5000", 250),
            ("640.00", 350),
            ("3,200.00", 550),
        ],
    ]);
    assert_eq!(r.draft.items.len(), 1, "{:?}", r.rejected);
    assert_eq!(r.draft.items[0].rate, None);
}

#[test]
fn the_name_signed_at_the_foot_or_with_a_company_ending_is_the_suppliers() {
    let name = |rows: &[Line<'_>]| {
        read(rows)
            .draft
            .party_name
            .map(|n| (n.value, n.confidence_permille))
    };
    let is = |n: &str| Some((n.to_owned(), 0));
    assert_eq!(
        name(&[
            &[("Sri Lakshmi", 300)],
            &[("Pamba Hardware", 300)],
            &[("Grand Total", 60), ("500.00", 400)],
            &[("For PAMBA HARDWARE", 400)],
        ]),
        is("Pamba Hardware")
    );
    assert_eq!(
        name(&[
            &[("chilikacloud", 300)],
            &[
                ("Invoice Number", 60),
                ("Chilika Cloud Services LLP", 200),
                ("BILLED TO", 440),
            ],
            &[
                ("CC-871", 60),
                ("Janpath", 200),
                ("Meena Stores Pvt Ltd", 440)
            ],
            &[("Grand Total", 60), ("500.00", 400)],
        ]),
        is("Chilika Cloud Services LLP")
    );
    // The value of a label is no name, nor is the court the bill names.
    assert_eq!(
        name(&[
            &[("Subject to Erode Jurisdiction", 200)],
            &[
                ("Sone Offset Printers", 60),
                ("Invoice #", 330),
                ("SO/31", 480)
            ],
            &[
                ("Exhibition Road", 60),
                ("Payment", 330),
                ("Immediate", 480)
            ],
        ]),
        is("Sone Offset Printers")
    );
    // Neither: not chosen.
    assert_eq!(
        name(&[
            &[("Sri Lakshmi", 300)],
            &[("Pamba Hardware", 300)],
            &[("Grand Total", 60), ("500.00", 400)],
        ]),
        None
    );
    // The buyer's block after `To :` is not the letterhead.
    assert_eq!(
        name(&[
            &[("NOYYAL FABRICS", 300)],
            &[("To : MEENA STORES", 60)],
            &[("DHARWAD", 60)],
        ]),
        is("NOYYAL FABRICS")
    );
}

/// 2 x 2,360 = 4,720 with 18% in it: 4,000 before tax, which the table does not print.
#[test]
fn an_amount_with_tax_in_it_is_said_and_left_out() {
    for amount in ["Total", "Amount"] {
        let r = read(&[
            &[
                ("Item", 60),
                ("Qty", 250),
                ("Price (incl. GST)", 330),
                ("GST", 500),
                (amount, 600),
            ],
            &[
                ("Table fan", 60),
                ("2", 255),
                ("2,360.00", 360),
                ("18%", 500),
                ("4,720.00", 590),
            ],
        ]);
        assert_eq!(r.draft.items.len(), 1, "{:?}", r.rejected);
        assert_eq!(r.draft.items[0].amount, None);
        assert_eq!(r.draft.items[0].rate, None);
        assert!(
            r.rejected.iter().any(|x| x.reason.contains("include tax")),
            "{:?}",
            r.rejected
        );
    }
}
