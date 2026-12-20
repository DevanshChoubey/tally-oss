//! Round s49: the particulars of an accounting invoice (and of an invoice as voucher) take cost
//! centres, as the voucher entry screen's lines do.
//!
//! Sources: on a ledger with cost centres applicable, accepting the amount opens the cost
//! allocation for that ledger
//! (<https://help.tallysolutions.com/tally-prime/financial-controlling/cost-centre-or-profit-centre-tally/>,
//! read 2026-11-29, the source of the voucher entry screen's popup, round s25); an accounting
//! invoice is the party and the ledgers under Particulars with their amounts
//! (<https://help.tallysolutions.com/tally-prime/sales-process/sales-of-goods-services/>, read
//! 2026-11-30). The allocation selects the Cost Category, then its centres and amounts
//! (<https://help.tallysolutions.com/allocate-payments-to-cost-centre/>, read 2026-12-06).
//!
//! A company without GST (as `s27_no_gst_invoice.rs`), so the lines are the party and the
//! particulars only. Expected figures are derived by hand next to each one. All data is
//! fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::item_invoice::{CostBox, Field, InvoiceMode, ItemInvoiceScreen};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Clock, CompanyId, CostCategoryId, CostCentreId, DrCr, FinancialYear, GroupId, LedgerId,
    Outcome, Paise, SignedAmount, StateCode, StockItemId, UnitId,
};
use ledgerly_model::seed_godowns::default_godowns;
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, CostAllocation, CostCategory, CostCentre, EntityKind,
    Features, Ledger, Masters, NegativeStockPolicy, ReservedGroup, StockItem, TaxDetails,
    TaxLedgerKind, Unit, UnitKind, ValuationMethod, Voucher,
};
use time::OffsetDateTime;
use time::macros::date;

const BUYER: LedgerId = LedgerId(101);
const SUPPLIER: LedgerId = LedgerId(102);
const SALES: LedgerId = LedgerId(103);
const PURCHASE: LedgerId = LedgerId(104);
const SERVICES: LedgerId = LedgerId(105);
const CGST: LedgerId = LedgerId(106);

const PRIMARY: CostCategoryId = CostCategoryId(1);
const PROJECTS: CostCategoryId = CostCategoryId(2);
const PUNE: CostCentreId = CostCentreId(11);
const NASHIK: CostCentreId = CostCentreId(12);
const OZAR: CostCentreId = CostCentreId(21);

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
        // Service charges takes cost centres.
        Ledger {
            cost_centres_applicable: true,
            ..plain(SERVICES, "Service charges", ReservedGroup::SalesAccounts)
        },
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
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s49_particular_cost");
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
    for c in categories() {
        let out = api.execute(Command::CreateCostCategory(c.clone())).unwrap();
        assert!(matches!(out, Outcome::Value(_)), "{out:?}");
        masters.cost_categories.insert(c.id, c);
    }
    for c in centres() {
        let out = api.execute(Command::CreateCostCentre(c.clone())).unwrap();
        assert!(matches!(out, Outcome::Value(_)), "{out:?}");
        masters.cost_centres.insert(c.id, c);
    }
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

fn categories() -> Vec<CostCategory> {
    vec![
        CostCategory {
            id: PRIMARY,
            name: "Primary Cost Category".to_owned(),
        },
        CostCategory {
            id: PROJECTS,
            name: "Projects".to_owned(),
        },
    ]
}

fn centres() -> Vec<CostCentre> {
    [
        (PUNE, "Pune", PRIMARY),
        (NASHIK, "Nashik", PRIMARY),
        (OZAR, "Ozar pump house", PROJECTS),
    ]
    .into_iter()
    .map(|(id, name, category)| CostCentre {
        id,
        name: name.to_owned(),
        category,
        parent: None,
    })
    .collect()
}

fn part(category: CostCategoryId, centre: CostCentreId, rupees: i64) -> CostAllocation {
    CostAllocation {
        category,
        centre,
        amount: Paise::new(rupees * 100),
    }
}

/// Types the party, then Service charges with `amount` on the first particular, and Enter on the
/// amount.
fn service_line(s: &mut ItemInvoiceScreen, m: &Masters, amount: &str) {
    s.set_party_text("asha");
    for _ in 0..10 {
        if s.focus() == Field::Ledger(0) {
            break;
        }
        s.submit(m);
    }
    assert_eq!(s.focus(), Field::Ledger(0), "{:?}", s.error_text());
    s.set_particular_text(0, "service");
    s.submit(m);
    assert_eq!(s.focus(), Field::LedgerAmount(0), "{:?}", s.error_text());
    amount.clone_into(&mut s.draft_mut().particulars[0].amount_text);
    s.submit(m);
}

