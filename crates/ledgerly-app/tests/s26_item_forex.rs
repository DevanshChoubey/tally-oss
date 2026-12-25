//! S26: an item invoice priced in a foreign currency. The help's "How to Create Sales Invoice
//! with Foreign Currency" (help.tallysolutions.com/create-sales-voucher-with-foreign-currency-and-
//! print-invoice-in-tallyprime/, read 2026-11-30) enters "the Rate of the item in the foreign
//! currency by adding the currency symbol along with the rate", then the Forex Rate of Exchange;
//! the currency FAQ (help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/,
//! read 2026-11-30) gives the same: "$10 in the Rate field", then the rate of exchange. The screen
//! takes both in the rate cell as `$10 @ 82`, as the voucher screen takes a foreign amount.
//!
//! Provenance: derived. Ten Widgets at $10 are $100 (quantity x rate); at 82 that is Rs 8,200.00
//! (the FAQ: the value in the company's currency is the amount times the rate of exchange). The
//! item's rate in rupees is $10 x 82 = Rs 820. Sold to a party outside India through an Exports
//! LUT/Bond ledger, no IGST is charged (IGST Act s.16(3)(a)), so the party owes the $100 alone:
//! its line and its one New Ref bill are $100 at 82 too, and the receivables in a foreign currency
//! show the bill pending $100 at 82, 8,200.00 Dr. Neither page says how a party's foreign amount
//! is worked out when rupee tax is added to it, so a taxed invoice priced in dollars is refused,
//! never posted with a guessed figure.
//!
//! The print with base and foreign totals (2026-11-30): written before the code. It first failed
//! with the export invoice refused by the printer ("the item lines total 8,200.00 but the stored
//! taxable value is 0.00", then the overseas party's missing GSTIN and place of supply, then the
//! GST rate of an invoice with no tax line); once it printed, it was seen failing against a
//! mutation that never printed the foreign total, then restored.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use ledgerly_api::{
    Api, Cell, ColumnSpec, Command, CommandResult, CreatedId, CurrencyCommand, Detail, ForexReport,
    ReportFilter, ReportKind, ReportParams,
};
use ledgerly_app::screens::item_invoice::{
    BillRow, ExportField, Field, GstStatus, ItemInvoiceScreen,
};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Clock, CompanyId, CurrencyId, Decimal, FinancialYear, GroupId, Gstin, Hsn, LedgerId, Outcome,
    Paise, Period, Rate, SignedAmount, StateCode, StockItemId, UnitId, gstin_check_character,
};
use ledgerly_model::seed_godowns::default_godowns;
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, BillWiseConfig, Books, Company, Currency, EntityKind, Features,
    ForexAmount, ForexTarget, GstClassification, GstHistory, GstRegistration, Ledger, Masters,
    NatureOfTransaction, NegativeStockPolicy, PartyDetails, RegistrationType, ReservedGroup,
    Scenario, StockItem, TaxDetails, TaxLedgerKind, Taxability, Unit, UnitKind, ValuationMethod,
};
use time::OffsetDateTime;
use time::macros::date;

fn usd() -> Currency {
    Currency {
        id: CurrencyId(0),
        symbol: "$".to_owned(),
        formal_name: "USD".to_owned(),
        iso_code: "USD".to_owned(),
        decimal_places: 2,
        show_in_millions: true,
        suffix_symbol: false,
        space_between: true,
        word_after_decimal: "Cent".to_owned(),
        words_decimal_places: 2,
        rates: Vec::new(),
        tally: None,
    }
}

