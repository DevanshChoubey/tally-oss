//! Round s110: an imported invoice or voucher opens for alteration when the details the import
//! kept carry no fact, and altering keeps those details.
//!
//! Provenance (`derived`): the tags are those of the help's sample voucher
//! (<https://help.tallysolutions.com/sample-xml/>) and its import questions
//! (<https://help.tallysolutions.com/import-data-faq/>), both read 2026-12-21. The invoices are
//! the sample company's own, laid out as an import lays them out: the ledger lines in another
//! order, a purchase or sales ledger split by item, and no tax details. No amount is changed, so
//! what is saved must post every ledger the amounts it had.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use ledgerly_api::Api;
use ledgerly_app::screens::item_invoice::ItemInvoiceScreen;
use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, FinancialYear, LedgerId, Outcome, TallyRef, VoucherId};
use ledgerly_model::{Books, Voucher};
use time::OffsetDateTime;

/// The tags an import keeps on the help's sample voucher.
const TAGS: [(&str, &str); 6] = [
    ("@ACTION", "Create"),
    ("@REMOTEID", "a-1"),
    ("@VCHTYPE", "Sales"),
    ("ISCANCELLED", "No"),
    ("ISINVOICE", "Yes"),
    ("PERSISTEDVIEW", "Invoice Voucher View"),
];

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn sample() -> (tempfile::TempDir, AppCtx) {
    sample_with(|_| {})
}

/// The sample company after `edit`.
fn sample_with(edit: impl FnOnce(&mut Api)) -> (tempfile::TempDir, AppCtx) {
    let dir = tempfile::tempdir().unwrap();
    let mut api: Api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    edit(&mut api);
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (dir, app)
}

fn id_of(books: &Books, number: &str) -> VoucherId {
    books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some(number))
        .unwrap()
        .id
}

/// Changes voucher `number` of the books on screen, and gives it as it then stands.
fn change(app: &mut AppCtx, number: &str, edit: impl FnOnce(&mut Voucher)) -> Voucher {
    let books = app.books.as_mut().unwrap();
    let id = id_of(books, number);
    let mut v = books.vouchers.get(&id).unwrap().clone();
    edit(&mut v);
    books.vouchers.insert(id, v.clone());
    v
}

fn tag(v: &mut Voucher) {
    v.tally = Some(Box::new(TallyRef {
        guid: "g-1".to_owned(),
        alter_id: Some(1),
    }));
    for (key, value) in TAGS {
        v.rare.extra.insert(key.to_owned(), value.to_owned());
    }
}

/// `v` as an import lays it out.
fn as_imported(v: &mut Voucher) {
    tag(v);
    v.gst = None;
    // A voucher of ledger lines alone (PB/0144) has no item lines to split its account by.
    let Some(account) = v.inventory_lines.first().map(|l| l.ledger.unwrap()) else {
        return;
    };
    let mut lines = Vec::new();
    for line in v.ledger_lines.iter().rev() {
        if line.ledger == account {
            for item in &v.inventory_lines {
                let mut own = line.clone();
                own.amount.amount = item.amount;
                lines.push(own);
            }
        } else {
            lines.push(line.clone());
        }
    }
    v.ledger_lines = lines.into();
}

/// What `v` posts to each ledger, debits positive.
fn postings(v: &Voucher) -> BTreeMap<LedgerId, i64> {
    let mut out = BTreeMap::new();
    for l in &v.ledger_lines {
        *out.entry(l.ledger).or_insert(0) += l.amount.to_signed().unwrap().get();
    }
    out
}

