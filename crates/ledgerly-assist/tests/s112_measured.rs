//! Round s112: the measured set. Thirty-one invented bills in ten layouts (`support::bills`, the
//! expected values written by hand beside each) are drawn, then read two ways: as PDFs with a
//! text layer, and as lines such as an OCR engine might return for photos of them, tilted, cut
//! and misread.
//!
//! These are drawn bills, not scans of real ones, and `ocrs` was not run on them: the figures
//! measure the bill reader, not the OCR engine. Run with `-- --nocapture` for the table.
//!
//! What must hold: **no value that is wrong is unmarked.** A wrong value is one that differs from
//! what a person reads there, or one read where the bill prints none.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::print_stdout,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod support;

use std::collections::BTreeMap;

use ledgerly_assist::bill_file::read_bill_file;
use ledgerly_assist::ocr::{OcrOutput, read_bill};
use ledgerly_core::CancelToken;
use ledgerly_model::Masters;
use support::bills::{Bill, Drawn, Layout, Want, all};
use support::draw::{PHOTOS, as_ocr, as_pdf, texts};
use support::measure::{Score, measure, read, show};
use support::unseen::{Unseen, again, third, unseen};

fn by_layout(scores: &BTreeMap<Layout, Score>) -> Vec<(String, Score)> {
    Layout::ALL
        .iter()
        .map(|(layout, name)| ((*name).to_owned(), scores[layout]))
        .collect()
}

#[test]
fn the_set_has_thirty_bills_and_three_of_each_layout() {
    let bills = all();
    assert!(bills.len() >= 30, "{}", bills.len());
    for (layout, name) in Layout::ALL {
        let count = bills.iter().filter(|b| b.layout == layout).count();
        assert!(count >= 3, "{name}: {count}");
    }
}

#[test]
fn pdfs_with_a_text_layer_give_nothing_wrong() {
    let mut scores: BTreeMap<Layout, Score> = BTreeMap::new();
    let mut notes = Vec::new();
    for bill in all() {
        let file = as_pdf(&texts(&bill));
        let ocr = read_bill_file(&file, &"ab".repeat(32), None, &CancelToken::new()).unwrap();
        let (score, wrong, left) = measure(&bill, "PDF", &read(&ocr));
        for l in left {
            println!("left out: {l}");
        }
        scores.entry(bill.layout).or_default().add(score);
        notes.extend(wrong);
        // The same without telling the reader which GSTIN is the company's own.
        let untold = read_bill(&ocr, &Masters::default()).unwrap();
        let (score, wrong, _) = measure(&bill, "PDF, own GSTIN not told", &untold);
        assert_eq!(score.wrong_unmarked, 0, "{wrong:#?}");
    }
    show("PDF with a text layer", &by_layout(&scores));
    for note in &notes {
        println!("{note}");
    }
    let mut total = Score::default();
    for s in scores.values() {
        total.add(*s);
    }
    assert_eq!(total.wrong_unmarked, 0, "{notes:#?}");
    // A floor under what was read when the set was made (570 of 576), so that a change that
    // reads less is seen.
    assert!(total.right >= 570, "{total:?}");
}

