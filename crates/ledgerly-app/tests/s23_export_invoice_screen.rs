//! S23: an export or SEZ sale on the invoice screen. The zero-rated choice comes from the sales
//! ledger's nature of transaction and the country from the party's details, as the accounting
//! product takes them (help.tallysolutions.com/supplies-to-sez-gst/ and
//! /generate-e-invoices-for-export-transactions/, read 2026-11-29); the sale asks only the
//! shipping bill and port, which go to the engine in `Voucher::extra` (read by the e-invoice).
//!
//! Provenance: derived. Ten Widgets (HSN 8471, 18 per cent slab of the bundled pack) at
//! Rs 1,000.00 are Rs 10,000.00 taxable. A sale to a party outside India is a zero-rated export
//! (IGST Act s.16(1)(a)) and inter-State whatever the place of supply (s.7(5)(a)). Under bond or
//! LUT no IGST is charged (s.16(3)(a)): the value is 10,000.00 with no tax line. With payment of
//! IGST (s.16(3)(b)) it is 18% of 10,000.00 = 1,800.00 and the value 11,800.00. With no choice the
//! engine refuses, since the supplier makes it (s.16(3)). The keys and their formats are those
//! `ledgerly_api::einvoice` reads (shipping bill date as yyyy-mm-dd); the e-invoice's country is
//! the code of the party's Country in the Country Codes master (`ledgerly_model::country`).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::item_invoice::{ExportField, Field, GstStatus, ItemInvoiceScreen};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Clock, CompanyId, Decimal, FinancialYear, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Rate,
    SignedAmount, StateCode, StockItemId, UnitId, gstin_check_character,
};
use ledgerly_model::seed_godowns::default_godowns;
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, GstClassification, GstHistory,
    GstRegistration, Ledger, Masters, NatureOfTransaction, NegativeStockPolicy, PartyDetails,
    RegistrationType, ReservedGroup, StockItem, TaxDetails, TaxLedgerKind, Taxability, Unit,
    UnitKind, ValuationMethod,
};
use time::OffsetDateTime;
use time::macros::date;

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
    widget_with("8471")
}

fn widget_with(hsn: &str) -> StockItem {
    StockItem {
        ineligible_itc: None,
        id: StockItemId(1),
        name: "Widget".to_owned(),
        aliases: Vec::new(),
        group: None,
        unit: UnitId(1),
        alt_unit: None,
        hsn: Some(Hsn::parse(hsn).unwrap()),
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
    setup_with(name, widget())
}

/// The books with `item` as stock item 1 (a Widget, or a service with a SAC).
fn setup_with(name: &str, item: StockItem) -> (ApiWorker, Books) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s23_export_invoice_screen");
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
        api.execute(Command::CreateStockItem(item.clone())).unwrap(),
        Outcome::Value(_)
    ));
    masters.units.insert(UnitId(1), unit());
    masters.stock_items.insert(StockItemId(1), item);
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
/// details, and one line of ten Widgets at 1,000.00.
fn fill_export(s: &mut ItemInvoiceScreen, m: &Masters, account: &str) {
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
    "1000".clone_into(&mut s.draft_mut().rows[0].rate_text);
    s.submit(m);
    s.submit(m);
}

fn rupees(r: i64) -> Paise {
    Paise::new(r * 100)
}

