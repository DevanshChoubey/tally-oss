//! Round s110: a voucher screen's save looks again at what another program saved since the voucher
//! was begun (`shell::stand`).
//!
//! The company is the sample company, opened by the app's worker and by a second program on the
//! same file. provenance: derived. What is checked is whether a voucher is saved, not an amount:
//! the 8,000 of the TDS case is worked out in `ledgerly-api/tests/s110_books_changed.rs`, and the
//! GST case changes an item's rate, which every tax line of an invoice of it is worked out from
//! (CGST Act s.9(1): tax "at such rates ... as may be notified" on the value of the supply).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::Duration;

use ledgerly_api::{Api, Command};
use ledgerly_app::shell::stand::Stand;
use ledgerly_app::shell::submit::{BooksReply, CommandReply, fetch_books, send_voucher_from};
use ledgerly_app::worker::{ApiWorker, Poll, Ticket};
use ledgerly_core::{Clock, Decimal, LedgerId, Outcome, Rate, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, ReservedGroup, StockItem, Voucher};
use time::OffsetDateTime;

fn wait<T: Send + 'static>(mut ticket: Ticket<T>) -> T {
    for _ in 0..4000 {
        if let Poll::Ready(v) = ticket.poll() {
            return v;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the worker did not answer")
}

/// The app's worker and another program on one company file.
fn two_programs() -> (tempfile::TempDir, ApiWorker, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.ledgerly");
    let app = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let other = Api::open(&path).unwrap();
    (dir, ApiWorker::spawn(app).unwrap(), other)
}

/// What the shell does with a books read: the copy for the screen, whose stand follows it.
fn read(worker: &ApiWorker, stand: &Stand) -> Books {
    let BooksReply::Loaded(books, at) = wait(fetch_books(worker)) else {
        panic!("the books were not read")
    };
    stand.follow(Some(at));
    *books
}

/// A new voucher like the first one of the sample that `fits`.
fn like(books: &Books, base: BaseVoucherKind, fits: impl Fn(&Voucher) -> bool) -> Voucher {
    let found = books
        .vouchers
        .values()
        .find(|v| books.masters.voucher_types.get(&v.type_id).unwrap().base == base && fits(v))
        .unwrap();
    Voucher {
        id: VoucherId(0),
        number: None,
        ..found.clone()
    }
}

fn run(api: &mut Api, cmd: Command) {
    let done = api.execute(cmd);
    assert!(matches!(done, Ok(Outcome::Value(_))), "{done:?}");
}

/// The stock item with its first GST rate made another one.
fn at_another_rate(item: &StockItem) -> StockItem {
    let five = Some(Rate(Decimal::from(5)));
    let mut changed = item.clone();
    let first = changed.gst_history.first_mut().unwrap();
    first.rate_percent = if first.rate_percent == five {
        Some(Rate(Decimal::from(18)))
    } else {
        five
    };
    changed
}

fn held(reply: &CommandReply, why: &str) -> bool {
    matches!(reply, CommandReply::Failed(text)
        if text.contains(why) && text.contains("Nothing was saved"))
}

#[test]
fn an_invoice_worked_at_an_old_gst_rate_is_held_until_the_screen_has_the_new_books() {
    let (_dir, worker, mut other) = two_programs();
    let stand = Stand::default();
    let books = read(&worker, &stand);
    let invoice = like(&books, BaseVoucherKind::Sales, |v| {
        !v.inventory_lines.is_empty()
    });
    let item = invoice.inventory_lines.first().unwrap().item;
    let item = books.masters.stock_items.get(&item).unwrap();
    run(&mut other, Command::AlterStockItem(at_another_rate(item)));

    let save = || {
        wait(send_voucher_from(
            &worker,
            Vec::new(),
            invoice.clone(),
            None,
            &stand,
        ))
    };
    let reply = save();
    assert!(held(&reply, &item.name), "{reply:?}");
    // The screen still shows the old figures, so a second press does not get through either.
    let reply = save();
    assert!(held(&reply, &item.name), "{reply:?}");
    // Once the screen has the newest books (and works its tax out on them), it is not held again.
    let newest = read(&worker, &stand);
    assert_eq!(newest.vouchers.len(), books.vouchers.len(), "nothing saved");
    let reply = save();
    assert!(!held(&reply, &item.name), "{reply:?}");
}

#[test]
fn a_change_noticed_before_the_save_still_holds_it() {
    let (_dir, worker, mut other) = two_programs();
    let stand = Stand::default();
    let books = read(&worker, &stand);
    let invoice = like(&books, BaseVoucherKind::Sales, |v| {
        !v.inventory_lines.is_empty()
    });
    let item = invoice.inventory_lines.first().unwrap().item;
    let item = books.masters.stock_items.get(&item).unwrap();
    run(&mut other, Command::AlterStockItem(at_another_rate(item)));
    // The shell looked (a screen opened, the window got the keyboard back) and read it.
    assert!(wait(worker.run(|api| api.catch_up().unwrap())));
    let reply = wait(send_voucher_from(
        &worker,
        Vec::new(),
        invoice,
        None,
        &stand,
    ));
    assert!(held(&reply, &item.name), "{reply:?}");
}

#[test]
fn a_change_that_has_nothing_to_do_with_the_voucher_lets_it_through() {
    let (_dir, worker, mut other) = two_programs();
    let stand = Stand::default();
    let books = read(&worker, &stand);
    let contra = like(&books, BaseVoucherKind::Contra, |_| true);
    // An item's rate and a new ledger: a contra between cash and bank rests on neither.
    let item = books.masters.stock_items.values().next().unwrap();
    run(&mut other, Command::AlterStockItem(at_another_rate(item)));
    let mut ledger = books
        .masters
        .ledgers
        .values()
        .find(|l| {
            l.tax.is_none()
                && l.group
                    .and_then(|g| books.masters.groups.get(&g))
                    .is_some_and(|g| g.reserved == Some(ReservedGroup::IndirectExpenses))
        })
        .unwrap()
        .clone();
    ledger.id = LedgerId(0);
    "Tea and Snacks".clone_into(&mut ledger.name);
    ledger.aliases = Vec::new();
    run(&mut other, Command::CreateLedger(ledger));

    let reply = wait(send_voucher_from(&worker, Vec::new(), contra, None, &stand));
    assert!(matches!(reply, CommandReply::Booked(_)), "{reply:?}");
    let newest = read(&worker, &stand);
    assert_eq!(newest.vouchers.len(), books.vouchers.len() + 1);
    assert_eq!(
        newest.masters.ledgers.len(),
        books.masters.ledgers.len() + 1,
        "what the other program saved is there too"
    );
}