/// The three designs, with what a person reads on each.
#[allow(clippy::too_many_lines, reason = "one table of cases")]
fn designs() -> [(&'static [u8], Want); 3] {
    [
        (
            include_bytes!("fixtures/pdf/design-modern.pdf"),
            Want {
                number: "INV-000123",
                date: "2026-06-04",
                gstin: "32ZZZZZ1111Z1ZT",
                name: "Malabar Coir Works Pvt. Ltd.",
                place: "Karnataka (29)",
                taxable: "5580.00",
                round_off: "0.40",
                total: "5935.00",
                // The name is the whole description cell, as in the rest of the set (corrected in
                // the same round: it was first labelled with the cell's first line alone).
                items: &[
                    [
                        "Coir mat Natural, 60 x 40 cm",
                        "5702",
                        "30",
                        "pcs",
                        "150",
                        "",
                        "5",
                        "4500.00",
                    ],
                    ["Rope bundle", "5607", "12", "kg", "90", "", "12", "1080.00"],
                ],
                ..Want::default()
            },
        ),
        (
            include_bytes!("fixtures/pdf/design-trader.pdf"),
            Want {
                number: "A-1187",
                date: "2026-02-14",
                gstin: "29ZZZZZ1111Z1ZG",
                name: "SHARAVATHI AGRO TRADERS",
                taxable: "15676.00",
                cgst: "240.00",
                sgst: "240.00",
                total: "16156.00",
                items: &[
                    [
                        "Urea 45 kg",
                        "3102",
                        "40",
                        "",
                        "240",
                        "Rs 0.00",
                        "",
                        "9600.00",
                    ],
                    ["Paddy seed", "1006", "100", "", "62", "2%", "", "6076.00"],
                ],
                ..Want::default()
            },
        ),
        (
            include_bytes!("fixtures/pdf/design-software.pdf"),
            Want {
                number: "PS/26-27/09",
                date: "2026-07-01",
                gstin: "37ZZZZZ1111Z1ZJ",
                name: "Pennar Software LLP",
                taxable: "12000.00",
                igst: "2160.00",
                total: "14160.00",
                // The number and the SAC are printed inside the description.
                items: &[[
                    "1. Billing software, yearly (HSN/SAC: 997331)",
                    "997331",
                    "1",
                    "",
                    "12000",
                    "",
                    "18",
                    "12000.00",
                ]],
                ..Want::default()
            },
        ),
    ]
}

/// Three bills in designs the reader was not written for: laid out in HTML after the reader and the
/// set above were finished, and printed by a browser (Chromium, 2026-12-26). One thing was changed
/// after seeing them read: `Rounding` became a label. The labels and tables above were chosen by whoever wrote the reader, so this row says more about a
/// bill it has not met. provenance: derived, copied by hand from the HTML beside each PDF.
#[test]
fn designs_the_reader_was_not_written_for_give_nothing_wrong() {
    let mut rows = Vec::new();
    for (file, want) in designs() {
        let ocr = read_bill_file(file, &"ab".repeat(32), None, &CancelToken::new()).unwrap();
        let bill = Bill {
            layout: Layout::TwoColumnHead,
            drawn: Drawn {
                number: want.number,
                ..Drawn::default()
            },
            want,
        };
        let (score, wrong, left) = measure(&bill, "PDF", &read(&ocr));
        for l in left {
            println!("left out: {l}");
        }
        assert_eq!(score.wrong_unmarked, 0, "{wrong:#?}");
        rows.push((bill.drawn.number.to_owned(), score));
    }
    show("PDFs in designs the reader was not written for", &rows);
}

/// Six designs drawn after the reader was finished: see `support::unseen`.
#[test]
fn unseen_designs() {
    measure_designs("PDFs in designs never tuned for, first six", unseen());
}

/// Five more, drawn after the mending: see `support::unseen::again`.
#[test]
fn unseen_designs_again() {
    measure_designs("PDFs in designs never tuned for, five more", again());
}

/// Six more by other tools, measured once: see `support::unseen::third`.
#[test]
fn unseen_designs_by_another_tool() {
    measure_designs("PDFs by another tool, never tuned for", third());
}

fn measure_designs(title: &str, designs: Vec<Unseen>) {
    let mut rows = Vec::new();
    let mut notes = Vec::new();
    for design in designs {
        let ocr = read_bill_file(design.pdf, &"ab".repeat(32), None, &CancelToken::new()).unwrap();
        let bill = Bill {
            layout: Layout::TwoColumnHead,
            drawn: Drawn::default(),
            want: design.want,
        };
        let reading = read(&ocr);
        let (score, wrong, left) = measure(&bill, design.name, &reading);
        for l in left {
            println!("left out: {l}");
        }
        for r in reading.rejected {
            println!("said: {}: {}: {}", design.name, r.field, r.reason);
        }
        notes.extend(wrong);
        rows.push((design.name.to_owned(), score));
    }
    show(title, &rows);
    for n in &notes {
        println!("{n}");
    }
    let unmarked: usize = rows.iter().map(|(_, s)| s.wrong_unmarked).sum();
    assert_eq!(unmarked, 0, "{notes:#?}");
}

#[test]
fn simulated_photos_give_nothing_wrong_that_is_not_marked() {
    let mut scores: BTreeMap<Layout, Score> = BTreeMap::new();
    let mut photos: Vec<(String, Score)> = Vec::new();
    let mut notes = Vec::new();
    for photo in PHOTOS {
        let mut of_photo = Score::default();
        for (n, bill) in all().iter().enumerate() {
            let ocr = as_ocr(&texts(bill), photo, u64::try_from(n).unwrap());
            let (score, wrong, left) = measure(bill, photo.name, &read(&ocr));
            if photo.name == "clean" {
                for l in left {
                    println!("left out: {l}");
                }
            }
            scores.entry(bill.layout).or_default().add(score);
            of_photo.add(score);
            notes.extend(wrong);
        }
        photos.push((photo.name.to_owned(), of_photo));
    }
    show("Simulated OCR lines, by layout", &by_layout(&scores));
    show("Simulated OCR lines, by photo", &photos);
    for note in &notes {
        println!("{note}");
    }
    let unmarked: usize = scores.values().map(|s| s.wrong_unmarked).sum();
    assert_eq!(unmarked, 0, "{notes:#?}");
}

/// What `ocrs` 0.14.0 itself returned for made pictures of five of the bills, recorded 2026-12-26 by
/// `examples/bill_ocr.rs` with the two model files (the test needs neither). provenance: the lines
/// are observed; what a person reads on each bill is `support::bills`, written by hand.
#[test]
fn recorded_ocrs_lines_give_nothing_wrong_that_is_not_marked() {
    // The bill's place in the set, its lines, and a floor under what was read when recorded.
    let recorded: [(&str, usize, &str, usize); 5] = [
        (
            "clean 200",
            6,
            include_str!("fixtures/ocrs/set-06-clean-200.json"),
            21,
        ),
        (
            "photo 300",
            6,
            include_str!("fixtures/ocrs/set-06-photo-300.json"),
            20,
        ),
        (
            "photo 200",
            4,
            include_str!("fixtures/ocrs/set-04-photo-200.json"),
            9,
        ),
        (
            "photo 150",
            8,
            include_str!("fixtures/ocrs/set-08-photo-150.json"),
            24,
        ),
        (
            "Hindi, photo 220",
            25,
            include_str!("fixtures/ocrs/set-25-photo-220.json"),
            3,
        ),
    ];
    let bills = all();
    let mut rows = Vec::new();
    for (how, n, lines, floor) in recorded {
        let ocr: OcrOutput = serde_json::from_str(lines).unwrap();
        let (score, wrong, _) = measure(&bills[n], how, &read(&ocr));
        assert_eq!(score.wrong_unmarked, 0, "{wrong:#?}");
        assert_eq!(
            score.right, score.right_marked,
            "all of it waits for the person"
        );
        assert!(score.right >= floor, "{how}: {score:?}");
        rows.push((format!("{} ({how})", bills[n].drawn.number), score));
    }
    show("Recorded from ocrs", &rows);
}