// provenance: derived (module docs): through an Exports – LUT/Bond ledger, no IGST, value
// 10,000.00; the keys as the e-invoice reads them, and its country from the party.
#[test]
fn under_lut_the_engine_charges_no_igst_and_the_sale_carries_the_export_keys() {
    let (worker, books) = setup("under_lut");
    let mut screen = sales_screen(&books);
    fill_export(&mut screen, &books.masters, "exports lut");
    let mut app = app(books, worker);
    until(&mut screen, &mut app, "tax block", |s, m| {
        matches!(s.gst_status(m), GstStatus::Computed(_))
    });
    let masters = app.books.as_ref().unwrap().masters.clone();
    let GstStatus::Computed(block) = screen.gst_status(&masters) else {
        panic!("computed");
    };
    assert_eq!(block.invoice_total, rupees(10_000));
    assert!(
        block.heads.is_empty(),
        "no tax under LUT: {:?}",
        block.heads
    );
    let fy = FinancialYear::april(2026).unwrap();
    let v = screen.draft().build_voucher(&masters, fy).unwrap();
    assert_eq!(v.place_of_supply, None);
    let keys: Vec<(&str, &str)> = v
        .rare
        .extra
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(
        keys,
        vec![
            ("export_port_code", "INNSA1"),
            ("export_shipping_bill_date", "2026-10-06"),
            ("export_shipping_bill_no", "4411207"),
        ]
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
        let json = match api.einvoice_json(saved.id).unwrap() {
            Outcome::Value(j) => j,
            Outcome::Unsupported(u) => panic!("no e-invoice: {u:?}"),
        };
        (saved, json)
    });
    let start = Instant::now();
    let (saved, json) = loop {
        if let Poll::Ready(v) = ticket.poll() {
            break v;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "timed out");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(
        saved.rare.extra, v.rare.extra,
        "the saved sale keeps the keys"
    );
    // The e-invoice reads the keys the screen wrote: an export without payment (EXPWOP) and its
    // ExpDtls, the shipping bill date as dd/mm/yyyy (e-invoice schema, cited in einvoice.rs), and
    // the party's country.
    let compact: String = json.chars().filter(|c| !c.is_whitespace()).collect();
    for want in [
        "\"SupTyp\":\"EXPWOP\"",
        "\"ShipBNo\":\"4411207\"",
        "\"ShipBDt\":\"06/10/2026\"",
        "\"Port\":\"INNSA1\"",
        "\"CntCode\":\"US\"",
    ] {
        assert!(compact.contains(want), "{want} in {compact}");
    }
}

// provenance: derived (module docs): through an Exports Taxable ledger, with payment, IGST 18%
// of 10,000.00 = 1,800.00.
#[test]
fn with_payment_the_engine_charges_igst() {
    let (worker, books) = setup("with_payment");
    let mut screen = sales_screen(&books);
    fill_export(&mut screen, &books.masters, "exports taxable");
    let mut app = app(books, worker);
    until(&mut screen, &mut app, "tax block", |s, m| {
        matches!(s.gst_status(m), GstStatus::Computed(_))
    });
    let masters = &app.books.as_ref().unwrap().masters;
    let GstStatus::Computed(block) = screen.gst_status(masters) else {
        panic!("computed");
    };
    let heads: Vec<(&str, Paise)> = block
        .heads
        .iter()
        .map(|h| (h.head.as_str(), h.amount))
        .collect();
    assert_eq!(heads, vec![("IGST", rupees(1_800))]);
    assert_eq!(block.invoice_total, rupees(11_800));
}

// provenance: derived (module docs): through a sales ledger with no nature of transaction there
// is no choice, and the engine says the supplier must make it (IGST Act s.16(3)); the screen
// never picks one.
#[test]
fn with_no_choice_the_engine_says_one_is_needed() {
    let (worker, books) = setup("no_choice");
    let mut screen = sales_screen(&books);
    fill_export(&mut screen, &books.masters, "sales");
    let mut app = app(books, worker);
    until(&mut screen, &mut app, "answer", |s, m| {
        matches!(s.gst_status(m), GstStatus::Unsupported(_))
    });
    let masters = &app.books.as_ref().unwrap().masters;
    let GstStatus::Unsupported(u) = screen.gst_status(masters) else {
        panic!("unsupported");
    };
    assert!(u.reason.contains("s.16(3)"), "{}", u.reason);
}

