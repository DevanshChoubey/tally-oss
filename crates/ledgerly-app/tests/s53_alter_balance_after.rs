//! Round s53: a contra open for alteration shows the credited bank's balance after saving with the
//! stored voucher replaced, not counted a second time.
//!
//! Found in the round s52 capture `contra.alter-forex`: "Saptagiri Commercial Bank A/c after
//! 5,67,640.00", the stored 41,000.00 and the typed 41,500.00 both taken off.
//!
//! Provenance: `derived` by hand, as in `ledgerly-sample/tests/s53_alter_balance.rs`: Saptagiri
//! holds 6,50,140.00 Dr on 12 Nov 2026 before the forex sample's contra of that day; the contra
//! typed again as $500 @ 83 = 41,500.00 in the stored one's place leaves 6,50,140.00 - 41,500.00 =
//! 6,08,640.00. An alteration saves in the stored voucher's place
//! (help.tallysolutions.com/edit-log-for-masters-transactions/, read 2026-12-06).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::epaint::ClippedShape;
use egui::{Context, Pos2, RawInput, Rect, Shape, Vec2};
use ledgerly_api::Api;
use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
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

#[test]
fn the_altered_contra_shows_the_bank_after_it_replaces_the_stored_one() {
    let dir = tempfile::tempdir().unwrap();
    let api: Api = ledgerly_sample::forex::create_with_forex(
        &dir.path().join("forex.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books unsupported")
    };
    let books: Books = books;
    let id = books
        .vouchers
        .values()
        .find(|v| {
            v.date == date!(2026 - 11 - 12)
                && books.masters.voucher_types.get(&v.type_id).unwrap().base
                    == BaseVoucherKind::Contra
        })
        .unwrap()
        .id;
    let mut app = AppCtx {
        books: Some(books.clone()),
        api: Some(ledgerly_app::worker::ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let fy = FinancialYear::april(2026).unwrap();
    let Ok(Outcome::Value(mut screen)) = VoucherEntryScreen::alter(&books, id, fy) else {
        panic!("the contra opens for alteration")
    };
    screen.set_amount_text(0, "$500 @ 83");
    screen.set_amount_text(1, "41500");
    let ctx = Context::default();
    let start = std::time::Instant::now();
    let shown = loop {
        let shown = frame(&ctx, &mut screen, &mut app);
        if shown
            .iter()
            .any(|t| t == "Saptagiri Commercial Bank A/c after")
        {
            break shown;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(20),
            "no foot box: {shown:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    assert!(shown.iter().any(|t| t == "41,500.00"), "{shown:?}");
    assert!(
        shown.iter().any(|t| t == "6,08,640.00"),
        "6,50,140.00 - 41,500.00: {shown:?}"
    );
}
