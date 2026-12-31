//! Round s113: the turn the bill reader read a picture at is stored with the draft, so that the
//! screen shows the picture the boxes are in, today and when the draft is opened again.
//!
//! No model is run. The reader is a double with invented text: it reads a bill from a picture
//! wider than it is high, and letters in no order from one that lies on its side.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s112_fixture;

use std::collections::BTreeMap;
use std::sync::Arc;

use ledgerly_api::{
    Api, BillOcr, BillRead, OcrLine, OcrOutput, PageTurn, ProviderInfo, ProviderPlace,
    ProviderStatus,
};
use ledgerly_assist::AssistError;
use ledgerly_core::{CancelToken, EventSeq};
use s112_fixture::books;

/// 200 wide and 300 high: a picture that lies on its side.
const SIDEWAYS: &[u8] = include_bytes!("fixtures/s113-sideways.png");
/// 300 wide and 200 high.
const UPRIGHT: &[u8] = include_bytes!("fixtures/s113-upright.png");

#[derive(Debug)]
struct Reader;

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
        // The width stands in the PNG's first chunk.
        let wide = u32::from_be_bytes(png[16..20].try_into().unwrap());
        let texts: &[&str] = if wide == 300 {
            &[
                "Tax Invoice",
                "Invoice No: KT/1042",
                "Date: 04/11/2026",
                "Total 1,180.00",
            ]
        } else {
            &["ll1 =- |"]
        };
        Ok(OcrOutput {
            doc_hash: sha256.to_owned(),
            lines: texts
                .iter()
                .zip(0_u32..)
                .map(|(text, n)| OcrLine {
                    page: 1,
                    text: (*text).to_owned(),
                    bbox: [10, 20 * n + 10, 120, 12],
                    confidence_permille: 0,
                    tilt_permille: None,
                })
                .collect(),
        })
    }
}

fn drafted(api: &mut Api, bytes: &[u8]) -> EventSeq {
    api.attach_bill_ocr(Arc::new(Reader));
    let read = api
        .read_bill_photo(bytes, "bill.png", &CancelToken::new())
        .unwrap();
    let BillRead::Drafted { id, proposal, .. } = read else {
        panic!("expected a draft: {read:?}");
    };
    // The stored draft reads back as the one returned.
    assert_eq!(api.ai_draft(id).unwrap().proposal, proposal);
    id
}

#[test]
fn a_sideways_photo_is_drafted_with_the_turn_it_was_read_at() {
    let (_dir, mut api) = books(true);
    let id = drafted(&mut api, SIDEWAYS);
    assert_eq!(
        api.draft_page_turns(id).unwrap(),
        BTreeMap::from([(1, PageTurn::Right)])
    );
}

#[test]
fn an_upright_photo_is_drafted_with_no_turn() {
    let (_dir, mut api) = books(true);
    let id = drafted(&mut api, UPRIGHT);
    assert_eq!(api.draft_page_turns(id).unwrap(), BTreeMap::new());
}
