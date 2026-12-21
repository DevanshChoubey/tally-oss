//! Round s25, piece 7b: the price level screens. A party ledger's "Pricing level applicable"
//! (mock `masters.party-price-level`), an item's Standard Selling Price rows
//! (`masters.item-standard-price`), the sales invoice's Price Level and its rates from the engine
//! (`sales-invoice.price-level`), and the Price List screen (`price-list.*`).
//!
//! Sources, read 2026-11-29: the set up price list page
//! (<https://help.tallysolutions.com/set-up-price-list/>): price lists per stock group and Price
//! Level from an Applicable From date, with From, Less than, Rate and Disc. % per item; the party
//! ledger's field "Pricing level applicable". The price list page
//! (<https://help.tallysolutions.com/price-list/>). The sales with price list page
//! (<https://help.tallysolutions.com/sales-with-price-list/>): "The Price Level appears
//! automatically as defined in the party ledger", it can be changed, and the rate and discount
//! come by price level, stock item, voucher date and quantity. The set up standard selling price
//! page (<https://help.tallysolutions.com/set-up-standard-selling-price/>): Standard Selling Price
//! rows of "Applicable From" and "Rate per" unit. The sales with standard price page
//! (<https://help.tallysolutions.com/sales-with-standard-price/>): without a price level, the
//! standard selling price of the voucher date. Every expected figure is derived by hand from the
//! lists set up in [`priced`], with the working next to it.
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
use ledgerly_app::screens::item_invoice::{InvoiceMode, InvoiceRow, ItemInvoiceScreen};
use ledgerly_app::screens::masters::{MasterDraft, MasterError, StandardPriceRow};
use ledgerly_app::screens::masters::{MasterKind, MasterRef, MastersScreen};
use ledgerly_app::screens::price_list::{PriceListScreen, Scope, SlabRow};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Decimal, FinancialYear, LedgerId, Outcome, Qty, Rate, StockItemId};
use ledgerly_model::{BaseVoucherKind, Books, PriceList, PriceSlab, StandardCost};
use time::OffsetDateTime;
use time::macros::date;

fn sample(name: &str) -> (Api, Books) {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap();
    (api, books)
}

fn ctx(books: &Books, api: Option<ApiWorker>) -> AppCtx {
    AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books.clone()),
        api,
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

fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

fn slab(from: Option<&str>, less_than: Option<&str>, rate: &str, disc: Option<&str>) -> PriceSlab {
    PriceSlab {
        from: from.map(|q| Qty(dec(q))),
        less_than: less_than.map(|q| Qty(dec(q))),
        rate: Rate(dec(rate)),
        discount_percent: disc.map(|d| Rate(dec(d))),
    }
}

fn committed(api: &mut Api, command: Command) {
    let out = api.execute(command).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}

