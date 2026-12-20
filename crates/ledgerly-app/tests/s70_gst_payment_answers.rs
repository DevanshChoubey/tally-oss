//! Round s70: the payment answers form of the GSTR-3B tab (mock `gst.gstr3b-payment-answers`,
//! opened with Alt+Y). The figures are derived by hand, as written beside each test.
//!
//! Provenance: `derived`. The sample's November 2026 output tax is IGST 20,370.00 and CGST and
//! SGST 15,323.65 each and the credit accepted in IMS is IGST 11,520.00 (`s16_gst_3b.rs`,
//! `ledgerly-sample/tests/s70_payment_answers.rs`). An opening balance of IGST 5,000.00, CGST
//! 200.00 and SGST 100.00 joins the credit (CGST Rules, Rule 88A and CGST Act s.49(5)): IGST left
//! to pay 3,850.00; CGST 15,323.65 - 200.00 = 15,123.65 and SGST 15,323.65 - 100.00 = 15,223.65,
//! which s.170 rounds up to 15,124.00 and 15,224.00. The cash total is 34,198.00. All the credit
//! is used, so the balance left is nil in every head.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Gstr3bPaymentAnswers, Gstr3bTaxAmounts, Rule86bAnswers, Rule86bStatus};
use ledgerly_app::i18n::Tr;
use ledgerly_app::screens::gst::look::{self, Line3b};
use ledgerly_app::screens::gst::{GstScreen, GstTab};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Gstin, Outcome, Paise, Period};
use time::OffsetDateTime;
use time::macros::date;

fn gstin() -> Gstin {
    Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap()
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

fn december() -> Period {
    Period::new(date!(2026 - 12 - 01), date!(2026 - 12 - 31)).unwrap()
}

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn opening() -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: rs(5_000),
        central: rs(200),
        state_ut: rs(100),
        cess: Paise::ZERO,
    }
}

fn open(stored: Option<Gstr3bPaymentAnswers>) -> (tempfile::TempDir, ApiWorker) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.ledgerly");
    let mut api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    if let Some(a) = stored {
        let saved = api
            .set_gstr3b_payment_answers(&gstin(), november(), &a)
            .unwrap();
        assert!(matches!(saved, Outcome::Value(())));
    }
    (dir, ApiWorker::spawn(api).unwrap())
}

fn settle(s: &mut GstScreen, w: &ApiWorker) {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        s.tick(Some(w));
        if !s.is_loading() && !s.has_pending_changes() {
            return;
        }
        assert!(Instant::now() < until, "the worker did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn screen(w: &ApiWorker) -> GstScreen {
    let mut s = GstScreen::new("November 2026", Some(gstin()));
    s.switch_tab(GstTab::Gstr3b);
    s.request_load(gstin(), november());
    settle(&mut s, w);
    s
}

/// The tax heads (integrated, central, State/UT, cess) of the row labelled `label`.
fn heads_of(s: &GstScreen, label: &str) -> Option<[Paise; 4]> {
    s.gstr3b_lines().iter().find_map(|l| {
        if let Line3b::Row { label: x, tax, .. } | Line3b::Total { label: x, tax, .. } = l
            && *x == label
        {
            Some(*tax)
        } else {
            None
        }
    })
}

fn total_of(s: &GstScreen, label: &str) -> Option<Paise> {
    s.gstr3b_lines().iter().find_map(|l| {
        if let Line3b::Total {
            label: x, taxable, ..
        } = l
            && *x == label
        {
            Some(*taxable)
        } else {
            None
        }
    })
}

fn frame(gst: &mut GstScreen, events: Vec<Event>) {
    let ctx = egui::Context::default();
    let mut app = AppCtx {
        tr: Tr::default(),
        books: None,
        api: None,
        lock_date: None,
        ai_tier: None,
        ..AppCtx::default()
    };
    let input = RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 900.0),
        )),
        events,
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| {
        let _ = gst.ui(ui, &mut app);
    });
    out.drop_without_applying_deltas();
}