#[test]
fn enter_on_a_particular_s_amount_opens_its_cost_centres_and_the_sale_posts_them() {
    let mut app = setup("posts");
    let m = app.books.as_ref().unwrap().masters.clone();
    let mut sale = screen(&app, BaseVoucherKind::Sales, InvoiceMode::Accounting);
    service_line(&mut sale, &m, "1000");
    let panel = sale
        .cost_panel()
        .expect("the cost centres open on the amount");
    assert!(panel.particular);
    assert_eq!((panel.line, panel.at), (0, CostBox::Category(0)));
    // Untouched, the box keeps Primary Cost Category.
    sale.submit(&m);
    sale.set_cost_centre_text(0, "pune");
    sale.submit(&m);
    // provenance: derived. The particular is 1,000.00, all offered to the first part.
    assert_eq!(sale.draft().particulars[0].cost[0].amount_text, "1000.00");
    sale.set_cost_amount_text(0, "600");
    sale.submit(&m);
    sale.set_cost_centre_text(1, "nashik");
    sale.submit(&m);
    // provenance: derived, 1,000.00 - 600.00 = 400.00 left for the second part.
    assert_eq!(sale.draft().particulars[0].cost[1].amount_text, "400.00");
    sale.submit(&m);
    sale.submit(&m);
    assert!(sale.cost_panel().is_none());
    assert_eq!(sale.focus(), Field::Ledger(1));
    let sold = save(&mut sale, &mut app, 1);
    // provenance: derived. The buyer is debited 1,000.00 and Service charges credited 1,000.00,
    // 600.00 to Pune and 400.00 to Nashik in Primary Cost Category.
    let services = sold
        .ledger_lines
        .iter()
        .find(|l| l.ledger == SERVICES)
        .unwrap();
    assert_eq!(
        (services.amount.side, services.amount.amount),
        (DrCr::Cr, Paise::new(100_000))
    );
    assert_eq!(
        services.cost.to_vec(),
        vec![part(PRIMARY, PUNE, 600), part(PRIMARY, NASHIK, 400)]
    );
}

#[test]
fn a_particular_whose_ledger_takes_cost_centres_is_not_built_without_them() {
    let app = setup("needs");
    let m = app.books.as_ref().unwrap().masters.clone();
    let mut sale = screen(&app, BaseVoucherKind::Sales, InvoiceMode::Accounting);
    service_line(&mut sale, &m, "1000");
    sale.close_cost();
    let err = sale
        .draft()
        .build_voucher(&m, FinancialYear::april(2026).unwrap())
        .unwrap_err();
    assert!(err.to_string().contains("cost centres"), "{err}");
}

#[test]
fn a_saved_particular_with_cost_centres_opens_for_alteration_and_builds_back_the_same() {
    let mut app = setup("alter");
    let m = app.books.as_ref().unwrap().masters.clone();
    let mut sale = screen(&app, BaseVoucherKind::Sales, InvoiceMode::Accounting);
    service_line(&mut sale, &m, "1000");
    sale.set_cost_category_text("proj");
    sale.submit(&m);
    sale.set_cost_centre_text(0, "ozar pump house");
    sale.submit(&m);
    sale.submit(&m);
    sale.submit(&m);
    let sold = save(&mut sale, &mut app, 1);
    let mut books = app.books.clone().unwrap();
    books.vouchers.insert(sold.id, sold.clone());
    let altered =
        match ItemInvoiceScreen::alter(&books, sold.id, FinancialYear::april(2026).unwrap())
            .unwrap()
        {
            Outcome::Value(s) => s,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        };
    let built = altered
        .draft()
        .build_voucher(&books.masters, FinancialYear::april(2026).unwrap())
        .unwrap();
    let cost = |v: &Voucher| {
        v.ledger_lines
            .iter()
            .find(|l| l.ledger == SERVICES)
            .map(|l| l.cost.to_vec())
    };
    // provenance: derived. The particular went all to Ozar pump house in Projects, 1,000.00.
    assert_eq!(cost(&sold), Some(vec![part(PROJECTS, OZAR, 1000)]));
    assert_eq!(cost(&built), cost(&sold));
}
