//! Times the app's own path over a company file, against spec section 8: opening it, saving a
//! voucher (validate, post, audit event and the books brought up to date), and the full-year
//! reports. `reports.rs` times the engine alone, on books in memory.
//!
//! The file holds the synthetic company of `synth`. Its size comes from `LEDGERLY_BENCH_VOUCHERS`,
//! or is 1,000,000 under `cargo bench` and 1,000 in a test run.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stderr,
    reason = "benchmark harness: rule B2 lets benches unwrap, and the run prints its timings"
)]

mod synth;

use std::time::{Duration, Instant};

use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, Outcome, UserId, VoucherId};
use ledgerly_model::MasterSnapshot;
use ledgerly_reports::{Detail, ReportKind};
use ledgerly_store::{Actor, AuditMeta, Event, SqliteStore, Store};
use synth::{Shape, fresh_voucher, report_params, synth_books};

const SAVES: usize = 20;

fn vouchers() -> u64 {
    let asked = std::env::var("LEDGERLY_BENCH_VOUCHERS")
        .ok()
        .and_then(|v| v.parse().ok());
    let full = std::env::args().any(|a| a == "--bench");
    asked.unwrap_or(if full { 1_000_000 } else { 1_000 })
}

fn timed<T>(name: &str, target: Duration, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = f();
    report(name, target, start.elapsed());
    out
}

fn report(name: &str, target: Duration, took: Duration) {
    let verdict = if took <= target { "within" } else { "OVER" };
    eprintln!("{name}: {took:?} ({verdict} the {target:?} target)");
}

fn write_company(path: &std::path::Path, shape: Shape) {
    let books = synth_books(shape).unwrap();
    let mut store = SqliteStore::create(path, &books.company, Clock::System).unwrap();
    store.enable_projections().unwrap();
    let meta = AuditMeta {
        actor: Actor::User(UserId(1)),
        at: Clock::System.now(),
        reason: None,
        app_version: "bench".to_owned(),
    };
    let m = books.masters;
    let masters: Vec<Event> = m
        .groups
        .into_values()
        .map(MasterSnapshot::Group)
        .chain(m.ledgers.into_values().map(MasterSnapshot::Ledger))
        .chain(
            m.voucher_types
                .into_values()
                .map(MasterSnapshot::VoucherType),
        )
        .map(Event::MasterCreated)
        .collect();
    store.commit(&masters, &meta).unwrap();
    let mut vouchers = books.vouchers.into_values().map(Event::VoucherPosted);
    loop {
        let batch: Vec<Event> = vouchers.by_ref().take(10_000).collect();
        if batch.is_empty() {
            break;
        }
        store.commit(&batch, &meta).unwrap();
    }
}

fn main() {
    let count = vouchers();
    let shape = if count >= 1_000_000 {
        Shape {
            vouchers: count,
            ..Shape::spec_target()
        }
    } else {
        Shape::small(count)
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bench.ledgerly");
    write_company(&path, shape);
    eprintln!("company file: {count} vouchers");

    let mut api = timed("open", Duration::from_millis(1500), || {
        Api::open(&path).unwrap()
    });
    let mut saves = Vec::with_capacity(SAVES);
    for next in (count + 1..).take(SAVES) {
        let mut voucher = fresh_voucher(shape, true).unwrap();
        voucher.id = VoucherId(next);
        voucher.number = None;
        let start = Instant::now();
        let done = api.execute(Command::PostVoucher(voucher)).unwrap();
        saves.push(start.elapsed());
        assert!(matches!(done, Outcome::Value(_)), "{done:?}");
    }
    saves.sort();
    report(
        "voucher save, slowest but one of 20",
        Duration::from_millis(30),
        saves.get(SAVES - 2).copied().expect("20 saves"),
    );
    for (name, kind) in [
        ("trial balance", ReportKind::TrialBalance),
        ("balance sheet", ReportKind::BalanceSheet),
        ("profit and loss", ReportKind::ProfitAndLoss),
    ] {
        let params = report_params(kind, Detail::Detailed).unwrap();
        timed(name, Duration::from_millis(300), || {
            api.report(&params).unwrap()
        });
    }
    timed(
        "books handed to the screens",
        Duration::from_millis(16),
        || api.books().unwrap(),
    );
}
