//! Round s54: while a payment line's cost centres are open, the account's "balance now" line
//! stays (mock state `payment.cost-centres`). The app dropped it because it asked the engine
//! about the voucher as it stands, which does not build until the line's parts are accepted; the
//! balance now does not depend on the voucher, so the screen asks for the account's balance on
//! the date (`Api::balance_on`).
//!
//! Provenance: `derived` by hand in `ledgerly-sample/tests/s9_bank.rs`: Saptagiri Commercial Bank
//! A/c holds 7,27,524.50 Dr on 20 Nov 2026; the cost centres sample adds journals against Cash
//! only (`ledgerly-sample/src/cost_centres.rs`), so the bank holds the same there.
//!
//! The books changing while the cost centres stay open (a save on another computer sharing the
//! company): the line is asked again. Another copy of the sample's PY/0316 (12 Nov 2026, City
//! Power, 14,860.00 from Saptagiri, `assets/godavari.toml`) leaves the bank 7,27,524.50 -
//! 14,860.00 = 7,12,664.50 Dr on 20 Nov.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::epaint::ClippedShape;
use egui::{Context, Pos2, RawInput, Rect, Shape, Vec2};
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::voucher_entry::{Field, VoucherEntryScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, FinancialYear, Outcome};
use ledgerly_model::{BaseVoucherKind, Books};
use time::OffsetDateTime;
use time::macros::date;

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

fn frame(ctx: &Context, screen: &mut VoucherEntryScreen, app: &mut AppCtx) -> Vec<String> {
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

/// A payment on 20 Nov with Freight inward's cost centres open, and the app over its company.
fn popup_open() -> (tempfile::TempDir, AppCtx, VoucherEntryScreen) {
    let dir = tempfile::tempdir().unwrap();
    let api: Api = ledgerly_sample::cost_centres::create_with_cost_centres(
        &dir.path().join("costs.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books unsupported")
    };
    let b: Books = books;
    let payment = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap()
        .id;
    let Ok(Outcome::Value(mut s)) = VoucherEntryScreen::open(
        &b,
        payment,
        FinancialYear::april(2026).unwrap(),
        date!(2026 - 11 - 20),
    ) else {
        panic!("a payment opens")
    };
    s.set_ledger_text(0, "Saptagiri Commercial Bank");
    s.submit(&b.masters);
    if s.focus() == Field::Mode {
        "NEFT".clone_into(&mut s.draft_mut().mode_text);
        s.submit(&b.masters);
        s.submit(&b.masters);
        s.submit(&b.masters);
    }
    assert_eq!(s.focus(), Field::Ledger(1), "{:?}", s.error_text());
    s.set_ledger_text(1, "Freight inward");
    s.submit(&b.masters);
    s.set_amount_text(1, "6500");
    s.submit(&b.masters);
    s.set_cost_centre_text(0, "Pune");
    s.submit(&b.masters);
    s.set_cost_amount_text(0, "4000");
    s.submit(&b.masters);
    assert!(
        matches!(
            s.focus(),
            Field::CostCentre(_) | Field::CostAmount(_) | Field::CostCategory
        ),
        "the cost centres are not open: {:?} {:?}",
        s.focus(),
        s.error_text()
    );
    let app = AppCtx {
        books: Some(b),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (dir, app, s)
}

/// Runs frames until a "balance now" line containing `want` is shown.
fn hint_with(ctx: &Context, s: &mut VoucherEntryScreen, app: &mut AppCtx, want: &str) -> String {
    let start = Instant::now();
    loop {
        let shown = frame(ctx, s, app);
        if let Some(line) = shown
            .iter()
            .find(|t| t.contains("balance now") && t.contains(want))
        {
            return line.clone();
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "no balance now line with {want}: {:?}",
            shown
                .iter()
                .filter(|t| t.contains("balance now"))
                .collect::<Vec<_>>()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn assert_popup_open(s: &VoucherEntryScreen) {
    assert!(
        matches!(
            s.focus(),
            Field::CostCentre(_) | Field::CostAmount(_) | Field::CostCategory
        ),
        "the cost centres closed while drawing: {:?}",
        s.focus()
    );
}

#[test]
fn the_bank_s_balance_now_stays_while_the_cost_centres_are_open() {
    let (_dir, mut app, mut s) = popup_open();
    let ctx = Context::default();
    let shown = hint_with(&ctx, &mut s, &mut app, "7,27,524.50");
    assert!(
        shown.ends_with("balance now \u{20b9}7,27,524.50 Dr (engine)"),
        "{shown:?}"
    );
    assert_popup_open(&s);
}

#[test]
fn the_balance_now_is_asked_again_when_the_books_change_with_the_cost_centres_open() {
    let (_dir, mut app, mut s) = popup_open();
    let ctx = Context::default();
    hint_with(&ctx, &mut s, &mut app, "7,27,524.50");
    // Another computer saves a second City Power payment of 12 Nov.
    let worker = app.api.as_ref().unwrap();
    let mut ticket = worker.run(|api: &mut Api| {
        let Outcome::Value(books) = api.books().unwrap() else {
            panic!("books unsupported")
        };
        let mut v = books
            .vouchers
            .values()
            .find(|v| v.number.as_deref() == Some("PY/0316"))
            .unwrap()
            .clone();
        v.id = ledgerly_core::VoucherId(books.vouchers.keys().map(|k| k.0).max().unwrap() + 1);
        v.number = None;
        let posted = api.execute(Command::PostVoucher(v)).unwrap();
        assert!(matches!(posted, Outcome::Value(_)), "{posted:?}");
        let Outcome::Value(after) = api.books().unwrap() else {
            panic!("books unsupported")
        };
        after
    });
    let start = Instant::now();
    let books = loop {
        if let ledgerly_app::worker::Poll::Ready(b) = ticket.poll() {
            break b;
        }
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(2));
    };
    // The shell hands the new books in.
    app.books = Some(books);
    app.books_serial += 1;
    let shown = hint_with(&ctx, &mut s, &mut app, "7,12,664.50");
    assert!(
        shown.ends_with("balance now \u{20b9}7,12,664.50 Dr (engine)"),
        "{shown:?}"
    );
    assert_popup_open(&s);
}
