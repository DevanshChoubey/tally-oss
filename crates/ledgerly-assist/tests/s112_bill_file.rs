//! Round s112: opening a bill's file. PDFs are written by `support`, not by the reader's crate.
//!
//! provenance: derived. Every expected text is the text drawn beside it, at the place it is drawn;
//! orientations follow the EXIF table (tag 0x0112: 6 is "row 0 on the right", shown by turning
//! the stored picture 90 degrees clockwise). Names are invented.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod support;

use std::io::Cursor;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use image::{GrayImage, ImageFormat, Luma, RgbImage};
use ledgerly_assist::AssistError;
use ledgerly_assist::bill_file::{
    BillFileError, BillPage, MAX_PDF_PAGES, PDF_TEXT_PERMILLE, PageContent, open_bill,
    read_bill_file,
};
use ledgerly_assist::ocr::{OcrLine, OcrOutput, read_bill};
use ledgerly_assist::ocr_models::BillOcr;
use ledgerly_assist::provider::{ProviderInfo, ProviderPlace, ProviderStatus};
use ledgerly_core::{CancelToken, DrCr};
use ledgerly_model::Masters;
use support::{Page, Pdf, pdf};
use time::macros::date;

fn open(bytes: &[u8]) -> Result<Vec<BillPage>, BillFileError> {
    open_bill(bytes, &CancelToken::new())
}

fn words(bytes: &[u8]) -> Vec<OcrLine> {
    let pages = open(bytes).unwrap();
    let [page] = pages.as_slice() else {
        panic!("{} pages", pages.len());
    };
    let PageContent::Text(lines) = &page.content else {
        panic!("a picture");
    };
    lines.clone()
}

fn texts(bytes: &[u8]) -> Vec<(String, u16)> {
    words(bytes)
        .into_iter()
        .map(|l| (l.text, l.confidence_permille))
        .collect()
}

fn one(draw: impl FnOnce(&mut Page)) -> Vec<u8> {
    let mut page = Page::default();
    draw(&mut page);
    pdf(&[page])
}

#[test]
fn text_is_read_where_it_stands() {
    let bytes = one(|p| {
        p.text(40, 100, 10, "Grand Total");
        p.text(500, 100, 10, "17,700.00");
        p.text(40, 130, 10, "\u{915}\u{941}\u{932} \u{20b9} 5.00");
    });
    let lines = words(&bytes);
    let got: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(
        got,
        [
            "Grand Total",
            "17,700.00",
            "\u{915}\u{941}\u{932} \u{20b9} 5.00"
        ]
    );
    // Half points: x 40 is 80; the line at 100 is 200 and letters 10 high start 8 above it, at
    // 184; eleven letters of half the size are 55 points, 110 units.
    assert_eq!(lines[0].bbox, [80, 184, 110, 20]);
    assert_eq!(lines[1].bbox[0], 1000);
    // The order of Devanagari's shapes is not that of its letters, so that line waits.
    let sure: Vec<u16> = lines.iter().map(|l| l.confidence_permille).collect();
    assert_eq!(sure, [PDF_TEXT_PERMILLE, PDF_TEXT_PERMILLE, 0]);
}

#[test]
fn a_turned_page_is_read_as_it_is_shown() {
    // The page is stored upright and shown turned: /Rotate 90. Text drawn up the stored page
    // (matrix 0 1 -1 0) is level on the shown one.
    let bytes = one(|p| {
        p.extra = "/Rotate 90".to_owned();
        p.raw("BT /F1 10 Tf 0 1 -1 0 100 50 Tm (Grand Total 5.00) Tj ET");
    });
    let lines = words(&bytes);
    assert_eq!(lines[0].text, "Grand Total 5.00");
    // Shown, x is the stored y (50, so 100) and the line is the stored x (100 from the top).
    assert_eq!(lines[0].bbox[0], 100);
    assert_eq!(lines[0].bbox[1], 184);
}