/// The sample company with the lists the mock's states show: Dealer from 1 Nov 2026 for the
/// sprayer (below 10 at 1,420.00; from 10 at 1,400.00 less 2%) and the pump (8,700.00 for any
/// quantity), Retail from 1 Nov 2026 for the sprayer (1,450.00), and the nozzle set's standard
/// selling prices (495.00 from 1 Apr 2026, 505.00 from 1 Nov 2026).
fn priced(name: &str) -> (Api, Books) {
    let (mut api, books) = sample(name);
    let mut sprayer = books.masters.stock_items[&item(&books, "Hand sprayer 16 L")].clone();
    sprayer.prices = vec![
        PriceList {
            level: "Dealer".to_owned(),
            applicable_from: date!(2026 - 11 - 01),
            slabs: vec![
                slab(None, Some("10"), "1420.00", None),
                slab(Some("10"), None, "1400.00", Some("2")),
            ],
        },
        PriceList {
            level: "Retail".to_owned(),
            applicable_from: date!(2026 - 11 - 01),
            slabs: vec![slab(None, None, "1450.00", None)],
        },
    ];
    committed(&mut api, Command::AlterStockItem(sprayer));
    let mut pump = books.masters.stock_items[&item(&books, "Monoblock pump 1 HP")].clone();
    pump.prices = vec![PriceList {
        level: "Dealer".to_owned(),
        applicable_from: date!(2026 - 11 - 01),
        slabs: vec![slab(None, None, "8700.00", None)],
    }];
    committed(&mut api, Command::AlterStockItem(pump));
    let mut nozzle = books.masters.stock_items[&item(&books, "Brass nozzle set (6 pc)")].clone();
    nozzle.standard_prices = vec![
        StandardCost {
            from: date!(2026 - 04 - 01),
            rate: Rate(dec("495.00")),
        },
        StandardCost {
            from: date!(2026 - 11 - 01),
            rate: Rate(dec("505.00")),
        },
    ];
    committed(&mut api, Command::AlterStockItem(nozzle));
    let books = api.books().unwrap().value().unwrap();
    (api, books)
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

fn party_level(books: &Books, id: LedgerId) -> Option<String> {
    books.masters.ledgers[&id]
        .party
        .as_ref()
        .and_then(|p| p.price_level.clone())
}

/// Seen failing (round s25): before the form drew the field, the offer was empty and the
/// assertion on it failed.
#[test]
fn the_party_form_offers_the_engine_s_levels_and_saves_the_one_picked() {
    let (api, books) = priced("s25_pr_party.ledgerly");
    let ksk = ledger(&books, "Kisan Seva Kendra");
    assert_eq!(party_level(&books, ksk), None);
    let mut screen = MastersScreen::with_kind(MasterKind::Ledger);
    screen.select(MasterRef {
        kind: MasterKind::Ledger,
        id: ksk.0,
    });
    screen.begin_alter(&books).unwrap();
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    run_until(&mut screen, &mut app, MastersScreen::price_levels_loaded);
    // provenance: derived. The lists in `priced` name Dealer and Retail (sorted); a party may
    // also have none, Not Applicable.
    assert_eq!(
        screen.price_level_offer(),
        vec![
            "Dealer".to_owned(),
            "Retail".to_owned(),
            "Not Applicable".to_owned()
        ]
    );
    let Some(MasterDraft::Ledger(d)) = screen.draft_mut() else {
        panic!("no ledger form");
    };
    "Dealer".clone_into(&mut d.party.as_mut().unwrap().price_level);
    let snapshot = screen.draft().unwrap().build(&books, Some(ksk.0)).unwrap();
    let ledgerly_model::MasterSnapshot::Ledger(l) = snapshot else {
        panic!("not a ledger");
    };
    assert_eq!(
        l.party.as_ref().and_then(|p| p.price_level.as_deref()),
        Some("Dealer")
    );
}

fn row(from: &str, rate: &str) -> StandardPriceRow {
    StandardPriceRow {
        from: from.to_owned(),
        rate: rate.to_owned(),
    }
}

/// The item form with `name` open for altering.
fn alter_item(books: &Books, name: &str) -> MastersScreen {
    let mut screen = MastersScreen::with_kind(MasterKind::StockItem);
    screen.select(MasterRef {
        kind: MasterKind::StockItem,
        id: item(books, name).0,
    });
    screen.begin_alter(books).unwrap();
    screen
}

/// Seen failing (round s25): before the form held the rows, it loaded none and the first
/// assertion failed.
#[test]
fn the_item_form_shows_and_saves_the_standard_selling_prices() {
    let (mut api, books) = priced("s25_pr_std.ledgerly");
    let nozzle = item(&books, "Brass nozzle set (6 pc)");
    let mut screen = alter_item(&books, "Brass nozzle set (6 pc)");
    let Some(MasterDraft::StockItem(d)) = screen.draft_mut() else {
        panic!("no item form");
    };
    // provenance: derived. `priced` set 495.00 from 1 Apr 2026 and 505.00 from 1 Nov 2026; a
    // date shows as dd-mm-yyyy and a rate as it was stored.
    assert_eq!(
        d.standard_prices,
        vec![row("01-04-2026", "495.00"), row("01-11-2026", "505.00")]
    );
    // A new row typed day-month takes the company's financial year (April 2026 to March 2027),
    // so 1-1 is 1 Jan 2027; the blank row is left out.
    d.standard_prices.push(row("1-1", "510.50"));
    d.standard_prices.push(row("", ""));
    let snapshot = screen
        .draft()
        .unwrap()
        .build(&books, Some(nozzle.0))
        .unwrap();
    let ledgerly_model::MasterSnapshot::StockItem(built) = snapshot else {
        panic!("not an item");
    };
    // provenance: derived, from the rows above.
    assert_eq!(
        built.standard_prices,
        vec![
            StandardCost {
                from: date!(2026 - 04 - 01),
                rate: Rate(dec("495.00")),
            },
            StandardCost {
                from: date!(2026 - 11 - 01),
                rate: Rate(dec("505.00")),
            },
            StandardCost {
                from: date!(2027 - 01 - 01),
                rate: Rate(dec("510.50")),
            },
        ]
    );
    committed(&mut api, Command::AlterStockItem(built));
    let books = api.books().unwrap().value().unwrap();
    // provenance: derived. The engine now gives 510.50 for a sale on 2 Jan 2027 without a level.
    let price = api
        .price_for(nozzle, None, date!(2027 - 01 - 02), Qty(dec("1")))
        .unwrap()
        .value()
        .unwrap()
        .unwrap();
    assert_eq!(price.rate, Rate(dec("510.50")));
    // Half a row is refused, naming the field; a second rate for one date is the engine's to
    // refuse, and it does.
    let mut screen = alter_item(&books, "Brass nozzle set (6 pc)");
    let Some(MasterDraft::StockItem(d)) = screen.draft_mut() else {
        panic!("no item form");
    };
    d.standard_prices.push(row("15-02-2027", ""));
    assert!(matches!(
        screen.draft().unwrap().build(&books, Some(nozzle.0)),
        Err(MasterError::Invalid { ref field, .. }) if field == "Standard Selling Price"
    ));
    let Some(MasterDraft::StockItem(d)) = screen.draft_mut() else {
        panic!("no item form");
    };
    d.standard_prices.pop();
    d.standard_prices.push(row("01-11-2026", "520.00"));
    let twice = screen
        .draft()
        .unwrap()
        .build(&books, Some(nozzle.0))
        .unwrap();
    let ledgerly_model::MasterSnapshot::StockItem(twice) = twice else {
        panic!("not an item");
    };
    assert!(api.execute(Command::AlterStockItem(twice)).is_err());
}

/// The item form's Standard Cost rows (mock `masters.item-standard-price`; the set up standard
/// selling price page, read 2026-11-29: the Standard Rates screen of an altered item has a
/// "Standard Cost" with "Applicable From" and "Rate per" unit beside the Standard Selling Price).
/// Seen failing: the draft had no `standard_costs` field.
#[test]
fn the_item_form_shows_and_saves_the_standard_costs() {
    use ledgerly_model::ValuationMethod;
    let (mut api, books) = priced("s25_pr_cost.ledgerly");
    let nozzle = item(&books, "Brass nozzle set (6 pc)");
    let mut it = books.masters.stock_items[&nozzle].clone();
    it.standard_costs = vec![StandardCost {
        from: date!(2026 - 04 - 01),
        rate: Rate(dec("410.00")),
    }];
    committed(&mut api, Command::AlterStockItem(it));
    let books = api.books().unwrap().value().unwrap();
    let mut screen = alter_item(&books, "Brass nozzle set (6 pc)");
    let Some(MasterDraft::StockItem(d)) = screen.draft_mut() else {
        panic!("no item form");
    };
    // provenance: derived. The cost set above, shown as stored.
    assert_eq!(d.standard_costs, vec![row("01-04-2026", "410.00")]);
    // A row typed before an earlier one is saved in date order; the engine wants them in order.
    d.standard_costs.insert(0, row("01-11-2026", "425.00"));
    d.standard_costs.push(row("", ""));
    d.valuation = ValuationMethod::StandardCost;
    let snapshot = screen
        .draft()
        .unwrap()
        .build(&books, Some(nozzle.0))
        .unwrap();
    let ledgerly_model::MasterSnapshot::StockItem(built) = snapshot else {
        panic!("not an item");
    };
    // provenance: derived, from the rows above, in date order; the selling prices are untouched.
    assert_eq!(
        built.standard_costs,
        vec![
            StandardCost {
                from: date!(2026 - 04 - 01),
                rate: Rate(dec("410.00")),
            },
            StandardCost {
                from: date!(2026 - 11 - 01),
                rate: Rate(dec("425.00")),
            },
        ]
    );
    assert_eq!(built.standard_prices.len(), 2);
    assert_eq!(built.valuation, ValuationMethod::StandardCost);
    committed(&mut api, Command::AlterStockItem(built));
    let books = api.books().unwrap().value().unwrap();
    // Half a row is refused, naming the field; two costs for one date are the engine's to refuse.
    let mut screen = alter_item(&books, "Brass nozzle set (6 pc)");
    let Some(MasterDraft::StockItem(d)) = screen.draft_mut() else {
        panic!("no item form");
    };
    d.standard_costs.push(row("", "430.00"));
    assert!(matches!(
        screen.draft().unwrap().build(&books, Some(nozzle.0)),
        Err(MasterError::Invalid { ref field, .. }) if field == "Standard Cost"
    ));
    let Some(MasterDraft::StockItem(d)) = screen.draft_mut() else {
        panic!("no item form");
    };
    d.standard_costs.pop();
    d.standard_costs.push(row("01-11-2026", "430.00"));
    let twice = screen
        .draft()
        .unwrap()
        .build(&books, Some(nozzle.0))
        .unwrap();
    let ledgerly_model::MasterSnapshot::StockItem(twice) = twice else {
        panic!("not an item");
    };
    assert!(api.execute(Command::AlterStockItem(twice)).is_err());
    // Standard cost valuation with every cost row cleared has no rate, so it is refused.
    let mut screen = alter_item(&books, "Brass nozzle set (6 pc)");
    let Some(MasterDraft::StockItem(d)) = screen.draft_mut() else {
        panic!("no item form");
    };
    d.standard_costs.clear();
    assert!(
        screen
            .draft()
            .unwrap()
            .build(&books, Some(nozzle.0))
            .is_err()
    );
}

/// `priced`, with Kisan Seva Kendra's "Pricing level applicable" set to Dealer.
fn priced_party(name: &str) -> (Api, Books) {
    let (mut api, books) = priced(name);
    let mut ksk = books.masters.ledgers[&ledger(&books, "Kisan Seva Kendra")].clone();
    ksk.party.as_mut().unwrap().price_level = Some("Dealer".to_owned());
    committed(&mut api, Command::AlterLedger(ksk));
    let books = api.books().unwrap().value().unwrap();
    (api, books)
}

/// An item invoice of the voucher type of `base`, dated 21 Nov 2026.
fn invoice(books: &Books, base: BaseVoucherKind) -> ItemInvoiceScreen {
    let id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == base)
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    match ItemInvoiceScreen::open_in(books, id, fy, date!(2026 - 11 - 21), InvoiceMode::Item)
        .unwrap()
    {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn set_party(s: &mut ItemInvoiceScreen, books: &Books, name: &str) {
    s.draft_mut().party = Some(ledger(books, name));
    name.clone_into(&mut s.draft_mut().party_text);
    "27".clone_into(&mut s.draft_mut().place_text);
}

/// Puts `name` at `qty` on line `at` (adding the line when needed), with `rate` typed.
fn set_line(
    s: &mut ItemInvoiceScreen,
    books: &Books,
    at: usize,
    name: &str,
    qty: &str,
    rate: &str,
) {
    while s.draft().rows.len() <= at {
        s.draft_mut().rows.push(InvoiceRow::default());
    }
    let row = &mut s.draft_mut().rows[at];
    row.item = Some(item(books, name));
    name.clone_into(&mut row.item_text);
    qty.clone_into(&mut row.qty_text);
    rate.clone_into(&mut row.rate_text);
}

fn rate_and_disc(s: &ItemInvoiceScreen, at: usize) -> (String, String) {
    let row = &s.draft().rows[at];
    (row.rate_text.clone(), row.discount_text.clone())
}

fn pair(rate: &str, disc: &str) -> (String, String) {
    (rate.to_owned(), disc.to_owned())
}

/// Seen failing (round s25): before the screen asked the engine, the level stayed None and the
/// first assertion failed.
#[test]
fn a_sales_invoice_takes_the_party_s_level_and_the_engine_s_rates() {
    let (api, books) = priced_party("s25_pr_sales.ledgerly");
    let mut s = invoice(&books, BaseVoucherKind::Sales);
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    set_party(&mut s, &books, "Kisan Seva Kendra");
    set_line(&mut s, &books, 0, "Hand sprayer 16 L", "12", "");
    set_line(&mut s, &books, 1, "Brass nozzle set (6 pc)", "20", "");
    run_until(&mut s, &mut app, ItemInvoiceScreen::prices_settled);
    // provenance: derived. The party's ledger names Dealer (`priced_party`).
    assert_eq!(s.price_level(), Some("Dealer"));
    // provenance: derived. The lists in `priced` name Dealer and Retail; Not Applicable is none.
    assert_eq!(
        s.price_level_offer(),
        vec![
            "Dealer".to_owned(),
            "Retail".to_owned(),
            "Not Applicable".to_owned()
        ]
    );
    // provenance: derived. 12 sprayers on 21 Nov 2026 fall in the Dealer slab "from 10" of the
    // list from 1 Nov 2026: 1,400.00 less 2%. The nozzle set has no Dealer list, so its standard
    // selling price of the date: 505.00 from 1 Nov 2026 (495.00 is from 1 Apr), no discount.
    assert_eq!(rate_and_disc(&s, 0), pair("1400.00", "2"));
    assert_eq!(rate_and_disc(&s, 1), pair("505.00", ""));
    let masters = &books.masters;
    // provenance: derived, from the two answers above (the mock's `sales-invoice.price-level`
    // foot line).
    assert_eq!(
        s.rate_source_text(masters).as_deref(),
        Some(
            "Rates from the engine: line 1, the Dealer price list from 1 Nov 2026; line 2, the \
             standard selling price from 1 Nov 2026. A rate you type is kept."
        )
    );

    // Retail: the sprayer's untouched rate is asked again; the nozzle set still has only its
    // standard price.
    s.set_price_level(Some("Retail".to_owned()));
    run_until(&mut s, &mut app, ItemInvoiceScreen::prices_settled);
    // provenance: derived. Retail from 1 Nov 2026 is 1,450.00 for any quantity, no discount.
    assert_eq!(rate_and_disc(&s, 0), pair("1450.00", ""));
    assert_eq!(rate_and_disc(&s, 1), pair("505.00", ""));

    // Back to Dealer at 5 sprayers: the slab "less than 10" is 1,420.00 with no discount.
    s.set_price_level(Some("Dealer".to_owned()));
    s.draft_mut().rows[0].qty_text = "5".to_owned();
    run_until(&mut s, &mut app, ItemInvoiceScreen::prices_settled);
    // provenance: derived, from the Dealer list in `priced`.
    assert_eq!(rate_and_disc(&s, 0), pair("1420.00", ""));
}

/// Seen failing (round s25): with no prefill the untyped line's rate stayed blank, and the
/// assertion on line 2 failed.
#[test]
fn a_typed_rate_is_kept_and_no_level_takes_the_standard_price() {
    let (api, books) = priced_party("s25_pr_typed.ledgerly");
    let mut s = invoice(&books, BaseVoucherKind::Sales);
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    set_party(&mut s, &books, "Kisan Seva Kendra");
    set_line(&mut s, &books, 0, "Hand sprayer 16 L", "12", "1500.00");
    set_line(&mut s, &books, 1, "Monoblock pump 1 HP", "1", "");
    run_until(&mut s, &mut app, ItemInvoiceScreen::prices_settled);
    // provenance: derived. The typed rate stays; the pump's Dealer list is 8,700.00.
    assert_eq!(rate_and_disc(&s, 0), pair("1500.00", ""));
    assert_eq!(rate_and_disc(&s, 1), pair("8700.00", ""));
    // The user types over the engine's rate; a later change of quantity keeps it.
    s.draft_mut().rows[1].rate_text = "8650.00".to_owned();
    s.draft_mut().rows[1].qty_text = "2".to_owned();
    s.draft_mut().rows[0].qty_text = "3".to_owned();
    run_until(&mut s, &mut app, ItemInvoiceScreen::prices_settled);
    assert_eq!(rate_and_disc(&s, 0), pair("1500.00", ""));
    assert_eq!(rate_and_disc(&s, 1), pair("8650.00", ""));

    // Not Applicable: the nozzle set takes its standard selling price; the pump has none, so a
    // new pump line gets no rate (none is made up).
    s.set_price_level(None);
    set_line(&mut s, &books, 2, "Brass nozzle set (6 pc)", "4", "");
    set_line(&mut s, &books, 3, "Monoblock pump 1 HP", "1", "");
    run_until(&mut s, &mut app, ItemInvoiceScreen::prices_settled);
    // provenance: derived. 505.00 from 1 Nov 2026; the pump has no standard selling price.
    assert_eq!(rate_and_disc(&s, 2), pair("505.00", ""));
    assert_eq!(rate_and_disc(&s, 3), pair("", ""));
}

/// Checked by mutation (round s25): offering the levels on every kind made the first assertion
/// fail.
#[test]
fn a_purchase_invoice_has_no_price_level_and_no_engine_rates() {
    let (api, books) = priced_party("s25_pr_purchase.ledgerly");
    let mut s = invoice(&books, BaseVoucherKind::Purchase);
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    set_party(&mut s, &books, "Kisan Seva Kendra");
    set_line(&mut s, &books, 0, "Hand sprayer 16 L", "12", "");
    run_until(&mut s, &mut app, ItemInvoiceScreen::prices_settled);
    for _ in 0..20 {
        run_until(&mut s, &mut app, |_| true);
    }
    assert_eq!(s.price_level_offer(), Vec::<String>::new());
    assert_eq!(s.price_level(), None);
    // provenance: derived. Price lists are selling rates; a purchase line keeps what is typed.
    assert_eq!(rate_and_disc(&s, 0), pair("", ""));
}

/// Seen failing (round s25): the line counted as typed once a discount was added, so the
/// sprayer kept 1,420.00 at 12 pieces.
#[test]
fn a_typed_discount_stays_and_the_engine_rate_still_follows_the_quantity() {
    let (api, books) = priced_party("s25_pr_disc.ledgerly");
    let mut s = invoice(&books, BaseVoucherKind::Sales);
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    set_party(&mut s, &books, "Kisan Seva Kendra");
    set_line(&mut s, &books, 0, "Hand sprayer 16 L", "5", "");
    run_until(&mut s, &mut app, ItemInvoiceScreen::prices_settled);
    // provenance: derived. Below 10 the Dealer slab is 1,420.00 with no discount.
    assert_eq!(rate_and_disc(&s, 0), pair("1420.00", ""));
    s.draft_mut().rows[0].discount_text = "5".to_owned();
    s.draft_mut().rows[0].qty_text = "12".to_owned();
    run_until(&mut s, &mut app, ItemInvoiceScreen::prices_settled);
    // provenance: derived. From 10 the Dealer slab is 1,400.00; the typed 5% is the user's and
    // stays instead of the slab's 2%.
    assert_eq!(rate_and_disc(&s, 0), pair("1400.00", "5"));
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

fn lists(books: &Books, name: &str) -> Vec<PriceList> {
    books.masters.stock_items[&item(books, name)].prices.clone()
}

/// The Price List screen over all items for `level` from `from`, with the levels read.
fn price_list(books: &Books, app: &mut AppCtx, level: &str, from: &str) -> PriceListScreen {
    let mut s = PriceListScreen::new(date!(2026 - 11 - 21));
    level.clone_into(&mut s.draft_mut().level);
    from.clone_into(&mut s.draft_mut().from_text);
    s.follow(books);
    run_until(&mut s, app, PriceListScreen::levels_loaded);
    s
}

fn rows(s: &PriceListScreen, name: &str) -> Vec<SlabRow> {
    s.draft()
        .blocks
        .iter()
        .find(|b| b.name == name)
        .unwrap()
        .rows
        .clone()
}

fn save(s: &mut PriceListScreen, app: &mut AppCtx) {
    s.ask_save(app.api.as_ref());
    run_until(s, app, |s| !s.is_saving());
}

/// Checked by mutation (round s25): reading the level's list from any date up to the one typed
/// (not exactly that date) made the 2 Nov assertion fail.
#[test]
fn the_price_list_is_prefilled_from_the_level_s_list_of_that_date() {
    let (api, books) = priced("s25_pl_prefill.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let s = price_list(&books, &mut app, "Dealer", "01-11-2026");
    // provenance: derived. The Dealer lists from 1 Nov 2026 in `priced`, shown as stored.
    assert_eq!(
        rows(&s, "Hand sprayer 16 L"),
        vec![
            SlabRow::new("", "10", "1420.00", ""),
            SlabRow::new("10", "", "1400.00", "2")
        ]
    );
    assert_eq!(
        rows(&s, "Monoblock pump 1 HP"),
        vec![SlabRow::new("", "", "8700.00", "")]
    );
    assert_eq!(rows(&s, "Brass nozzle set (6 pc)"), vec![]);
    assert!(!s.is_new_level());
    // provenance: derived. No Dealer list is from 2 Nov 2026.
    let s = price_list(&books, &mut app, "Dealer", "02-11-2026");
    assert_eq!(rows(&s, "Hand sprayer 16 L"), vec![]);
}

/// Checked by mutation (round s25): counting every item as changed (not only the changed ones)
/// failed the notice assertion.
#[test]
fn saving_alters_only_the_changed_items_and_keeps_their_other_lists() {
    let (api, books) = priced("s25_pl_save.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = price_list(&books, &mut app, "Dealer", "01-11-2026");
    let pump = item(&books, "Monoblock pump 1 HP");
    let nozzle = item(&books, "Brass nozzle set (6 pc)");
    s.rows_mut(pump).unwrap()[0].rate = "8800.00".to_owned();
    s.rows_mut(nozzle)
        .unwrap()
        .push(SlabRow::new("", "", "500.00", ""));
    save(&mut s, &mut app);
    // provenance: derived. Two items changed, named in the order shown (by name).
    assert_eq!(
        s.notice_text(),
        Some(
            "Saved the Dealer price list from 1 Nov 2026 for Brass nozzle set (6 pc), Monoblock \
             pump 1 HP."
        )
    );
    let after = books_now(&app);
    // provenance: derived, from the rows typed above.
    assert_eq!(
        lists(&after, "Monoblock pump 1 HP"),
        vec![PriceList {
            level: "Dealer".to_owned(),
            applicable_from: date!(2026 - 11 - 01),
            slabs: vec![slab(None, None, "8800.00", None)],
        }]
    );
    assert_eq!(
        lists(&after, "Brass nozzle set (6 pc)"),
        vec![PriceList {
            level: "Dealer".to_owned(),
            applicable_from: date!(2026 - 11 - 01),
            slabs: vec![slab(None, None, "500.00", None)],
        }]
    );
    // The nozzle set keeps its standard selling prices; the sprayer, untouched, keeps both lists.
    assert_eq!(
        after.masters.stock_items[&nozzle].standard_prices,
        books.masters.stock_items[&nozzle].standard_prices
    );
    assert_eq!(
        lists(&after, "Hand sprayer 16 L"),
        lists(&books, "Hand sprayer 16 L")
    );
    // Saving again changes nothing: the saved rows are now what the items hold.
    save(&mut s, &mut app);
    assert_eq!(
        s.notice_text(),
        Some("Nothing changed, so nothing was saved.")
    );
}

/// Checked by mutation (round s25): leaving an emptied list in place failed the first assertion.
#[test]
fn clearing_every_slab_removes_the_list_and_keeps_the_others() {
    let (api, books) = priced("s25_pl_clear.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = price_list(&books, &mut app, "Dealer", "01-11-2026");
    let sprayer = item(&books, "Hand sprayer 16 L");
    for row in s.rows_mut(sprayer).unwrap() {
        *row = SlabRow::default();
    }
    save(&mut s, &mut app);
    let after = books_now(&app);
    // provenance: derived. Only the Retail list from 1 Nov 2026 is left.
    assert_eq!(
        lists(&after, "Hand sprayer 16 L"),
        vec![PriceList {
            level: "Retail".to_owned(),
            applicable_from: date!(2026 - 11 - 01),
            slabs: vec![slab(None, None, "1450.00", None)],
        }]
    );
}

/// The save is one engine command for the whole list (round s25), so a refusal saves no item.
/// Replaces the earlier test of a save that stopped at the refusal and kept the items saved
/// before it (the partial save the coordinator asked to remove). Seen failing against that save:
/// the nozzle's new list was kept.
#[test]
fn a_refusal_saves_no_item_of_the_list() {
    let (api, books) = priced("s25_pl_refused.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = price_list(&books, &mut app, "Dealer", "01-11-2026");
    let (nozzle, sprayer, pump) = (
        item(&books, "Brass nozzle set (6 pc)"),
        item(&books, "Hand sprayer 16 L"),
        item(&books, "Monoblock pump 1 HP"),
    );
    s.rows_mut(nozzle)
        .unwrap()
        .push(SlabRow::new("", "", "500.00", ""));
    // From 5 overlaps the slab below 10.
    s.rows_mut(sprayer).unwrap()[1].from = "5".to_owned();
    s.rows_mut(pump).unwrap()[0].rate = "8800.00".to_owned();
    save(&mut s, &mut app);
    let notice = s.notice_text().unwrap().to_owned();
    assert!(s.notice_is_error());
    // provenance: derived. The slabs below 10 and from 5 both hold 5 to 9, which the engine
    // refuses; its reason names the refused item, Hand sprayer 16 L, and nothing is saved.
    assert_eq!(
        notice,
        "Not saved: prices: Hand sprayer 16 L: price list: Dealer from 2026-11-01: quantity \
         slabs overlap; one quantity would have two rates"
    );
    assert!(!notice.contains("Saved before it"), "{notice}");
    let after = books_now(&app);
    for name in [
        "Brass nozzle set (6 pc)",
        "Hand sprayer 16 L",
        "Monoblock pump 1 HP",
    ] {
        assert_eq!(lists(&after, name), lists(&books, name), "{name}");
    }
}

/// Checked by mutation (round s25): sending a change although a row could not be read failed the
/// assertion that nothing is being saved.
#[test]
fn a_row_that_cannot_be_read_sends_nothing() {
    let (api, books) = priced("s25_pl_bad_row.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = price_list(&books, &mut app, "Dealer", "01-11-2026");
    let nozzle = item(&books, "Brass nozzle set (6 pc)");
    let pump = item(&books, "Monoblock pump 1 HP");
    s.rows_mut(nozzle)
        .unwrap()
        .push(SlabRow::new("", "", "500.00", ""));
    s.rows_mut(pump).unwrap()[0].rate = "87OO".to_owned();
    s.ask_save(app.api.as_ref());
    assert!(!s.is_saving());
    // provenance: derived. The pump's row 1 has a letter O in its rate.
    assert_eq!(
        s.notice_text(),
        Some("Not saved: Monoblock pump 1 HP, row 1: Rate: '87OO' is not a number")
    );
    let after = books_now(&app);
    assert_eq!(after.masters.stock_items[&nozzle].prices, Vec::new());
}

/// Checked by mutation (round s25): showing a typed level as known whatever it was failed the
/// first assertion.
#[test]
fn a_new_level_starts_empty_and_is_a_level_once_saved() {
    let (api, books) = priced("s25_pl_new.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = price_list(&books, &mut app, "Wholesale", "01-12-2026");
    assert!(s.is_new_level());
    assert!(s.draft().blocks.iter().all(|b| b.rows.is_empty()));
    let sprayer = item(&books, "Hand sprayer 16 L");
    s.rows_mut(sprayer)
        .unwrap()
        .push(SlabRow::new("", "", "1380.00", ""));
    save(&mut s, &mut app);
    assert!(!s.notice_is_error(), "{:?}", s.notice_text());
    // provenance: derived. Wholesale now names a list, so it is a level (sorted).
    let levels = on_worker(&app, |api| api.price_levels().unwrap().value().unwrap());
    assert_eq!(
        levels,
        vec![
            "Dealer".to_owned(),
            "Retail".to_owned(),
            "Wholesale".to_owned()
        ]
    );
}

/// Checked by mutation (round s25): ignoring sub-groups made the group's list miss the pump and
/// failed the assertion on the names.
#[test]
fn a_stock_group_lists_its_items_and_those_of_its_sub_groups() {
    let (mut api, books) = priced("s25_pl_group.ledgerly");
    for (name, parent) in [
        ("Pumps and sprayers", None),
        ("Pumps", Some("Pumps and sprayers")),
    ] {
        let books = api.books().unwrap().value().unwrap();
        let parent = parent.map(|p| {
            books
                .masters
                .stock_groups
                .values()
                .find(|g| g.name == p)
                .unwrap()
                .id
        });
        committed(
            &mut api,
            Command::CreateStockGroup(ledgerly_model::StockGroup {
                id: ledgerly_core::StockGroupId(0),
                name: name.to_owned(),
                parent,
                ineligible_itc: None,
                tally: None,
            }),
        );
    }
    let groups = api.books().unwrap().value().unwrap().masters.stock_groups;
    let group = |n: &str| groups.values().find(|g| g.name == n).unwrap().id;
    for (it, g) in [
        ("Hand sprayer 16 L", "Pumps and sprayers"),
        ("Monoblock pump 1 HP", "Pumps"),
    ] {
        let mut x = books.masters.stock_items[&item(&books, it)].clone();
        x.group = Some(group(g));
        committed(&mut api, Command::AlterStockItem(x));
    }
    let books = api.books().unwrap().value().unwrap();
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = price_list(&books, &mut app, "Dealer", "01-11-2026");
    s.draft_mut().scope = Scope::Group(group("Pumps and sprayers"));
    s.follow(&books);
    let names: Vec<&str> = s.draft().blocks.iter().map(|b| b.name.as_str()).collect();
    // provenance: derived. The sprayer is in the group, the pump in its sub-group.
    assert_eq!(names, vec!["Hand sprayer 16 L", "Monoblock pump 1 HP"]);
}

/// The Price Level chosen on a sales invoice is saved on the voucher, shown when the saved
/// voucher is opened, and kept when the voucher is altered (coordinator's round s25 brief: the
/// product keeps the level on the voucher; the sales with price list page says the level is
/// chosen on the invoice, defaulting from the party, read 2026-11-29). Seen failing: the built
/// voucher had no level (`price_level` was None).
#[test]
fn the_invoice_s_price_level_is_saved_shown_and_kept() {
    let (api, books) = priced_party("s25_pr_keep.ledgerly");
    let mut s = invoice(&books, BaseVoucherKind::Sales);
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    set_party(&mut s, &books, "Kisan Seva Kendra");
    set_line(&mut s, &books, 0, "Hand sprayer 16 L", "12", "");
    s.draft_mut().account = Some(ledger(&books, "Sales"));
    "Sales".clone_into(&mut s.draft_mut().account_text);
    run_until(&mut s, &mut app, ItemInvoiceScreen::prices_settled);
    s.set_price_level(Some("Retail".to_owned()));
    run_until(&mut s, &mut app, ItemInvoiceScreen::prices_settled);
    let fy = FinancialYear::april(2026).unwrap();
    let voucher = s.draft().build_voucher(&books.masters, fy).unwrap();
    // provenance: derived. The level picked on the invoice (Retail over the party's Dealer).
    assert_eq!(voucher.rare.price_level.as_deref(), Some("Retail"));
    let id = on_worker(&app, move |api| {
        match api.execute(Command::PostVoucher(voucher)).unwrap() {
            Outcome::Value(c) => c.posted.unwrap().id,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        }
    });
    let books = books_now(&app);
    // provenance: derived. The posted voucher keeps the level it was saved with.
    assert_eq!(
        books.vouchers.get(&id).unwrap().rare.price_level.as_deref(),
        Some("Retail")
    );
    let view = ledgerly_app::screens::report_view::voucher_view(&books, id).unwrap();
    assert_eq!(view.price_level.as_deref(), Some("Retail"));
    // An alteration of something else (the narration) keeps the level.
    let mut altered = books.vouchers.get(&id).unwrap().clone();
    altered.narration = "Altered".into();
    on_worker(&app, move |api| {
        match api.execute(Command::AlterVoucher(altered)).unwrap() {
            Outcome::Value(_) => {}
            Outcome::Unsupported(u) => panic!("{u:?}"),
        }
    });
    let books = books_now(&app);
    // provenance: derived. Nothing in the alteration names a level, so it is kept.
    assert_eq!(
        books.vouchers.get(&id).unwrap().rare.price_level.as_deref(),
        Some("Retail")
    );
    assert_eq!(&*books.vouchers.get(&id).unwrap().narration, "Altered");
}

/// A purchase invoice has no Price Level, so its voucher saves none. Checked by mutation: with
/// the level saved for every kind, the assertion failed.
#[test]
fn a_purchase_voucher_saves_no_price_level() {
    let (api, books) = priced_party("s25_pr_nolevel.ledgerly");
    let mut s = invoice(&books, BaseVoucherKind::Purchase);
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    set_party(&mut s, &books, "Kisan Seva Kendra");
    set_line(&mut s, &books, 0, "Hand sprayer 16 L", "12", "1300");
    s.draft_mut().account = Some(ledger(&books, "Purchases"));
    "Purchases".clone_into(&mut s.draft_mut().account_text);
    run_until(&mut s, &mut app, |_| true);
    // Even a level left in the draft is not saved on a purchase.
    s.draft_mut().price_level = Some("Dealer".to_owned());
    let fy = FinancialYear::april(2026).unwrap();
    let voucher = s.draft().build_voucher(&books.masters, fy).unwrap();
    // provenance: derived. Price lists are selling rates; a purchase names no level.
    assert_eq!(voucher.rare.price_level, None);
}
