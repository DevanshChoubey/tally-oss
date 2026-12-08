//! S52: an alteration's page head draws its number as the lighter span after the title.
//!
//! Every alteration head of the mock is `{type} alteration <span class="t2">{number}</span>`
//! (`stockAltHead`, `payDoubleAlter`, the journal, contra, sales and payroll alteration states of
//! design/mock-v2/index.html): the bold title is "Payment alteration" and "PY/0305" follows in the
//! secondary ink. The breadcrumb and the key bar keep the whole "Payment alteration PY/0305"
//! (the same states' crumbs and `keys`), so the screen's title is unchanged.
//!
//! Provenance: derived from the mock's heads named above.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test code: rule B2 lets tests unwrap and panic; one test posts three stock vouchers"
)]

use ledgerly_api::{Api, Command};
use ledgerly_app::Screen;
use ledgerly_app::i18n::Tr;
use ledgerly_app::screens::item_invoice::ItemInvoiceScreen;
use ledgerly_app::screens::physical_stock::{CountRow, PhysicalStockScreen};
use ledgerly_app::screens::stock_journal::{JournalRow, StockJournalScreen};
use ledgerly_app::screens::stock_note::{NoteKind, NoteRow, StockNoteScreen};
use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
use ledgerly_core::{Clock, FinancialYear, Outcome, VoucherId};
use ledgerly_model::{Books, Voucher};
use time::OffsetDateTime;
use time::macros::date;

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn sample(dir: &tempfile::TempDir) -> Api {
    ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap()
}

fn books(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn id_of(books: &Books, number: &str) -> VoucherId {
    books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some(number))
        .unwrap()
        .id
}

fn post(api: &mut Api, v: Voucher) -> VoucherId {
    let before: Vec<VoucherId> = books(api).vouchers.keys().copied().collect();
    let out = api.execute(Command::PostVoucher(v)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    *books(api)
        .vouchers
        .keys()
        .find(|id| !before.contains(id))
        .unwrap()
}

fn span(title: &str, number: &str) -> (String, Option<String>) {
    (title.to_owned(), Some(number.to_owned()))
}

#[test]
fn a_voucher_and_an_invoice_alteration_draw_the_number_as_the_span() {
    let tr = Tr::default();
    let dir = tempfile::tempdir().unwrap();
    let api = sample(&dir);
    let b = books(&api);
    for (number, head) in [
        ("PY/0305", "Payment alteration"),
        ("JV/0032", "Journal alteration"),
    ] {
        let Ok(Outcome::Value(screen)) = VoucherEntryScreen::alter(&b, id_of(&b, number), fy())
        else {
            panic!("{number} opens");
        };
        assert_eq!(screen.heading(&tr), span(head, number));
        // The breadcrumb and the key bar keep the whole name.
        assert_eq!(screen.page_title(&tr), format!("{head} {number}"));
    }
    let Ok(Outcome::Value(screen)) = ItemInvoiceScreen::alter(&b, id_of(&b, "SI/0412"), fy())
    else {
        panic!("SI/0412 opens");
    };
    assert_eq!(screen.heading(&tr), span("Sales alteration", "SI/0412"));
    assert_eq!(screen.page_title(&tr), "Sales alteration SI/0412");
}

#[test]
fn a_new_voucher_head_is_unchanged() {
    let tr = Tr::default();
    let dir = tempfile::tempdir().unwrap();
    let api = sample(&dir);
    let b = books(&api);
    let s = match StockJournalScreen::open(&b, fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(s.heading(&tr), (s.title(&tr), s.number_heading()));
}

#[test]
fn the_stock_alterations_draw_the_number_as_the_span() {
    let tr = Tr::default();
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(&dir);
    let b = books(&api);
    let item = b
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with("Hand sprayer"))
        .unwrap();
    let main = b
        .masters
        .godowns
        .values()
        .find(|d| d.name == "Main Location")
        .unwrap();
    let party = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Shree Ganesh Traders")
        .unwrap();

    // A stock journal consuming 1 sprayer and producing 1.
    let mut s = match StockJournalScreen::open(&b, fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let row = JournalRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        godown: Some(main.id),
        godown_text: main.name.clone(),
        qty_text: "1".to_owned(),
        rate_text: "1080".to_owned(),
        ..JournalRow::default()
    };
    s.draft.source[0] = row.clone();
    s.draft.destination[0] = row;
    s.draft.keep_tails();
    let journal = post(&mut api, s.draft.build(&b.masters, fy()).unwrap());

    // A delivery note of 1 sprayer.
    let mut n = match StockNoteScreen::open(&b, NoteKind::DeliveryNote, fy(), date!(2026 - 11 - 21))
        .unwrap()
    {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    n.draft.party = Some(party.id);
    n.draft.party_text.clone_from(&party.name);
    n.draft.rows[0] = NoteRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        tracking_text: "DN-T1".to_owned(),
        godown: Some(main.id),
        godown_text: main.name.clone(),
        qty_text: "1".to_owned(),
        rate_text: "1450".to_owned(),
        ..NoteRow::default()
    };
    n.draft.keep_tail();
    let note = post(&mut api, n.draft.build(&b.masters, fy()).unwrap());

    // A physical count of 1 sprayer, on the next day: the engine refuses a count on a date
    // that also moves the item in the godown.
    let mut c = match PhysicalStockScreen::open(&b, fy(), date!(2026 - 11 - 22)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    c.draft.rows[0] = CountRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        godown: Some(main.id),
        godown_text: main.name.clone(),
        counted_text: "1".to_owned(),
        ..CountRow::default()
    };
    c.draft.keep_tail();
    let count = post(&mut api, c.draft.build(&b.masters, fy()).unwrap());

    let b = books(&api);
    let number = |id: VoucherId| b.vouchers.get(&id).unwrap().number.clone().unwrap();
    let Ok(Outcome::Value(s)) = StockJournalScreen::alter(&b, journal, fy()) else {
        panic!("the journal opens");
    };
    assert_eq!(
        s.heading(&tr),
        span("Stock Journal alteration", &number(journal))
    );
    let Ok(Outcome::Value(s)) = StockNoteScreen::alter(&b, note, fy()) else {
        panic!("the note opens");
    };
    assert_eq!(
        s.heading(&tr),
        span("Delivery Note alteration", &number(note))
    );
    let Ok(Outcome::Value(s)) = PhysicalStockScreen::alter(&b, count, fy()) else {
        panic!("the count opens");
    };
    assert_eq!(
        s.heading(&tr),
        span("Physical Stock alteration", &number(count))
    );
}

#[test]
fn a_payroll_alteration_draws_the_number_as_the_span() {
    use ledgerly_app::screens::payroll::PayrollAlterScreen;
    let tr = Tr::default();
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::payroll::create_payroll(
        &dir.path().join("p.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let b = books(&api);
    let salary = b
        .vouchers
        .values()
        .find(|v| {
            ledgerly_api::payroll::vouchers::stored_payroll(v)
                .unwrap()
                .is_some()
        })
        .unwrap();
    let number = salary.number.as_deref().unwrap().to_owned();
    let screen = match PayrollAlterScreen::alter(&b, salary.id, fy()) {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{}", u.reason),
    };
    assert_eq!(
        screen.heading(&tr),
        span("Payroll voucher alteration", &number)
    );
    assert_eq!(
        screen.title(&tr),
        format!("Payroll voucher alteration {number}")
    );
}
