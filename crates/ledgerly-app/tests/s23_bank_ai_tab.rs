//! Round s23: the bank screen's "AI suggestions" tab and the assistant's proposal card (mock state
//! `bank.ai-suggestions`, `design/mock-v2/index.html`, `SCREENS.bank`). The tab lists only the
//! lines the assistant has a suggestion for; the card's checks are the engine's; Y accepts and N
//! rejects, as the mock's key bar says.
//!
//! Provenance (derived). The sample company with receipt RC/0219 (Kisan Seva Kendra, 1,47,384.50
//! into Saptagiri) moved from 20 Nov to 14 Nov 2026. The statement's KSK INDORE credit of
//! 1,47,384.50 on 20 Nov is then 6 days from it, past the exact matcher's 3-day tolerance, so the
//! matcher leaves it and the assistant is asked (the mock's L09, "KSK INDORE ... receipt
//! RC/0219"). The line is row 23 of `saptagiri-nov-2026.mt940` (its `:61:` line, counted from 1).
//! The provider's reason is a sentence the screen must never show.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::Duration;

use egui::epaint::{ClippedShape, Shape};
use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{AiActivityKind, AiTier, Api, Command, FixedAnswers, MatchSuggestion};
use ledgerly_app::screens::bank::{BankScreen, LineStatus, Tab};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, LedgerId, Outcome, VoucherId};
use ledgerly_model::{BankAllocation, InstrumentKind};
use time::OffsetDateTime;
use time::macros::date;

/// The KSK INDORE line's row in the sample statement.
const KSK_ROW: u32 = 23;

/// Words of the provider's own reason, which the card must not show.
const PROVIDER_WORDS: &str = "alias of Kisan Seva Kendra";

