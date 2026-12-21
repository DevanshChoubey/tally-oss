//! Round s102: Alt+I (insert), Alt+2 (duplicate) and Alt+A (add) on a voucher in a list open the
//! entry screen for it, and nothing is written until the voucher is saved there.
//!
//! Provenance: the keys are the ones the product's keyboard page lists, read 2026-12-20
//! (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>: Alt+I "To insert a voucher
//! in a report", Alt+2 "To create an entry in the report, by duplicating a voucher", Alt+A "To add a
//! voucher in a report"). The new voucher's number is the engine's, not typed here.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Api, Books, Command, duplicate_of};
use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
use ledgerly_app::shell::submit::{self, CommandReply};
use ledgerly_app::shell::{Shell, WelcomeScreen};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, FinancialYear, Outcome, Paise, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, Voucher};
use time::OffsetDateTime;
use time::macros::date;

fn press(key: Key, modifiers: Modifiers) -> RawInput {
    RawInput {
        events: vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..RawInput::default()
    }
}

fn frame(ctx: &egui::Context, shell: &mut Shell, input: RawInput) {
    let out = ctx.run_ui(input, |ui| shell.show(ui));
    out.drop_without_applying_deltas();
}

fn until(ctx: &egui::Context, shell: &mut Shell, what: &str, done: impl Fn(&mut Shell) -> bool) {
    let start = Instant::now();
    loop {
        frame(ctx, shell, RawInput::default());
        if done(shell) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "did not happen within 20 seconds: {what}; notice {:?}",
            shell.notice()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A shell with the sample company open on its Home.
fn open(stem: &str) -> (egui::Context, Shell) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s102_insert_keys");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{stem}.ledgerly"));
    let _removed = std::fs::remove_file(&path);
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    drop(ledgerly_sample::create(&path, clock).unwrap());
    let mut welcome = WelcomeScreen::with_clock(clock);
    welcome.set_open_path(path.to_string_lossy());
    welcome.start_open();
    let ctx = egui::Context::default();
    let mut shell = Shell::new(Box::new(welcome));
    until(&ctx, &mut shell, "the company opens", |s| {
        s.app_ctx_mut().books.is_some()
    });
    frame(&ctx, &mut shell, RawInput::default());
    (ctx, shell)
}

fn books(shell: &mut Shell) -> Books {
    shell.app_ctx_mut().books.clone().unwrap()
}

/// A new voucher of `kind`: the newest plain one of the sample with two lines, its amounts set to
/// `rupees`, on 21 November 2026.
fn plain(books: &Books, kind: BaseVoucherKind, rupees: i64) -> Voucher {
    let mut v = books
        .vouchers
        .values()
        .rfind(|v| {
            v.ledger_lines.len() == 2
                && v.inventory_lines.is_empty()
                && v.ledger_lines.iter().all(|l| l.bills.is_empty())
                && books.masters.voucher_types[&v.type_id].base == kind
        })
        .unwrap()
        .clone();
    v.id = VoucherId(books.vouchers.keys().next_back().unwrap().0 + 1);
    v.number = None;
    v.date = date!(2026 - 11 - 21);
    for line in &mut v.ledger_lines {
        line.amount = SignedAmount {
            amount: Paise::new(rupees * 100),
            ..line.amount
        };
    }
    v
}

