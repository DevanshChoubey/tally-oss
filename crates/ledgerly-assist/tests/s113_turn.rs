//! Round s113: a photo taken sideways or upside down is read as well as an upright one.
//!
//! No model is run. The OCR reader is a double: it tells which way up the picture it is given
//! stands by a dark mark drawn at the upright picture's top left corner, and answers with the
//! invented text recorded for that way. The texts for the wrong ways are letters in no order, as
//! a recogniser gives for text that lies on its side. Expected values are derived from the
//! picture's geometry, written beside each.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and index"
)]

mod support;

use std::io::Cursor;
use std::sync::Mutex;

use image::{DynamicImage, GrayImage, ImageFormat, Luma};
use ledgerly_assist::AssistError;
use ledgerly_assist::bill_file::{PageTurn, read_bill_file, read_turned};
use ledgerly_assist::ocr::{OcrLine, OcrOutput};
use ledgerly_assist::ocr_models::BillOcr;
use ledgerly_assist::provider::{ProviderInfo, ProviderPlace, ProviderStatus};
use ledgerly_core::CancelToken;
use support::{Page, pdf};

/// The upright picture: 300 by 200, light, with a dark block at its top left corner.
fn upright() -> DynamicImage {
    DynamicImage::ImageLuma8(GrayImage::from_fn(300, 200, |x, y| {
        Luma([if x < 40 && y < 30 { 0 } else { 230 }])
    }))
}

fn png(image: &DynamicImage) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

/// How the mark stands in the picture given: 0 upright, 1 turned a quarter clockwise, 2 upside
/// down, 3 turned a quarter anticlockwise.
fn way(png: &[u8]) -> usize {
    let image = image::load_from_memory(png).unwrap().into_luma8();
    let (w, h) = image.dimensions();
    // A quarter turn clockwise takes the top left corner to the top right, and so on round.
    let corners = [(1, 1), (w - 2, 1), (w - 2, h - 2), (1, h - 2)];
    corners
        .iter()
        .position(|(x, y)| image.get_pixel(*x, *y).0[0] < 100)
        .unwrap()
}

/// What the double answers for each way the picture stands.
#[derive(Debug)]
struct Recorded {
    /// The texts read, by [`way`].
    texts: [&'static [&'static str]; 4],
    /// The ways asked for, in order.
    asked: Mutex<Vec<usize>>,
    /// Stops the reading after this many reads.
    cancel_after: Option<usize>,
    /// The way whose reading fails.
    fails: Option<usize>,
}

impl Recorded {
    fn new(texts: [&'static [&'static str]; 4]) -> Self {
        Recorded {
            texts,
            asked: Mutex::new(Vec::new()),
            cancel_after: None,
            fails: None,
        }
    }

    fn reads(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

impl BillOcr for Recorded {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: "recorded".to_owned(),
            version: "1".to_owned(),
            place: ProviderPlace::ThisComputer,
        }
    }

    fn status(&self) -> ProviderStatus {
        ProviderStatus::Ready
    }

    fn read_png(
        &self,
        png: &[u8],
        sha256: &str,
        cancel: &CancelToken,
    ) -> Result<OcrOutput, AssistError> {
        let way = way(png);
        let mut asked = self.asked.lock().unwrap();
        asked.push(way);
        if self.cancel_after == Some(asked.len()) {
            cancel.cancel();
        }
        if self.fails == Some(way) {
            return Err(AssistError::Output {
                reason: "recorded failure".to_owned(),
            });
        }
        let image = image::load_from_memory(png).unwrap();
        Ok(OcrOutput {
            doc_hash: sha256.to_owned(),
            lines: self.texts[way]
                .iter()
                .zip(0_u32..)
                .map(|(text, n)| OcrLine {
                    page: 1,
                    text: (*text).to_owned(),
                    // In the pixels of the picture given: the last column of each line ends at
                    // its right edge, so that the box says which picture it is in.
                    bbox: [image.width() - 60, 10 + 12 * n, 60, 10],
                    confidence_permille: 0,
                    tilt_permille: None,
                })
                .collect(),
        })
    }
}

/// A printed bill read the right way up: it shows six of a bill's words.
const BILL: &[&str] = &[
    "Tax Invoice",
    "Kaveri Traders",
    "Invoice No: KT/1042",
    "Date: 04/11/2026",
    "Taxable Amount 1,000.00",
    "Total 1,180.00",
];
const SIDEWAYS: &[&str] = &["ll1 =- |", "uu"];
const UPSIDE_DOWN: &[&str] = &["lejoL ooov", "ejnpo sjepeil", "00.081,1"];

fn printed() -> Recorded {
    Recorded::new([BILL, SIDEWAYS, UPSIDE_DOWN, SIDEWAYS])
}

fn texts(output: &OcrOutput) -> Vec<&str> {
    output.lines.iter().map(|l| l.text.as_str()).collect()
}

fn turned_read(reader: &Recorded, photo: &DynamicImage) -> (OcrOutput, PageTurn) {
    let cancel = CancelToken::new();
    read_turned(
        &png(photo),
        |png| reader.read_png(png, "ab", &cancel),
        &cancel,
    )
    .unwrap()
}

