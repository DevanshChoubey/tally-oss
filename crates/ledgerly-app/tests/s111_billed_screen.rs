//! Round s111: the Actual and Billed quantities on the item invoice.
//!
//! Provenance: derived from <https://help.tallysolutions.com/sales-with-free-items/> (read
//! 2026-12-25: Actual is what is supplied, Billed what the customer is billed for, both under the
//! Quantity column) and <https://help.tallysolutions.com/sample-xml/> (the rate is for the billed
//! quantity). The books are the bundled sample company, all data fictional.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_app::i18n::Catalog;
use ledgerly_app::screens::item_invoice::{InvoiceMode, InvoiceRow, ItemInvoiceScreen};
use ledgerly_app::screens::setup::form::{feature_rows, more_feature_rows};
use ledgerly_core::{Clock, Decimal, FinancialYear, LedgerId, Outcome, Paise, Qty};
use ledgerly_model::{BaseVoucherKind, Books, Features, Voucher};
use time::OffsetDateTime;
use time::macros::date;

fn sample(name: &str) -> Books {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    api.books().unwrap().value().unwrap()
}

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn ledger(books: &Books, name: &str) -> LedgerId {
    let of = books.masters.ledgers.values().find(|l| l.name == name);
    of.unwrap().id
}

fn invoice(books: &Books) -> ItemInvoiceScreen {
    let types = &books.masters.voucher_types;
    let id = types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    let on = date!(2026 - 11 - 23);
    match ItemInvoiceScreen::open_in(books, id, fy(), on, InvoiceMode::Item).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

/// A sale of Hand sprayers at 1,080 with the quantities as typed.
fn sale(
    books: &Books,
    s: &mut ItemInvoiceScreen,
    actual: &str,
    billed: &str,
) -> Result<Voucher, String> {
    let sprayer = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with("Hand sprayer") && !i.batches_enabled)
        .unwrap();
    let draft = s.draft_mut();
    draft.party = Some(ledger(books, "Kisan Seva Kendra"));
    "Kisan Seva Kendra".clone_into(&mut draft.party_text);
    "27".clone_into(&mut draft.place_text);
    draft.account = Some(ledger(books, "Sales"));
    "Sales".clone_into(&mut draft.account_text);
    draft.rows = vec![InvoiceRow {
        item: Some(sprayer.id),
        item_text: sprayer.name.clone(),
        qty_text: actual.to_owned(),
        billed_text: billed.to_owned(),
        rate_text: "1080".to_owned(),
        ..InvoiceRow::default()
    }];
    s.draft()
        .build_voucher(&books.masters, fy())
        .map_err(|e| e.to_string())
}

// derived: 12 supplied and 10 billed at 1,080 = 10,800.00; none billed = 0.00; 12 billed, or nothing
// typed, is one quantity: 12 x 1,080 = 12,960.00.
#[test]
fn the_rate_is_for_the_billed_quantity() {
    let books = sample("s111_billed.ledgerly");
    let mut s = invoice(&books);
    for (billed, held, rupees) in [
        ("10", Some(10), 10_800),
        ("0", Some(0), 0),
        ("12", None, 12_960),
        ("", None, 12_960),
    ] {
        let v = sale(&books, &mut s, "12", billed).unwrap();
        let line = &v.inventory_lines[0];
        assert_eq!(line.qty, Qty(Decimal::from(12)), "{billed}");
        assert_eq!(
            line.refs.billed,
            held.map(|n| Qty(Decimal::from(n))),
            "{billed}"
        );
        assert_eq!(line.amount, Paise::new(rupees * 100), "{billed}");
        let goods: Decimal = line.godowns.iter().map(|g| g.qty.0).sum();
        assert_eq!(goods, Decimal::from(12), "{billed}");
    }
    let why = sale(&books, &mut s, "12", "ten").unwrap_err();
    assert!(why.contains("billed quantity"), "{why}");
}

// derived: the feature is "set to No, by default"; a line that holds a billed quantity shows it all the
// same.
#[test]
fn the_column_follows_the_company_and_never_hides_a_quantity() {
    let mut books = sample("s111_billed_column.ledgerly");
    let mut s = invoice(&books);
    assert!(!s.billed_column());
    sale(&books, &mut s, "12", "10").unwrap();
    assert!(s.billed_column());
    books.company.features.actual_billed = true;
    assert!(invoice(&books).billed_column());
}

// derived: the voucher opened again for alteration has the 12 and the 10 it was saved with, and builds
// the same line, with the company's switch off.
#[test]
fn an_alteration_keeps_both_quantities() {
    let mut books = sample("s111_billed_alter.ledgerly");
    let stored = books
        .vouchers
        .values()
        .find(|v| {
            v.inventory_lines.len() == 1
                && v.inventory_lines[0].refs.tracking.is_none()
                && v.inventory_lines[0].refs.order.is_none()
                && books.masters.voucher_types[&v.type_id].base == BaseVoucherKind::Sales
                && matches!(
                    ItemInvoiceScreen::alter(&books, v.id, fy()),
                    Ok(Outcome::Value(_))
                )
        })
        .unwrap()
        .id;
    // One more moved than is billed: the amount and every posting stay.
    let more = |q: Qty| Qty(q.0 + Decimal::ONE);
    let voucher = books.vouchers.get_mut(&stored).unwrap();
    let line = &mut voucher.inventory_lines[0];
    let billed = line.qty;
    line.refs.billed = Some(billed);
    line.qty = more(billed);
    line.godowns[0].qty = more(line.godowns[0].qty);
    let line = line.clone();
    let s = match ItemInvoiceScreen::alter(&books, stored, fy()).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert!(s.billed_column());
    let row = &s.draft().rows[0];
    assert_eq!(row.qty_text, line.qty.0.normalize().to_string());
    assert_eq!(row.billed_text, billed.0.normalize().to_string());
    let built = s.draft().build_voucher(&books.masters, fy()).unwrap();
    assert_eq!(built.inventory_lines[0], line);
}

#[test]
fn the_switch_is_in_the_company_details_only_and_the_words_are_in_hindi() {
    let mut features = Features::default();
    for row in feature_rows() {
        *(row.switch)(&mut features) = true;
    }
    assert!(!features.actual_billed);
    for row in more_feature_rows() {
        assert!(!row.default_on);
        *(row.switch)(&mut features) = true;
    }
    assert!(features.actual_billed);
    let catalog = Catalog::builtin().unwrap();
    let (hi, en) = (catalog.tr("hi"), catalog.tr("en"));
    for key in [
        "invoice.col.actual",
        "invoice.col.billed",
        "setup.feature.actual_billed.label",
        "setup.feature.actual_billed.hint",
        "voucher_view.quantity_billed",
    ] {
        assert!(!hi.t(key).starts_with('\u{27E6}'), "{key} is missing");
        assert_ne!(hi.t(key), en.t(key), "{key} is not translated");
    }
}