// provenance: derived (module docs): an SEZ unit keeps its place of supply and is asked no
// export field (no shipping bill); through a Sales to SEZ – LUT/Bond ledger no IGST is charged
// (s.16(3)(a)), so the value is 10,000.00 with no tax line.
#[test]
fn an_sez_sale_asks_the_place_and_takes_the_choice_from_the_ledger() {
    let (worker, books) = setup("sez");
    let mut screen = sales_screen(&books);
    let m = books.masters.clone();
    screen.set_party_text("sez unit");
    screen.submit(&m);
    assert_eq!(screen.focus(), Field::Place);
    "27".clone_into(&mut screen.draft_mut().place_text);
    screen.submit(&m);
    screen.set_account_text("sez lut");
    screen.submit(&m);
    screen.submit(&m);
    assert_eq!(screen.focus(), Field::Item(0));
    screen.set_item_text(0, "widget");
    screen.submit(&m);
    "10".clone_into(&mut screen.draft_mut().rows[0].qty_text);
    screen.submit(&m);
    "1000".clone_into(&mut screen.draft_mut().rows[0].rate_text);
    screen.submit(&m);
    let mut app = app(books, worker);
    until(&mut screen, &mut app, "tax block", |s, m| {
        matches!(s.gst_status(m), GstStatus::Computed(_))
    });
    let masters = &app.books.as_ref().unwrap().masters;
    let GstStatus::Computed(block) = screen.gst_status(masters) else {
        panic!("computed");
    };
    assert!(block.heads.is_empty(), "no tax: {:?}", block.heads);
    assert_eq!(block.invoice_total, rupees(10_000));
}

// provenance: derived (module docs): a domestic buyer is asked no export field.
#[test]
fn a_domestic_sale_asks_no_export_field() {
    let (_worker, books) = setup("domestic");
    let mut screen = sales_screen(&books);
    let m = &books.masters;
    screen.set_party_text("ka buyer");
    screen.submit(m);
    assert_eq!(screen.focus(), Field::Place);
    "29".clone_into(&mut screen.draft_mut().place_text);
    screen.submit(m);
    screen.set_account_text("sales");
    screen.submit(m);
    screen.submit(m);
    assert_eq!(screen.focus(), Field::Item(0));
}

/// Every piece of text a frame of `screen` paints.
fn painted(screen: &mut ItemInvoiceScreen, app: &mut AppCtx) -> String {
    fn walk(shape: &egui::Shape, into: &mut String) {
        if let egui::Shape::Text(t) = shape {
            into.push_str(t.galley.text());
            into.push('\n');
        } else if let egui::Shape::Vec(shapes) = shape {
            for inner in shapes {
                walk(inner, into);
            }
        }
    }
    let ctx = egui::Context::default();
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let _stay = screen.ui(ui, app);
    });
    let mut text = String::new();
    for clipped in &out.shapes {
        walk(&clipped.shape, &mut text);
    }
    out.drop_without_applying_deltas();
    text
}

// provenance: derived (module docs): an export's place is outside India and its buyer has no
// GSTIN; the e-invoice maps an export (the buyer is URP, `ledgerly_api::einvoice`), so its cell
// is not "Not applicable: B2C".
#[test]
fn the_head_of_an_export_says_outside_india_and_offers_the_export_fields() {
    let (worker, books) = setup("head");
    let mut screen = sales_screen(&books);
    let m = books.masters.clone();
    screen.set_party_text("pacific");
    screen.submit(&m);
    let mut app = app(books, worker);
    let text = painted(&mut screen, &mut app);
    assert!(text.contains("Outside India\n"), "{text}");
    assert!(text.contains("Outside India: no GSTIN"), "{text}");
    assert!(!text.contains("Not applicable: B2C"), "{text}");
    for caption in ["Shipping bill no.", "Shipping bill date", "Port code"] {
        assert!(text.contains(caption), "{caption} in {text}");
    }
    assert!(
        !text.contains("Zero rated"),
        "the choice is the ledger's: {text}"
    );
}

// provenance: derived from the GSTR-1 data capture page
// (help.tallysolutions.com/tally-prime/gstr-1/india-gst-data-capturing-in-gstr-1-e-return-tally/,
// read 2026-12-06): the port code is "of 6 characters" and a longer one is a validation error in
// the offline tool. Enter on a seven-character code stays on the field and says why; a code put
// in place without Enter is refused by the voucher build as well, so it is never saved. Round s32
// (mock `sales-invoice.export-port-error`).
#[test]
fn a_port_code_of_seven_characters_is_refused_at_enter_and_at_save() {
    let (_worker, books) = setup("port_too_long");
    let mut s = sales_screen(&books);
    let m = books.masters.clone();
    s.set_party_text("pacific");
    s.submit(&m);
    s.set_account_text("exports lut");
    s.submit(&m);
    s.submit(&m);
    s.submit(&m);
    s.submit(&m);
    assert_eq!(s.focus(), Field::Export(ExportField::PortCode));
    "innsa12".clone_into(&mut s.draft_mut().export.port_code);
    s.submit(&m);
    assert_eq!(s.focus(), Field::Export(ExportField::PortCode));
    let said = "Port code INNSA12 has 7 characters; at most 6 (the GSTR-1 offline tool refuses a \
                longer one).";
    assert_eq!(s.error_text(), Some(said));
    let fy = FinancialYear::april(2026).unwrap();
    match s.draft().build_voucher(&m, fy) {
        Err(e) => assert_eq!(format!("{e}"), said),
        Ok(v) => panic!("a seven-character port code was built: {:?}", v.rare.extra),
    }
    " innsa1 ".clone_into(&mut s.draft_mut().export.port_code);
    s.submit(&m);
    assert_eq!(
        s.focus(),
        Field::Export(ExportField::ServicePlace),
        "six characters are taken (round s67: the service place of supply follows)"
    );
}

