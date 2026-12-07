//! S51: an alteration's heading names its number once.
//!
//! The mock's `payment.alter-double-entry` and `journal.alter` head the page "Payment alteration
//! PY/0305" and "Journal alteration JV/0032": the number is part of the title. The voucher screen
//! also drew the number after the title (the heading number of a new voucher, round s38), so the
//! capture of round s51 read "Payment alteration PY/0305 PY/0305". The stock screens' alterations
//! already drew it once; the invoice screen's (`sales-invoice.alter`, "Sales alteration
//! SI/0412") drew it twice too.
//!
//! Provenance: derived from the mock's headings named above.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::Api;
use ledgerly_app::Screen;
use ledgerly_app::i18n::Tr;
use ledgerly_app::screens::item_invoice::ItemInvoiceScreen;
use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
use ledgerly_core::{Clock, FinancialYear, Outcome};
use ledgerly_model::Books;
use time::OffsetDateTime;

fn sample() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    (dir, api)
}

fn books(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn an_alteration_heading_names_its_number_once() {
    let (_dir, api) = sample();
    let books = books(&api);
    for (number, title) in [
        ("PY/0305", "Payment alteration PY/0305"),
        ("JV/0032", "Journal alteration JV/0032"),
    ] {
        let id = books
            .vouchers
            .values()
            .find(|v| v.number.as_deref() == Some(number))
            .unwrap()
            .id;
        let Ok(Outcome::Value(screen)) =
            VoucherEntryScreen::alter(&books, id, FinancialYear::april(2026).unwrap())
        else {
            panic!("{number} opens");
        };
        assert_eq!(screen.page_title(&Tr::default()), title);
        assert_eq!(screen.number_heading(), None, "{number}");
    }
}

#[test]
fn an_invoice_alteration_heading_names_its_number_once() {
    let (_dir, api) = sample();
    let books = books(&api);
    let id = books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some("SI/0412"))
        .unwrap()
        .id;
    let Ok(Outcome::Value(screen)) =
        ItemInvoiceScreen::alter(&books, id, FinancialYear::april(2026).unwrap())
    else {
        panic!("SI/0412 opens");
    };
    assert_eq!(screen.title(&Tr::default()), "Sales alteration SI/0412");
    assert_eq!(screen.number_heading(), None);
}