const BUYER: LedgerId = LedgerId(10);
const SALES: LedgerId = LedgerId(20);
const CGST: LedgerId = LedgerId(30);
const SGST: LedgerId = LedgerId(31);
const IGST: LedgerId = LedgerId(32);
const OVERSEAS: LedgerId = LedgerId(13);
const SEZ_UNIT: LedgerId = LedgerId(14);
const EXPORT_LUT: LedgerId = LedgerId(21);
const EXPORT_TAXABLE: LedgerId = LedgerId(22);
const SEZ_LUT: LedgerId = LedgerId(23);

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn group(kind: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

fn plain(id: LedgerId, name: &str, kind: ReservedGroup) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group(kind)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn tax(id: LedgerId, name: &str, kind: TaxLedgerKind) -> Ledger {
    Ledger {
        tax: Some(TaxDetails {
            kind,
            rate_percent: None,
        }),
        ..plain(id, name, ReservedGroup::DutiesAndTaxes)
    }
}

fn gstin_of(first14: &str) -> Gstin {
    let check = gstin_check_character(first14).unwrap();
    Gstin::parse(&format!("{first14}{check}")).unwrap()
}

fn ledgers() -> Vec<Ledger> {
    vec![
        Ledger {
            party: Some(PartyDetails {
                registration: RegistrationType::Regular,
                gstin: Some(gstin_of("29FGHIJ5678K1Z")),
                pan: None,
                state: Some(state(29)),
                address: Address::default(),
                price_level: None,
                uin: None,
                ecommerce_operator: None,
                registration_changes: Vec::new(),
            }),
            ..plain(BUYER, "Ka Buyer", ReservedGroup::SundryDebtors)
        },
        Ledger {
            party: Some(PartyDetails {
                registration: RegistrationType::Overseas,
                gstin: None,
                pan: None,
                state: None,
                address: Address {
                    lines: vec!["200 Market Street".to_owned(), "San Francisco".to_owned()],
                    country: "United States of America".to_owned(),
                    ..Address::default()
                },
                price_level: None,
                uin: None,
                ecommerce_operator: None,
                registration_changes: Vec::new(),
            }),
            bill_wise: Some(BillWiseConfig {
                default_credit_days: None,
            }),
            ..plain(OVERSEAS, "Pacific Imports", ReservedGroup::SundryDebtors)
        },
        Ledger {
            party: Some(PartyDetails {
                registration: RegistrationType::Sez,
                gstin: Some(gstin_of("27SEZUN1234A1Z")),
                pan: None,
                state: Some(state(27)),
                address: Address::default(),
                price_level: None,
                uin: None,
                ecommerce_operator: None,
                registration_changes: Vec::new(),
            }),
            ..plain(SEZ_UNIT, "Sez Unit", ReservedGroup::SundryDebtors)
        },
        plain(SALES, "Sales", ReservedGroup::SalesAccounts),
        sales_with(
            EXPORT_LUT,
            "Exports LUT",
            NatureOfTransaction::ExportsLutBond,
        ),
        sales_with(
            EXPORT_TAXABLE,
            "Exports taxable",
            NatureOfTransaction::ExportsTaxable,
        ),
        sales_with(SEZ_LUT, "SEZ LUT", NatureOfTransaction::SalesToSezLutBond),
        tax(CGST, "CGST", TaxLedgerKind::Cgst),
        tax(SGST, "SGST", TaxLedgerKind::Sgst),
        tax(IGST, "IGST", TaxLedgerKind::Igst),
    ]
}

/// A sales ledger whose GST details carry `nature` and no rate (the item's rate applies).
fn sales_with(id: LedgerId, name: &str, nature: NatureOfTransaction) -> Ledger {
    Ledger {
        gst: Some(GstClassification {
            hsn: None,
            taxability: Taxability::Taxable,
            rate_percent: None,
            nature: Some(nature),
            reverse_charge: false,
        }),
        ..plain(id, name, ReservedGroup::SalesAccounts)
    }
}

fn unit() -> Unit {
    Unit {
        id: UnitId(1),
        symbol: "pcs".to_owned(),
        formal_name: "Pieces".to_owned(),
        decimals: 0,
        kind: UnitKind::Simple,
        uqc: Some("PCS".to_owned()),
        tally: None,
    }
}

fn widget() -> StockItem {
    StockItem {
        ineligible_itc: None,
        id: StockItemId(1),
        name: "Widget".to_owned(),
        aliases: Vec::new(),
        group: None,
        unit: UnitId(1),
        alt_unit: None,
        hsn: Some(Hsn::parse("8471").unwrap()),
        gst_history: vec![GstHistory {
            effective_from: date!(2025 - 09 - 22),
            taxability: Taxability::Taxable,
            rate_percent: Some(Rate(Decimal::from(18))),
        }],
        valuation: ValuationMethod::AverageCost,
        batches_enabled: false,
        track_mfg_date: false,
        use_expiry_dates: false,
        reverse_charge: false,
        opening: Vec::new(),
        standard_costs: Vec::new(),
        tally: None,
        prices: Vec::new(),
        standard_prices: Vec::new(),
        boms: Vec::new(),
    }
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address {
            lines: vec!["12 MG Road".to_owned(), "Bengaluru".to_owned()],
            pincode: Some("560001".to_owned()),
            state: Some(state(29)),
            ..Address::default()
        },
        state: state(29),
        pan: None,
        registrations: vec![GstRegistration {
            gstin: gstin_of("29ABCDE1234F1Z"),
            state: state(29),
            effective_from: date!(2026 - 04 - 01),
            composition: false,
            type_changes: Vec::new(),
            address: None,
        }],
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features {
            gst: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

/// The worker's company file and the same masters as a `Books` value for the screen.
fn setup(name: &str) -> (ApiWorker, Books) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s26_item_forex");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.ledgerly"));
    if path.exists() {
        std::fs::remove_file(&path).unwrap();
    }
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let mut masters = Masters::default();
    for l in ledgers() {
        let out = api.execute(Command::CreateLedger(l.clone())).unwrap();
        assert!(matches!(out, Outcome::Value(_)));
        masters.ledgers.insert(l.id, l);
    }
    assert!(matches!(
        api.execute(Command::CreateUnit(unit())).unwrap(),
        Outcome::Value(_)
    ));
    assert!(matches!(
        api.execute(Command::CreateStockItem(widget())).unwrap(),
        Outcome::Value(_)
    ));
    let created = api
        .execute(Command::Currency(CurrencyCommand::Create(usd())))
        .unwrap();
    let Outcome::Value(CommandResult {
        created: Some(CreatedId::Currency(id)),
        ..
    }) = created
    else {
        panic!("the currency is created: {created:?}");
    };
    masters.currencies.insert(id, Currency { id, ..usd() });
    masters.units.insert(UnitId(1), unit());
    masters.stock_items.insert(StockItemId(1), widget());
    for t in default_voucher_types() {
        masters.voucher_types.insert(t.id, t);
    }
    // The company file holds Main Location from creation (seed_godowns), so the screen's copy
    // of the masters does too.
    for g in default_godowns() {
        masters.godowns.insert(g.id, g);
    }
    let books = Books {
        company: company(),
        masters,
        vouchers: std::collections::BTreeMap::new().into(),
        postings: Vec::new().into(),
        stock_moves: Vec::new().into(),
    };
    (ApiWorker::spawn(api).unwrap(), books)
}