#[test]
fn text_the_eye_does_not_see_waits_for_the_person() {
    let bytes = one(|p| {
        p.text(40, 100, 10, "seen");
        p.raw("3 Tr");
        p.text(40, 130, 10, "unpainted");
        p.raw("0 Tr 1 1 1 rg");
        p.text(40, 160, 10, "white");
        p.raw("0 g /OC /Layer BDC");
        p.text(40, 190, 10, "layer");
        p.raw("EMC");
        p.text(40, 220, 10, "covered");
        p.objects.push((
            "Im".to_owned(),
            "/Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 \
             /ColorSpace /DeviceGray"
                .to_owned(),
            vec![255],
        ));
        // A picture painted later over y 210 to 230 from the top.
        p.raw("q 200 0 0 20 30 612 cm /Im Do Q");
    });
    assert_eq!(
        texts(&bytes),
        [
            ("seen".to_owned(), PDF_TEXT_PERMILLE),
            ("unpainted".to_owned(), 0),
            ("white".to_owned(), 0),
            ("layer".to_owned(), 0),
            ("covered".to_owned(), 0),
        ]
    );
}

#[test]
fn a_character_the_font_does_not_name_is_never_guessed() {
    // The two-byte font maps Devanagari only; code 0041 is named nowhere.
    let bytes = one(|p| {
        p.text(40, 100, 10, "Total of the whole bill");
        p.raw("BT /F2 10 Tf 1 0 0 1 40 600 Tm <00410915> Tj ET");
    });
    let got = texts(&bytes);
    assert_eq!(got[1], ("\u{fffd}\u{915}".to_owned(), 0));
    // When most of a page is so, the page is refused.
    let bytes = one(|p| p.raw("BT /F2 10 Tf 1 0 0 1 40 600 Tm <004100420043> Tj ET"));
    assert!(matches!(
        open(&bytes),
        Err(BillFileError::UnreadablePage { page: 1, .. })
    ));
}

/// An OCR reader that keeps the pictures it was given and reads one line from each.
#[derive(Debug, Default)]
struct Keeps(Mutex<Vec<Vec<u8>>>);

impl BillOcr for Keeps {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: "keeps".to_owned(),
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
        _cancel: &CancelToken,
    ) -> Result<OcrOutput, AssistError> {
        self.0.lock().unwrap().push(png.to_vec());
        Ok(OcrOutput {
            doc_hash: sha256.to_owned(),
            lines: vec![OcrLine {
                page: 1,
                text: "Total 5.00".to_owned(),
                bbox: [1, 1, 10, 5],
                confidence_permille: 0,
                tilt_permille: None,
            }],
        })
    }
}

/// A picture 40 wide and 20 high, white with a black left upper corner.
fn marked() -> GrayImage {
    GrayImage::from_fn(40, 20, |x, y| {
        Luma([if x < 10 && y < 10 { 0 } else { 255 }])
    })
}

fn scan(matrix: &str) -> Page {
    let mut page = Page::default();
    page.objects.push((
        "Im".to_owned(),
        "/Type /XObject /Subtype /Image /Width 40 /Height 20 /BitsPerComponent 8 \
         /ColorSpace /DeviceGray"
            .to_owned(),
        marked().into_raw(),
    ));
    page.raw(&format!("q {matrix} cm /Im Do Q"));
    page
}

#[test]
fn a_scanned_page_goes_through_ocr_and_keeps_its_number() {
    let mut first = Page::default();
    first.text(40, 100, 10, "Invoice No: KS/42");
    // Page 2 shows the picture turned a quarter clockwise: its left edge along the top.
    let bytes = pdf(&[first, scan("0 -842 595 0 0 842")]);
    let ocr = Keeps::default();
    let read = read_bill_file(&bytes, "ab", Some(&ocr), &CancelToken::new()).unwrap();
    let got: Vec<(u32, &str)> = read
        .lines
        .iter()
        .map(|l| (l.page, l.text.as_str()))
        .collect();
    assert_eq!(got, [(1, "Invoice No: KS/42"), (2, "Total 5.00")]);
    let kept = ocr.0.lock().unwrap();
    let image = image::load_from_memory(&kept[0]).unwrap().into_luma8();
    assert_eq!(image.dimensions(), (20, 40));
    // Turned clockwise, the marked corner is at the upper right.
    assert_eq!(image.get_pixel(19, 0).0, [0]);
    assert_eq!(image.get_pixel(0, 0).0, [255]);
    // With no OCR reader the picture is refused, not skipped.
    assert!(matches!(
        read_bill_file(&bytes, "ab", None, &CancelToken::new()),
        Err(AssistError::Unsupported(_))
    ));
}

