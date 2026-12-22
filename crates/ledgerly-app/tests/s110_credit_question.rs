//! Round s110: the question about a party's credit, asked by the shell for any screen that saves a
//! voucher, and the Credit limits screen.
//!
//! Provenance: `derived`. The party of the sample's sale SI/0412 gets a limit of 0, so the sale
//! entered again is past it by the whole of what the party then owes, whatever that is. The engine's figures are
//! worked in `ledgerly-engine/tests/s110_credit_limit.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Api, Books, Command, CreditPolicy};
use ledgerly_app::screens::credit_limits::CreditLimitsScreen;
use ledgerly_app::shell::navigate::{CREDIT_LIMITS_KEY, screen_entries, screen_for_key};
use ledgerly_app::shell::submit::{self, CommandReply};
use ledgerly_app::shell::{Shell, WelcomeScreen};
use ledgerly_app::worker::{ApiWorker, Poll, Ticket};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, LedgerId, Outcome, Paise, VoucherId};
use ledgerly_model::{CreditTerms, Voucher};
use time::OffsetDateTime;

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
            "did not happen within 20 seconds: {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn wait<R: Send + 'static>(mut ticket: Ticket<R>) -> R {
    let start = Instant::now();
    loop {
        if let Poll::Ready(answer) = ticket.poll() {
            return answer;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "no answer");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A shell with the sample company open.
fn open(stem: &str) -> (egui::Context, Shell) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s110_credit_question");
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
    (ctx, shell)
}

fn worker(shell: &mut Shell) -> &ApiWorker {
    shell.app_ctx_mut().api.as_ref().unwrap()
}

fn books(shell: &mut Shell) -> Books {
    wait(
        worker(shell).run(|api: &mut Api| match api.books().unwrap() {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => panic!("{u:?}"),
        }),
    )
}

/// The sample's invoice SI/0412 to be entered again, on a bill of its own.
fn sale_again(books: &Books) -> Voucher {
    let mut v = books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some("SI/0412"))
        .unwrap()
        .clone();
    v.id = VoucherId(books.vouchers.keys().next_back().unwrap().0 + 1);
    v.number = None;
    for line in &mut v.ledger_lines {
        for bill in &mut line.bills {
            "S110-1".clone_into(&mut bill.name);
        }
    }
    v
}

/// Gives `party` no credit at all, and stores what a voucher past it does.
fn no_credit(shell: &mut Shell, party: LedgerId, policy: CreditPolicy) {
    wait(worker(shell).run(move |api: &mut Api| {
        let terms = CreditTerms {
            ledger: party,
            limit: Some(Paise::ZERO),
            check_overdue: false,
        };
        assert!(matches!(
            api.execute(Command::SetCreditTerms(vec![terms])).unwrap(),
            Outcome::Value(_)
        ));
        api.set_credit_policy(policy).unwrap();
    }));
}

/// Saves the sale again with no credit allowed, up to the open question.
fn asked(stem: &str) -> (egui::Context, Shell, Voucher, Ticket<CommandReply>) {
    let (ctx, mut shell) = open(stem);
    let v = sale_again(&books(&mut shell));
    no_credit(&mut shell, v.party.unwrap(), CreditPolicy::Warn);
    let ticket = submit::send_voucher(worker(&mut shell), Vec::new(), v.clone());
    until(&ctx, &mut shell, "the question is asked", |s| {
        s.credit_question_text().is_some()
    });
    (ctx, shell, v, ticket)
}

#[test]
fn y_saves_the_voucher_and_the_screen_gets_the_booked_answer() {
    let (ctx, mut shell, v, mut ticket) = asked("yes");
    let text = shell.credit_question_text().unwrap();
    assert!(text.contains("Shree Ganesh Traders"), "{text}");
    // Nothing is written and the screen has no answer while the question is open. Enter, which
    // may be the key that saved, does not answer it.
    frame(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    assert!(shell.credit_question_text().is_some());
    assert!(submit::settle(&mut ticket).is_none());
    assert!(!books(&mut shell).vouchers.contains_key(&v.id));
    frame(&ctx, &mut shell, press(Key::Y, Modifiers::NONE));
    assert!(shell.credit_question_text().is_none());
    let reply = wait(ticket);
    assert!(matches!(reply, CommandReply::Booked(_)), "{reply:?}");
    assert!(books(&mut shell).vouchers.contains_key(&v.id));
}

#[test]
fn n_saves_nothing_and_tells_the_screen_why() {
    let (ctx, mut shell, v, ticket) = asked("no");
    frame(&ctx, &mut shell, press(Key::N, Modifiers::NONE));
    assert!(shell.credit_question_text().is_none());
    match wait(ticket) {
        CommandReply::Failed(why) => assert!(why.contains("credit limit"), "{why}"),
        other @ (CommandReply::Booked(_) | CommandReply::Unsupported(_)) => {
            panic!("expected a refusal, got {other:?}")
        }
    }
    assert!(!books(&mut shell).vouchers.contains_key(&v.id));
}

#[test]
fn a_company_that_refuses_asks_nothing() {
    let (ctx, mut shell) = open("refuse");
    let v = sale_again(&books(&mut shell));
    no_credit(&mut shell, v.party.unwrap(), CreditPolicy::Refuse);
    let ticket = submit::send_voucher(worker(&mut shell), Vec::new(), v.clone());
    let reply = wait(ticket);
    assert!(matches!(reply, CommandReply::Failed(_)), "{reply:?}");
    frame(&ctx, &mut shell, RawInput::default());
    assert!(shell.credit_question_text().is_none());
    assert!(!books(&mut shell).vouchers.contains_key(&v.id));
}

/// Round s110: the same question for stock. provenance: derived. The sample buys 212 rolls of
/// drip lateral once (PB/0125) and SI/0412 sells 25 of them, so 187 are left; 1,000 more leave 187 - 1,000 = -813.
#[test]
fn stock_below_zero_is_asked_about_the_same_way() {
    let (ctx, mut shell) = open("stock");
    let mut v = sale_again(&books(&mut shell));
    // Only the stock matters here: the goods leave with a delivery note of the same party.
    let note = books(&mut shell)
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == ledgerly_model::BaseVoucherKind::DeliveryNote)
        .unwrap()
        .id;
    let thousand = ledgerly_core::Qty(ledgerly_core::Decimal::from(1_000));
    v.type_id = note;
    v.gst = None;
    v.ledger_lines = Vec::new().into();
    v.place_of_supply = None;
    let mut line = v.inventory_lines[0].clone();
    line.qty = thousand;
    line.ledger = None;
    line.amount = Paise::new(1_000 * 385_000);
    line.godowns[0].qty = thousand;
    line.godowns[0].amount = line.amount;
    v.inventory_lines = vec![line].into();
    let ticket = submit::send_voucher(worker(&mut shell), Vec::new(), v.clone());
    until(&ctx, &mut shell, "the stock question is asked", |s| {
        s.credit_question_text().is_some()
    });
    let text = shell.credit_question_text().unwrap();
    assert!(text.contains("813") && text.contains("187"), "{text}");
    assert!(text.contains("Company details"), "{text}");
    assert!(!books(&mut shell).vouchers.contains_key(&v.id));
    frame(&ctx, &mut shell, press(Key::Y, Modifiers::NONE));
    let reply = wait(ticket);
    assert!(matches!(reply, CommandReply::Booked(_)), "{reply:?}");
    assert!(books(&mut shell).vouchers.contains_key(&v.id));
}

