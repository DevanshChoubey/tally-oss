//! Round s113, second pass: dates with the month run into the year, figures that stay refused, and
//! dates that are never the bill's.
//!
//! provenance: derived. Every bill here is invented; what each line says is read by hand from the
//! line as it is written in the test.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap"
)]

use ledgerly_assist::ocr::{OcrLine, OcrOutput, OcrReading, read_bill_on};
use ledgerly_model::Masters;
use time::macros::date;

fn read(texts: &[&str]) -> OcrReading {
    let lines = (0_u32..)
        .zip(texts)
        .map(|(y, text)| OcrLine {
            page: 1,
            text: (*text).to_owned(),
            bbox: [
                60,
                60 + y * 26,
                7 * u32::try_from(text.chars().count()).unwrap(),
                12,
            ],
            confidence_permille: 0,
            tilt_permille: None,
        })
        .collect();
    let ocr = OcrOutput {
        doc_hash: "ab".repeat(32),
        lines,
    };
    read_bill_on(&ocr, &Masters::default(), &[], Some(date!(2026 - 12 - 26))).unwrap()
}

fn date_of(texts: &[&str]) -> Option<time::Date> {
    read(texts).draft.date.map(|d| d.value)
}

#[test]
fn a_month_name_run_into_the_year_or_the_day_is_read() {
    let day = date!(2025 - 08 - 13);
    for text in [
        "13.Aug2025",
        "13-Aug2025",
        "13/Aug2025",
        "13 Aug2025",
        "13Aug2025",
        "13Aug 2025",
        "13Aug-2025",
        "13-August2025",
        "13.Aug2025 16:02:29",
        "13-Aug-25",
        "13.Aug25",
        "13Aug25",
    ] {
        let line = format!("Invoice Date: {text}");
        assert_eq!(date_of(&[&line]), Some(day), "{text}");
    }
}

#[test]
fn a_run_together_date_keeps_every_other_rule() {
    for text in [
        // Cut short, too long, no such day, no such month, no day.
        "13.Aug202",
        "13.Aug20255",
        "31.Jun2025",
        "13.Auq2025",
        "Aug2025",
        "13th2025",
        "13.08Aug2025",
        // A two-digit year after today and before GST, as before.
        "13.Aug27",
        "13.Aug16",
    ] {
        let line = format!("Invoice Date: {text}");
        assert_eq!(date_of(&[&line]), None, "{text}");
    }
}

/// Two equal figures in one text may be one figure printed twice, or the central and the State
/// tax side by side, whose total is both together: the text alone does not say.
#[test]
fn two_figures_after_a_total_stay_refused_even_when_they_are_equal() {
    for text in [
        "Total Tax: 90.00 90.00",
        "Total GST 90.00 90.00",
        "Total 90.00 90.00",
        "Taxable Value 1250.50 1520.50",
    ] {
        let draft = read(&[text]).draft;
        assert_eq!(draft.document_tax, None, "{text}");
        assert_eq!(draft.document_total, None, "{text}");
        assert_eq!(draft.lines, [], "{text}");
    }
}

/// `1 41250.75` may be `1,41,250.75` with its comma read as a space: without the `1` it would be a
/// lakh short.
#[test]
fn a_lone_one_before_a_figure_stays_refused() {
    let r = read(&["AMOUNT BEFORE TAX :1 41250.75"]);
    assert_eq!(r.draft.lines, []);
    assert!(r.rejected.iter().any(|x| x.field == "taxable_value"));
}

const OTHER_DATES: [&str; 12] = [
    "FSSAI Exp Date: 24-Jun-2027",
    "FSSAI Exp. Dt : 24/06/2027",
    "FSSAI Expiry Date: 24-Jun-2027",
    "Expiry Date: 24-Jun-2025",
    "Mfg Date: 24-Jun-2025",
    "Mfg. Date 24/06/2025",
    "Due Date: 24-Jun-2025",
    "Payment Due Dt: 24/06/2025",
    "Valid Till Date: 24-Jun-2027",
    "Best Before Date: 24-Jun-2027",
    "Use By Date: 24-Jun-2027",
    "Packed Date: 24-Jun-2025",
];

#[test]
fn an_expiry_a_making_or_a_due_date_is_never_the_bills() {
    for text in OTHER_DATES {
        assert_eq!(date_of(&[text]), None, "{text}");
        // Nor does it stand against the bill's own.
        assert_eq!(
            date_of(&["Date: 15/09/2026", text]),
            Some(date!(2026 - 09 - 15)),
            "{text}"
        );
    }
}

#[test]
fn the_bills_date_is_read_after_another_date_in_the_same_text() {
    let day = Some(date!(2026 - 09 - 15));
    assert_eq!(date_of(&["Due Date: 30/09/2026 Date: 15/09/2026"]), day);
    assert_eq!(date_of(&["Lic valid 3 years Date: 15/09/2026"]), day);
    assert_eq!(date_of(&["Sunrise Exports Date: 15/09/2026"]), day);
}