fn key(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn the_form_opens_with_its_key_and_closes_with_escape() {
    // The mock: Alt+Y on gst.gstr3b opens gst.gstr3b-payment-answers; Esc goes back. The key is
    // offered only once a return has been asked for.
    let tr = Tr::default();
    let (_d, w) = open(None);
    let mut s = GstScreen::new("November 2026", Some(gstin()));
    s.switch_tab(GstTab::Gstr3b);
    assert!(!s.keys(&tr).iter().any(|k| k.keys == "Alt+Y"));
    s.request_load(gstin(), november());
    settle(&mut s, &w);
    assert!(s.keys(&tr).iter().any(|k| k.keys == "Alt+Y"));
    assert!(s.payment_answers_form().is_none());
    frame(&mut s, vec![key(Key::Y, Modifiers::ALT)]);
    assert!(s.payment_answers_form().is_some());
    let bar: Vec<String> = s.keys(&tr).into_iter().map(|k| k.keys).collect();
    assert_eq!(bar, ["Ctrl+A", "Esc"]);
    frame(&mut s, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(s.payment_answers_form().is_none());
}

#[test]
fn the_form_shows_the_answers_already_saved() {
    let stored = Gstr3bPaymentAnswers {
        opening_credit: Some(opening()),
        rule_86b: Rule86bAnswers {
            public_body: Some(true),
            ..Rule86bAnswers::default()
        },
    };
    let (_d, w) = open(Some(stored));
    let mut s = screen(&w);
    assert_eq!(s.payment_answers(), Some(&stored));
    s.open_payment_answers();
    let form = s.payment_answers_form().unwrap();
    assert_eq!(form.opening, ["5,000.00", "200.00", "100.00", "0.00"]);
    assert_eq!(form.public_body, Some(true));
    assert_eq!(form.income_tax, None);
    assert_eq!(form.year, "2026-27");
    assert!(form.clause_f);
}

#[test]
fn saving_stores_the_answers_and_works_the_month_out_again() {
    let (_d, w) = open(None);
    let mut s = screen(&w);
    // Nothing stored: no opening row, as before.
    assert_eq!(
        heads_of(&s, "Credit ledger at the start of the month"),
        None
    );
    s.open_payment_answers();
    let form = s.payment_answers_form_mut().unwrap();
    form.opening = ["5000".into(), "200".into(), "100".into(), "0".into()];
    s.save_payment_answers();
    settle(&mut s, &w);
    assert!(s.payment_answers_form().is_none());
    assert_eq!(s.payment_answers().unwrap().opening_credit, Some(opening()));
    let at = |l: &str| heads_of(&s, l).unwrap();
    assert_eq!(
        at("Credit ledger at the start of the month"),
        [rs(5_000), rs(200), rs(100), Paise::ZERO]
    );
    assert_eq!(
        at("Credit ledger left after this set-off"),
        [Paise::ZERO; 4]
    );
    assert_eq!(
        total_of(&s, "Payable in cash, rounded to rupees"),
        Some(rs(34_198))
    );
}

#[test]
fn a_bad_amount_stays_on_the_form_with_its_reason() {
    let (_d, w) = open(None);
    let mut s = screen(&w);
    s.open_payment_answers();
    let form = s.payment_answers_form_mut().unwrap();
    form.opening = ["abc".into(), "0".into(), "0".into(), "0".into()];
    s.save_payment_answers();
    settle(&mut s, &w);
    let form = s.payment_answers_form().unwrap();
    assert!(form.error.is_some());
    assert_eq!(s.payment_answers().unwrap().opening_credit, None);
    // A half-typed balance is not guessed at.
    let form = s.payment_answers_form_mut().unwrap();
    form.opening = ["5000".into(), String::new(), String::new(), String::new()];
    s.save_payment_answers();
    assert!(s.payment_answers_form().unwrap().error.is_some());
}

#[test]
fn the_rule_86b_line_says_only_what_the_engine_decided() {
    let tr = Tr::default();
    assert_eq!(look::rule_86b_line(Rule86bStatus::NotInForce, &tr), None);
    assert_eq!(
        look::rule_86b_line(Rule86bStatus::TurnoverNotOverLimit, &tr),
        None
    );
    let capped = look::rule_86b_line(Rule86bStatus::Capped, &tr).unwrap();
    assert!(capped.contains("Only that total is the rule's"));
    assert!(capped.contains("suggestion"));
    let within = look::rule_86b_line(Rule86bStatus::CreditUseWithinNinetyNinePercent, &tr);
    assert!(within.unwrap().contains("99%"));
}

#[test]
fn a_refusal_for_a_missing_answer_names_the_key_and_others_do_not() {
    let tr = Tr::default();
    let missing: Outcome<ledgerly_api::Gstr3bPayment> = Outcome::unsupported(
        "GSTR-3B payment: Rule 86B (one per cent cash)",
        "not answered: clause (a) income tax paid in the last two years",
    );
    let hint = look::payment_answer_hint(&missing, &tr).unwrap();
    assert!(hint.contains("Alt+Y"));
    let other: Outcome<ledgerly_api::Gstr3bPayment> =
        Outcome::unsupported("GSTR-3B payment", "the books could not be read");
    assert_eq!(look::payment_answer_hint(&other, &tr), None);
}

#[test]
fn the_form_does_not_open_before_the_stored_answers_are_read() {
    // Saving replaces every answer, so a form opened blank over stored answers would clear them.
    let tr = Tr::default();
    let stored = Gstr3bPaymentAnswers {
        opening_credit: Some(opening()),
        rule_86b: Rule86bAnswers::default(),
    };
    let (_d, w) = open(Some(stored));
    let mut s = GstScreen::new("November 2026", Some(gstin()));
    s.switch_tab(GstTab::Gstr3b);
    s.request_load(gstin(), november());
    assert!(!s.keys(&tr).iter().any(|k| k.keys == "Alt+Y"));
    s.open_payment_answers();
    assert!(s.payment_answers_form().is_none());
    settle(&mut s, &w);
    s.open_payment_answers();
    let form = s.payment_answers_form().unwrap();
    assert_eq!(form.opening, ["5,000.00", "200.00", "100.00", "0.00"]);
}

#[test]
fn answers_are_saved_for_the_month_they_were_typed_for() {
    // Ctrl+A for November, then December is asked for before the save has run.
    let (_d, w) = open(None);
    let mut s = screen(&w);
    s.open_payment_answers();
    let form = s.payment_answers_form_mut().unwrap();
    form.opening = ["5000".into(), "200".into(), "100".into(), "0".into()];
    s.save_payment_answers();
    s.request_load(gstin(), december());
    assert!(s.payment_answers_form().is_none());
    settle(&mut s, &w);
    assert_eq!(s.payment_answers().unwrap().opening_credit, None);
    s.request_load(gstin(), november());
    settle(&mut s, &w);
    assert_eq!(s.payment_answers().unwrap().opening_credit, Some(opening()));
}
