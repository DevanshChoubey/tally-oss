//! Round s110: a sale to an ordinary customer whose source gave another GSTIN than the customer's
//! ledger has is in the return as the ledger says, and is named as a thing to check before filing.
//!
//! Provenance: `derived`. CGST Rules, rule 46(d)
//! (<https://cbic-gst.gov.in/pdf/CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-21) puts the
//! recipient's GSTIN on the invoice "if registered", and Table 4 lists sales by it, so a GSTIN that
//! differs from the ledger's is another recipient, or a ledger or a tag that is out of date. The
//! ledger's registration on the date of the sale does not have it, and the books cannot say which: the figures
//! follow the ledger and nothing is refused. The sale is 10,000.00 at 18 per cent.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Bucket, Command, Gstr1Return};
use ledgerly_core::{LedgerId, Period, VoucherId};
use ledgerly_model::{BaseVoucherKind, RegistrationType, ReservedGroup};
use s23_fixture::{
    BUYER_GSTIN, COMPANY, KA_BUYER, KA_BUYER_GSTIN, MH_BUYER, company_file, gstin_of, note_of, ok,
    party, save_note,
};
use time::macros::date;

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

/// A sale to `customer` whose source gave `tag`, and October's GSTR-1.
fn sale_with_tag(api: &mut Api, customer: LedgerId, pos: u8, tag: &str) -> Gstr1Return {
    let mut sale = note_of(BaseVoucherKind::Sales, customer, Some(pos), 10, 1_000_000);
    sale.rare
        .extra
        .insert("PARTYGSTIN".to_owned(), tag.to_owned());
    let _ = save_note(api, "INV/0001", sale);
    ok(api.gstr1(&gstin_of(COMPANY), october()))
}

// The Maharashtra buyer's ledger, and a source that named the Karnataka one: Table 4 under the
// ledger's GSTIN, both numbers in the line, the JSON still made.
#[test]
fn another_gstin_than_the_ledgers_is_named_and_not_refused() {
    let (_dir, mut api) = company_file();
    let other = gstin_of(KA_BUYER_GSTIN);
    let ret = sale_with_tag(&mut api, MH_BUYER, 27, other.as_str());
    assert_eq!(ret.gstr1.b2b.len(), 1);
    assert_eq!(ret.buckets[0].bucket, Bucket::Ready);
    assert!(ret.is_complete());
    assert_eq!(ret.to_check.len(), 1);
    assert_eq!(ret.to_check[0].0, VoucherId(1));
    let lines = api.gstr1_check_lines(&ret).unwrap();
    assert!(lines[0].contains("INV/0001"), "{lines:?}");
    assert!(lines[0].contains(other.as_str()), "{lines:?}");
    assert!(
        lines[0].contains(gstin_of(BUYER_GSTIN).as_str()),
        "{lines:?}"
    );
    let _ = ok(api.gstr1_json(&gstin_of(COMPANY), october()));
}

// A different GSTIN kept in small letters is still a different one.
#[test]
fn another_gstin_in_small_letters_is_named_too() {
    let (_dir, mut api) = company_file();
    let other = gstin_of(KA_BUYER_GSTIN).as_str().to_lowercase();
    let ret = sale_with_tag(&mut api, MH_BUYER, 27, &other);
    assert_eq!(ret.to_check.len(), 1);
}

// The same GSTIN, in the other case of letters too, and a tag that is no GSTIN say nothing.
#[test]
fn a_tag_that_agrees_or_says_nothing_is_not_named() {
    let own = gstin_of(BUYER_GSTIN);
    for tag in [
        own.as_str().to_owned(),
        own.as_str().to_lowercase(),
        "URP".to_owned(),
        String::new(),
    ] {
        let (_dir, mut api) = company_file();
        let ret = sale_with_tag(&mut api, MH_BUYER, 27, &tag);
        assert_eq!(ret.to_check, Vec::new(), "{tag}");
    }
}

// A customer marked unregistered whose source gave a GSTIN is in Table 7 and named. Once the
// ledger has that GSTIN the sale is in Table 4 with nothing to check.
#[test]
fn a_gstin_on_an_unregistered_customer_is_named_until_the_ledger_has_it() {
    let (_dir, mut api) = company_file();
    let registered = party(
        KA_BUYER,
        "Ka Buyer",
        ReservedGroup::SundryDebtors,
        KA_BUYER_GSTIN,
        29,
    );
    let mut unregistered = registered.clone();
    let details = unregistered.party.as_mut().unwrap();
    details.registration = RegistrationType::Unregistered;
    details.gstin = None;
    ok(api.execute(Command::AlterLedger(unregistered)));
    let given = gstin_of(KA_BUYER_GSTIN);
    let ret = sale_with_tag(&mut api, KA_BUYER, 29, given.as_str());
    assert_eq!((ret.gstr1.b2cs.len(), ret.gstr1.b2b.len()), (1, 0));
    assert!(ret.is_complete());
    assert_eq!(ret.to_check.len(), 1);
    assert!(ret.to_check[0].1.contains(given.as_str()));
    assert!(ret.to_check[0].1.contains("an unregistered buyer"));

    ok(api.execute(Command::AlterLedger(registered)));
    let ret = ok(api.gstr1(&gstin_of(COMPANY), october()));
    assert_eq!((ret.gstr1.b2cs.len(), ret.gstr1.b2b.len()), (0, 1));
    assert_eq!(ret.to_check, Vec::new());
}
