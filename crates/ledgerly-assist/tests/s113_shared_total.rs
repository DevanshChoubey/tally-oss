//! Round s113: the total under a column headed for State tax and Union territory tax together.
//!
//! provenance: derived. The bill is drawn in this file and every figure is invented: 2 x 500.00 and
//! 1 x 200.00 are 1,200.00, 9% of which is 108.00.

#![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

use ledgerly_assist::ocr::{OcrLine, OcrOutput, read_bill};
use ledgerly_model::Masters;

const COLUMNS: [u32; 7] = [60, 400, 520, 640, 800, 960, 1160];

fn bill(rows: &[[&str; 7]]) -> OcrOutput {
    let mut lines = Vec::new();
    for (y, row) in (0_u32..).zip(rows) {
        for (text, x) in row.iter().zip(COLUMNS).filter(|(t, _)| !t.is_empty()) {
            lines.push(OcrLine {
                page: 1,
                text: (*text).to_owned(),
                bbox: [
                    x,
                    100 + 40 * y,
                    10 * u32::try_from(text.chars().count()).unwrap(),
                    18,
                ],
                confidence_permille: 0,
                tilt_permille: None,
            });
        }
    }
    OcrOutput {
        doc_hash: "ef".repeat(32),
        lines,
    }
}

#[test]
fn the_total_under_a_shared_state_tax_column_is_state_tax() {
    let ocr = bill(&[
        [
            "Description",
            "Qty",
            "Rate",
            "Taxable Amt",
            "CGST Amt",
            "SGST/UTGST Amt",
            "",
        ],
        [
            "Steel bracket",
            "2",
            "500.00",
            "1000.00",
            "90.00",
            "90.00",
            "",
        ],
        ["Door hinge", "1", "200.00", "200.00", "18.00", "18.00", ""],
        ["Total", "3", "", "1200.00", "108.00", "108.00", ""],
    ]);
    let reading = read_bill(&ocr, &Masters::default()).unwrap();
    let taxes: Vec<(&str, i64, u16)> = reading
        .draft
        .lines
        .iter()
        .map(|l| {
            (
                l.ledger_name.value.as_str(),
                l.amount.value.get(),
                l.amount.confidence_permille,
            )
        })
        .filter(|(name, ..)| name.contains("GST"))
        .collect();
    assert_eq!(
        taxes,
        [("CGST", 10_800, 0), ("SGST", 10_800, 0)],
        "{:?}",
        reading.rejected
    );
}
