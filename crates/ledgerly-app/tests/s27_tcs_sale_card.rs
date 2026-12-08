//! S27: Alt+T on a sale shows the engine's TCS working before the voucher is saved, as the mock's
//! `sales-invoice.tcs` shows it (design/mock-v2/index.html). The TDS card of a journal is
//! `s25_tds_journal_card`.
//!
//! Provenance: `derived` by hand. In the TCS variant of the TDS sample
//! (crates/ledgerly-sample/src/tds.rs, `create_tds_with_tcs`) the company is registered for GST
//! in Maharashtra and Mula Scrap Traders, a company with a PAN in Maharashtra, buys scrap on
//! 21 Nov 2026: Scrap sales 50,000.00 at GST 18%, intra-state, so CGST 9% = 4,500.00 and SGST
//! 9% = 4,500.00, and the amount payable is 59,000.00. TCS is collected on the amount payable by
//! the buyer, GST included (1961 s.206C(1); 2025 s.394(1)(c); derived the same way in
//! `ledgerly-api/tests/s25_tds_voucher.rs`). Scrap is 2% under the Income-tax Act 2025 s.394(1)
//! Table Sl. 4 (incometaxindia.gov.in, read 2026-11-29, as cited in
//! crates/ledgerly-tds/src/pack.rs): 2% x 59,000.00 = 1,180.00, credited to "TCS payable"; the
//! buyer is debited 59,000.00 + 1,180.00 = 60,180.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::Duration;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{
    DeductorDetails, DeductorIncomeTax, ReceiptCollection, TcsLedgerRole,
};
use ledgerly_api::tds::rules::{DeducteeType, DeductorOffice, DeductorStatus, TcsNature};
use ledgerly_app::screens::item_invoice::{Field, InvoiceMode, ItemInvoiceScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, FinancialYear, Outcome};
use ledgerly_model::BaseVoucherKind;
use time::OffsetDateTime;
use time::macros::date;

fn texts(shapes: &[ClippedShape]) -> Vec<String> {
    fn walk(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(t) => out.push(t.galley.text().to_owned()),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            Shape::Noop
            | Shape::Circle(_)
            | Shape::Ellipse(_)
            | Shape::LineSegment { .. }
            | Shape::Path(_)
            | Shape::Rect(_)
            | Shape::Mesh(_)
            | Shape::QuadraticBezier(_)
            | Shape::CubicBezier(_)
            | Shape::Band(_)
            | Shape::Callback(_) => {}
        }
    }
    let mut out = Vec::new();
    for clipped in shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

/// An accounting-invoice sale of 21 Nov 2026 on the TCS variant of the TDS sample to Mula Scrap
/// Traders, with one particular: `ledger` (typed as shown) for 50,000.00.
fn sale(name: &str, ledger: &str) -> (ItemInvoiceScreen, AppCtx) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api =
        ledgerly_sample::tds::create_tds_with_tcs(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH))
            .unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    let mut s = match ItemInvoiceScreen::open_in(
        &books,
        type_id,
        fy,
        date!(2026 - 11 - 21),
        InvoiceMode::Accounting,
    )
    .unwrap()
    {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("unexpectedly unsupported: {u:?}"),
    };
    let m = &books.masters;
    s.set_party_text("Mula Scrap Traders");
    s.submit(m);
    for _ in 0..4 {
        if s.focus() == Field::Ledger(0) {
            break;
        }
        if s.focus() == Field::Place {
            // The buyer is in Maharashtra, as the company is.
            "27".clone_into(&mut s.draft_mut().place_text);
        }
        s.submit(m);
    }
    assert_eq!(s.focus(), Field::Ledger(0), "{:?}", s.error_text());
    s.set_particular_text(0, ledger);
    s.submit(m);
    assert_eq!(s.focus(), Field::LedgerAmount(0), "{:?}", s.error_text());
    "50000".clone_into(&mut s.draft_mut().particulars.get_mut(0).unwrap().amount_text);
    s.submit(m);
    assert_eq!(s.focus(), Field::Ledger(1), "{:?}", s.error_text());
    let app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (s, app)
}

/// Presses Alt+T, then runs frames until a frame paints a text containing `until`; returns that
/// frame's texts.
fn alt_t_until(s: &mut ItemInvoiceScreen, app: &mut AppCtx, until: &str) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut painted = Vec::new();
    for i in 0..2000 {
        let events = if i == 1 {
            vec![Event::Key {
                key: Key::T,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::ALT,
            }]
        } else {
            Vec::new()
        };
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
            )),
            events,
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _stay: ScreenAction = s.ui(ui, app);
        });
        painted = texts(&out.shapes);
        out.drop_without_applying_deltas();
        if i > 1 && painted.iter().any(|p| p.contains(until)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    painted
}

