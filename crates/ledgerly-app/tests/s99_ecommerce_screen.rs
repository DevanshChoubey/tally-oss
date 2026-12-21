//! Round s99: the screens that set an e-commerce operator. The party form's "E-commerce operator
//! GSTIN" (mock `masters.party-ecommerce-operator`), the sales invoice's operator and section
//! (`sales-invoice.ecommerce-52`, `-95` and `-choose`) and, through the engine, GSTR-1 Table 14.
//!
//! Provenance: derived. GSTR-1 Table 14(a) lists, by the operator's GSTIN, the net value and tax of
//! supplies made through an operator that collects tax at source under CGST Act s.52 (GSTN advisory
//! on Tables 14 and 15, read 2026-12-20,
//! <https://tutorial.gst.gov.in/downloads/news/updated_advisory_new_table1415_cr23892_sj_10.01.2024.pdf>).
//! The sale below is 2 units at 1,300.00 each, so its taxable value is 2 x 130,000 = 260,000 paise.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::Duration;

use egui::RawInput;
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::item_invoice::{
    InvoiceError, InvoiceMode, InvoiceRow, ItemInvoiceScreen,
};
use ledgerly_app::screens::masters::{MasterDraft, MasterKind, MasterRef, MastersScreen};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Clock, FinancialYear, Gstin, LedgerId, Outcome, Period, StockItemId, gstin_check_character,
};
use ledgerly_model::{BaseVoucherKind, Books, EcommerceSection, MasterSnapshot, RegistrationType};
use time::OffsetDateTime;
use time::macros::date;

fn sample(name: &str) -> (Api, Books) {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap();
    (api, books)
}

fn ctx(books: &Books, api: ApiWorker) -> AppCtx {
    AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books.clone()),
        api: Some(api),
        lock_date: None,
        ai_tier: None,
        signed_in: None,
        company_file: None,
        recent_dir: None,
        reset_to_home: false,
        books_serial: 0,
        books_at: None,
        opening: None,
        shared: None,
        joined: None,
    }
}

fn ledger(books: &Books, name: &str) -> LedgerId {
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap()
        .id
}

fn item(books: &Books, name: &str) -> StockItemId {
    books
        .masters
        .stock_items
        .values()
        .find(|i| i.name == name)
        .unwrap()
        .id
}

/// Runs `job` on the worker and waits for its answer.
fn on_worker<R: Send + 'static>(
    app: &AppCtx,
    job: impl FnOnce(&mut Api) -> R + Send + 'static,
) -> R {
    let mut ticket = app.api.as_ref().unwrap().run(job);
    for _ in 0..2000 {
        match ticket.poll() {
            Poll::Ready(r) => return r,
            Poll::Pending | Poll::Taken => std::thread::sleep(Duration::from_millis(5)),
            Poll::Lost => panic!("the worker stopped"),
        }
    }
    panic!("the worker did not answer");
}

fn books_now(app: &AppCtx) -> Books {
    on_worker(app, |api| api.books().unwrap().value().unwrap())
}

fn operator_gstin() -> Gstin {
    // A fictional registration; the check character is worked out by the GSTIN rule.
    let first14 = "29AABCB1234C1C";
    let check = gstin_check_character(first14).unwrap();
    Gstin::parse(&format!("{first14}{check}")).unwrap()
}

