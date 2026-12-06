//! Times the app's own path over a company file, against spec section 8: opening it, saving a
//! voucher (validate, post, audit event and the books brought up to date), and the full-year
//! reports. `reports.rs` times the engine alone, on books in memory.
//!
//! The file holds the synthetic company of `synth`. Its size comes from `LEDGERLY_BENCH_VOUCHERS`,
//! or is 1,000,000 under `cargo bench` and 1,000 in a test run.
//!
//! `LEDGERLY_BENCH_FILE` names a company file kept between runs, so the app's own memory can be
//! measured without the building of the synthetic company: when the file does not exist it is
//! written and the run ends; when it exists, a copy of it is opened (each run starts from the same
//! books) and timed.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stderr,
    reason = "benchmark harness: rule B2 lets benches unwrap, and the run prints its timings"
)]

mod synth;

use std::time::{Duration, Instant};

use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, Outcome, Period, UserId, VoucherId};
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

/// Prints the process's resident memory now and at its peak (Linux `/proc/self/status`; nothing
/// elsewhere), so a run shows where its memory goes.
fn memory(at: &str) {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return;
    };
    let field = |name: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(name))
            .map_or(String::new(), |l| l.trim().to_owned())
    };
    eprintln!(
        "memory {at}: resident {}, peak {}",
        field("VmRSS:"),
        field("VmHWM:")
    );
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
    match std::env::var_os("LEDGERLY_BENCH_FILE").map(std::path::PathBuf::from) {
        Some(kept) if kept.exists() => {
            std::fs::copy(&kept, &path).unwrap();
        }
        Some(kept) => {
            write_company(&kept, shape);
            eprintln!("company file written: {count} vouchers");
            return;
        }
        None => write_company(&path, shape),
    }
    eprintln!("company file: {count} vouchers");
    memory("before open");
    let mut api = timed("open", Duration::from_millis(1500), || {
        Api::open(&path).unwrap()
    });
    memory("after open");
    let mut next_id = count + 1;
    let mut save = |api: &mut Api| {
        let mut voucher = fresh_voucher(shape, true).unwrap();
        voucher.id = VoucherId(next_id);
        next_id += 1;
        voucher.number = None;
        let start = Instant::now();
        let done = api.execute(Command::PostVoucher(voucher)).unwrap();
        assert!(matches!(done, Outcome::Value(_)), "{done:?}");
        start.elapsed()
    };
    let mut saves: Vec<Duration> = (0..SAVES).map(|_| save(&mut api)).collect();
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
    log_reads(&api, count);
    let held = timed(
        "books handed to the screens",
        Duration::from_millis(16),
        || api.books().unwrap(),
    );
    // A screen may still hold the books it was handed when the next voucher is saved.
    let took = save(&mut api);
    report(
        "voucher save while a screen holds the books",
        Duration::from_millis(30),
        took,
    );
    drop(held);
    memory("at the end");
}

/// Round s31: the voucher view and the day book read the records about their own vouchers, not
/// the whole log.
fn log_reads(api: &Api, count: u64) {
    timed(
        "voucher view (its audit card from the log)",
        Duration::from_millis(300),
        || api.voucher_detail(VoucherId(count / 2)).unwrap(),
    );
    let mut day = report_params(ReportKind::DayBook, Detail::Detailed).unwrap();
    let first = day.period.from();
    day.period = Period::new(first, first).unwrap();
    day.as_of = first;
    let book = timed(
        "day book of one day (who entered each voucher, from the log)",
        Duration::from_millis(300),
        || api.report(&day).unwrap(),
    );
    if let Outcome::Value(book) = &book {
        eprintln!("  ({} rows)", book.rows.len());
    }
}
