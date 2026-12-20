//! Round s27: a company without GST enters sales and purchase invoices with no tax lines.
//!
//! Source, read 2026-11-30: recording sales of goods and services
//! (<https://help.tallysolutions.com/tally-prime/sales-process/sales-of-goods-services/>): an
//! item invoice is the party, the sales ledger and the stock items with quantity and rate; an
//! accounting invoice is the party and the ledgers under Particulars with their amounts; then
//! Ctrl+A saves. No step asks a tax ledger. GST and its place of supply belong to a company with
//! GST enabled (F11), so a company without GST posts the party against the sales or purchase
//! ledger for the value of the lines, with no tax line and no GST block on the voucher.
//!
//! Seen failing (2026-11-30): both tests timed out unsaved on "place of supply: type a state
//! code or name"; with a place typed, on "Not supported yet: GST on a voucher (GST is not enabled
//! for this company; enable it in the company features)".
//!
//! Expected figures are derived by hand next to each one. All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::item_invoice::{GstStatus, InvoiceMode, ItemInvoiceScreen};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Clock, CompanyId, Decimal, DrCr, FinancialYear, GroupId, LedgerId, Outcome, Paise,
    SignedAmount, StateCode, StockItemId, UnitId,
};
use ledgerly_model::seed_godowns::default_godowns;
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, Ledger, Masters,
    NegativeStockPolicy, ReservedGroup, StockItem, TaxDetails, TaxLedgerKind, Unit, UnitKind,
    ValuationMethod, Voucher,
};
use time::OffsetDateTime;
use time::macros::date;

const BUYER: LedgerId = LedgerId(101);
const SUPPLIER: LedgerId = LedgerId(102);
const SALES: LedgerId = LedgerId(103);
const PURCHASE: LedgerId = LedgerId(104);
const SERVICES: LedgerId = LedgerId(105);
const CGST: LedgerId = LedgerId(106);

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

fn ledgers() -> Vec<Ledger> {
    vec![
        plain(BUYER, "Asha Stores", ReservedGroup::SundryDebtors),
        plain(SUPPLIER, "Mehta Wholesale", ReservedGroup::SundryCreditors),
        plain(SALES, "Sales", ReservedGroup::SalesAccounts),
        plain(PURCHASE, "Purchase", ReservedGroup::PurchaseAccounts),
        plain(SERVICES, "Service charges", ReservedGroup::SalesAccounts),
        // A GST tax ledger left from before GST was turned off: as voucher must not treat a
        // blank amount on it as the engine's to fill.
        Ledger {
            tax: Some(TaxDetails {
                kind: TaxLedgerKind::Cgst,
                rate_percent: None,
            }),
            ..plain(CGST, "Output CGST", ReservedGroup::DutiesAndTaxes)
        },
    ]
}

fn unit() -> Unit {
    Unit {
        id: UnitId(1),
        symbol: "pcs".to_owned(),
        formal_name: "Pieces".to_owned(),
        decimals: 0,
        kind: UnitKind::Simple,
        uqc: None,
        tally: None,
    }
}

