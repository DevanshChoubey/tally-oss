//! Round s103: Add (Alt+A) and Duplicate (Alt+2) on a date between two dated vouchers, driven on
//! the entry screen with the keys the question takes (Enter, Esc).
//!
//! Provenance: help.tallysolutions.com/day-book-tally/, read 2026-12-20: an added voucher "gets
//! added to the last position of that voucher type for the selected date and all the remaining
//! vouchers of that particular type are renumbered"; a duplicate with another date "will take the
//! last voucher number of that particular voucher type of the new date". Under Renumber Vouchers
//! (help.tallysolutions.com/use-voucher-numbering-methods/) the later vouchers move up by one.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::{Key, Modifiers, RawInput};
use ledgerly_api::{Api, Books, Command, EwbAnswer, duplicate_of};
use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Date, FinancialYear, Outcome, Paise, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, Voucher};
use time::OffsetDateTime;
use time::macros::{date, datetime};

/// A new payment: the newest plain one of the sample, its amounts set to `rupees`, on `day`.
fn plain(books: &Books, rupees: i64, day: Date) -> Voucher {
    let mut v = books
        .vouchers
        .values()
        .rfind(|v| {
            v.ledger_lines.len() == 2
                && v.inventory_lines.is_empty()
                && v.ledger_lines.iter().all(|l| l.bills.is_empty())
                && books.masters.voucher_types[&v.type_id].base == BaseVoucherKind::Payment
        })
        .unwrap()
        .clone();
    v.id = VoucherId(books.vouchers.keys().next_back().unwrap().0 + 1);
    v.number = None;
    v.date = day;
    for line in &mut v.ledger_lines {
        line.amount = SignedAmount {
            amount: Paise::new(rupees * 100),
            ..line.amount
        };
    }
    v
}

fn read(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(books) => books,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

/// The sample with two more payments, on 21 and 25 November 2026, and their ids.
fn two_payments(stem: &str, record_ewb_on_second: bool) -> (Api, VoucherId, VoucherId) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s103_position_keys");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{stem}.ledgerly"));
    let _removed = std::fs::remove_file(&path);
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = ledgerly_sample::create(&path, clock).unwrap();
    let mut ids = Vec::new();
    for (rupees, day) in [
        (1_234, date!(2026 - 11 - 21)),
        (2_345, date!(2026 - 11 - 25)),
    ] {
        let v = plain(&read(&api), rupees, day);
        ids.push(v.id);
        let posted = api.execute(Command::PostVoucher(v)).unwrap();
        assert!(matches!(posted, Outcome::Value(_)), "{posted:?}");
    }
    if record_ewb_on_second {
        let answer = EwbAnswer {
            ewb_no: 123_456_789_012,
            generated_at: datetime!(2026-11-26 10:00 +05:30),
            valid_until: None,
        };
        api.record_ewb(ids[1], &answer).unwrap().value().unwrap();
    }
    (api, ids[0], ids[1])
}

