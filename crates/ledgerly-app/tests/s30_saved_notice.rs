//! Round s30, UX review F-08: one notice after a save, whatever the voucher type, and the
//! product's own ways to take a saved voucher back.
//!
//! Provenance: behaviour `derived` from the product's help, read 2026-12-05. Its keyboard page
//! (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>) lists Page Up for the
//! previously saved voucher, Alt+X to cancel a voucher and Alt+D to delete one; its day book page
//! (<https://help.tallysolutions.com/day-book-tally/>) says a cancelled voucher keeps its number.
//! The notice's layout is the mock's toast (`Saved <type number> · <party> · ₹<amount>`,
//! design/mock-v2/index.html). Amounts are typed here and expected back; the sales amount is
//! 1,234.00 to the party, as set.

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
use ledgerly_model::{BaseVoucherKind, Voucher, VoucherStatus};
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
            "did not happen within 20 seconds: {what}; notice {:?}, question {:?}",
            shell.notice(),
            shell.voucher_question_text()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A shell with the sample company open on its Home.
fn open(stem: &str) -> (egui::Context, Shell) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s30_saved_notice");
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

fn type_name(shell: &mut Shell, v: &Voucher) -> String {
    books(shell).masters.voucher_types[&v.type_id].name.clone()
}

#[test]
fn every_voucher_type_gives_the_same_notice() {
    let (ctx, mut shell) = open("same_notice");
    for (kind, rupees, amount) in [
        (BaseVoucherKind::Payment, 1_234, "\u{20b9}1,234.00"),
        (BaseVoucherKind::Journal, 123_456, "\u{20b9}1,23,456.00"),
    ] {
        let v = plain(&books(&mut shell), kind, rupees);
        let saved = save(&ctx, &mut shell, v);
        let mut parts = vec![format!(
            "Saved {} {}",
            type_name(&mut shell, &saved),
            saved.number.clone().unwrap()
        )];
        if let Some(party) = saved.party {
            parts.push(books(&mut shell).masters.ledgers[&party].name.clone());
        }
        parts.push(amount.to_owned());
        assert_eq!(shell.notice(), Some(parts.join(" \u{b7} ").as_str()));
        assert_eq!(shell.notice_action(), Some("Open Page Up"));
    }
}

#[test]
fn a_sale_saves_with_the_notice_the_mock_shows() {
    // Moved from `u5_item_invoice` (the item invoice drew this notice itself until s30): the
    // number, the party and the invoice total. derived: the sample's SI/0412 sold again: 25 x
    // 3,850.00 + 67 x 505.00 = 1,30,085.00, GST 18% 23,415.30, rounded to 1,53,500.00 (the
    // derivation is in ledgerly-sample/tests/s16_print_si0412.rs). The sales series of the sample
    // ends at SI/0417.
    let (ctx, mut shell) = open("sale");
    let now = books(&mut shell);
    let mut v = now
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some("SI/0412"))
        .unwrap()
        .clone();
    v.id = VoucherId(now.vouchers.keys().next_back().unwrap().0 + 1);
    v.number = None;
    for line in &mut v.ledger_lines {
        for bill in &mut line.bills {
            "S30-1".clone_into(&mut bill.name);
        }
    }
    let _saved = save(&ctx, &mut shell, v);
    assert_eq!(
        shell.notice(),
        Some("Saved Sales SI/0418 \u{b7} Shree Ganesh Traders \u{b7} \u{20b9}1,53,500.00")
    );
}

/// Saves a payment and opens it with the notice's Open.
fn opened_payment(stem: &str) -> (egui::Context, Shell, Voucher) {
    let (ctx, mut shell) = open(stem);
    let v = plain(&books(&mut shell), BaseVoucherKind::Payment, 1_234);
    let saved = save(&ctx, &mut shell, v);
    frame(&ctx, &mut shell, press(Key::F5, Modifiers::NONE));
    frame(&ctx, &mut shell, RawInput::default());
    frame(&ctx, &mut shell, press(Key::PageUp, Modifiers::NONE));
    frame(&ctx, &mut shell, RawInput::default());
    let number = saved.number.as_deref().unwrap().to_owned();
    assert!(
        shell.top_key_bar_name().contains(&number),
        "Page Up opens the voucher saved last ({number}), not {}",
        shell.top_key_bar_name()
    );
    (ctx, shell, saved)
}