/// A stock item with no HSN and no GST rate: the company has no GST.
fn widget() -> StockItem {
    StockItem {
        ineligible_itc: None,
        id: StockItemId(1),
        name: "Widget".to_owned(),
        aliases: Vec::new(),
        group: None,
        unit: UnitId(1),
        alt_unit: None,
        hsn: None,
        gst_history: Vec::new(),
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

/// A company with inventory and no GST: no registration, the GST feature off.
fn company() -> Company {
    let state = StateCode::new(29).unwrap();
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Plain Traders".to_owned(),
        mailing_name: None,
        address: Address {
            lines: vec!["4 Market Road".to_owned()],
            state: Some(state),
            ..Address::default()
        },
        state,
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features {
            inventory: true,
            gst: false,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

/// The worker's company file and the same masters as a `Books` value for the screen.
fn setup(name: &str) -> AppCtx {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s27_no_gst_invoice");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.ledgerly"));
    if path.exists() {
        std::fs::remove_file(&path).unwrap();
    }
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let mut masters = Masters::default();
    for l in ledgers() {
        let out = api.execute(Command::CreateLedger(l.clone())).unwrap();
        assert!(matches!(out, Outcome::Value(_)), "{out:?}");
        masters.ledgers.insert(l.id, l);
    }
    let out = api.execute(Command::CreateUnit(unit())).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    let out = api.execute(Command::CreateStockItem(widget())).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
    masters.units.insert(UnitId(1), unit());
    masters.stock_items.insert(StockItemId(1), widget());
    for t in default_voucher_types() {
        masters.voucher_types.insert(t.id, t);
    }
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
    AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    }
}

fn screen(app: &AppCtx, base: BaseVoucherKind, mode: InvoiceMode) -> ItemInvoiceScreen {
    let books = app.books.as_ref().unwrap();
    let type_id = default_voucher_types()
        .into_iter()
        .find(|t| t.base == base)
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    match ItemInvoiceScreen::open_in(books, type_id, fy, date!(2026 - 10 - 05), mode).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn frame(screen: &mut ItemInvoiceScreen, app: &mut AppCtx) {
    let ctx = egui::Context::default();
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let _stay = screen.ui(ui, app);
    });
    out.drop_without_applying_deltas();
}

