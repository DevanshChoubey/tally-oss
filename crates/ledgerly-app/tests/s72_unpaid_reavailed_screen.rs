//! S72: the unpaid bills screen's part for credit re-availed under Rule 37(2) (mock
//! `gst.unpaid-bills-reavailed`, design/mock-v2/index.html `unpaidReavail`), over the sample
//! company's books plus payments after the 180th day.
//!
//! Provenance: `derived` by hand, as in `crates/ledgerly-sample/tests/s72_unpaid_reavailed.rs`
//! (CGST Rules 2017 Rule 37(1) and (2), CBIC tax information portal, read 2026-12-18):
//! KP/2231, 75,520.00 with IGST 11,520.00, is reversed in June 2027 (180th day 7 May 2027); paid
//! 30,208.00 (2/5) on 25 Jun 2027 re-avails 11,520.00 x 2/5 = 4,608.00 and paid 45,312.00 (3/5) on
//! 12 Jul 2027 re-avails 6,912.00, all of the 11,520.00. NST/1145, 1,18,000.00 with IGST 18,000.00
//! (180th day 19 May 2027), paid 59,000.00 (1/2) on 28 Jun 2027 re-avails 9,000.00; 9,000.00 stays
//! reversed.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::epaint::ClippedShape;
use egui::{Event, RawInput, Shape};
use ledgerly_api::{Api, Command, GstFiling};
use ledgerly_app::screens::unpaid_bills::{UnpaidBillsScreen, UnpaidFeed};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Clock, Gstin, LedgerId, Outcome, Paise, SignedAmount, StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, LedgerLine, Voucher, VoucherMode, VoucherStatus,
};
use time::macros::date;
use time::{Date, OffsetDateTime};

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

fn sample(dir: &std::path::Path, filing: Option<GstFiling>) -> Api {
    let mut api = ledgerly_sample::create(
        &dir.join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    if let Some(f) = filing {
        assert!(matches!(api.set_gst_filing(f), Ok(Outcome::Value(()))));
    }
    api
}

fn app(api: Api) -> AppCtx {
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        lock_date: None,
        ai_tier: None,
        ..AppCtx::default()
    }
}

fn screen_on(today: time::Date) -> UnpaidBillsScreen {
    // The sample's GSTIN (godavari.toml [company]) and its state.
    UnpaidBillsScreen::new(
        Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap(),
        StateCode::new(27).unwrap(),
        today,
    )
}

/// Runs frames until the screen has an answer. `events` go in the first frame after that, and
/// frames run on until the screen has answered again. Returns what the last frame painted.
fn settle(screen: &mut UnpaidBillsScreen, app: &mut AppCtx, events: &[Event]) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut painted = Vec::new();
    let mut delivered = events.is_empty();
    for _ in 0..1000 {
        let send = !delivered && !matches!(screen.feed(), UnpaidFeed::Loading);
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 2400.0),
            )),
            events: if send { events.to_vec() } else { Vec::new() },
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _stay = screen.ui(ui, app);
        });
        painted = texts(&out.shapes);
        out.drop_without_applying_deltas();
        if send {
            delivered = true;
            continue;
        }
        if delivered && !matches!(screen.feed(), UnpaidFeed::Loading) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    painted
}

fn has(painted: &[String], text: &str) -> bool {
    painted.iter().any(|t| t.contains(text))
}

fn ledger_named(api: &Api, name: &str) -> LedgerId {
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books");
    };
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .map(|l| l.id)
        .unwrap_or_else(|| panic!("no ledger {name}"))
}

/// Pays `paise` to `supplier` from Cash on `on` against the bill `bill`.
fn pay(api: &mut Api, supplier: &str, bill: &str, on: Date, paise: i64) {
    let (party, cash) = (ledger_named(api, supplier), ledger_named(api, "Cash"));
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("no books");
    };
    let next = books.vouchers.keys().map(|k| k.0).max().unwrap() + 1;
    let type_id: VoucherTypeId = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .map(|t| t.id)
        .unwrap();
    let amount = SignedAmount::dr(Paise::new(paise));
    let line = |ledger, amount, bills: Vec<BillAllocation>| LedgerLine {
        ledger,
        amount,
        bills: bills.into(),
        cost: Vec::new().into(),
        rare: ledgerly_model::LineRare::new(),
    };
    let v = Voucher {
        id: VoucherId(next),
        type_id,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(
                party,
                amount,
                vec![BillAllocation {
                    kind: BillRefKind::Against,
                    name: bill.to_owned(),
                    due_date: None,
                    credit_days: None,
                    amount,
                }],
            ),
            line(cash, SignedAmount::cr(Paise::new(paise)), Vec::new()),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    match api.execute(Command::PostVoucher(v)) {
        Ok(Outcome::Value(_)) => {}
        other => panic!("the payment was not posted: {other:?}"),
    }
}

fn paid_late(api: &mut Api) {
    pay(
        api,
        "Kaveri Packaging Pvt Ltd",
        "KP/2231",
        date!(2027 - 06 - 25),
        3_020_800,
    );
    pay(
        api,
        "Kaveri Packaging Pvt Ltd",
        "KP/2231",
        date!(2027 - 07 - 12),
        4_531_200,
    );
    pay(
        api,
        "Nilgiri Steel Traders",
        "NST/1145",
        date!(2027 - 06 - 28),
        5_900_000,
    );
}

#[test]
fn bills_paid_late_have_a_part_for_the_credit_that_came_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path(), Some(GstFiling::Monthly));
    paid_late(&mut api);
    let mut app = app(api);
    let mut s = screen_on(date!(2027 - 07 - 15));
    let painted = settle(&mut s, &mut app, &[]);
    for text in [
        "Credit re-availed after paying late",
        "25 Jun 2027",
        "12 Jul 2027",
        "28 Jun 2027",
        "30,208.00",
        "45,312.00",
        "59,000.00",
        "IGST 4,608.00",
        "IGST 6,912.00",
        "IGST 9,000.00",
        "July 2027",
        "KP/2231: Rule 37(1) gives a reversal of 11,520.00 in June 2027; Rule 37(2) gives back all of it.",
        "NST/1145: Rule 37(1) gives a reversal of 18,000.00 in June 2027; Rule 37(2) gives back 9,000.00 so far; 9,000.00 stays reversed.",
        // The rows above keep their reversal.
        "11,520.00 in June 2027",
        "18,000.00 in June 2027",
    ] {
        assert!(has(&painted, text), "{text:?} not in {painted:?}");
    }
}

#[test]
fn the_part_is_absent_when_nothing_was_paid_late() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(sample(dir.path(), Some(GstFiling::Monthly)));
    let mut s = screen_on(date!(2027 - 06 - 15));
    let painted = settle(&mut s, &mut app, &[]);
    assert!(has(&painted, "11,520.00 in June 2027"), "{painted:?}");
    assert!(!has(&painted, "Credit re-availed after paying late"));
    assert!(!has(&painted, "Rule 37(2) gives back"));
}

#[test]
fn with_no_filing_frequency_the_part_says_why_per_bill() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path(), None);
    paid_late(&mut api);
    let mut app = app(api);
    let mut s = screen_on(date!(2027 - 07 - 15));
    let painted = settle(&mut s, &mut app, &[]);
    assert!(has(&painted, "Credit re-availed after paying late"));
    assert!(has(&painted, "the filing frequency"), "{painted:?}");
    assert!(!has(&painted, "IGST 4,608.00"));
}
