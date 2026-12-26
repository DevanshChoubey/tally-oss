//! Round s54: a sales invoice open for alteration shows the party's "balance now, after saving"
//! line, with the stored invoice replaced by the typed one, not counted a second time (mock state
//! `sales-invoice.alter`; the round s33 DELIBERATE line held it back because the engine's "after"
//! counted the stored invoice twice; round s53's `Api::balance_change_without` answers that).
//!
//! Provenance: `derived` by hand from the sample (`ledgerly-sample/assets/godavari.toml`). Shree
//! Ganesh Traders has no opening balance; on 14 Nov 2026 it holds SI/0372 1,20,000.00 Dr (15 Sep)
//! less RC/0215 80,000.00 Cr (10 Nov) plus SI/0412 itself: 25 x 3,850.00 + 67 x 505.00 =
//! 1,30,085.00, CGST and SGST 9% each 11,707.65, round off -0.30, total 1,53,500.00. Now
//! 1,20,000.00 - 80,000.00 + 1,53,500.00 = 1,93,500.00 Dr. Untouched, the alteration saves the
//! same invoice in its place (help.tallysolutions.com/edit-log-for-masters-transactions/, read
//! 2026-12-06): after saving 1,93,500.00 - 1,53,500.00 + 1,53,500.00 = 1,93,500.00 Dr. Altered to
//! 60 nozzle sets the invoice is 1,49,329.00 (derived in `s33_invoice_alteration.rs`): after saving
//! 1,93,500.00 - 1,53,500.00 + 1,49,329.00 = 1,89,329.00 Dr.
//!
//! Over every sample company: a sales invoice opened for alteration and left untouched saves as
//! the stored voucher (`s33_invoice_alteration.rs`), so its party's balance after saving is the
//! balance now, whatever the invoice carries (TCS, a foreign currency, a cash sale).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::epaint::ClippedShape;
use egui::{Context, Pos2, RawInput, Rect, Shape, Vec2};
use ledgerly_api::Api;
use ledgerly_app::screens::item_invoice::ItemInvoiceScreen;
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, FinancialYear, Outcome};
use ledgerly_model::{BaseVoucherKind, Books};
use ledgerly_sample::SampleError;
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

