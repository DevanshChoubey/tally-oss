//! Round s33: a saved voucher with amounts in a foreign currency is altered on the entry screen
//! (mock state `contra.alter-forex`).
//!
//! The product opens a saved voucher in alteration mode
//! (help.tallysolutions.com/edit-log-for-masters-transactions/, read 2026-12-06). A foreign amount
//! is typed "along with the foreign currency symbol" and then the rate of exchange, and is worth
//! the amount times the rate (the currency FAQ,
//! help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/, read 2026-11-30).
//! So an altered voucher's foreign amounts open as they are typed on a new voucher.
//!
//! Provenance (`derived`): the forex sample (ledgerly-sample `forex.rs`) has CT/0022 on
//! 12-11-2026, Dollar Account Dr $500 at 82 = 41,000.00 from Saptagiri Commercial Bank A/c, and
//! JV/0033 on 14-11-2026, Gulf Agro Imports Dr $1,000 at 83 = 83,000.00 (new bill GAI/01, $1,000 at
//! 83) to Export sales. CT/0022 typed again as $500 @ 83 is worth 500 x 83 = 41,500.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
use ledgerly_core::{Clock, Decimal, FinancialYear, Outcome, Paise, Rate, SignedAmount, VoucherId};
use ledgerly_model::{Books, ForexTarget, Voucher};
use time::OffsetDateTime;

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn company(dir: &tempfile::TempDir) -> Api {
    ledgerly_sample::forex::create_with_forex(
        &dir.path().join("f.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap()
}

fn books_of(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn stored(books: &Books, number: &str) -> Voucher {
    books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some(number))
        .unwrap()
        .clone()
}

fn opened(books: &Books, id: VoucherId) -> VoucherEntryScreen {
    match VoucherEntryScreen::alter(books, id, fy()) {
        Ok(Outcome::Value(screen)) => screen,
        Ok(Outcome::Unsupported(u)) => panic!("refused: {}", u.reason),
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn the_dollar_vouchers_open_with_their_amounts_as_typed_and_save_back_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let api = company(&dir);
    let books = books_of(&api);
    for number in ["CT/0022", "JV/0033"] {
        let v = stored(&books, number);
        let mut screen = opened(&books, v.id);
        screen.save(&books.masters);
        let sent = screen
            .take_save_request()
            .unwrap_or_else(|| panic!("{number}: {:?}", screen.error_text()));
        assert_eq!(sent, v, "{number}");
    }
    let contra = stored(&books, "CT/0022");
    assert_eq!(
        opened(&books, contra.id).draft().rows[0].amount_text,
        "$500 @ 82"
    );
}

#[test]
fn a_contra_typed_again_at_a_new_rate_is_worth_the_new_rate() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let books = books_of(&api);
    let v = stored(&books, "CT/0022");
    let mut screen = opened(&books, v.id);
    screen.set_amount_text(0, "$500 @ 83");
    screen.set_amount_text(1, "41500");
    screen.save(&books.masters);
    let sent = screen
        .take_save_request()
        .unwrap_or_else(|| panic!("{:?}", screen.error_text()));
    assert_eq!(sent.id, v.id);
    assert_eq!(sent.number, v.number);
    assert_eq!(
        sent.ledger_lines[0].amount,
        SignedAmount::dr(Paise::new(4_150_000))
    );
    let dollars = sent.forex_for(ForexTarget::Line(0)).unwrap();
    assert_eq!(dollars.amount, Decimal::from(500));
    assert_eq!(dollars.rate, Rate(Decimal::from(83)));
    let out = api.execute(Command::AlterVoucher(sent)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}