// provenance: observed, round s43. The e-invoice system's Port Codes master
// (einvoice1.gst.gov.in/Others/MasterCodes, read 2026-12-07) lists INNSA1 as "Jawaharlal Nehru
// (Nh" (cut short on the page); the export head shows the name under a listed code (mock
// `sales-invoice.export`), and nothing under a code the master does not hold, which is still
// taken as typed.
#[test]
fn a_listed_port_code_shows_its_ports_name() {
    let (worker, books) = setup("port_name");
    let mut screen = sales_screen(&books);
    let m = books.masters.clone();
    screen.set_party_text("pacific");
    screen.submit(&m);
    "innsa1".clone_into(&mut screen.draft_mut().export.port_code);
    let mut app = app(books, worker);
    let text = painted(&mut screen, &mut app);
    assert!(text.contains("Jawaharlal Nehru (Nh\n"), "{text}");
    "INZZZ9".clone_into(&mut screen.draft_mut().export.port_code);
    let text = painted(&mut screen, &mut app);
    assert!(!text.contains("Jawaharlal Nehru"), "{text}");
}

/// Types the overseas party through the Exports – LUT/Bond ledger, no shipping bill or port, the
/// service place of supply `place`, and one line of ten units at 1,000.00.
fn fill_service(s: &mut ItemInvoiceScreen, m: &Masters, place: &str) {
    s.set_party_text("pacific");
    s.submit(m);
    s.set_account_text("exports lut");
    s.submit(m);
    for _ in 0..4 {
        s.submit(m);
    }
    assert_eq!(s.focus(), Field::Export(ExportField::ServicePlace));
    place.clone_into(&mut s.draft_mut().export.service_place);
    s.submit(m);
    assert_eq!(s.focus(), Field::Item(0));
    s.set_item_text(0, "widget");
    s.submit(m);
    "10".clone_into(&mut s.draft_mut().rows[0].qty_text);
    s.submit(m);
    "1000".clone_into(&mut s.draft_mut().rows[0].rate_text);
    s.submit(m);
    s.submit(m);
}

// provenance: derived. IGST Act s.2(6) and s.16(1)(a) (CBIC tax information portal, read
// 2026-12-09): a service (SAC 9983) to a party outside India whose place of supply under s.13 is
// outside India is an export of services; through an Exports – LUT/Bond ledger no IGST is
// charged (s.16(3)(a)), value 10,000.00. "outside" is written "Outside India" after Enter and
// saved as `export_service_place` = `outside_india`. Round s67 (mock
// `sales-invoice.export-service`).
#[test]
fn a_service_with_its_place_outside_india_is_an_export_under_lut() {
    let (worker, books) = setup_with("service_outside", widget_with("9983"));
    let mut screen = sales_screen(&books);
    fill_service(&mut screen, &books.masters, "outside");
    assert_eq!(screen.draft().export.service_place, "Outside India");
    let mut app = app(books, worker);
    let text = painted(&mut screen, &mut app);
    assert!(text.contains("Service place of supply"), "{text}");
    assert!(
        text.contains("IGST Act s.13 puts it outside India: an export of services"),
        "{text}"
    );
    until(&mut screen, &mut app, "tax block", |s, m| {
        matches!(s.gst_status(m), GstStatus::Computed(_))
    });
    let masters = app.books.as_ref().unwrap().masters.clone();
    let GstStatus::Computed(block) = screen.gst_status(&masters) else {
        panic!("computed");
    };
    assert_eq!(block.invoice_total, rupees(10_000));
    assert!(
        block.heads.is_empty(),
        "no tax under LUT: {:?}",
        block.heads
    );
    let fy = FinancialYear::april(2026).unwrap();
    let v = screen.draft().build_voucher(&masters, fy).unwrap();
    assert_eq!(
        v.rare.extra.get("export_service_place").map(String::as_str),
        Some("outside_india")
    );
}