/// A JPEG with an EXIF orientation: the APP1 segment goes right after the first two bytes.
fn jpeg(orientation: u8) -> Vec<u8> {
    let mut plain = Vec::new();
    RgbImage::from_fn(40, 20, |x, y| {
        image::Rgb([if x < 10 && y < 10 { 0 } else { 255 }; 3])
    })
    .write_to(&mut Cursor::new(&mut plain), ImageFormat::Jpeg)
    .unwrap();
    // "Exif", a big-endian TIFF header, one entry: tag 0112, SHORT, one value.
    let mut exif = b"Exif\0\0MM\0\x2A\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
    exif.extend([orientation, 0, 0, 0, 0, 0, 0]);
    let (head, rest) = plain.split_at(2);
    let mut out = head.to_vec();
    out.extend([0xFF, 0xE1]);
    out.extend(u16::try_from(exif.len() + 2).unwrap().to_be_bytes());
    out.extend(exif);
    out.extend_from_slice(rest);
    out
}

#[test]
fn a_photo_is_turned_as_its_camera_says() {
    let upright = |orientation| {
        let pages = open(&jpeg(orientation)).unwrap();
        let PageContent::Picture { png } = &pages[0].content else {
            panic!("no picture");
        };
        image::load_from_memory(png).unwrap().into_luma8()
    };
    let dark = |image: &GrayImage, x, y| image.get_pixel(x, y).0[0] < 60;
    let stored = upright(1);
    assert_eq!(stored.dimensions(), (40, 20));
    assert!(dark(&stored, 3, 3));
    // 6: turn 90 clockwise, the corner goes to the upper right. 8: turn 90 the other way, it
    // goes to the lower left. 3: upside down, lower right.
    let six = upright(6);
    assert_eq!(six.dimensions(), (20, 40));
    assert!(dark(&six, 16, 3));
    assert!(dark(&upright(8), 3, 36));
    assert!(dark(&upright(3), 36, 16));
}

#[test]
fn a_picture_that_says_it_is_huge_is_refused_before_it_is_unpacked() {
    // A PNG head saying 60,000 by 60,000, with the CRC of those bytes left wrong or right: the
    // size is refused either way, and no memory for it is taken.
    let mut png = Vec::new();
    marked()
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .unwrap();
    png[16..20].copy_from_slice(&60_000_u32.to_be_bytes());
    png[20..24].copy_from_slice(&60_000_u32.to_be_bytes());
    let crc = crc32(&png[12..29]);
    png[29..33].copy_from_slice(&crc.to_be_bytes());
    assert_eq!(
        open(&png),
        Err(BillFileError::PictureTooLarge {
            width: 60_000,
            height: 60_000
        })
    );
}

/// The CRC of a PNG chunk (PNG specification, annex D), bit by bit.
fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |crc, b| {
        (0..8).fold(crc ^ u32::from(*b), |c, _| {
            if c & 1 == 1 {
                c >> 1 ^ 0xEDB8_8320
            } else {
                c >> 1
            }
        })
    })
}

#[test]
fn files_that_are_no_bill_or_are_damaged_say_so() {
    assert_eq!(open(b"PK\x03\x04 a zip"), Err(BillFileError::NotABill));
    assert_eq!(open(b""), Err(BillFileError::NotABill));
    assert!(matches!(
        open(b"\xFF\xD8\xFF\xE0 not a picture"),
        Err(BillFileError::DamagedPicture { .. })
    ));
    assert!(matches!(
        open(b"%PDF-1.7\nnothing here"),
        Err(BillFileError::DamagedPdf { .. })
    ));
    // Cut in half: the index at its end is gone.
    let whole = one(|p| p.text(40, 100, 10, "Grand Total 5.00"));
    assert!(matches!(
        open(&whole[..whole.len() / 2]),
        Err(BillFileError::DamagedPdf { .. })
    ));
}