/// Runs frames until a text starting with `lead` is shown; returns it.
fn shown_line(
    ctx: &Context,
    screen: &mut ItemInvoiceScreen,
    app: &mut AppCtx,
    lead: &str,
    want: &str,
) -> String {
    let start = Instant::now();
    loop {
        let shown = frame(ctx, screen, app);
        if let Some(line) = shown
            .iter()
            .find(|t| t.starts_with(lead) && t.contains(want))
        {
            return line.clone();
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "no line {lead:?} with {want:?}: {:?}",
            shown
                .iter()
                .filter(|t| t.starts_with(lead))
                .collect::<Vec<_>>()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn open_si_0412() -> (tempfile::TempDir, AppCtx, ItemInvoiceScreen) {
    let dir = tempfile::tempdir().unwrap();
    let api: Api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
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
        .find(|v| v.number.as_deref() == Some("SI/0412"))
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    let Ok(Outcome::Value(screen)) = ItemInvoiceScreen::alter(&books, id, fy) else {
        panic!("SI/0412 opens for alteration")
    };
    let app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (dir, app, screen)
}

#[test]
fn an_untouched_invoice_alteration_shows_the_party_balance_unchanged_after_saving() {
    let (_dir, mut app, mut screen) = open_si_0412();
    let ctx = Context::default();
    let line = shown_line(
        &ctx,
        &mut screen,
        &mut app,
        "Shree Ganesh Traders: balance now",
        "after saving",
    );
    assert_eq!(
        line,
        "Shree Ganesh Traders: balance now \u{20b9}1,93,500.00 Dr, after saving \u{20b9}1,93,500.00 Dr (engine)."
    );
}

#[test]
fn an_altered_quantity_shows_the_balance_with_the_typed_invoice_in_the_stored_one_s_place() {
    let (_dir, mut app, mut screen) = open_si_0412();
    // Line 2 is the nozzle sets.
    "60".clone_into(&mut screen.draft_mut().rows[1].qty_text);
    let ctx = Context::default();
    let line = shown_line(
        &ctx,
        &mut screen,
        &mut app,
        "Shree Ganesh Traders: balance now",
        "1,89,329.00",
    );
    assert_eq!(
        line,
        "Shree Ganesh Traders: balance now \u{20b9}1,93,500.00 Dr, after saving \u{20b9}1,89,329.00 Dr (engine)."
    );
}

type Make = fn(&std::path::Path, Clock) -> Result<Api, SampleError>;

const MAKERS: [(&str, Make); 9] = [
    ("sample", ledgerly_sample::create),
    (
        "negative_stock",
        ledgerly_sample::create_allowing_negative_stock,
    ),
    (
        "cost_centres",
        ledgerly_sample::cost_centres::create_with_cost_centres,
    ),
    ("forex", ledgerly_sample::forex::create_with_forex),
    (
        "composition",
        ledgerly_sample::composition::create_composition,
    ),
    ("tds", ledgerly_sample::tds::create_tds),
    ("tds_abroad", ledgerly_sample::tds::create_tds_abroad),
    ("tds_with_tcs", ledgerly_sample::tds::create_tds_with_tcs),
    ("payroll", ledgerly_sample::payroll::create_payroll),
];

/// The "now" and "after saving" parts of a balance line.
fn now_and_after(line: &str) -> Option<(String, String)> {
    let rest = line.split_once(": balance now ")?.1;
    let (now, rest) = rest.split_once(", after saving ")?;
    let after = rest.strip_suffix(" (engine).")?;
    Some((now.to_owned(), after.to_owned()))
}

#[test]
fn every_untouched_sales_alteration_shows_the_same_balance_after_saving_as_now() {
    let mut differ = Vec::new();
    let mut shown = 0usize;
    for (name, make) in MAKERS {
        let dir = tempfile::tempdir().unwrap();
        let api = make(
            &dir.path().join("s.ledgerly"),
            Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
        )
        .unwrap();
        let Outcome::Value(books) = api.books().unwrap() else {
            panic!("{name}: books unsupported")
        };
        let books: Books = books;
        let mut app = AppCtx {
            books: Some(books.clone()),
            api: Some(ApiWorker::spawn(api).unwrap()),
            ..AppCtx::default()
        };
        let fy = FinancialYear::april(2026).unwrap();
        for (id, stored) in &books.vouchers {
            let base = books
                .masters
                .voucher_types
                .get(&stored.type_id)
                .unwrap()
                .base;
            if base != BaseVoucherKind::Sales {
                continue;
            }
            let Ok(Outcome::Value(mut screen)) = ItemInvoiceScreen::alter(&books, *id, fy) else {
                continue;
            };
            if screen.alteration_refused().is_some() {
                continue;
            }
            let ctx = Context::default();
            let start = Instant::now();
            let line = loop {
                let texts = frame(&ctx, &mut screen, &mut app);
                if let Some(line) = texts.iter().find(|t| t.contains(": balance now ")) {
                    break Some(line.clone());
                }
                if screen.alteration_refused().is_some() || start.elapsed() > Duration::from_secs(5)
                {
                    break None;
                }
                std::thread::sleep(Duration::from_millis(2));
            };
            let Some(line) = line else { continue };
            shown += 1;
            match now_and_after(&line) {
                Some((now, after)) if now == after => {}
                Some(_) | None => differ.push(format!("{name} {:?}: {line}", stored.number)),
            }
        }
    }
    assert_eq!(differ, Vec::<String>::new());
    assert_ne!(shown, 0);
}

/// Round s56: the cause of the flaky
/// `every_untouched_sales_alteration_shows_the_same_balance_after_saving_as_now` (failed once in
/// the gates on 67f0ea7d). The sample's SI/0372 is an alteration the screen refuses (its draft does
/// not give back the stored invoice), but the balance line under the narration was drawn for it
/// all the same: "balance now 1,20,000.00 Dr, after saving 1,41,600.00 Dr" for an invoice that
/// cannot be saved, and under load it came before the refusal, so the untouched test read it.
/// SI/0372 states its tax since round s111, so PB/0118, an opening bill still without any, is the
/// alteration refused here.
/// An alteration shows the line only once the screen has checked that the opened draft gives the
/// stored invoice back; while it checks, or when it refuses, there is no "after saving" figure.
#[test]
fn a_refused_alteration_shows_no_balance_after_saving() {
    let dir = tempfile::tempdir().unwrap();
    let api: Api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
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
        .find(|v| v.number.as_deref() == Some("PB/0118"))
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    let Ok(Outcome::Value(mut screen)) = ItemInvoiceScreen::alter(&books, id, fy) else {
        panic!("PB/0118 opens")
    };
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let ctx = Context::default();
    let start = Instant::now();
    let mut before = Vec::new();
    while screen.alteration_refused().is_none() {
        let shown = frame(&ctx, &mut screen, &mut app);
        before.extend(shown.into_iter().filter(|t| t.contains(": balance now ")));
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "PB/0118 was never refused"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(before, Vec::<String>::new(), "a line before the check");
    let mut after = Vec::new();
    let settle = Instant::now();
    while settle.elapsed() < Duration::from_millis(500) {
        let shown = frame(&ctx, &mut screen, &mut app);
        after.extend(shown.into_iter().filter(|t| t.contains(": balance now ")));
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        after,
        Vec::<String>::new(),
        "refused: {:?}",
        screen.alteration_refused()
    );
}