// provenance: derived. Left blank, whether the service's place of supply is outside India is not
// stated, so it is not known to be an export (s.2(6)(iii)): the engine refuses and names s.13;
// a word that is neither Outside India nor In India stays on the field and says why.
#[test]
fn a_service_without_its_place_is_refused_and_a_wrong_word_stays() {
    let (worker, books) = setup_with("service_blank", widget_with("9983"));
    let mut screen = sales_screen(&books);
    fill_service(&mut screen, &books.masters, "");
    let mut app = app(books, worker);
    until(&mut screen, &mut app, "answer", |s, m| {
        matches!(s.gst_status(m), GstStatus::Unsupported(_))
    });
    let masters = app.books.as_ref().unwrap().masters.clone();
    let GstStatus::Unsupported(u) = screen.gst_status(&masters) else {
        panic!("unsupported");
    };
    assert!(u.reason.contains("s.13"), "{}", u.reason);

    let (_w, books) = setup_with("service_word", widget_with("9983"));
    let mut s = sales_screen(&books);
    let m = books.masters.clone();
    s.set_party_text("pacific");
    s.submit(&m);
    s.set_account_text("exports lut");
    s.submit(&m);
    for _ in 0..4 {
        s.submit(&m);
    }
    "abroad".clone_into(&mut s.draft_mut().export.service_place);
    s.submit(&m);
    assert_eq!(s.focus(), Field::Export(ExportField::ServicePlace));
    assert_eq!(
        s.error_text(),
        Some(
            "Service place of supply \"abroad\": type Outside India or In India (where IGST Act \
             s.13 puts it)."
        )
    );
}

// Round s111. provenance: observed: the Port Codes master (as above) lists INABG1 as "Alibag" and
// holds no code that starts with INZZZ. Typing a port's name lists it under the field, below the
// text as typed; Down and Enter write its code. Enter alone keeps what was typed.
#[test]
fn a_port_is_picked_from_the_list_by_its_name_and_typed_text_stays_otherwise() {
    let (worker, books) = setup("port_list");
    let mut screen = sales_screen(&books);
    let m = books.masters.clone();
    screen.set_party_text("pacific");
    screen.submit(&m);
    screen.set_account_text("exports lut");
    for _ in 0..4 {
        screen.submit(&m);
    }
    assert_eq!(screen.focus(), Field::Export(ExportField::PortCode));
    "alibag".clone_into(&mut screen.draft_mut().export.port_code);
    let mut app = app(books, worker);
    let ctx = egui::Context::default();
    let step = |screen: &mut ItemInvoiceScreen, app: &mut AppCtx, key: Option<egui::Key>| {
        let input = egui::RawInput {
            events: key
                .map(|key| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
                .into_iter()
                .collect(),
            ..egui::RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _stay = screen.ui(ui, app);
        });
        out.drop_without_applying_deltas();
    };
    // The field takes the keyboard, then Down leaves the typed text for the first port.
    step(&mut screen, &mut app, None);
    step(&mut screen, &mut app, None);
    step(&mut screen, &mut app, Some(egui::Key::ArrowDown));
    step(&mut screen, &mut app, Some(egui::Key::Enter));
    assert_eq!(screen.draft().export.port_code, "INABG1");
    assert_eq!(screen.focus(), Field::Export(ExportField::ServicePlace));

    // Back on the field, a code the list does not hold is kept as typed.
    screen.step_back();
    assert_eq!(screen.focus(), Field::Export(ExportField::PortCode));
    "inabg".clone_into(&mut screen.draft_mut().export.port_code);
    screen.submit(&m);
    assert_eq!(screen.draft().export.port_code, "inabg");
    assert_eq!(screen.focus(), Field::Export(ExportField::ServicePlace));
}
