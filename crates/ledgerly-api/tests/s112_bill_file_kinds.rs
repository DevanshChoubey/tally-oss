//! Round s112: a bill comes as a PNG or JPEG photo or as a PDF, and each reaches the reader it
//! needs. A PDF's own words are read without the OCR reader; a JPEG reaches it as an upright PNG.
//!
//! Provenance (derived). The PDF is the reader's fixture, printed from
//! `ledgerly-assist/tests/fixtures/pdf/bill.html`; the values are copied from that HTML by hand.
//! Its supplier and buyer are invented.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s112_fixture;

use std::sync::{Arc, Mutex};

use ledgerly_api::{
    AiActivityKind, AiGate, Api, BillOcr, BillRead, OcrLine, OcrOutput, Proposal, ProviderInfo,
    ProviderPlace, ProviderStatus,
};
use ledgerly_assist::AssistError;
use ledgerly_core::{CancelToken, Paise};
use s112_fixture::books;

const PDF: &[u8] = include_bytes!("../../ledgerly-assist/tests/fixtures/pdf/bill-office.pdf");
/// A JPEG of 4 by 2 pixels.
const JPEG: &[u8] = include_bytes!("fixtures/s112-photo.jpg");

/// Three pages: words, a picture, words.
const MIXED: &[u8] = include_bytes!("fixtures/s112-text-and-picture.pdf");

/// The company with a reader whose models are not installed.
fn without_models() -> (tempfile::TempDir, Api, Arc<Reader>) {
    let (dir, mut api) = books(true);
    let reader = Arc::new(Reader {
        missing: true,
        ..Reader::default()
    });
    api.attach_bill_ocr(reader.clone());
    (dir, api, reader)
}

/// An OCR reader that keeps the pictures it was given and reads one line of each.
#[derive(Debug, Default)]
struct Reader {
    given: Mutex<Vec<Vec<u8>>>,
    missing: bool,
}

impl BillOcr for Reader {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: "recorded".to_owned(),
            version: "1".to_owned(),
            place: ProviderPlace::ThisComputer,
        }
    }
    fn status(&self) -> ProviderStatus {
        if self.missing {
            ProviderStatus::NotInstalled {
                reason: "the OCR model files are not there".to_owned(),
            }
        } else {
            ProviderStatus::Ready
        }
    }
    fn read_png(
        &self,
        png: &[u8],
        sha256: &str,
        _cancel: &CancelToken,
    ) -> Result<OcrOutput, AssistError> {
        self.given.lock().unwrap().push(png.to_vec());
        Ok(OcrOutput {
            doc_hash: sha256.to_owned(),
            lines: vec![OcrLine {
                tilt_permille: None,
                page: 1,
                text: "Total 68,000.00".to_owned(),
                bbox: [0, 0, 4, 2],
                confidence_permille: 0,
            }],
        })
    }
}

fn with_reader() -> (tempfile::TempDir, Api, Arc<Reader>) {
    let (dir, mut api) = books(true);
    let reader = Arc::new(Reader::default());
    api.attach_bill_ocr(reader.clone());
    (dir, api, reader)
}

fn read(api: &mut Api, bytes: &[u8]) -> BillRead {
    api.read_bill_photo(bytes, "bill", &CancelToken::new())
        .unwrap()
}

#[test]
fn a_pdf_is_read_from_its_own_words_and_no_picture_reaches_the_ocr_reader() {
    let (_dir, mut api, reader) = with_reader();
    let BillRead::Drafted { proposal, .. } = read(&mut api, PDF) else {
        panic!("expected a draft");
    };
    let Proposal::VoucherDraft(draft) = proposal else {
        panic!("expected a voucher draft");
    };
    assert_eq!(draft.invoice_number.as_ref().unwrap().value, "KS/42");
    assert_eq!(
        draft.document_total.as_ref().unwrap().value,
        Paise::new(483_800)
    );
    assert_eq!(draft.items.len(), 2);
    assert_eq!(reader.given.lock().unwrap().len(), 0);
}

#[test]
fn a_jpeg_reaches_the_ocr_reader_as_a_png() {
    let (_dir, mut api, reader) = with_reader();
    let _ = read(&mut api, JPEG);
    let given = reader.given.lock().unwrap().clone();
    assert_eq!(given.len(), 1);
    assert!(given[0].starts_with(&[0x89, b'P', b'N', b'G']));
}

/// A file cut short is refused with the reason, logged as a failed read, and makes no draft.
#[test]
fn a_damaged_pdf_makes_no_draft_and_the_log_has_the_reason() {
    let (_dir, mut api, reader) = with_reader();
    let BillRead::Failed(reason) = read(&mut api, &PDF[..900]) else {
        panic!("expected a failed read");
    };
    assert!(reason.contains("PDF is damaged"), "{reason}");
    assert_eq!(api.ai_drafts().unwrap().len(), 0);
    assert_eq!(reader.given.lock().unwrap().len(), 0);
    let log = api.ai_activity().unwrap();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].activity.kind, AiActivityKind::ReadFailed { reason });
}

/// Round s112, the coordinator's rule: nothing in a PDF with a text layer goes through OCR, so it
/// is read with no model installed, and the log says that none ran.
#[test]
fn a_pdf_with_its_own_words_needs_no_model_and_the_log_says_that_none_ran() {
    let (_dir, mut api, reader) = without_models();
    let BillRead::Drafted { id, .. } = read(&mut api, PDF) else {
        panic!("expected a draft");
    };
    assert_eq!(reader.given.lock().unwrap().len(), 0);
    let log = api.ai_activity().unwrap();
    let entry = log.iter().find(|e| e.seq == id).unwrap();
    assert_eq!(entry.activity.provider, "PDF text layer");
    assert_eq!(entry.activity.model_version, "no model ran");
    // With the models there it is the same file, read the same way.
    let (_dir, mut api, _reader) = with_reader();
    let BillRead::Drafted { id, .. } = read(&mut api, PDF) else {
        panic!("expected a draft");
    };
    let log = api.ai_activity().unwrap();
    let entry = log.iter().find(|e| e.seq == id).unwrap();
    assert_eq!(entry.activity.model_version, "no model ran");
}

/// Pages of words are never drafted from alone while a page between them was not read.
#[test]
fn a_pdf_with_a_page_that_is_a_picture_asks_for_the_models_and_names_the_page() {
    let (_dir, mut api, reader) = without_models();
    let BillRead::Refused(AiGate::NotInstalled(reason)) = read(&mut api, MIXED) else {
        panic!("expected a refusal");
    };
    assert!(reason.contains("page 2"), "{reason}");
    assert_eq!(api.ai_drafts().unwrap().len(), 0);
    assert_eq!(api.ai_activity().unwrap().len(), 0);
    assert_eq!(reader.given.lock().unwrap().len(), 0);
    // With the models the page is read with the others.
    let (_dir, mut api, reader) = with_reader();
    assert!(matches!(read(&mut api, MIXED), BillRead::Drafted { .. }));
    assert_eq!(reader.given.lock().unwrap().len(), 1);
}

#[test]
fn a_photo_still_needs_the_models_and_no_tier_or_feature_is_passed_by() {
    let (_dir, mut api, _reader) = without_models();
    assert!(matches!(
        read(&mut api, JPEG),
        BillRead::Refused(AiGate::NotInstalled(_))
    ));
    api.set_ai_tier(ledgerly_api::AiTier::Off).unwrap();
    assert_eq!(read(&mut api, PDF), BillRead::Refused(AiGate::Off));
}
