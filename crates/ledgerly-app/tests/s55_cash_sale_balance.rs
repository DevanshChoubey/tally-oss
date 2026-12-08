//! Round s55: a cash sale's "balance now, after saving" line follows the ledger the sale is
//! received in (Cash or a bank), not the buyer (mock states `sales-invoice.alter-cash` and
//! `sales-invoice.cash-buyer`).
//!
//! Provenance (`derived`):
//! - The product shows "the account balance of the party ledger just below the Party A/c name
//!   field" ("Show final Ledger Balance",
//!   <https://help.tallysolutions.com/f12-configurations-in-txns/>, read 2026-12-08), and the
//!   Party A/c name of a cash sale is Cash or a bank ("Select Cash or Bank for cash sales and the
//!   party name for credit sales", <https://help.tallysolutions.com/sales-of-goods-services/>,
//!   read 2026-12-08). Here that ledger is the Received in box (round s34); the buyer box holds
//!   Party Details.
//! - Cash in the sample (`ledgerly-sample/assets/godavari.toml`): opening 48,215.50 Dr; CT/0021
//!   on 15 Nov 2026 puts 20,000.00 Dr in; SI/0415 on 18 Nov 2026 is received in Cash: 4 x
//!   1,450.00 + 6 x 640.00 = 9,640.00, CGST and SGST 2.5% each 241.00, 10,122.00. No other
//!   voucher of the sample touches Cash. On 18 Nov: 48,215.50 + 20,000.00 + 10,122.00 =
//!   78,337.50 Dr. Untouched, the alteration saves the same invoice in its place
//!   (<https://help.tallysolutions.com/edit-log-for-masters-transactions/>, read 2026-12-06):
//!   after saving 78,337.50 Dr.
//! - Altered to 3 pickaxes: 5,800.00 + 1,920.00 = 7,720.00, CGST and SGST 193.00 each, 8,106.00;
//!   after saving 78,337.50 - 10,122.00 + 8,106.00 = 76,321.50 Dr.
//! - A new cash sale on 21 Nov 2026 of 2 hand sprayers at 1,450.00: 2,900.00 + 72.50 + 72.50 =
//!   3,045.00; Cash now 78,337.50 Dr, after saving 81,382.50 Dr.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::epaint::ClippedShape;
use egui::{Context, Pos2, RawInput, Rect, Shape, Vec2};
use ledgerly_app::screens::item_invoice::{Field, ItemInvoiceScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, FinancialYear, Outcome};
use ledgerly_model::{BaseVoucherKind, Books};
use time::OffsetDateTime;

fn texts(shapes: &[ClippedShape]) -> Vec<String> {
    fn walk(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(t) => out.push(t.galley.text().to_owned()),
            Shape::Vec(v) => v.iter().for_each(|x| walk(x, out)),
            Shape::Noop
            | Shape::Circle(_)
            | Shape::Ellipse(_)
            | Shape::LineSegment { .. }
            | Shape::Path(_)
            | Shape::Band(_)
            | Shape::Rect(_)
            | Shape::Mesh(_)
            | Shape::QuadraticBezier(_)
            | Shape::CubicBezier(_)
            | Shape::Callback(_) => {}
        }
    }
    let mut out = Vec::new();
    for c in shapes {
        walk(&c.shape, &mut out);
    }
    out
}

fn frame(ctx: &Context, screen: &mut ItemInvoiceScreen, app: &mut AppCtx) -> Vec<String> {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| {
        let _ = screen.ui(ui, app);
    });
    let shown = texts(&out.shapes);
    out.drop_without_applying_deltas();
    shown
}

/// Runs frames until a balance line containing `want` is shown; returns it.
fn balance_line(screen: &mut ItemInvoiceScreen, app: &mut AppCtx, want: &str) -> String {
    let ctx = Context::default();
    let start = Instant::now();
    loop {
        let shown = frame(&ctx, screen, app);
        if let Some(line) = shown
            .iter()
            .find(|t| t.contains(": balance now ") && t.contains(want))
        {
            return line.clone();
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "no balance line with {want:?}: {:?}",
            shown
                .iter()
                .filter(|t| t.contains("balance now") || t.contains("Cash sale"))
                .collect::<Vec<_>>()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn sample() -> (tempfile::TempDir, AppCtx) {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    let app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (dir, app)
}

fn books(app: &AppCtx) -> &Books {
    app.books.as_ref().unwrap()
}

fn si_0415(app: &AppCtx) -> ItemInvoiceScreen {
    let id = books(app)
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some("SI/0415"))
        .unwrap()
        .id;
    match ItemInvoiceScreen::alter(books(app), id, fy()).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("refused: {}", u.reason),
    }
}

#[test]
fn an_untouched_cash_sale_alteration_shows_the_cash_balance() {
    let (_dir, mut app) = sample();
    let mut s = si_0415(&app);
    let line = balance_line(&mut s, &mut app, "after saving");
    assert_eq!(
        line,
        "Cash: balance now \u{20b9}78,337.50 Dr, after saving \u{20b9}78,337.50 Dr (engine)."
    );
}

#[test]
fn an_altered_cash_sale_shows_cash_with_the_typed_invoice_in_the_stored_one_s_place() {
    let (_dir, mut app) = sample();
    let mut s = si_0415(&app);
    // Line 2 is the pickaxes.
    "3".clone_into(&mut s.draft_mut().rows[1].qty_text);
    let line = balance_line(&mut s, &mut app, "76,321.50");
    assert_eq!(
        line,
        "Cash: balance now \u{20b9}78,337.50 Dr, after saving \u{20b9}76,321.50 Dr (engine)."
    );
}

#[test]
fn a_new_cash_sale_with_a_buyer_shows_the_cash_balance() {
    let (_dir, mut app) = sample();
    let m = books(&app).masters.clone();
    let type_id = books(&app)
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    let Outcome::Value(mut s) = ItemInvoiceScreen::open(
        books(&app),
        type_id,
        fy(),
        time::macros::date!(2026 - 11 - 21),
    )
    .unwrap() else {
        panic!("the sale opens")
    };
    s.set_party_text("Cash");
    s.submit(&m);
    s.set_party_text("Cash sale (unregistered)");
    s.submit(&m);
    for _ in 0..6 {
        if s.focus() == Field::Item(0) {
            break;
        }
        s.submit(&m);
    }
    assert_eq!(s.focus(), Field::Item(0), "{:?}", s.error_text());
    s.set_item_text(0, "Hand sprayer 16 L");
    s.submit(&m);
    "2".clone_into(&mut s.draft_mut().rows[0].qty_text);
    s.submit(&m);
    "1450".clone_into(&mut s.draft_mut().rows[0].rate_text);
    s.submit(&m);
    let line = balance_line(&mut s, &mut app, "after saving");
    assert_eq!(
        line,
        "Cash: balance now \u{20b9}78,337.50 Dr, after saving \u{20b9}81,382.50 Dr (engine)."
    );
}