fn sample(dir: &std::path::Path, tier: AiTier) -> (Api, LedgerId) {
    let path = dir.join("sample.ledgerly");
    let mut api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let bank = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Saptagiri Commercial Bank A/c")
        .unwrap()
        .id;
    let mut receipt = books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some("RC/0219"))
        .cloned()
        .unwrap();
    receipt.date = date!(2026 - 11 - 14);
    // The seed records bank details only on a line the bank cleared or a cheque, and the engine
    // matches a voucher only through its bank details, so the NEFT receipt gets them here.
    for line in &mut receipt.ledger_lines {
        if line.ledger == bank {
            line.bank = Some(Box::new(BankAllocation {
                instrument: InstrumentKind::Neft,
                instrument_number: None,
                instrument_date: None,
                bank_date: None,
                favouring: None,
            }));
        }
    }
    let rc: VoucherId = receipt.id;
    match api.execute(Command::AlterVoucher(receipt)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    api.attach_assistant(Box::new(FixedAnswers::new().with_bank_line(
        KSK_ROW,
        MatchSuggestion {
            statement_row: KSK_ROW,
            vouchers: vec![rc],
            ledger_name: None,
            reason: "KSK is the alias of Kisan Seva Kendra (Indore)".to_owned(),
            confidence_permille: 600,
        },
    )));
    match api.set_ai_tier(tier).unwrap() {
        Outcome::Value(()) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    (api, bank)
}

fn drawn_text(shapes: &[ClippedShape]) -> String {
    fn walk(shape: &Shape, out: &mut String) {
        if let Shape::Text(text) = shape {
            out.push_str(text.galley.text());
            out.push('\n');
        } else if let Shape::Vec(shapes) = shape {
            for shape in shapes {
                walk(shape, out);
            }
        }
    }
    let mut out = String::new();
    for clipped in shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

struct Harness {
    _dir: tempfile::TempDir,
    ctx: egui::Context,
    screen: BankScreen,
    app: AppCtx,
}

impl Harness {
    fn new(tier: AiTier) -> Self {
        ledgerly_app::release::set_ai_enabled(true);
        let dir = tempfile::tempdir().unwrap();
        let (api, bank) = sample(dir.path(), tier);
        let screen =
            BankScreen::worker("Saptagiri Commercial Bank A/c", bank, date!(2026 - 11 - 20));
        let mut h = Self {
            _dir: dir,
            ctx: egui::Context::default(),
            screen,
            app: AppCtx {
                api: Some(ApiWorker::spawn(api).unwrap()),
                ai_tier: Some(tier),
                ..AppCtx::default()
            },
        };
        let _ = h.settle_on("KSK INDORE");
        h
    }

    fn frame(&mut self, events: Vec<Event>) -> String {
        let out = self.ctx.run_ui(
            RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1400.0, 1000.0),
                )),
                ..RawInput::default()
            },
            |ui| {
                let _stay = self.screen.ui(ui, &mut self.app);
            },
        );
        let text = drawn_text(&out.shapes);
        out.drop_without_applying_deltas();
        text
    }

    fn settle_on(&mut self, wanted: &str) -> String {
        let mut text = self.frame(Vec::new());
        for _ in 0..3000 {
            if text.contains(wanted) && !self.screen.is_loading() {
                return text;
            }
            std::thread::sleep(Duration::from_millis(2));
            text = self.frame(Vec::new());
        }
        panic!("never drew {wanted:?}; last frame:\n{text}");
    }

    fn key(&mut self, key: Key) {
        let _ = self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
    }

    fn settle(&mut self) {
        for _ in 0..3000 {
            let _ = self.frame(Vec::new());
            if !self.screen.is_loading() {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("the bank screen did not settle");
    }

    fn activity(&self) -> Vec<AiActivityKind> {
        let mut ticket = self.app.api.as_ref().unwrap().run(|api: &mut Api| {
            api.ai_activity()
                .unwrap()
                .into_iter()
                .map(|e| e.activity.kind)
                .collect::<Vec<_>>()
        });
        for _ in 0..3000 {
            if let Poll::Ready(kinds) = ticket.poll() {
                return kinds;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("the worker never answered");
    }
}

#[test]
fn the_ai_tab_lists_the_assistants_line_with_the_engines_checks() {
    let mut h = Harness::new(AiTier::Local);
    let all = h.frame(Vec::new());
    assert!(all.contains("AI suggestions"), "{all}");
    h.key(Key::A);
    assert_eq!(h.screen.tab(), Tab::Suggestions);
    assert_eq!(h.screen.focused_line_no(), Some(KSK_ROW));
    let text = h.settle_on("Accept match");
    for wanted in [
        "KSK INDORE",
        "Bank match",
        "Matches RC/0219",
        "1,47,384.50",
        "Amounts are equal (engine).",
        "RC/0219 is not matched to any other line.",
        "Dates are 6 days apart.",
        "Y accepts",
    ] {
        assert!(text.contains(wanted), "missing {wanted:?} in:\n{text}");
    }
    // Only the assistant's line is listed, and the provider's words are not shown.
    assert!(!text.contains("SHARMA PROPERTIES"), "{text}");
    assert!(!text.contains(PROVIDER_WORDS), "{text}");
}

#[test]
fn y_accepts_the_suggestion_and_the_acceptance_is_logged() {
    let mut h = Harness::new(AiTier::Local);
    h.key(Key::A);
    h.key(Key::Y);
    h.settle();
    assert_eq!(
        h.screen.status(KSK_ROW),
        Some(LineStatus::Matched),
        "{:?}",
        h.screen.notice()
    );
    assert!(
        h.activity()
            .iter()
            .any(|k| matches!(k, AiActivityKind::DraftAccepted { .. }))
    );
}

#[test]
fn n_rejects_the_suggestion_and_the_line_waits_unmatched() {
    let mut h = Harness::new(AiTier::Local);
    h.key(Key::A);
    h.key(Key::N);
    h.settle();
    assert_eq!(h.screen.status(KSK_ROW), Some(LineStatus::Skipped));
    assert!(
        h.activity()
            .iter()
            .any(|k| matches!(k, AiActivityKind::DraftRejected { .. }))
    );
}

#[test]
fn with_ai_off_there_is_no_ai_tab_and_a_does_nothing() {
    let mut h = Harness::new(AiTier::Off);
    let text = h.frame(Vec::new());
    assert!(!text.contains("AI suggestions"), "{text}");
    h.key(Key::A);
    assert_eq!(h.screen.tab(), Tab::Matching);
}
