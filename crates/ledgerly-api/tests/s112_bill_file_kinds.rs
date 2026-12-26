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
    AiActivityKind, Api, BillOcr, BillRead, OcrLine, OcrOutput, Proposal, ProviderInfo,
    ProviderPlace, ProviderStatus,
};
use ledgerly_assist::AssistError;
use ledgerly_core::{CancelToken, Paise};
use s112_fixture::books;

const PDF: &[u8] = include_bytes!("../../ledgerly-assist/tests/fixtures/pdf/bill-office.pdf");
/// A JPEG of 4 by 2 pixels.
const JPEG: &[u8] = include_bytes!("fixtures/s112-photo.jpg");

/// An OCR reader that keeps the pictures it was given and reads one line of each.
#[derive(Debug, Default)]
struct Reader(Mutex<Vec<Vec<u8>>>);

impl BillOcr for Reader {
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
        _cancel: &CancelToken,
    ) -> Result<OcrOutput, AssistError> {
        self.0.lock().unwrap().push(png.to_vec());
        Ok(OcrOutput {
            doc_hash: sha256.to_owned(),
            lines: vec![OcrLine {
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
    assert_eq!(reader.0.lock().unwrap().len(), 0);
}

#[test]
fn a_jpeg_reaches_the_ocr_reader_as_a_png() {
    let (_dir, mut api, reader) = with_reader();
    let _ = read(&mut api, JPEG);
    let given = reader.0.lock().unwrap().clone();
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
    assert_eq!(reader.0.lock().unwrap().len(), 0);
    let log = api.ai_activity().unwrap();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].activity.kind, AiActivityKind::ReadFailed { reason });
}
