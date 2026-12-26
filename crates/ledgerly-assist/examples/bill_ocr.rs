//! Runs the real `ocrs` over pictures of the measured set (`tests/support/bills.rs`). It needs the
//! two model files, so it is run by hand and is no test: the tests use the outputs it recorded.
//!
//! ```text
//! cargo run --release -p ledgerly-assist --example bill_ocr -- draw  <pages>
//! node scripts/bill-photos.cjs <pages>            # each page as a picture, 300 dpi
//! python3 scripts/bill-photos.py <pages> <photos> # one folder of photos per kind
//! cargo run --release -p ledgerly-assist --example bill_ocr -- read  <models> <photos> <lines>
//! cargo run --release -p ledgerly-assist --example bill_ocr -- score <lines>
//! cargo run --release -p ledgerly-assist --example bill_ocr -- score-designs <lines>
//! ```
//!
//! `read` keeps what `ocrs` returned as JSON, so that `score` can be run again without it.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::print_stdout,
    clippy::indexing_slicing,
    reason = "a program run by hand by whoever works on the reader"
)]

#[path = "../tests/support/mod.rs"]
mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use ledgerly_assist::bill_file::read_bill_file;
use ledgerly_assist::ocr::{OcrLine, OcrOutput};
use ledgerly_assist::ocr_models::OcrsReader;
use ledgerly_core::CancelToken;
use support::bills::{Bill, Drawn, Layout, all};
use support::draw::{as_svg, texts};
use support::measure::{Score, measure, read, show};
use support::unseen::{again, unseen};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["draw", pages] => draw(Path::new(pages)),
        ["read", models, photos, lines] => {
            recognise(Path::new(models), Path::new(photos), Path::new(lines));
        }
        ["score", lines] => score(Path::new(lines)),
        ["score-designs", lines] => score_designs(Path::new(lines)),
        _ => panic!("draw <pages> | read <models> <photos> <lines> | score <lines>"),
    }
}

fn draw(pages: &Path) {
    std::fs::create_dir_all(pages).unwrap();
    for (n, bill) in all().iter().enumerate() {
        for (page, svg) in as_svg(&texts(bill)).iter().enumerate() {
            let name = format!("{n:02}-{}.svg", page + 1);
            std::fs::write(pages.join(name), svg).unwrap();
        }
    }
}

fn sorted(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().path())
        .collect();
    found.sort();
    found
}

fn name_of(path: &Path) -> String {
    path.file_stem().unwrap().to_string_lossy().into_owned()
}

fn recognise(models: &Path, photos: &Path, lines: &Path) {
    let reader = OcrsReader::new(models);
    for kind in sorted(photos) {
        let to = lines.join(name_of(&kind));
        std::fs::create_dir_all(&to).unwrap();
        let mut times = Vec::new();
        for photo in sorted(&kind) {
            let bytes = std::fs::read(&photo).unwrap();
            let begun = Instant::now();
            let ocr = read_bill_file(&bytes, &"ab".repeat(32), Some(&reader), &CancelToken::new())
                .unwrap();
            times.push(begun.elapsed().as_millis());
            let file = to.join(format!("{}.json", name_of(&photo)));
            std::fs::write(file, serde_json::to_string_pretty(&ocr).unwrap()).unwrap();
        }
        times.sort_unstable();
        println!(
            "{}: {} pages, middle {} ms, longest {} ms",
            name_of(&kind),
            times.len(),
            times[times.len() / 2],
            times[times.len() - 1]
        );
    }
}

/// The lines of a bill's pages, each with its page number.
fn lines_of(kind: &Path, bill: usize) -> OcrOutput {
    let mut lines = Vec::new();
    for page in 1..=9 {
        let file = kind.join(format!("{bill:02}-{page}.json"));
        let Ok(json) = std::fs::read_to_string(&file) else {
            break;
        };
        let ocr: OcrOutput = serde_json::from_str(&json).unwrap();
        lines.extend(ocr.lines.into_iter().map(|l| OcrLine { page, ..l }));
    }
    assert!(
        !lines.is_empty(),
        "no lines for bill {bill} in {}",
        kind.display()
    );
    OcrOutput {
        doc_hash: "ab".repeat(32),
        lines,
    }
}

fn score(lines: &Path) {
    let mut layouts: BTreeMap<Layout, Score> = BTreeMap::new();
    let mut kinds = Vec::new();
    let (mut wrong, mut left, mut said) = (Vec::new(), Vec::new(), Vec::new());
    for kind in sorted(lines) {
        let how = name_of(&kind);
        let mut of_kind = Score::default();
        for (n, bill) in all().iter().enumerate() {
            let reading = read(&lines_of(&kind, n));
            for r in &reading.rejected {
                said.push(format!(
                    "{} ({how}): {}: '{}': {}",
                    bill.drawn.number, r.field, r.text, r.reason
                ));
            }
            let (score, w, l) = measure(bill, &how, &reading);
            layouts.entry(bill.layout).or_default().add(score);
            of_kind.add(score);
            wrong.extend(w);
            left.extend(l);
        }
        kinds.push((how, of_kind));
    }
    let by_layout: Vec<(String, Score)> = Layout::ALL
        .iter()
        .map(|(layout, name)| ((*name).to_owned(), layouts[layout]))
        .collect();
    show("ocrs, by layout", &by_layout);
    show("ocrs, by picture", &kinds);
    for note in wrong {
        println!("{note}");
    }
    for note in left {
        println!("left out: {note}");
    }
    for note in said {
        println!("said: {note}");
    }
}

/// The designs of `support::unseen`, the first six and then the five more, as pages `00-1` on.
fn score_designs(lines: &Path) {
    let designs: Vec<_> = unseen().into_iter().chain(again()).collect();
    let mut kinds = Vec::new();
    let mut each: Vec<(String, Score)> = designs
        .iter()
        .map(|d| (d.name.to_owned(), Score::default()))
        .collect();
    let mut notes = Vec::new();
    let bills: Vec<Bill> = designs
        .into_iter()
        .map(|d| Bill {
            layout: Layout::TwoColumnHead,
            drawn: Drawn {
                number: d.name,
                ..Drawn::default()
            },
            want: d.want,
        })
        .collect();
    for kind in sorted(lines) {
        let how = name_of(&kind);
        let mut of_kind = Score::default();
        for (n, bill) in bills.iter().enumerate() {
            let (score, wrong, _) = measure(bill, &how, &read(&lines_of(&kind, n)));
            of_kind.add(score);
            each[n].1.add(score);
            notes.extend(wrong);
        }
        kinds.push((how, of_kind));
    }
    show("ocrs on the designs, by picture", &kinds);
    show("ocrs on the designs, by design", &each);
    for note in notes {
        println!("{note}");
    }
}