/// The Credit limits screen over the sample, its list read.
fn screen() -> (tempfile::TempDir, egui::Context, CreditLimitsScreen, AppCtx) {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let mut app = AppCtx {
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    let mut screen = CreditLimitsScreen::new();
    settle(&ctx, &mut screen, &mut app, RawInput::default(), |s| {
        !s.listed().is_empty()
    });
    (dir, ctx, screen, app)
}

fn settle(
    ctx: &egui::Context,
    screen: &mut CreditLimitsScreen,
    app: &mut AppCtx,
    first: RawInput,
    done: impl Fn(&CreditLimitsScreen) -> bool,
) {
    let mut input = Some(first);
    let start = Instant::now();
    loop {
        let out = ctx.run_ui(input.take().unwrap_or_default(), |ui| {
            let _action = screen.ui(ui, app);
        });
        out.drop_without_applying_deltas();
        if done(screen) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "no answer; notice {:?}",
            screen.notice()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_limit_typed_while_the_terms_are_read_again_is_kept() {
    // The books changed, so the terms are read again; the user types before the answer is in.
    let (_dir, ctx, mut screen, mut app) = screen();
    submit::note_changed();
    let held = app.api.as_ref().unwrap().hold();
    settle(&ctx, &mut screen, &mut app, RawInput::default(), |s| {
        s.is_busy()
    });
    screen.set("Shree Ganesh Traders", "2,50,000", true);
    drop(held);
    settle(&ctx, &mut screen, &mut app, RawInput::default(), |s| {
        !s.is_busy()
    });
    assert!(screen.is_changed(), "what was typed is still to be saved");
    assert!(screen.listed().contains(&(
        "Shree Ganesh Traders".to_owned(),
        "2,50,000".to_owned(),
        true
    )));
}

#[test]
fn a_limit_typed_on_the_screen_is_saved_with_ctrl_a() {
    let (_dir, ctx, mut screen, mut app) = screen();
    screen.set("Shree Ganesh Traders", "2,50,000", false);
    screen.choose(CreditPolicy::Refuse);
    assert!(screen.is_changed());
    settle(
        &ctx,
        &mut screen,
        &mut app,
        press(Key::A, Modifiers::COMMAND),
        |s| s.notice() == Some("Credit limits saved."),
    );
    assert!(!screen.is_changed());
    let (limits, policy) = wait(app.api.as_ref().unwrap().run(|api: &mut Api| {
        let Outcome::Value(rows) = api.credit_terms().unwrap() else {
            panic!("the terms are read")
        };
        let limits: Vec<(String, Paise)> = rows
            .into_iter()
            .filter_map(|r| Some((r.party, r.terms.limit?)))
            .collect();
        (limits, api.credit_policy().unwrap())
    }));
    // 2,50,000 rupees are 2,50,00,000 paise.
    assert_eq!(
        limits,
        vec![("Shree Ganesh Traders".to_owned(), Paise::new(25_000_000))]
    );
    assert_eq!(policy, CreditPolicy::Refuse);
}

#[test]
fn an_amount_that_cannot_be_read_saves_nothing() {
    let (_dir, ctx, mut screen, mut app) = screen();
    screen.set("Shree Ganesh Traders", "2,50", false);
    settle(
        &ctx,
        &mut screen,
        &mut app,
        press(Key::A, Modifiers::COMMAND),
        |s| {
            s.notice()
                .is_some_and(|n| n.starts_with("Nothing was saved. Shree Ganesh Traders:"))
        },
    );
    assert!(screen.is_changed());
}

#[test]
fn the_palette_opens_the_screen() {
    assert!(
        screen_entries(None)
            .iter()
            .any(|e| e.title == "Credit limits")
    );
    let (_dir, _ctx, _screen, app) = screen();
    let opened = screen_for_key(CREDIT_LIMITS_KEY, &app).unwrap();
    assert!(opened.is_ok());
}