/// Saves `screen` through the worker and returns the voucher stored under `number_of_vouchers`
/// (the newest). Fails with what the screen says when it is not saved in ten seconds.
fn save(screen: &mut ItemInvoiceScreen, app: &mut AppCtx, stored: usize) -> Voucher {
    let start = Instant::now();
    loop {
        frame(screen, app);
        let masters = app.books.as_ref().unwrap().masters.clone();
        if screen.info_text() == Some("Saved.") {
            break;
        }
        if screen.save_enabled(&masters) && screen.info_text() != Some("Saving...") {
            screen.save(&masters);
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "not saved: status {:?}, error {:?}",
            screen.gst_status(&masters),
            screen.error_text()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut ticket = app.api.as_ref().unwrap().run(|api: &mut Api| {
        let Outcome::Value(books) = api.books().unwrap() else {
            panic!("books");
        };
        books.vouchers.values().cloned().collect::<Vec<_>>()
    });
    loop {
        if let Poll::Ready(all) = ticket.poll() {
            assert_eq!(all.len(), stored, "{all:?}");
            return all.last().unwrap().clone();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The voucher's ledger lines as (ledger, side, rupees).
fn lines(v: &Voucher) -> Vec<(LedgerId, DrCr, Paise)> {
    v.ledger_lines
        .iter()
        .map(|l| (l.ledger, l.amount.side, l.amount.amount))
        .collect()
}

/// Types `party` and `account` and one line of `qty` Widgets at `rate` rupees.
fn fill_items(
    s: &mut ItemInvoiceScreen,
    party: (LedgerId, &str),
    account: (LedgerId, &str),
    qty: &str,
    rate: &str,
) {
    let d = s.draft_mut();
    d.party = Some(party.0);
    party.1.clone_into(&mut d.party_text);
    d.account = Some(account.0);
    account.1.clone_into(&mut d.account_text);
    let row = &mut d.rows[0];
    row.item = Some(StockItemId(1));
    "Widget".clone_into(&mut row.item_text);
    qty.clone_into(&mut row.qty_text);
    rate.clone_into(&mut row.rate_text);
}

#[test]
fn a_company_without_gst_saves_a_purchase_and_a_sale_with_no_tax_lines() {
    let mut app = setup("items");
    let mut purchase = screen(&app, BaseVoucherKind::Purchase, InvoiceMode::Item);
    fill_items(
        &mut purchase,
        (SUPPLIER, "Mehta Wholesale"),
        (PURCHASE, "Purchase"),
        "10",
        "200",
    );
    let bought = save(&mut purchase, &mut app, 1);
    // provenance: derived. 10 x 200.00 = 2,000.00: the supplier is credited and Purchase
    // debited with it; there is no tax line and no GST block.
    assert_eq!(
        lines(&bought),
        vec![
            (SUPPLIER, DrCr::Cr, Paise::new(200_000)),
            (PURCHASE, DrCr::Dr, Paise::new(200_000)),
        ]
    );
    assert_eq!(bought.gst, None);

    let mut sale = screen(&app, BaseVoucherKind::Sales, InvoiceMode::Item);
    fill_items(
        &mut sale,
        (BUYER, "Asha Stores"),
        (SALES, "Sales"),
        "4",
        "250",
    );
    let sold = save(&mut sale, &mut app, 2);
    // provenance: derived. 4 x 250.00 = 1,000.00: the buyer is debited and Sales credited.
    assert_eq!(
        lines(&sold),
        vec![
            (BUYER, DrCr::Dr, Paise::new(100_000)),
            (SALES, DrCr::Cr, Paise::new(100_000)),
        ]
    );
    assert_eq!(sold.gst, None);
    assert_eq!(sold.inventory_lines[0].qty.0, Decimal::from(4));
}

#[test]
fn a_company_without_gst_saves_an_accounting_invoice_with_no_tax_lines() {
    let mut app = setup("accounting");
    let mut sale = screen(&app, BaseVoucherKind::Sales, InvoiceMode::Accounting);
    let d = sale.draft_mut();
    d.party = Some(BUYER);
    "Asha Stores".clone_into(&mut d.party_text);
    let row = &mut d.particulars[0];
    row.ledger = Some(SERVICES);
    "Service charges".clone_into(&mut row.ledger_text);
    "1500".clone_into(&mut row.amount_text);
    let sold = save(&mut sale, &mut app, 1);
    // provenance: derived. One particular of 1,500.00: the buyer is debited and Service charges
    // credited with it; no tax line.
    assert_eq!(
        lines(&sold),
        vec![
            (BUYER, DrCr::Dr, Paise::new(150_000)),
            (SERVICES, DrCr::Cr, Paise::new(150_000)),
        ]
    );
    assert_eq!(sold.gst, None);
}

/// Sets the party and the particulars of an as-voucher or accounting draft.
fn particulars(
    screen: &mut ItemInvoiceScreen,
    party: (LedgerId, &str),
    rows: &[(LedgerId, &str, &str)],
) {
    let d = screen.draft_mut();
    d.party = Some(party.0);
    party.1.clone_into(&mut d.party_text);
    while d.particulars.len() < rows.len() {
        d.particulars.push(d.particulars[0].clone());
    }
    for (row, (ledger, name, amount)) in d.particulars.iter_mut().zip(rows) {
        row.ledger = Some(*ledger);
        (*name).clone_into(&mut row.ledger_text);
        (*amount).clone_into(&mut row.amount_text);
    }
}

// As voucher on a company without GST (round s27). The sales page: "In the Dr field, select the
// party ledger", then the sales ledger and the amount under Cr
// (<https://help.tallysolutions.com/tally-prime/sales-process/sales-of-goods-services/>, read
// 2026-11-30); a purchase is the other way round. With no GST there is no tax ledger to fill, so
// the voucher is the party for the sum of the typed lines against each of them.
// Seen failing (2026-11-30): both saves timed out unsaved on "Not supported yet: accounting
// lines for this voucher (only an item invoice without ledger lines, or an accounting invoice
// with only its particulars, gets its lines here; ...)". The subtitle check, added after, failed on
// "As voucher mode · ledger lines · GST is worked out as you type".
#[test]
fn a_company_without_gst_saves_a_sale_and_a_purchase_as_voucher() {
    let mut app = setup("as_voucher");
    let mut sale = screen(&app, BaseVoucherKind::Sales, InvoiceMode::AsVoucher);
    // derived: with no GST there is no tax to recompute, so the subtitle drops that clause.
    assert_eq!(
        sale.subtitle(&app.tr).as_deref(),
        Some("As voucher mode \u{b7} ledger lines")
    );
    particulars(
        &mut sale,
        (BUYER, "Asha Stores"),
        &[
            (SALES, "Sales", "1000"),
            (SERVICES, "Service charges", "500"),
        ],
    );
    let sold = save(&mut sale, &mut app, 1);
    // provenance: derived. 1,000.00 + 500.00 = 1,500.00 debited to the buyer; each ledger
    // credited with its own amount; no tax line, nothing stored for GST.
    assert_eq!(
        lines(&sold),
        vec![
            (BUYER, DrCr::Dr, Paise::new(150_000)),
            (SALES, DrCr::Cr, Paise::new(100_000)),
            (SERVICES, DrCr::Cr, Paise::new(50_000)),
        ]
    );
    assert_eq!(sold.gst, None);

    let mut purchase = screen(&app, BaseVoucherKind::Purchase, InvoiceMode::AsVoucher);
    particulars(
        &mut purchase,
        (SUPPLIER, "Mehta Wholesale"),
        &[(PURCHASE, "Purchase", "800")],
    );
    let bought = save(&mut purchase, &mut app, 2);
    // provenance: derived. Purchase debited 800.00, the supplier credited 800.00.
    assert_eq!(
        lines(&bought),
        vec![
            (SUPPLIER, DrCr::Cr, Paise::new(80_000)),
            (PURCHASE, DrCr::Dr, Paise::new(80_000)),
        ]
    );
    assert_eq!(bought.gst, None);
}

/// Frames `screen` until the engine's answer for the invoice on screen is shown (ten seconds at
/// most).
fn computed(screen: &mut ItemInvoiceScreen, app: &mut AppCtx) {
    let start = Instant::now();
    loop {
        frame(screen, app);
        let masters = app.books.as_ref().unwrap().masters.clone();
        if matches!(screen.gst_status(&masters), GstStatus::Computed(_)) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "not computed: {:?}",
            screen.gst_status(&masters)
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn headings(screen: &ItemInvoiceScreen) -> Vec<&'static str> {
    screen.heading_rects().into_iter().map(|(h, _)| h).collect()
}

// Mock `sales-invoice.no-gst` and `purchase.no-gst` (round s27): a company without GST is drawn
// no place of supply, party GSTIN, e-invoice, HSN or GST column; the line amounts are the
// engine's. Seen failing (2026-11-30) on the place of supply box still drawn on both.
#[test]
fn a_company_without_gst_draws_no_gst_boxes_or_columns() {
    let mut app = setup("drawn");
    let masters = app.books.as_ref().unwrap().masters.clone();
    let mut sale = screen(&app, BaseVoucherKind::Sales, InvoiceMode::Item);
    fill_items(
        &mut sale,
        (BUYER, "Asha Stores"),
        (SALES, "Sales"),
        "4",
        "250",
    );
    computed(&mut sale, &mut app);
    for name in ["Place of supply", "Party GSTIN", "e-Invoice"] {
        assert_eq!(sale.field_rect(name), None, "{name}");
    }
    assert!(sale.field_rect("Sales ledger").is_some());
    assert_eq!(
        headings(&sale),
        vec!["#", "Item", "Qty", "Unit", "Rate", "Amount"]
    );
    let shown = sale.lines_shown(&masters);
    // provenance: derived. 4 x 250.00 = 1,000.00, the engine's line value; no GST rate.
    assert_eq!(shown[0].amount, "1,000.00");
    assert_eq!(shown[0].gst, "");
    assert_eq!(shown[0].hsn, "");

    let mut purchase = screen(&app, BaseVoucherKind::Purchase, InvoiceMode::Item);
    fill_items(
        &mut purchase,
        (SUPPLIER, "Mehta Wholesale"),
        (PURCHASE, "Purchase"),
        "20",
        "190",
    );
    computed(&mut purchase, &mut app);
    assert_eq!(purchase.field_rect("Place of supply"), None);
    assert!(purchase.field_rect("Purchase ledger").is_some());
    assert_eq!(
        headings(&purchase),
        vec!["#", "Item", "Qty", "Rate", "Amount"]
    );
    // provenance: derived. 20 x 190.00 = 3,800.00.
    assert_eq!(purchase.lines_shown(&masters)[0].amount, "3,800.00");

    let mut accounting = screen(&app, BaseVoucherKind::Sales, InvoiceMode::Accounting);
    frame(&mut accounting, &mut app);
    assert_eq!(headings(&accounting), vec!["#", "Particulars", "Amount"]);
}

#[test]
fn a_company_without_gst_has_no_reverse_charge_on_a_purchase() {
    // derived: F12 marks a purchase "Applicable for Reverse Charge"
    // (<https://help.tallysolutions.com/gst-reverse-charge-mechanism/>, read 2026-11-29), a GST
    // rule; the API refuses reverse charge for a company without GST. So the key bar does not
    // offer F12 there and pressing it leaves the purchase unmarked.
    // Seen failing (2026-11-30): the key bar listed "F12 Reverse charge" and F12 marked it.
    let mut app = setup("no_reverse_charge");
    let masters = app.books.as_ref().unwrap().masters.clone();
    let mut purchase = screen(&app, BaseVoucherKind::Purchase, InvoiceMode::Item);
    frame(&mut purchase, &mut app);
    let keys: Vec<String> = purchase.keys(&app.tr).into_iter().map(|k| k.keys).collect();
    assert!(!keys.iter().any(|k| k == "F12"), "keys were {keys:?}");
    purchase.toggle_reverse_charge(&masters);
    assert!(!purchase.is_reverse_charge(&masters));
}

// Round s27: an as-voucher particular with no amount is refused, never posted at zero. In a GST
// company the engine fills a GST ledger left blank (the sales page: the tax ledgers' amounts are
// calculated); a company without GST has no engine to fill it, so the blank is the user's to
// fill, and the API refuses a zero particular whoever sends it.
// Seen failing (2026-11-30), each with its guard taken out: the draft built a voucher with a
// 0.00 line on Output CGST; the API answered a Value with Output CGST credited 0.00.
#[test]
fn a_company_without_gst_refuses_an_as_voucher_line_with_no_amount() {
    let app = setup("blank_amount");
    let masters = app.books.as_ref().unwrap().masters.clone();
    let fy = FinancialYear::april(2026).unwrap();
    let mut sale = screen(&app, BaseVoucherKind::Sales, InvoiceMode::AsVoucher);
    particulars(
        &mut sale,
        (BUYER, "Asha Stores"),
        &[(SALES, "Sales", "1000"), (CGST, "Output CGST", "")],
    );
    let refused = sale.draft().build_voucher(&masters, fy);
    assert!(refused.is_err(), "built {refused:?}");

    // The API, handed a zero particular directly.
    particulars(
        &mut sale,
        (BUYER, "Asha Stores"),
        &[(SALES, "Sales", "1000"), (CGST, "Output CGST", "90")],
    );
    let mut voucher = sale.draft().build_voucher(&masters, fy).unwrap();
    voucher.ledger_lines[1].amount.amount = Paise::ZERO;
    let mut ticket = app.api.as_ref().unwrap().run(move |api: &mut Api| {
        api.plain_invoice_with_bills(&voucher, &[])
            .map_err(|e| e.to_string())
    });
    let answer = loop {
        if let Poll::Ready(answer) = ticket.poll() {
            break answer;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    match answer {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("has no amount"), "{u:?}"),
        other => panic!("not refused: {other:?}"),
    }
}