#[test]
fn a_pdf_with_a_password_is_refused_as_such() {
    use lopdf::{Document, EncryptionState, EncryptionVersion, Object, Permissions};
    let bytes = one(|p| p.text(40, 100, 10, "Grand Total 5.00"));
    let locked = |user: &str| {
        let mut doc = Document::load_mem(&bytes).unwrap();
        let id = Object::string_literal("0123456789abcdef");
        doc.trailer.set("ID", vec![id.clone(), id]);
        let version = EncryptionVersion::V2 {
            document: &doc,
            owner_password: "owner",
            user_password: user,
            key_length: 128,
            permissions: Permissions::all(),
        };
        let state = EncryptionState::try_from(version).unwrap();
        doc.encrypt(&state).unwrap();
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    };
    assert_eq!(open(&locked("secret")), Err(BillFileError::PdfPassword));
    // Locked against changes only: it opens with no password, as in any reader.
    assert_eq!(texts(&locked(""))[0].0, "Grand Total 5.00");
}

#[test]
fn a_long_pdf_is_refused_not_cut_short() {
    let page = Page::default();
    let pages = vec![page; MAX_PDF_PAGES + 1];
    assert_eq!(
        open(&pdf(&pages)),
        Err(BillFileError::TooManyPages {
            pages: MAX_PDF_PAGES + 1
        })
    );
    assert!(open(&pdf(&pages[1..])).is_ok());
}

/// Files made to cost the reader memory, time or stack. Each gets an answer in good time.
#[test]
fn hostile_pdfs_get_an_answer() {
    let form = |inner: &str| {
        let mut page = Page::default();
        page.objects.push((
            "Fm".to_owned(),
            "/Type /XObject /Subtype /Form /BBox [0 0 1 1]".to_owned(),
            inner.as_bytes().to_vec(),
        ));
        page.raw("/Fm Do");
        pdf(&[page])
    };
    let cases: Vec<(&str, Vec<u8>)> = vec![
        // The form has no resources of its own, so `Fm` inside it is itself: ten times ten ...
        ("a form that draws itself", form(&"/Fm Do ".repeat(10))),
        ("states never closed", one(|p| p.raw(&"q ".repeat(100_000)))),
        ("arrays in arrays", one(|p| p.raw(&"[".repeat(100_000)))),
        (
            "a great deal of text",
            one(|p| {
                p.raw("BT /F1 1 Tf");
                p.raw(&"(aaaaaaaaaaaaaaaaaaaa) Tj ".repeat(20_000));
            }),
        ),
        ("a page that is its own parent", {
            let mut file = Pdf::default();
            let root = file.add("<< /Type /Catalog /Pages 2 0 R >>");
            file.add("<< /Type /Pages /Kids [2 0 R] /Count 1 /Parent 2 0 R >>");
            file.finish(root)
        }),
        (
            "numbers past any page",
            one(|p| {
                p.raw("99999999999999999999 0 0 99999999999999999999 1e38 -1e38 cm");
                p.raw("BT /F1 99999999999 Tf 1e30 Tc (Total) Tj ET");
            }),
        ),
        ("a bomb", {
            let mut page = Page::default();
            // 64 MB of spaces, packed.
            let packed = zlib(&vec![b' '; 64 * 1024 * 1024]);
            page.objects.push((
                "Fm".to_owned(),
                "/Type /XObject /Subtype /Form /Filter /FlateDecode".to_owned(),
                packed,
            ));
            page.raw("/Fm Do");
            pdf(&[page])
        }),
    ];
    for (what, bytes) in cases {
        let begun = Instant::now();
        let read = open(&bytes);
        assert!(
            begun.elapsed() < Duration::from_secs(20),
            "{what}: {:?}",
            begun.elapsed()
        );
        if what == "numbers past any page" {
            // Nothing lands on the page; the answer is an empty page.
            assert!(read.is_ok(), "{what}: {read:?}");
        } else {
            assert!(
                matches!(
                    read,
                    Err(BillFileError::TooComplex { .. } | BillFileError::DamagedPdf { .. })
                ),
                "{what}: {read:?}"
            );
        }
    }
}

