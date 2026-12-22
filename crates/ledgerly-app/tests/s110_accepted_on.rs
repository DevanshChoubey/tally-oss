//! Round s110: the day a purchase bill was accepted, typed in More details of the invoice screen.
//!
//! Provenance: derived. The voucher holds the date typed; a purchase opened for alteration shows
//! the date it was saved with; an invoice of another kind holds none.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, ApiError, Command};
use ledgerly_app::screens::item_invoice::{InvoiceError, ItemInvoiceScreen};
use ledgerly_core::{Clock, FinancialYear, Outcome, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books};
use time::OffsetDateTime;
use time::macros::date;

fn sample(name: &str) -> (Api, Books) {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let mut api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    // The sample's books are locked to 31-10-2026; the lock is moved back so its vouchers can be
    // altered (a locked period refuses that).
    api.execute(ledgerly_api::Command::LockPeriod(date!(2026 - 04 - 01)))
        .unwrap();
    let books = api.books().unwrap().value().unwrap();
    (api, books)
}

/// The first voucher of `kind` the invoice screen opens for alteration.
fn first(
    books: &Books,
    kind: BaseVoucherKind,
    fy: FinancialYear,
) -> (VoucherId, ItemInvoiceScreen) {
    books
        .vouchers
        .values()
        .filter(|v| {
            books
                .masters
                .voucher_types
                .get(&v.type_id)
                .is_some_and(|t| t.base == kind)
        })
        .find_map(|v| match ItemInvoiceScreen::alter(books, v.id, fy) {
            Ok(Outcome::Value(s)) => Some((v.id, s)),
            Ok(Outcome::Unsupported(_)) | Err(_) => None,
        })
        .unwrap()
}

#[test]
fn a_purchase_keeps_the_day_typed_and_opens_with_the_day_it_was_saved_with() {
    let (mut api, books) = sample("s110_accepted.ledgerly");
    let fy = FinancialYear::april(2026).unwrap();
    let (id, mut s) = first(&books, BaseVoucherKind::Purchase, fy);
    assert_eq!(s.draft().acceptance_text, "");
    "2-4-2027".clone_into(&mut s.draft_mut().acceptance_text);
    let v = s.draft().build_voucher(&books.masters, fy).unwrap();
    assert_eq!(v.rare.acceptance_date, Some(date!(2027 - 04 - 02)));
    "soon".clone_into(&mut s.draft_mut().acceptance_text);
    assert!(matches!(
        s.draft().build_voucher(&books.masters, fy),
        Err(InvoiceError::AcceptanceDate(_))
    ));

    // The sample's books are locked up to 31 Oct 2026 and the bill is older: it is altered once the
    // lock is moved back to the day the books begin.
    let day = Some(date!(2027 - 04 - 02));
    let refused = api.set_bill_acceptance(id, day);
    assert!(
        matches!(&refused, Err(ApiError::Engine(e))
            if e.to_string().contains("locked up to 2026-10-31")),
        "{refused:?}"
    );
    let unlocked = api.execute(Command::LockPeriod(books.company.books_begin));
    assert!(matches!(unlocked, Ok(Outcome::Value(_))), "{unlocked:?}");
    let saved = api.set_bill_acceptance(id, day).unwrap();
    assert!(matches!(saved, Outcome::Value(_)));
    let books = api.books().unwrap().value().unwrap();
    let Outcome::Value(again) = ItemInvoiceScreen::alter(&books, id, fy).unwrap() else {
        panic!("the purchase did not open for alteration");
    };
    assert_eq!(again.draft().acceptance_text, "02-04-2027");
}

#[test]
fn a_sale_holds_no_day_of_acceptance() {
    let (_api, books) = sample("s110_accepted_sale.ledgerly");
    let fy = FinancialYear::april(2026).unwrap();
    let (_, mut s) = first(&books, BaseVoucherKind::Sales, fy);
    "2-4-2027".clone_into(&mut s.draft_mut().acceptance_text);
    let v = s.draft().build_voucher(&books.masters, fy).unwrap();
    assert_eq!(v.rare.acceptance_date, None);
}