fn save_now(screen: &mut ItemInvoiceScreen, app: &mut AppCtx) -> Result<Voucher, String> {
    let start = Instant::now();
    loop {
        let ctx = egui::Context::default();
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = screen.ui(ui, app);
        });
        out.drop_without_applying_deltas();
        let masters = app.books.as_ref().unwrap().masters.clone();
        if let Some(why) = screen.alteration_refused() {
            return Err(why.to_owned());
        }
        if screen.save_enabled(&masters) {
            screen.save(&masters);
            if let Some(v) = screen.take_save_request() {
                return Ok(v);
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "never saveable: {:?}",
            screen.error_text()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn open(app: &AppCtx, id: VoucherId) -> Result<ItemInvoiceScreen, String> {
    match ItemInvoiceScreen::alter(app.books.as_ref().unwrap(), id, fy()) {
        Ok(Outcome::Value(screen)) => Ok(screen),
        Ok(Outcome::Unsupported(u)) => Err(u.reason),
        Err(e) => Err(e.to_string()),
    }
}

#[test]
fn an_imported_invoice_is_altered_and_keeps_its_tags_and_amounts() {
    for number in ["SI/0412", "PB/0144"] {
        let (_dir, mut app) = sample();
        let stored = change(&mut app, number, as_imported);
        let mut screen = open(&app, stored.id).unwrap_or_else(|e| panic!("{number}: {e}"));
        "Checked".clone_into(&mut screen.draft_mut().narration);
        let sent = save_now(&mut screen, &mut app).unwrap_or_else(|e| panic!("{number}: {e}"));
        assert_eq!(&*sent.narration, "Checked", "{number}");
        assert_eq!(postings(&sent), postings(&stored), "{number}");
        assert_eq!(sent.inventory_lines, stored.inventory_lines, "{number}");
        assert_eq!(sent.tally, stored.tally, "{number}");
        for (key, value) in TAGS {
            assert_eq!(
                sent.rare.extra.get(key).map(String::as_str),
                Some(value),
                "{number}: {key}"
            );
        }
    }
}

// derived: a rupee moved from the party to nowhere the engine would put it is another amount, so
// the invoice is not one the engine gives back.
#[test]
fn an_imported_invoice_with_its_own_amounts_is_still_refused() {
    let (_dir, mut app) = sample();
    let stored = change(&mut app, "SI/0412", |v| {
        as_imported(v);
        let amount = &mut v.ledger_lines[0].amount.amount;
        *amount = ledgerly_core::Paise::new(amount.get() + 100);
    });
    let mut screen = open(&app, stored.id).unwrap();
    let why = save_now(&mut screen, &mut app).unwrap_err();
    assert!(why.contains("figures nobody touched"), "{why}");
}

#[test]
fn a_tag_that_carries_a_fact_still_refuses() {
    let (_dir, mut app) = sample();
    let stored = change(&mut app, "SI/0412", |v| {
        tag(v);
        v.rare
            .extra
            .insert("CONSIGNEESTATENAME".to_owned(), "Kerala".to_owned());
    });
    let Err(why) = open(&app, stored.id) else {
        panic!("a consignee the screen does not show must refuse");
    };
    assert!(why.contains("another screen made"), "{why}");
}

#[test]
fn an_imported_journal_opens_and_builds_back_with_its_tags() {
    let (_dir, mut app) = sample();
    let stored = change(&mut app, "JV/0032", tag);
    let books = app.books.as_ref().unwrap();
    match VoucherEntryScreen::alter(books, stored.id, fy()) {
        Ok(Outcome::Value(screen)) => assert_eq!(screen.altering(), Some(&stored)),
        other => panic!("the journal did not open: {:?}", other.map(|_| ())),
    }
    let held = change(&mut app, "JV/0032", |v| {
        v.rare
            .extra
            .insert("CONSIGNEESTATENAME".to_owned(), "Kerala".to_owned());
    });
    let books = app.books.as_ref().unwrap();
    assert!(matches!(
        VoucherEntryScreen::alter(books, held.id, fy()),
        Ok(Outcome::Unsupported(_))
    ));
}

// derived: SI/0415, a counter sale of the sample on Cash, whose source names the GSTIN of Shree
// Ganesh Traders. It opens, and with that ledger as the party the value moves from Cash to it: the
// same amounts otherwise, the tag kept, and nothing left for the returns to hold the sale back by.
#[test]
fn a_cash_sale_is_moved_to_the_buyer_its_source_names() {
    use ledgerly_model::BaseVoucherKind::Sales;
    use ledgerly_model::cash_buyer::registered_buyer_note;
    let (_dir, mut app) = sample();
    let masters = app.books.as_ref().unwrap().masters.clone();
    let named = |name: &str| masters.ledgers.values().find(|l| l.name == name).unwrap();
    let (cash, buyer) = (named("Cash").id, named("Shree Ganesh Traders"));
    let gstin = buyer.party.as_ref().unwrap().gstin.clone().unwrap();
    let stored = change(&mut app, "SI/0415", |v| {
        tag(v);
        v.party = Some(cash);
        v.rare
            .extra
            .insert("PARTYGSTIN".to_owned(), gstin.to_string());
    });
    assert!(registered_buyer_note(&masters, Sales, &stored).is_some());
    let mut screen = open(&app, stored.id).unwrap();
    screen.set_party_text(&buyer.name);
    screen.draft_mut().party = Some(buyer.id);
    let sent = save_now(&mut screen, &mut app).unwrap();
    assert_eq!(sent.party, Some(buyer.id));
    assert_eq!(registered_buyer_note(&masters, Sales, &sent), None);
    assert!(sent.rare.extra.contains_key("PARTYGSTIN"));
    let (before, after) = (postings(&stored), postings(&sent));
    assert_eq!(after.get(&buyer.id), before.get(&cash));
    assert_eq!(after.get(&cash), None);
}

// derived: SI/0412 was saved with its bill on the customer's credit days of that day. The customer
// is given another 45 days for new bills; the invoice agreed before still opens, and altering its
// narration leaves its bill as it was, terms included.
#[test]
fn a_change_of_credit_days_leaves_earlier_invoices_alterable_with_their_own() {
    let mut days = None;
    let (_dir, mut app) = sample_with(|api| {
        let books = match api.books().unwrap() {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        };
        let invoice = books.vouchers.get(&id_of(&books, "SI/0412")).unwrap();
        let mut party = books.masters.ledgers[&invoice.party.unwrap()].clone();
        let terms = party.bill_wise.as_mut().unwrap();
        let longer = terms.default_credit_days.unwrap_or(0) + 45;
        terms.default_credit_days = Some(longer);
        days = Some(longer);
        assert!(matches!(
            api.execute(ledgerly_api::Command::AlterLedger(party)),
            Ok(Outcome::Value(_))
        ));
    });
    let id = id_of(app.books.as_ref().unwrap(), "SI/0412");
    let stored = app
        .books
        .as_ref()
        .unwrap()
        .vouchers
        .get(&id)
        .unwrap()
        .clone();
    assert_ne!(stored.ledger_lines[0].bills[0].credit_days, days);
    let mut screen = open(&app, id).unwrap();
    "Checked".clone_into(&mut screen.draft_mut().narration);
    let sent = save_now(&mut screen, &mut app).unwrap();
    assert_eq!(&*sent.narration, "Checked");
    assert_eq!(sent.ledger_lines, stored.ledger_lines);
}