fn frame(screen: &mut ItemInvoiceScreen, app: &mut AppCtx) {
    let ctx = egui::Context::default();
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let _stay = screen.ui(ui, app);
    });
    out.drop_without_applying_deltas();
}

/// Runs frames until `done` holds, or fails after ten seconds.
fn until(
    screen: &mut ItemInvoiceScreen,
    app: &mut AppCtx,
    what: &str,
    done: impl Fn(&ItemInvoiceScreen, &Masters) -> bool,
) {
    let start = Instant::now();
    loop {
        frame(screen, app);
        let masters = &app.books.as_ref().unwrap().masters;
        if done(screen, masters) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out: {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn sales_screen(books: &Books) -> ItemInvoiceScreen {
    let fy = FinancialYear::april(2026).unwrap();
    let type_id = default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    let Outcome::Value(screen) =
        ItemInvoiceScreen::open(books, type_id, fy, date!(2026 - 10 - 05)).unwrap()
    else {
        panic!("the sales type is entered on this screen");
    };
    screen
}

fn app(books: Books, worker: ApiWorker) -> AppCtx {
    AppCtx {
        books: Some(books),
        api: Some(worker),
        ..AppCtx::default()
    }
}

/// Types the overseas party, the sales ledger `account` and the reference, then the export
/// details, and one line of ten Widgets at `rate`.
fn fill_export(s: &mut ItemInvoiceScreen, m: &Masters, account: &str, rate: &str) {
    s.set_party_text("pacific");
    s.submit(m);
    assert_eq!(s.focus(), Field::Account, "an export's place is not asked");
    s.set_account_text(account);
    s.submit(m);
    assert_eq!(s.focus(), Field::Reference);
    s.submit(m);
    assert_eq!(s.focus(), Field::Export(ExportField::ShippingBillNo));
    "4411207".clone_into(&mut s.draft_mut().export.shipping_bill_no);
    s.submit(m);
    "6-10-2026".clone_into(&mut s.draft_mut().export.shipping_bill_date_text);
    s.submit(m);
    assert_eq!(s.draft().export.shipping_bill_date_text, "06-10-2026");
    "innsa1".clone_into(&mut s.draft_mut().export.port_code);
    s.submit(m);
    // round s67: the service place of supply follows; left blank for goods
    assert_eq!(s.focus(), Field::Export(ExportField::ServicePlace));
    s.submit(m);
    assert_eq!(s.focus(), Field::Item(0));
    s.set_item_text(0, "widget");
    s.submit(m);
    "10".clone_into(&mut s.draft_mut().rows[0].qty_text);
    s.submit(m);
    rate.clone_into(&mut s.draft_mut().rows[0].rate_text);
    s.submit(m);
    s.submit(m);
}

fn rupees(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn dollars(amount: i64, currency: CurrencyId) -> ForexAmount {
    ForexAmount {
        currency,
        amount: Decimal::from(amount),
        rate: Rate(Decimal::from(82)),
    }
}

/// Seen failing (2026-11-30) before the rate cell read a foreign rate: "timed out: tax block",
/// the line's rate was not a number so the invoice stayed incomplete.
// provenance: derived (module docs): $10 x 10 = $100, at 82 = 8,200.00; the party and its bill
// $100 at 82; the bill pending 8,200.00 Dr, $100 at 82.
#[test]
fn a_rate_in_dollars_values_the_line_at_the_rate_of_exchange_and_the_party_owes_the_dollars() {
    let (worker, books) = setup("lut_in_dollars");
    let currency = *books.masters.currencies.keys().next().unwrap();
    let mut screen = sales_screen(&books);
    fill_export(&mut screen, &books.masters, "exports lut", "$10 @ 82");
    let mut app = app(books, worker);
    until(&mut screen, &mut app, "tax block", |s, m| {
        !matches!(
            s.gst_status(m),
            GstStatus::NotComputedYet | GstStatus::Incomplete(_)
        )
    });
    let masters = app.books.as_ref().unwrap().masters.clone();
    let status = screen.gst_status(&masters);
    let GstStatus::Computed(block) = status else {
        panic!("computed: {status:?}");
    };
    assert_eq!(block.invoice_total, rupees(8_200));
    let fy = FinancialYear::april(2026).unwrap();
    let v = screen.draft().build_voucher(&masters, fy).unwrap();
    assert_eq!(v.inventory_lines[0].amount, rupees(8_200));
    assert_eq!(v.inventory_lines[0].rate, Rate(Decimal::from(820)));
    assert_eq!(
        v.forex_for(ForexTarget::Item(0)),
        Some(&dollars(100, currency))
    );

    screen.save(&masters);
    until(&mut screen, &mut app, "saved", |s, _| {
        s.info_text() == Some("Saved.")
    });
    let mut ticket = app.api.as_ref().unwrap().run(|api: &mut Api| {
        let Outcome::Value(books) = api.books().unwrap() else {
            panic!("books");
        };
        let saved = books.vouchers.values().next().unwrap().clone();
        let params = ReportParams {
            kind: ReportKind::Forex(ForexReport::Outstanding { receivable: true }),
            period: Period::new(date!(2026 - 04 - 01), date!(2026 - 10 - 31)).unwrap(),
            as_of: date!(2026 - 10 - 31),
            scenario: Scenario::Actual,
            detail: Detail::Detailed,
            columns: ColumnSpec::Single,
            filter: ReportFilter::default(),
            exceptions_only: false,
        };
        let Outcome::Value(report) = api.report(&params).unwrap() else {
            panic!("the receivables in a foreign currency are reported");
        };
        (saved, report)
    });
    let (saved, report) = loop {
        if let ledgerly_app::worker::Poll::Ready(r) = ticket.poll() {
            break r;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(saved.ledger_lines[0].ledger, OVERSEAS);
    assert_eq!(
        saved.forex_for(ForexTarget::Line(0)),
        Some(&dollars(100, currency))
    );
    assert_eq!(
        saved.forex_for(ForexTarget::Bill(0, 0)),
        Some(&dollars(100, currency))
    );
    let bill = report.rows.iter().find(|r| r.depth == 1).unwrap();
    assert_eq!(bill.cells[2], Cell::Text("$ 100.00 Dr".to_owned()));
    assert_eq!(bill.cells[3], Cell::Text("82".to_owned()));
    assert_eq!(bill.cells[4], Cell::Amount(SignedAmount::dr(rupees(8_200))));

    // Printed with "Show Base & Foreign Currency for Total" (help.tallysolutions.com/create-and-
    // print-a-sales-invoice-with-foreign-currency/, read 2026-11-30: "The Total Invoice Amount
    // appears in both the base currency and the foreign currency"), the grand total of 8,200.00
    // is followed by the party's $100.00; without it only the rupee total prints.
    let (both, base) = printed_texts(&app, saved.id);
    // provenance: derived. The party owes $100 (ten Widgets at $10), worth 8,200.00 at 82.
    let at = both
        .iter()
        .position(|t| t == "Grand total in $")
        .unwrap_or_else(|| panic!("{both:?}"));
    assert_eq!(both[at + 1], "$ 100.00");
    assert!(both.iter().any(|t| t.contains("8,200.00")), "{both:?}");
    assert!(!base.iter().any(|t| t.contains('$')), "{base:?}");
}

/// The texts of voucher `id` printed with and then without "Show Base & Foreign Currency for
/// Total".
fn printed_texts(app: &AppCtx, id: ledgerly_core::VoucherId) -> (Vec<String>, Vec<String>) {
    let mut ticket = app.api.as_ref().unwrap().run(move |api: &mut Api| {
        let texts = |both: bool| {
            let setup = ledgerly_api::PrintSetup {
                base_and_foreign_total: both,
                ..ledgerly_api::PrintSetup::default()
            };
            match api.print_voucher_document_with(id, &setup) {
                Ok(Outcome::Value(doc)) => Ok(doc
                    .pages
                    .iter()
                    .flat_map(|p| p.items.iter())
                    .filter_map(|i| match i {
                        ledgerly_api::PageItem::Text { text, .. } => Some(text.clone()),
                        ledgerly_api::PageItem::Rule { .. }
                        | ledgerly_api::PageItem::Fill { .. } => None,
                    })
                    .collect::<Vec<String>>()),
                other => Err(format!("the export invoice does not print: {other:?}")),
            }
        };
        (texts(true), texts(false))
    });
    let start = Instant::now();
    let (both, base) = loop {
        if let ledgerly_app::worker::Poll::Ready(r) = ticket.poll() {
            break r;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "no answer");
        std::thread::sleep(Duration::from_millis(5));
    };
    (both.unwrap(), base.unwrap())
}

/// Seen failing (2026-11-30): "timed out: tax block", the rate unread, so no refusal was given.
// provenance: derived (module docs): with payment of IGST the party owes rupee tax on top of the
// dollars, and no page says what its foreign amount is then: refused, nothing posted.
#[test]
fn a_taxed_invoice_priced_in_dollars_is_refused_with_the_reason() {
    let (worker, books) = setup("taxed_in_dollars");
    let mut screen = sales_screen(&books);
    fill_export(&mut screen, &books.masters, "exports taxable", "$10 @ 82");
    let mut app = app(books, worker);
    until(&mut screen, &mut app, "tax block", |s, m| {
        !matches!(
            s.gst_status(m),
            GstStatus::NotComputedYet | GstStatus::Incomplete(_)
        )
    });
    let masters = app.books.as_ref().unwrap().masters.clone();
    match screen.gst_status(&masters) {
        GstStatus::Unsupported(u) => {
            assert!(u.reason.contains("foreign currency"), "{}", u.reason);
        }
        other @ (GstStatus::Incomplete(_)
        | GstStatus::NotComputedYet
        | GstStatus::Computed(_)
        | GstStatus::Failed(_)) => panic!("refused: {other:?}"),
    }
}

/// A pinning test: it passed when written, so it was not seen failing.
// provenance: derived: the FAQ's $602.34 at 74.16 is Rs 44,669.53 (602.34 x 74.16 = 44,669.5344,
// to the nearest paisa); the invoice is rounded to the whole rupee, and no page says what the
// party owes in dollars once a rupee round-off is added, so it is refused, not posted.
#[test]
fn a_dollar_invoice_the_round_off_would_change_is_refused() {
    let (worker, books) = setup("round_off_in_dollars");
    let mut screen = sales_screen(&books);
    fill_export(
        &mut screen,
        &books.masters,
        "exports lut",
        "$602.34 @ 74.16",
    );
    "1".clone_into(&mut screen.draft_mut().rows[0].qty_text);
    let mut app = app(books, worker);
    until(&mut screen, &mut app, "tax block", |s, m| {
        !matches!(
            s.gst_status(m),
            GstStatus::NotComputedYet | GstStatus::Incomplete(_)
        )
    });
    let masters = app.books.as_ref().unwrap().masters.clone();
    let fy = FinancialYear::april(2026).unwrap();
    let v = screen.draft().build_voucher(&masters, fy).unwrap();
    assert_eq!(v.inventory_lines[0].amount, Paise::new(4_466_953));
    match screen.gst_status(&masters) {
        GstStatus::Unsupported(u) => assert!(u.reason.contains("round"), "{}", u.reason),
        other @ (GstStatus::Incomplete(_)
        | GstStatus::NotComputedYet
        | GstStatus::Computed(_)
        | GstStatus::Failed(_)) => panic!("refused: {other:?}"),
    }
}

/// The export invoice of ten Widgets at `$10 @ 82` with the party's bill references typed as
/// `(name, amount)`, worked out by the engine; returns the screen and the app once the tax block
/// is answered.
fn with_bills(
    name: &str,
    rate: &str,
    qty: &str,
    bills: &[(&str, &str)],
) -> (ItemInvoiceScreen, AppCtx) {
    let (worker, books) = setup(name);
    let mut screen = sales_screen(&books);
    fill_export(&mut screen, &books.masters, "exports lut", rate);
    qty.clone_into(&mut screen.draft_mut().rows[0].qty_text);
    screen.draft_mut().bills = bills
        .iter()
        .map(|(name, amount)| BillRow {
            kind_text: "New Ref".to_owned(),
            name: (*name).to_owned(),
            amount_text: (*amount).to_owned(),
        })
        .collect();
    let mut app = app(books, worker);
    until(&mut screen, &mut app, "tax block", |s, m| {
        !matches!(
            s.gst_status(m),
            GstStatus::NotComputedYet | GstStatus::Incomplete(_)
        )
    });
    (screen, app)
}

/// The voucher saved from `screen`.
fn saved(screen: &mut ItemInvoiceScreen, app: &mut AppCtx) -> ledgerly_model::Voucher {
    let masters = app.books.as_ref().unwrap().masters.clone();
    screen.save(&masters);
    until(screen, app, "saved", |s, _| s.info_text() == Some("Saved."));
    let mut ticket = app.api.as_ref().unwrap().run(|api: &mut Api| {
        let Outcome::Value(books) = api.books().unwrap() else {
            panic!("books");
        };
        books.vouchers.values().next().unwrap().clone()
    });
    loop {
        if let ledgerly_app::worker::Poll::Ready(v) = ticket.poll() {
            return v;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Several bills on an invoice priced in a foreign currency. The currency FAQ
/// (help.tallysolutions.com/currency-in-tallyprime-faq/, read 2026-11-30) settles a party's bills
/// one by one in the currency, each with its own foreign amount, "in the foreign currency" typed
/// in the Forex Amount screen; so each bill reference of the invoice is typed as `$60 @ 82`, and
/// the bills' foreign amounts and their rupee values both make the invoice's.
///
/// Seen failing (2026-11-30) before the bill amount took a foreign amount: "timed out: tax
/// block", the bill amount `$60 @ 82` was refused as text in a foreign currency, so the invoice
/// stayed incomplete and nothing was asked of the engine.
// provenance: derived: ten Widgets at $10 are $100, at 82 Rs 8,200.00; $60 x 82 = 4,920.00 and
// $40 x 82 = 3,280.00, together $100 and 8,200.00.
#[test]
fn two_bills_in_dollars_each_carry_their_own_foreign_amount() {
    let (mut screen, mut app) = with_bills(
        "two_bills_in_dollars",
        "$10 @ 82",
        "10",
        &[("PI/1", "$60 @ 82"), ("PI/2", "$40 @ 82")],
    );
    let currency = *app
        .books
        .as_ref()
        .unwrap()
        .masters
        .currencies
        .keys()
        .next()
        .unwrap();
    let masters = app.books.as_ref().unwrap().masters.clone();
    let status = screen.gst_status(&masters);
    assert!(matches!(status, GstStatus::Computed(_)), "{status:?}");
    let v = saved(&mut screen, &mut app);
    let party = &v.ledger_lines[0];
    assert_eq!(party.ledger, OVERSEAS);
    assert_eq!(party.bills.len(), 2);
    assert_eq!(party.bills[0].amount.amount, rupees(4_920));
    assert_eq!(party.bills[1].amount.amount, rupees(3_280));
    assert_eq!(
        v.forex_for(ForexTarget::Line(0)),
        Some(&dollars(100, currency))
    );
    assert_eq!(
        v.forex_for(ForexTarget::Bill(0, 0)),
        Some(&dollars(60, currency))
    );
    assert_eq!(
        v.forex_for(ForexTarget::Bill(0, 1)),
        Some(&dollars(40, currency))
    );
}

/// A bill left without an amount takes what the others leave, in the currency as in rupees.
///
/// Seen failing (2026-11-30) with the first test: "timed out: tax block".
// provenance: derived: $100 less $60 is $40, worth 3,280.00 at 82 (8,200.00 less 4,920.00).
#[test]
fn a_bill_without_an_amount_takes_the_rest_of_the_dollars() {
    let (mut screen, mut app) = with_bills(
        "rest_in_dollars",
        "$10 @ 82",
        "10",
        &[("PI/1", "$60 @ 82"), ("PI/2", "")],
    );
    let currency = *app
        .books
        .as_ref()
        .unwrap()
        .masters
        .currencies
        .keys()
        .next()
        .unwrap();
    let v = saved(&mut screen, &mut app);
    assert_eq!(v.ledger_lines[0].bills[1].amount.amount, rupees(3_280));
    assert_eq!(
        v.forex_for(ForexTarget::Bill(0, 1)),
        Some(&dollars(40, currency))
    );
}

/// The FAQ's own case: bills whose separately rounded rupee values do not add up to the
/// invoice's are refused ("does not allow to set off multiple bills").
///
/// Seen failing (2026-11-30) with the first test: "timed out: tax block", the bill amounts read
/// as rupee amounts and refused, so the rounding was never reached.
// provenance: derived: one line at $1,202.98 @ 74.16 is 89,212.9968, Rs 89,213.00 to the paisa;
// $600.02 x 74.16 = 44,497.4832 (44,497.48) and $602.96 x 74.16 = 44,715.5136 (44,715.51), which
// add up to 89,212.99, a paisa short.
#[test]
fn bills_in_dollars_whose_rounded_values_do_not_add_up_are_refused() {
    let (screen, app) = with_bills(
        "bills_rounding_in_dollars",
        "$1202.98 @ 74.16",
        "1",
        &[("PI/1", "$600.02 @ 74.16"), ("PI/2", "$602.96 @ 74.16")],
    );
    let masters = app.books.as_ref().unwrap().masters.clone();
    match screen.gst_status(&masters) {
        GstStatus::Unsupported(u) => {
            assert!(u.reason.contains("89,212.99"), "{}", u.reason);
            assert!(u.reason.contains("rounded"), "{}", u.reason);
        }
        other @ (GstStatus::Incomplete(_)
        | GstStatus::NotComputedYet
        | GstStatus::Computed(_)
        | GstStatus::Failed(_)) => panic!("refused: {other:?}"),
    }
}

/// With several bills, a bill typed in rupees has no foreign amount, and none can be worked out
/// exactly from its rupees: refused.
///
/// Seen failing (2026-11-30): "timed out: tax block", the second bill's `$40 @ 82` refused as
/// text, so the engine never gave its reason.
// provenance: derived: Rs 4,920.00 is not said to be any amount in dollars; the help gives a
// bill's foreign amount only as typed.
#[test]
fn a_bill_in_rupees_among_several_on_a_dollar_invoice_is_refused() {
    let (screen, app) = with_bills(
        "rupee_bill_in_dollars",
        "$10 @ 82",
        "10",
        &[("PI/1", "4920"), ("PI/2", "$40 @ 82")],
    );
    let masters = app.books.as_ref().unwrap().masters.clone();
    match screen.gst_status(&masters) {
        GstStatus::Unsupported(u) => {
            assert!(u.reason.contains("bill 1"), "{}", u.reason);
            assert!(u.reason.contains("symbol"), "{}", u.reason);
        }
        other @ (GstStatus::Incomplete(_)
        | GstStatus::NotComputedYet
        | GstStatus::Computed(_)
        | GstStatus::Failed(_)) => panic!("refused: {other:?}"),
    }
}

/// Enter on a bill amount typed in dollars moves on and opens the next bill row, as a rupee
/// amount does; the bill row is not refused for its currency.
///
/// Seen failing (2026-11-30) before Enter on the bill amount read a foreign amount: the focus
/// stayed on `BillAmount(0)` with the error "Amount: '$60 @ 82' is in a foreign currency; type an
/// item line's amount in rupees".
// provenance: derived: the help's Forex Amount screen takes a bill's amount "in the foreign
// currency" (currency FAQ, read 2026-11-30), so the amount cell takes `$60 @ 82`.
#[test]
fn enter_on_a_bill_amount_in_dollars_moves_to_the_next_bill() {
    let (_worker, books) = setup("enter_bill_in_dollars");
    let m = &books.masters;
    let mut screen = sales_screen(&books);
    fill_export(&mut screen, m, "exports lut", "$10 @ 82");
    screen.toggle_more(m);
    assert_eq!(screen.focus(), Field::BillKind(0));
    screen.submit(m);
    screen.submit(m);
    assert_eq!(screen.focus(), Field::BillAmount(0));
    "$60 @ 82".clone_into(&mut screen.draft_mut().bills[0].amount_text);
    screen.submit(m);
    assert_eq!(screen.error_text(), None);
    assert_eq!(screen.focus(), Field::BillKind(1));
}

/// The books as the worker has them now, given to the app.
fn refreshed(app: &mut AppCtx) -> Books {
    let mut ticket = app.api.as_ref().unwrap().run(|api: &mut Api| {
        let Outcome::Value(books) = api.books().unwrap() else {
            panic!("books");
        };
        books
    });
    let books = loop {
        if let ledgerly_app::worker::Poll::Ready(b) = ticket.poll() {
            break b;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    app.books = Some(books.clone());
    books
}

/// Saved invoice `v` opened for alteration on the invoice screen (round s34, mock
/// `sales-invoice.alter-forex`).
fn altered(app: &mut AppCtx, v: &ledgerly_model::Voucher) -> ItemInvoiceScreen {
    let books = refreshed(app);
    let fy = FinancialYear::april(2026).unwrap();
    match ItemInvoiceScreen::alter(&books, v.id, fy).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("refused: {}", u.reason),
    }
}

/// Runs frames until the alteration can be saved, then saves: the voucher it queues.
fn alteration_sent(screen: &mut ItemInvoiceScreen, app: &mut AppCtx) -> ledgerly_model::Voucher {
    let start = Instant::now();
    loop {
        frame(screen, app);
        assert_eq!(screen.alteration_refused(), None);
        let masters = app.books.as_ref().unwrap().masters.clone();
        if screen.save_enabled(&masters) {
            screen.save(&masters);
            if let Some(v) = screen.take_save_request() {
                return v;
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "never saveable: {:?}",
            screen.error_text()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Round s34: a saved export invoice in dollars opens for alteration with its rate, its bills and
/// its export details as they are typed on a new invoice, and saves back unchanged. The product
/// alters any saved voucher (help.tallysolutions.com/edit-log-for-masters-transactions/, read
/// 2026-12-06); the rate in the currency is typed with its symbol (module docs).
// provenance: derived: the invoice of `two_bills_in_dollars_each_carry_their_own_foreign_amount`,
// ten Widgets at $10 @ 82 with bills of $60 and $40 at 82, opens as typed.
#[test]
fn a_saved_invoice_in_dollars_opens_as_typed_and_saves_back_unchanged() {
    let (mut screen, mut app) = with_bills(
        "alter_in_dollars",
        "$10 @ 82",
        "10",
        &[("PI/1", "$60 @ 82"), ("PI/2", "$40 @ 82")],
    );
    let stored = saved(&mut screen, &mut app);
    let mut s = altered(&mut app, &stored);
    assert_eq!(s.draft().rows[0].rate_text, "$10 @ 82");
    assert_eq!(s.draft().rows[0].amount_text, "");
    let bills: Vec<&str> = s
        .draft()
        .bills
        .iter()
        .map(|b| b.amount_text.as_str())
        .collect();
    assert_eq!(bills, ["$60 @ 82", "$40 @ 82"]);
    assert_eq!(s.draft().export.shipping_bill_no, "4411207");
    assert_eq!(s.draft().export.shipping_bill_date_text, "06-10-2026");
    assert_eq!(s.draft().export.port_code, "INNSA1");
    assert_eq!(alteration_sent(&mut s, &mut app), stored);
}

/// Round s34: the invoice in dollars typed down to 8 Widgets, its bills retyped, is saved on the
/// same voucher with the new foreign amounts.
// provenance: derived: 8 x $10 = $80, at 82 = 6,560.00 (amount x rate of exchange, currency FAQ);
// bills $50 @ 82 = 4,100.00 and $30 @ 82 = 2,460.00, together $80 and 6,560.00.
#[test]
fn an_invoice_in_dollars_altered_keeps_its_number_with_the_new_foreign_amounts() {
    let (mut screen, mut app) = with_bills(
        "alter_in_dollars_down",
        "$10 @ 82",
        "10",
        &[("PI/1", "$60 @ 82"), ("PI/2", "$40 @ 82")],
    );
    let currency = *app
        .books
        .as_ref()
        .unwrap()
        .masters
        .currencies
        .keys()
        .next()
        .unwrap();
    let stored = saved(&mut screen, &mut app);
    let mut s = altered(&mut app, &stored);
    "8".clone_into(&mut s.draft_mut().rows[0].qty_text);
    "$50 @ 82".clone_into(&mut s.draft_mut().bills[0].amount_text);
    "$30 @ 82".clone_into(&mut s.draft_mut().bills[1].amount_text);
    let v = alteration_sent(&mut s, &mut app);
    assert_eq!(v.id, stored.id);
    assert_eq!(v.number, stored.number);
    assert_eq!(v.inventory_lines[0].amount, rupees(6_560));
    assert_eq!(
        v.forex_for(ForexTarget::Item(0)),
        Some(&dollars(80, currency))
    );
    assert_eq!(
        v.forex_for(ForexTarget::Line(0)),
        Some(&dollars(80, currency))
    );
    assert_eq!(
        v.forex_for(ForexTarget::Bill(0, 0)),
        Some(&dollars(50, currency))
    );
    assert_eq!(
        v.forex_for(ForexTarget::Bill(0, 1)),
        Some(&dollars(30, currency))
    );
    assert_eq!(v.ledger_lines[0].bills[0].amount.amount, rupees(4_100));
    let mut ticket = app
        .api
        .as_ref()
        .unwrap()
        .run(move |api: &mut Api| api.execute(Command::AlterVoucher(v)).unwrap());
    let out = loop {
        if let ledgerly_app::worker::Poll::Ready(o) = ticket.poll() {
            break o;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}
