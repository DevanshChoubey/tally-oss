//! Round s111: the screens of a company with several GSTINs: an invoice to its own other GSTIN asks
//! what the value rests on, and the CMP-08 screen shows one composition GSTIN at a time.
//!
//! Provenance: derived. CGST Rules, rule 28
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>) and CGST Act s.10(2),
//! proviso, and s.25(4) (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>), read
//! 2026-12-25. The second GSTIN is of the sample company's PAN in another State.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, RULE_28_KEY, Rule28Value};
use ledgerly_app::screens::cmp08::cmp08_screen;
use ledgerly_app::screens::item_invoice::{InvoiceMode, ItemInvoiceScreen};
use ledgerly_core::{Clock, FinancialYear, Gstin, Outcome, gstin_check_character};
use ledgerly_model::{BaseVoucherKind, Books};
use time::OffsetDateTime;
use time::macros::date;

fn sample(name: &str) -> Api {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

fn books_of(api: &Api) -> Books {
    api.books().unwrap().value().unwrap()
}

/// The sample company with a second GSTIN, and the two GSTINs.
fn two(name: &str) -> (Api, Gstin, Gstin) {
    let mut api = sample(name);
    let books = books_of(&api);
    let own = books.company.registrations[0].gstin.clone();
    let other = if own.as_str().starts_with("29") {
        "27"
    } else {
        "29"
    };
    let first14 = format!("{other}{}", &own.as_str()[2..14]);
    let check = gstin_check_character(&first14).unwrap();
    let other = Gstin::parse(&format!("{first14}{check}")).unwrap();
    let added = api.add_gst_registration(&other, books.company.fy_start, false);
    assert!(matches!(added, Ok(Outcome::Value(()))), "{added:?}");
    (api, own, other)
}

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

#[test]
fn an_invoice_to_the_other_gstin_keeps_what_its_value_rests_on_and_no_other_invoice_does() {
    let (api, own, other) = two("s111_own_invoice.ledgerly");
    let mut books = books_of(&api);
    let id = |books: &Books, name: &str| {
        let found = books.masters.ledgers.values().find(|l| l.name == name);
        found.unwrap().id
    };
    let party = id(&books, "Kisan Seva Kendra");
    let account = id(&books, "Sales");
    let types = &books.masters.voucher_types;
    let sales = types.values().find(|t| t.base == BaseVoucherKind::Sales);
    let (sales, on) = (sales.unwrap().id, date!(2026 - 11 - 21));
    let items = &books.masters.stock_items;
    let item = items.values().find(|i| i.name == "Hand sprayer 16 L");
    let item = item.unwrap().id;
    let Outcome::Value(mut s) =
        ItemInvoiceScreen::open_in(&books, sales, fy(), on, InvoiceMode::Item).unwrap()
    else {
        panic!("the invoice did not open");
    };
    let d = s.draft_mut();
    d.party = Some(party);
    "Kisan Seva Kendra".clone_into(&mut d.party_text);
    other.state().unwrap().name().clone_into(&mut d.place_text);
    d.account = Some(account);
    "Sales".clone_into(&mut d.account_text);
    let row = &mut d.rows[0];
    row.item = Some(item);
    "Hand sprayer 16 L".clone_into(&mut row.item_text);
    "2".clone_into(&mut row.qty_text);
    "1300".clone_into(&mut row.rate_text);
    s.registration_mut().choose(&own);
    s.set_own_supply_value(Some(Rule28Value::FullCredit));

    let kept = |s: &ItemInvoiceScreen, books: &Books| {
        let v = s.draft().build_voucher(&books.masters, fy()).unwrap();
        v.rare.extra.get(RULE_28_KEY).cloned()
    };
    // The party is a customer: the answer is not saved.
    assert_eq!(kept(&s, &books), None);
    // The party holds the company's other GSTIN.
    let ledger = books.masters.ledgers.get_mut(&party).unwrap();
    ledger.party.as_mut().unwrap().gstin = Some(other);
    assert_eq!(kept(&s, &books).as_deref(), Some("full_credit"));
}

#[test]
fn the_cmp08_screen_offers_each_gstin_when_all_are_on_composition() {
    let (api, own, other) = two("s111_cmp08.ledgerly");
    let mut books = books_of(&api);
    let today = date!(2026 - 11 - 21);
    books.company.registrations[0].composition = true;
    // Beside a regular GSTIN the screen opens and its statement is refused by `Api::cmp08`, which
    // reads whether that GSTIN's registration is cancelled (s23_api_cmp08.rs has both answers); the
    // opening refused both alike before.
    assert!(cmp08_screen(&books, today).unwrap().is_some());

    books.company.registrations[1].composition = true;
    let mut screen = cmp08_screen(&books, today).unwrap().unwrap();
    assert_eq!(screen.gstin(), &own);
    screen.choose_registration(1);
    assert_eq!(screen.gstin(), &other);
}