/// Draws `s` until `done` holds, with the engine answering on its worker.
fn run_until<S: Screen>(s: &mut S, app: &mut AppCtx, done: impl Fn(&S) -> bool) {
    let egui_ctx = egui::Context::default();
    for _ in 0..2000 {
        let out = egui_ctx.run_ui(RawInput::default(), |ui| {
            let _stay = s.ui(ui, app);
        });
        out.drop_without_applying_deltas();
        if done(s) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the engine did not answer");
}

/// A sales invoice of 2 Hand sprayers at 1,300.00 to Kisan Seva Kendra, dated 21 Nov 2026.
fn sales_screen(books: &Books) -> ItemInvoiceScreen {
    let id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    let Outcome::Value(mut s) =
        ItemInvoiceScreen::open_in(books, id, fy, date!(2026 - 11 - 21), InvoiceMode::Item)
            .unwrap()
    else {
        panic!("the invoice did not open");
    };
    s.draft_mut().party = Some(ledger(books, "Kisan Seva Kendra"));
    "Kisan Seva Kendra".clone_into(&mut s.draft_mut().party_text);
    "27".clone_into(&mut s.draft_mut().place_text);
    while s.draft().rows.is_empty() {
        s.draft_mut().rows.push(InvoiceRow::default());
    }
    let row = &mut s.draft_mut().rows[0];
    row.item = Some(item(books, "Hand sprayer 16 L"));
    "Hand sprayer 16 L".clone_into(&mut row.item_text);
    "2".clone_into(&mut row.qty_text);
    "1300".clone_into(&mut row.rate_text);
    s.draft_mut().account = Some(ledger(books, "Sales"));
    "Sales".clone_into(&mut s.draft_mut().account_text);
    s
}

/// The party form marks Kisan Seva Kendra's copy as an operator; the copy is created as its own
/// ledger. Returns its id.
fn create_operator(books: &Books, app: &AppCtx) -> LedgerId {
    // The party form: "E-commerce operator GSTIN" typed on a ledger is on the ledger built.
    let ksk = ledger(books, "Kisan Seva Kendra");
    let mut form = MastersScreen::with_kind(MasterKind::Ledger);
    form.select(MasterRef {
        kind: MasterKind::Ledger,
        id: ksk.0,
    });
    form.begin_alter(books).unwrap();
    let Some(MasterDraft::Ledger(d)) = form.draft_mut() else {
        panic!("no ledger form");
    };
    d.party.as_mut().unwrap().ecommerce_gstin = operator_gstin().to_string();
    let MasterSnapshot::Ledger(marked) = form.draft().unwrap().build(books, Some(ksk.0)).unwrap()
    else {
        panic!("not a ledger");
    };
    assert_eq!(
        marked.party.as_ref().unwrap().ecommerce_operator,
        Some(operator_gstin())
    );
    // The operator is its own ledger (a copy of the form's ledger, unregistered, with no GSTIN of
    // its own); the buyer stays Kisan Seva Kendra, unmarked.
    let mut operator = marked.clone();
    operator.id = LedgerId(ksk.0 + 1000);
    "Marketplace Co".clone_into(&mut operator.name);
    operator.aliases.clear();
    let party = operator.party.as_mut().unwrap();
    party.registration = RegistrationType::Unregistered;
    party.gstin = None;
    let operator_id = operator.id;
    on_worker(app, move |api| {
        assert!(matches!(
            api.execute(Command::CreateLedger(operator)).unwrap(),
            Outcome::Value(_)
        ));
    });
    operator_id
}

#[test]
fn the_party_form_marks_an_operator_the_invoice_names_it_and_table_14a_lists_the_sale() {
    let (api, books) = sample("s99_screen.ledgerly");
    let gstin = books.company.registrations[0].gstin.clone();
    let mut app = ctx(&books, ApiWorker::spawn(api).unwrap());

    let operator_id = create_operator(&books, &app);
    let books = books_now(&app);
    app.books = Some(books.clone());

    // The invoice: an operator with no section is not saved; with one it is on the voucher.
    let mut s = sales_screen(&books);
    run_until(&mut s, &mut app, ItemInvoiceScreen::prices_settled);
    let fy = FinancialYear::april(2026).unwrap();
    s.set_ecommerce_operator(Some(operator_id));
    assert!(matches!(
        s.draft().build_voucher(&books.masters, fy),
        Err(InvoiceError::EcommerceSection)
    ));
    s.set_ecommerce_section(Some(EcommerceSection::Collects52));
    let voucher = s.draft().build_voucher(&books.masters, fy).unwrap();
    let supply = voucher.rare.ecommerce.unwrap();
    assert_eq!(
        (supply.operator, supply.section),
        (operator_id, EcommerceSection::Collects52)
    );
    let id = on_worker(&app, move |api| {
        // The screen saves the engine's party, sales and tax lines with the invoice.
        let built = api.invoice_gst(&voucher).unwrap().value().unwrap();
        let mut voucher = voucher;
        voucher.ledger_lines = built.ledger_lines.into();
        voucher.gst = Some(Box::new(built.stored));
        match api.execute(Command::PostVoucher(voucher)).unwrap() {
            Outcome::Value(c) => c.posted.unwrap().id,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        }
    });

    // Table 14(a) lists the sale under the operator's GSTIN: 2 x 130,000 = 260,000 paise.
    let november = Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap();
    let ret = on_worker(&app, move |api| {
        match api.gstr1(&gstin, november).unwrap() {
            Outcome::Value(r) => r,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        }
    });
    assert_eq!(ret.ecommerce.collects_52.len(), 1);
    let row = &ret.ecommerce.collects_52[0];
    assert_eq!(row.operator, operator_gstin());
    assert_eq!(row.net_value.get(), 260_000);
    assert_eq!(ret.ecommerce.pays_95.len(), 0);
    assert!(ret.sections().unwrap().iter().any(|x| x.code == "14(a)"));

    // Altered: the invoice opens with the operator and section it was saved with; clearing the
    // operator takes both off the voucher.
    let books = books_now(&app);
    let Outcome::Value(mut again) = ItemInvoiceScreen::alter(&books, id, fy).unwrap() else {
        panic!("the invoice did not open for alteration");
    };
    assert_eq!(again.ecommerce_operator(), Some(operator_id));
    assert_eq!(
        again.ecommerce_section(),
        Some(EcommerceSection::Collects52)
    );
    again.set_ecommerce_operator(None);
    let cleared = again.draft().build_voucher(&books.masters, fy).unwrap();
    assert_eq!(cleared.rare.ecommerce, None);
}