#[test]
fn a_photo_is_read_upright_whichever_way_it_was_taken() {
    // The photo as taken, and the turn that stands it up again.
    let photos = [
        (upright(), PageTurn::Unturned),
        (upright().rotate90(), PageTurn::Left),
        (upright().rotate180(), PageTurn::Half),
        (upright().rotate270(), PageTurn::Right),
    ];
    for (photo, turn) in photos {
        let reader = printed();
        let (read, turned) = turned_read(&reader, &photo);
        assert_eq!(turned, turn);
        assert_eq!(texts(&read), BILL);
        // The boxes are in the upright picture: 300 wide, so the column starts at 240.
        assert_eq!(read.lines[0].bbox, [240, 10, 60, 10]);
    }
}

#[test]
fn a_clearly_upright_picture_is_read_once() {
    let reader = printed();
    let _ = turned_read(&reader, &upright());
    assert_eq!(reader.reads(), 1);
}

#[test]
fn an_upside_down_photo_stops_at_the_turn_that_reads_as_a_bill() {
    let reader = printed();
    let (_, turn) = turned_read(&reader, &upright().rotate180());
    assert_eq!(turn, PageTurn::Half);
    assert!(reader.reads() <= 4);
}

/// A handwritten bill has few printed words: upright it gives little, and the other ways less or
/// not clearly more.
#[test]
fn a_poor_reading_stays_as_it_was_without_a_clearly_better_turn() {
    const HAND: &[&str] = &["Lakshmi Stores", "sugar 250.00", "rice 900.00"];
    // Half as much again is no clear margin.
    const MORE: &[&str] = &["Iahsmkl Serots", "raguz 00.052", "ecir 00.006 qwerty"];
    let reader = Recorded::new([HAND, SIDEWAYS, MORE, SIDEWAYS]);
    let (read, turn) = turned_read(&reader, &upright());
    assert_eq!(turn, PageTurn::Unturned);
    assert_eq!(texts(&read), HAND);
    assert_eq!(reader.reads(), 4);
}

#[test]
fn two_turns_that_read_alike_are_no_reason_to_turn() {
    const LONG: &[&str] = &["abcdefgh ijklmnop qrstuvwx abcdefgh ijklmnop qrstuvwx abcdefgh ijkl"];
    let reader = Recorded::new([SIDEWAYS, LONG, SIDEWAYS, LONG]);
    let (read, turn) = turned_read(&reader, &upright());
    assert_eq!(turn, PageTurn::Unturned);
    assert_eq!(texts(&read), SIDEWAYS);
}

/// With no printed bill word at all, what stands up must read at least twice as much.
#[test]
fn a_sideways_handwritten_bill_is_turned_by_what_it_reads() {
    const HAND: &[&str] = &[
        "Lakshmi Stores Mysuru",
        "sugar 250.00 jaggery 180.00",
        "rice 900.00 coffee powder 420.00",
        "received goods 1750.00",
    ];
    let reader = Recorded::new([HAND, SIDEWAYS, SIDEWAYS, SIDEWAYS]);
    let (read, turn) = turned_read(&reader, &upright().rotate90());
    assert_eq!(turn, PageTurn::Left);
    assert_eq!(texts(&read), HAND);
}

#[test]
fn a_turn_the_reader_fails_on_is_passed_over() {
    let mut reader = printed();
    reader.fails = Some(2);
    // Upright on its side: the turn that reads upside down fails, the upright one is found.
    let (_, turn) = turned_read(&reader, &upright().rotate90());
    assert_eq!(turn, PageTurn::Left);
}

#[test]
fn cancelling_stops_between_readings() {
    let mut reader = printed();
    reader.cancel_after = Some(1);
    let cancel = CancelToken::new();
    let read = read_turned(
        &png(&upright().rotate180()),
        |png| reader.read_png(png, "ab", &cancel),
        &cancel,
    );
    assert!(matches!(read, Err(AssistError::Cancelled)));
    assert_eq!(reader.reads(), 1);
}

#[test]
fn a_picture_too_small_to_hold_a_bill_is_read_once() {
    let small = DynamicImage::ImageLuma8(GrayImage::from_fn(80, 60, |x, y| {
        Luma([if x < 10 && y < 10 { 0 } else { 230 }])
    }));
    let reader = Recorded::new([SIDEWAYS, BILL, BILL, BILL]);
    let (read, turn) = turned_read(&reader, &small);
    assert_eq!((turn, reader.reads()), (PageTurn::Unturned, 1));
    assert_eq!(texts(&read), SIDEWAYS);
}

#[test]
fn a_bill_file_that_is_a_sideways_photo_is_read_upright() {
    let reader = printed();
    let file = png(&upright().rotate270());
    let read = read_bill_file(&file, "ab", Some(&reader), &CancelToken::new()).unwrap();
    assert_eq!(texts(&read), BILL);
}

#[test]
fn a_scanned_page_that_lies_on_its_side_is_read_upright_and_keeps_its_number() {
    let mut first = Page::default();
    first.text(40, 100, 10, "Invoice No: KS/42");
    let mut scan = Page::default();
    scan.objects.push((
        "Im".to_owned(),
        "/Type /XObject /Subtype /Image /Width 200 /Height 300 /BitsPerComponent 8 \
         /ColorSpace /DeviceGray"
            .to_owned(),
        upright().rotate90().into_luma8().into_raw(),
    ));
    scan.raw("q 595 0 0 842 0 0 cm /Im Do Q");
    let reader = printed();
    let read = read_bill_file(
        &pdf(&[first, scan]),
        "ab",
        Some(&reader),
        &CancelToken::new(),
    )
    .unwrap();
    let second: Vec<&str> = read
        .lines
        .iter()
        .filter(|l| l.page == 2)
        .map(|l| l.text.as_str())
        .collect();
    assert_eq!(second, BILL);
}