/// Saves `v` as the entry screens do and waits until the books hold it.
fn save(ctx: &egui::Context, shell: &mut Shell, v: Voucher) -> Voucher {
    let id = v.id;
    let worker = shell.app_ctx_mut().api.as_ref().unwrap();
    let mut ticket = submit::send_voucher(worker, Vec::<Command>::new(), v);
    let start = Instant::now();
    let reply = loop {
        if let Some(reply) = submit::settle(&mut ticket) {
            break reply;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "no answer");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(matches!(reply, CommandReply::Booked(_)), "{reply:?}");
    until(ctx, shell, "the books hold the voucher", |s| {
        books(s).vouchers.contains_key(&id)
    });
    books(shell).vouchers.get(&id).unwrap().clone()
}

/// A payment saved to the sample and opened in the voucher view, as a list row would be.
fn opened_payment(stem: &str) -> (egui::Context, Shell, Voucher) {
    let (ctx, mut shell) = open(stem);
    let v = plain(&books(&mut shell), BaseVoucherKind::Payment, 1_234);
    let saved = save(&ctx, &mut shell, v);
    let view = ledgerly_app::screens::report_view::VoucherViewScreen::new(saved.id);
    shell
        .tabs_mut()
        .active_stack_mut()
        .unwrap()
        .push(Box::new(view));
    frame(&ctx, &mut shell, RawInput::default());
    (ctx, shell, saved)
}

#[test]
fn alt_i_opens_the_entry_screen_and_esc_leaves_the_books_as_they_were() {
    let (ctx, mut shell, saved) = opened_payment("insert_esc");
    let number = saved.number.clone().unwrap();
    let before = books(&mut shell);
    assert!(shell.top_key_bar_name().contains(&*number));
    frame(&ctx, &mut shell, press(Key::I, Modifiers::ALT));
    frame(&ctx, &mut shell, RawInput::default());
    let now = shell.top_key_bar_name();
    assert!(
        !now.contains(&*number) && now.contains("Payment"),
        "the entry screen for a payment opened, not {now}"
    );
    // An untouched voucher closes on Esc, with nothing written.
    frame(&ctx, &mut shell, press(Key::Escape, Modifiers::NONE));
    frame(&ctx, &mut shell, RawInput::default());
    assert!(shell.top_key_bar_name().contains(&*number));
    assert_eq!(books(&mut shell).vouchers, before.vouchers);
}

#[test]
fn alt_2_opens_a_copy_that_saves_with_a_number_of_its_own() {
    let (ctx, mut shell, saved) = opened_payment("duplicate");
    let first = books(&mut shell);
    frame(&ctx, &mut shell, press(Key::Num2, Modifiers::ALT));
    // Let the screen read what it needs from the engine before saving.
    for _ in 0..40 {
        frame(&ctx, &mut shell, RawInput::default());
        std::thread::sleep(Duration::from_millis(5));
    }
    frame(&ctx, &mut shell, press(Key::A, Modifiers::COMMAND));
    let count = first.vouchers.len();
    until(&ctx, &mut shell, "the copy is saved", |s| {
        books(s).vouchers.len() == count + 1
    });
    let now = books(&mut shell);
    let copy = now.vouchers.values().next_back().unwrap();
    assert_ne!(copy.id, saved.id);
    assert!(
        copy.number.is_some() && copy.number != saved.number,
        "{:?}",
        copy.number
    );
    assert_eq!(copy.date, saved.date);
    // The copy is saved from the single-entry screen, which puts the bank or cash account first,
    // so the same lines are compared in the order of their ledgers.
    let lines = |v: &Voucher| -> Vec<_> {
        let mut all: Vec<_> = v
            .ledger_lines
            .iter()
            .map(|l| (l.ledger, l.amount))
            .collect();
        all.sort_by_key(|(ledger, _)| *ledger);
        all
    };
    assert_eq!(lines(copy), lines(&saved));
    assert_eq!(
        now.vouchers.get(&saved.id),
        first.vouchers.get(&saved.id),
        "the first voucher is as it was"
    );
}

fn read(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(books) => books,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

/// The books as the worker holds them now.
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
    let input = key.map_or_else(RawInput::default, |k| press(k, Modifiers::NONE));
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

/// The sample with two more payments on 21 November 2026: the company, and their ids.
fn two_payments(stem: &str) -> (Api, VoucherId, VoucherId) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s102_insert_keys");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{stem}.ledgerly"));
    let _removed = std::fs::remove_file(&path);
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = ledgerly_sample::create(&path, clock).unwrap();
    let mut ids = Vec::new();
    for rupees in [1_234, 2_345] {
        let v = plain(&read(&api), BaseVoucherKind::Payment, rupees);
        ids.push(v.id);
        let posted = api.execute(Command::PostVoucher(v)).unwrap();
        assert!(matches!(posted, Outcome::Value(_)), "{posted:?}");
    }
    (api, ids[0], ids[1])
}

#[test]
fn the_question_is_asked_before_numbers_move_and_enter_inserts() {
    // derived: the payments posted last hold the highest numbers, N and N+1. One inserted before
    // the first takes N; the two move to N+1 and N+2. Esc on the question writes nothing.
    let (api, first, second) = two_payments("question");
    let before = read(&api);
    let number = |books: &Books, id: VoucherId| -> String {
        books
            .vouchers
            .get(&id)
            .unwrap()
            .number
            .as_deref()
            .unwrap()
            .to_owned()
    };
    let (n, next) = (number(&before, first), number(&before, second));
    let fy = FinancialYear::april(2026).unwrap();
    let mut screen = VoucherEntryScreen::insert_before(&before, first, fy)
        .unwrap()
        .value()
        .unwrap();
    let copy = duplicate_of(before.vouchers.get(&first).unwrap(), None);
    let filled = VoucherEntryScreen::duplicate(&before, &copy, fy)
        .unwrap()
        .value()
        .unwrap();
    screen.draft_mut().clone_from(filled.draft());
    let mut app = AppCtx {
        books: Some(before.clone()),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    let words = ask(&ctx, &mut screen, &mut app);
    assert!(words.contains(&n) && words.contains(&next), "{words}");
    draw(&ctx, &mut screen, &mut app, Some(Key::Escape));
    assert_eq!(screen.insertion_question(), None);
    assert_eq!(stored(&app).vouchers, before.vouchers);
    let _words = ask(&ctx, &mut screen, &mut app);
    draw(&ctx, &mut screen, &mut app, Some(Key::Enter));
    let start = Instant::now();
    let now = loop {
        draw(&ctx, &mut screen, &mut app, None);
        let now = stored(&app);
        if now.vouchers.len() == before.vouchers.len() + 1 {
            break now;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "not inserted; {:?}",
            screen.error_text()
        );
    };
    let new = *now.vouchers.keys().next_back().unwrap();
    assert_eq!(number(&now, new), n);
    assert_eq!(number(&now, first), next);
    let moved = number(&now, second);
    assert!(moved != n && moved != next, "{moved}");
}