#[test]
fn alt_t_shows_the_tcs_working_of_a_scrap_sale() {
    let (mut s, mut app) = sale("s27_tcs_sale_card.ledgerly", "Scrap sales");
    let saving = "Saving posts TCS payable Cr 1,180.00 and Mula Scrap Traders Dr 60,180.00.";
    let painted = alt_t_until(&mut s, &mut app, saving);
    for text in [
        "TCS",
        "394(1) Sl. 4",
        "Nature of goods",
        "Scrap",
        "Buyer",
        "Company, PAN given: 2%",
        "This sale",
        "59,000.00",
        "1,180.00",
        saving,
    ] {
        assert!(
            painted.iter().any(|p| p == text),
            "no \"{text}\" in {painted:?}"
        );
    }
    // TDS figures have no place on a sale.
    assert!(!painted.iter().any(|p| p == "Year to date"), "{painted:?}");
    let keys = s.keys(&app.tr);
    assert!(
        keys.iter()
            .any(|k| k.keys == "Alt+T" && k.label == "Work out TDS or TCS"),
        "{keys:?}"
    );
}

#[test]
fn a_sale_with_no_nature_of_goods_has_no_tcs() {
    let (mut s, mut app) = sale("s27_tcs_sale_card_none.ledgerly", "Sales");
    let none = "No TDS or TCS on this voucher: no line is on a ledger with a nature of payment \
                or of goods.";
    let painted = alt_t_until(&mut s, &mut app, none);
    assert!(painted.iter().any(|p| p == none), "{painted:?}");
}

#[test]
fn on_an_item_invoice_the_card_shows_the_refusal_not_no_tax() {
    // provenance: derived. The engine works TDS and TCS out on ledger lines only and refuses a
    // voucher whose stock lines go to a nature-of-goods ledger ("TDS or TCS on an item invoice",
    // `Api::apply_tax_at_source`), so saving would be refused; the card must say that, never
    // that the voucher has no TCS. The sample company is given TCS details, its Sales ledger the
    // nature Scrap and Shree Ganesh Traders the buyer role; SI/0418 is typed as an item invoice.
    let dir = tempfile::tempdir().unwrap();
    let mut api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    tcs_on_sales(&mut api, &books);
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    let Outcome::Value(mut s) =
        ItemInvoiceScreen::open(&books, type_id, fy, date!(2026 - 11 - 21)).unwrap()
    else {
        panic!("the sales type is entered on this screen");
    };
    let m = &books.masters;
    s.set_party_text("shree ganesh");
    s.submit(m);
    "27".clone_into(&mut s.draft_mut().place_text);
    s.submit(m);
    s.set_account_text("sales");
    s.submit(m);
    s.submit(m);
    assert_eq!(s.focus(), Field::Item(0), "{:?}", s.error_text());
    s.set_item_text(0, "drip lateral");
    s.submit(m);
    "25".clone_into(&mut s.draft_mut().rows[0].qty_text);
    s.submit(m);
    "3850".clone_into(&mut s.draft_mut().rows[0].rate_text);
    s.submit(m);
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let refused = "TDS or TCS on an item invoice";
    let painted = alt_t_until(&mut s, &mut app, refused);
    assert!(painted.iter().any(|p| p.contains(refused)), "{painted:?}");
    assert!(
        !painted
            .iter()
            .any(|p| p.starts_with("No TDS or TCS") || p.starts_with("No TCS")),
        "{painted:?}"
    );
}

/// Gives the sample company TCS details, its Sales ledger the nature Scrap and Shree Ganesh
/// Traders the buyer role.
fn tcs_on_sales(api: &mut ledgerly_api::Api, books: &ledgerly_model::Books) {
    let id = |name: &str| {
        books
            .masters
            .ledgers
            .values()
            .find(|l| l.name == name)
            .unwrap()
            .id
    };
    let details = DeductorDetails {
        tan: "PNEI04521K".to_owned(),
        status: DeductorStatus::NotIndividualHuf,
        office: DeductorOffice::Other,
        responsible_name: "Meera Patwardhan".to_owned(),
        responsible_designation: "Director".to_owned(),
        buyer_years: std::collections::BTreeMap::new(),
        bank: false,
        government_challan: None,
        government: ledgerly_api::tds::masters::GovernmentDetails::default(),
        statement: Box::default(),
        seller_years: std::collections::BTreeMap::new(),
        income_tax: DeductorIncomeTax::default(),
    };
    assert_eq!(
        api.set_deductor_details(TaxKind::Tcs, Some(&details))
            .unwrap(),
        Outcome::Value(())
    );
    for (ledger, role) in [
        (
            id("Sales"),
            TcsLedgerRole::Goods {
                nature: TcsNature::Scrap,
            },
        ),
        (
            id("Shree Ganesh Traders"),
            TcsLedgerRole::Buyer {
                buyer: DeducteeType::Company,
                manufacturing_declaration: false,
                certificates: Vec::new(),
                sale_of_goods: ReceiptCollection::NotApplicable,
                non_filer_years: std::collections::BTreeMap::new(),
            },
        ),
    ] {
        assert_eq!(
            api.set_tcs_ledger_role(ledger, Some(&role)).unwrap(),
            Outcome::Value(())
        );
    }
}
