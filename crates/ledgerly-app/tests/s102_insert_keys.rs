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
use ledgerly_api::{Books, Command};
use ledgerly_app::shell::submit::{self, CommandReply};
use ledgerly_app::shell::{Shell, WelcomeScreen};
use ledgerly_core::{Clock, Paise, SignedAmount, VoucherId};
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
    assert!(shell.top_key_bar_name().contains(&number));
    frame(&ctx, &mut shell, press(Key::I, Modifiers::ALT));
    frame(&ctx, &mut shell, RawInput::default());
    let now = shell.top_key_bar_name();
    assert!(
        !now.contains(&number) && now.contains("Payment"),
        "the entry screen for a payment opened, not {now}"
    );
    // An untouched voucher closes on Esc, with nothing written.
    frame(&ctx, &mut shell, press(Key::Escape, Modifiers::NONE));
    frame(&ctx, &mut shell, RawInput::default());
    assert!(shell.top_key_bar_name().contains(&number));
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
    frame(&ctx, &mut shell, press(Key::A, Modifiers::CTRL));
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
    let lines = |v: &Voucher| -> Vec<_> {
        v.ledger_lines
            .iter()
            .map(|l| (l.ledger, l.amount))
            .collect()
    };
    assert_eq!(lines(copy), lines(&saved));
    assert_eq!(
        now.vouchers.get(&saved.id),
        first.vouchers.get(&saved.id),
        "the first voucher is as it was"
    );
}