fn stored(app: &AppCtx) -> Books {
    let mut ticket = app.api.as_ref().unwrap().run(|api| read(api));
    let start = Instant::now();
    loop {
        match ticket.poll() {
            Poll::Ready(books) => return books,
            Poll::Pending => {}
            Poll::Taken | Poll::Lost => panic!("the worker gave no books"),
        }
        assert!(start.elapsed() < Duration::from_secs(20), "no answer");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn draw(ctx: &egui::Context, screen: &mut VoucherEntryScreen, app: &mut AppCtx, key: Option<Key>) {
    let input = key.map_or_else(RawInput::default, |k| RawInput {
        events: vec![egui::Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        ..RawInput::default()
    });
    let out = ctx.run_ui(input, |ui| {
        let _stay: ScreenAction = screen.ui(ui, app);
    });
    out.drop_without_applying_deltas();
}

/// Saves the voucher on screen and draws until the question is asked.
fn ask(ctx: &egui::Context, screen: &mut VoucherEntryScreen, app: &mut AppCtx) -> String {
    let masters = app.books.as_ref().unwrap().masters.clone();
    screen.save(&masters);
    let start = Instant::now();
    loop {
        draw(ctx, screen, app, None);
        if let Some(words) = screen.insertion_question() {
            return words;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "no question; {:?}",
            screen.error_text()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn number(books: &Books, id: VoucherId) -> String {
    books
        .vouchers
        .get(&id)
        .unwrap()
        .number
        .as_deref()
        .unwrap()
        .to_owned()
}

/// The number one after `n`, in the sample's form `PY/0001`.
fn after(n: &str) -> String {
    let counter: u64 = n.strip_prefix("PY/").unwrap().parse().unwrap();
    format!("PY/{:04}", counter + 1)
}

/// The Alt+A screen for a payment on 22 November, its lines those of voucher `first`.
fn add_screen(books: &Books, first: VoucherId) -> VoucherEntryScreen {
    let fy = FinancialYear::april(2026).unwrap();
    let stored = books.vouchers.get(&first).unwrap();
    let mut screen = VoucherEntryScreen::add_on(books, stored.type_id, fy, date!(2026 - 11 - 22))
        .unwrap()
        .value()
        .unwrap();
    let copy = duplicate_of(stored, Some(date!(2026 - 11 - 22)));
    let filled = VoucherEntryScreen::duplicate(books, &copy, fy)
        .unwrap()
        .value()
        .unwrap();
    screen.draft_mut().clone_from(filled.draft());
    screen
}

fn app_of(books: Books, api: Api) -> AppCtx {
    AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    }
}

/// Draws until the books hold one voucher more than `count`.
fn until_saved(
    ctx: &egui::Context,
    screen: &mut VoucherEntryScreen,
    app: &mut AppCtx,
    count: usize,
) -> Books {
    let start = Instant::now();
    loop {
        draw(ctx, screen, app, None);
        let now = stored(app);
        if now.vouchers.len() == count + 1 {
            return now;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "not saved; {:?}",
            screen.error_text()
        );
    }
}

#[test]
fn a_duplicate_on_another_date_asks_before_the_later_voucher_moves_up() {
    // derived: the new payments are PY N (21 Nov) and PY N+1 (25 Nov). The copy of the first is
    // dated 22 Nov: the last payment on or before that day is PY N, so the copy takes N+1 and the
    // payment of 25 Nov moves to N+2. The question names N+1 and one change, N+1 to N+2. Esc
    // writes nothing; Enter writes the copy and the move.
    let (api, first, second) = two_payments("duplicate", false);
    let before = read(&api);
    let n = number(&before, first);
    let (up, top) = (after(&n), after(&after(&n)));
    let fy = FinancialYear::april(2026).unwrap();
    let copy = duplicate_of(
        before.vouchers.get(&first).unwrap(),
        Some(date!(2026 - 11 - 22)),
    );
    let mut screen = VoucherEntryScreen::duplicate(&before, &copy, fy)
        .unwrap()
        .value()
        .unwrap();
    let mut app = app_of(before.clone(), api);
    let ctx = egui::Context::default();
    let words = ask(&ctx, &mut screen, &mut app);
    assert!(words.contains(&up) && words.contains(&top), "{words}");
    draw(&ctx, &mut screen, &mut app, Some(Key::Escape));
    assert_eq!(screen.insertion_question(), None);
    assert_eq!(stored(&app).vouchers, before.vouchers);
    let _words = ask(&ctx, &mut screen, &mut app);
    draw(&ctx, &mut screen, &mut app, Some(Key::Enter));
    let now = until_saved(&ctx, &mut screen, &mut app, before.vouchers.len());
    let new = *now.vouchers.keys().next_back().unwrap();
    assert_eq!(number(&now, new), up);
    assert_eq!(now.vouchers.get(&new).unwrap().date, date!(2026 - 11 - 22));
    assert_eq!(number(&now, first), n);
    assert_eq!(number(&now, second), top);
}

#[test]
fn a_held_number_asks_to_save_with_the_next_number_or_go_back() {
    // derived: an e-way bill is recorded for PY N+1 (25 Nov), so its number cannot move. An add on
    // 22 Nov would go before it; the question says why and offers the next free number, N+2 (the
    // highest is N+1). Esc goes back and writes nothing. Enter writes the voucher as N+2 and
    // leaves PY N+1 as it is.
    let (api, first, second) = two_payments("held", true);
    let before = read(&api);
    let n = number(&before, first);
    let held_number = number(&before, second);
    let free = after(&held_number);
    let mut screen = add_screen(&before, first);
    let mut app = app_of(before.clone(), api);
    let ctx = egui::Context::default();
    let words = ask(&ctx, &mut screen, &mut app);
    assert!(words.contains("e-way bill"), "{words}");
    assert!(
        words.contains(&held_number) && words.contains(&free),
        "{words}"
    );
    draw(&ctx, &mut screen, &mut app, Some(Key::Escape));
    assert_eq!(stored(&app).vouchers, before.vouchers);
    let _words = ask(&ctx, &mut screen, &mut app);
    draw(&ctx, &mut screen, &mut app, Some(Key::Enter));
    let now = until_saved(&ctx, &mut screen, &mut app, before.vouchers.len());
    let new = *now.vouchers.keys().next_back().unwrap();
    assert_eq!(number(&now, new), free);
    assert_eq!(number(&now, first), n);
    assert_eq!(number(&now, second), held_number);
}

#[test]
fn an_add_on_the_last_day_asks_nothing_and_takes_the_next_number() {
    // derived: the new payments are PY N (21 Nov) and PY N+1 (25 Nov); an add dated 26 Nov has
    // no payment after it, so nothing moves, nothing is asked, and it takes N+2.
    let (api, first, second) = two_payments("last_day", false);
    let before = read(&api);
    let free = after(&number(&before, second));
    let fy = FinancialYear::april(2026).unwrap();
    let copy = duplicate_of(
        before.vouchers.get(&first).unwrap(),
        Some(date!(2026 - 11 - 26)),
    );
    let mut screen = VoucherEntryScreen::duplicate(&before, &copy, fy)
        .unwrap()
        .value()
        .unwrap();
    let mut app = app_of(before.clone(), api);
    let ctx = egui::Context::default();
    let masters = before.masters.clone();
    screen.save(&masters);
    let now = until_saved(&ctx, &mut screen, &mut app, before.vouchers.len());
    assert_eq!(screen.insertion_question(), None);
    let new = *now.vouchers.keys().next_back().unwrap();
    assert_eq!(number(&now, new), free);
}