#[test]
fn alt_x_cancels_the_voucher_after_a_question_and_it_keeps_its_number() {
    let (ctx, mut shell, saved) = opened_payment("cancel");
    frame(&ctx, &mut shell, press(Key::X, Modifiers::ALT));
    until(&ctx, &mut shell, "the question names the voucher", |s| {
        s.voucher_question_text()
            .is_some_and(|(_, body)| body.contains("1,234.00"))
    });
    // Esc keeps it, and the voucher stays on screen.
    frame(&ctx, &mut shell, press(Key::Escape, Modifiers::NONE));
    assert_eq!(shell.voucher_question_text(), None);
    frame(&ctx, &mut shell, RawInput::default());
    assert!(
        shell
            .top_key_bar_name()
            .contains(saved.number.as_deref().unwrap())
    );
    assert_eq!(
        books(&mut shell).vouchers.get(&saved.id).unwrap().status,
        VoucherStatus::Regular
    );

    frame(&ctx, &mut shell, press(Key::X, Modifiers::ALT));
    until(&ctx, &mut shell, "the question is ready", |s| {
        s.voucher_question_text()
            .is_some_and(|(_, body)| body.contains("1,234.00"))
    });
    frame(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    until(&ctx, &mut shell, "the voucher is cancelled", |s| {
        books(s).vouchers.get(&saved.id).unwrap().status == VoucherStatus::Cancelled
    });
    assert_eq!(
        books(&mut shell).vouchers.get(&saved.id).unwrap().number,
        saved.number
    );
    assert!(shell.notice().unwrap().starts_with("Cancelled "));
}

#[test]
fn alt_d_deletes_the_voucher_after_a_question() {
    let (ctx, mut shell, saved) = opened_payment("delete");
    frame(&ctx, &mut shell, press(Key::D, Modifiers::ALT));
    until(&ctx, &mut shell, "the question is ready", |s| {
        s.voucher_question_text()
            .is_some_and(|(_, body)| body.contains("1,234.00"))
    });
    frame(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    until(&ctx, &mut shell, "the voucher leaves the books", |s| {
        !books(s).vouchers.contains_key(&saved.id)
    });
    assert!(shell.notice().unwrap().starts_with("Deleted "));
    assert_eq!(shell.notice_action(), None, "there is nothing left to open");
    assert!(
        !shell
            .top_key_bar_name()
            .contains(saved.number.as_deref().unwrap()),
        "the deleted voucher's screen closes"
    );
}

#[test]
fn a_sale_is_not_deleted_and_the_question_says_why() {
    // spec section 5, invariant 7: a sales-side voucher is never deleted, so its number is never
    // reused.
    let (ctx, mut shell) = open("refused");
    let now = books(&mut shell);
    let sale = now
        .vouchers
        .values()
        .rfind(|v| now.masters.voucher_types[&v.type_id].base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    let view = ledgerly_app::screens::report_view::VoucherViewScreen::new(sale);
    let stack = shell.tabs_mut().active_stack_mut().unwrap();
    stack.push(Box::new(view));
    frame(&ctx, &mut shell, RawInput::default());
    frame(&ctx, &mut shell, press(Key::D, Modifiers::ALT));
    until(&ctx, &mut shell, "the reason is given", |s| {
        s.voucher_question_text()
            .is_some_and(|(_, body)| body != "Reading the voucher.")
    });
    let (_, why) = shell.voucher_question_text().unwrap();
    assert_eq!(
        why,
        "Vouchers in a sales or GST document series cannot be deleted; cancel the voucher instead."
    );
    frame(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    assert_eq!(shell.voucher_question_text(), None);
    for _ in 0..20 {
        frame(&ctx, &mut shell, RawInput::default());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(books(&mut shell).vouchers.contains_key(&sale));
}

#[test]
fn the_day_book_asks_about_the_row_under_the_cursor() {
    let (ctx, mut shell) = open("day_book");
    frame(&ctx, &mut shell, press(Key::D, Modifiers::NONE));
    until(&ctx, &mut shell, "the day book lists a voucher", |s| {
        s.top_cursor_label().is_some()
    });
    frame(&ctx, &mut shell, press(Key::X, Modifiers::ALT));
    assert!(shell.voucher_question_text().is_some());
}