fn zlib(bytes: &[u8]) -> Vec<u8> {
    let dict = lopdf::Dictionary::new();
    let mut stream = lopdf::Stream::new(dict, bytes.to_vec());
    stream.compress().unwrap();
    stream.content
}

#[test]
fn a_file_with_flipped_bytes_never_hangs_or_panics() {
    let bytes = one(|p| {
        p.text(40, 100, 10, "Grand Total");
        p.text(500, 100, 10, "17,700.00");
    });
    // Every 7th byte in turn, set to three values: about 1,500 files.
    for at in (0..bytes.len()).step_by(7) {
        for value in [0_u8, b'9', 0xFF] {
            let mut broken = bytes.clone();
            broken[at] = value;
            let read = open(&broken);
            assert!(
                !matches!(&read, Err(BillFileError::DamagedPdf { reason }) if reason.contains("stopped")),
                "byte {at} set to {value} stopped the reader"
            );
        }
    }
}

#[test]
fn a_cancelled_read_stops() {
    let cancel = CancelToken::new();
    cancel.cancel();
    let many: Vec<Page> = (0..5)
        .map(|_| {
            let mut p = Page::default();
            p.raw(&"0 g ".repeat(2_000));
            p
        })
        .collect();
    assert_eq!(
        open_bill(&pdf(&many), &cancel),
        Err(BillFileError::Cancelled)
    );
}

/// The same bill (`fixtures/pdf/bill.html`, invented) printed to PDF by two programs that know
/// nothing of the reader: a browser (Chromium) and an office suite (`LibreOffice`), 2026-12-26.
/// provenance: derived. Each value is copied by hand from the HTML the PDFs were printed from:
/// 100 x 40.00 less 5% is 3,800.00; 10 x 30.00 is 300.00; 18% of 4,100.00 is 738.00.
#[test]
fn pdfs_from_other_programs_read_with_nothing_wrong() {
    let browser: &[u8] = include_bytes!("fixtures/pdf/bill-browser.pdf");
    let office: &[u8] = include_bytes!("fixtures/pdf/bill-office.pdf");
    for (what, bytes) in [("browser", browser), ("office", office)] {
        let ocr = read_bill_file(bytes, "ab", None, &CancelToken::new()).unwrap();
        let r = read_bill(&ocr, &Masters::default()).unwrap();
        let d = &r.draft;
        assert_eq!(d.invoice_number.as_ref().unwrap().value, "KS/42", "{what}");
        assert_eq!(
            d.date.as_ref().unwrap().value,
            date!(2026 - 03 - 15),
            "{what}"
        );
        assert_eq!(d.supplier_gstin.as_ref().unwrap().value, "29ABCDE1234F1ZW");
        assert_eq!(d.place_of_supply.as_ref().unwrap().value, "Maharashtra");
        let lines: Vec<(&str, i64)> = d
            .lines
            .iter()
            .filter(|l| l.side == DrCr::Dr)
            .map(|l| (l.ledger_name.value.as_str(), l.amount.value.get()))
            .collect();
        assert_eq!(
            lines,
            [("Taxable Value", 410_000), ("IGST", 73_800)],
            "{what}"
        );
        assert_eq!(d.document_tax.as_ref().unwrap().value.get(), 73_800);
        let items: Vec<(&str, i64)> = d
            .items
            .iter()
            .map(|i| {
                let hsn = i.hsn.as_ref().unwrap().value.as_str();
                (hsn, i.amount.as_ref().unwrap().value.get())
            })
            .collect();
        assert_eq!(items, [("4820", 380_000), ("4202", 30_000)], "{what}");
        assert_eq!(
            d.items[0].name.value,
            "Notebook A5 ruled two hundred pages with hard cover and ribbon marker"
        );
        // The browser prints the rupee sign on a line of its own, so its total is left out.
        let total = d.document_total.as_ref().map(|t| t.value.get());
        assert_eq!(total, (what == "office").then_some(483_800));
        // The second name is partly Hindi: whatever was read of it waits for the person.
        assert_eq!(d.items[1].name.confidence_permille, 0);
    }
}
