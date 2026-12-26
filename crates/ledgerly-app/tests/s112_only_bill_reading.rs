//! Round s112: a release can turn on bill reading alone. Each assistant feature has a constant of
//! its own, all off in this release; these tests turn bill reading on for their own thread and
//! check that nothing leads to the others, and that a company still starts with AI off.
//!
//! What opening a company sends and downloads is checked beside `hand_over` in `shell::welcome`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s112_fixture/mod.rs"]
mod s112_fixture;

use std::time::Duration;

use egui::epaint::ClippedShape;
use egui::{RawInput, Shape};
use ledgerly_api::{AiFeature, AiGate, AiTier, Api, BillRead};
use ledgerly_app::keymap::classic;
use ledgerly_app::palette::{PaletteScope, PaletteTarget, RunCommand, legend, placeholder_key};
use ledgerly_app::release::{self, has, set_features, tier_for};
use ledgerly_app::screens::ai_settings::AiSettingsScreen;
use ledgerly_app::screens::ask::AskScreen;
use ledgerly_app::screens::quick_entry::QuickEntryScreen;
use ledgerly_app::shell::navigate::{host_entries, screen_entries, sidebar};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{CancelToken, Clock};
use s112_fixture::{books, company};
use time::macros::datetime;

fn only_bills() {
    set_features(&[AiFeature::BillReading]);
}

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

fn drawn(shapes: &[ClippedShape]) -> String {
    let mut out = String::new();
    for clipped in shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

/// What `screen` shows once its reads are answered.
fn settled(screen: &mut dyn Screen, app: &mut AppCtx) -> String {
    let ctx = egui::Context::default();
    let mut text = String::new();
    for _ in 0..100 {
        let out = ctx.run_ui(RawInput::default(), |ui| {
            let _stay = screen.ui(ui, app);
        });
        text = drawn(&out.shapes);
        out.drop_without_applying_deltas();
        std::thread::sleep(Duration::from_millis(3));
    }
    text
}

#[test]
fn every_feature_is_off_in_this_release() {
    const {
        assert!(!release::BILL_READING);
        assert!(!release::PLAIN_WORDS);
        assert!(!release::ASK);
        assert!(!release::BANK_SUGGESTIONS);
        assert!(!release::GSTR2B_EXPLANATIONS);
        assert!(!release::AI_IN_THIS_RELEASE);
    }
    for feature in AiFeature::ALL {
        assert!(!has(feature), "{feature:?}");
    }
}

#[test]
fn bill_reading_is_reached_and_no_row_key_or_prefix_leads_to_another_feature() {
    only_bills();
    let mut rows = host_entries(&classic());
    rows.extend(screen_entries(None));
    let to = |key: &str| {
        rows.iter()
            .any(|r| matches!(&r.target, PaletteTarget::Report(k) if k == key))
    };
    assert!(to("purchase-bill"));
    assert!(!to("quick-entry"));
    assert!(!to("ask"));
    assert!(
        rows.iter()
            .any(|r| r.target == PaletteTarget::Run(RunCommand::ReadBillPhoto))
    );
    let beside: Vec<String> = sidebar()
        .into_iter()
        .flat_map(|g| g.entries)
        .map(|e| e.label.to_string())
        .collect();
    assert!(
        !beside.iter().any(|l| l == "Plain-words entry"),
        "{beside:?}"
    );
    for query in ["?top debtors", "+paid rent"] {
        assert_eq!(PaletteScope::of_query(query), (PaletteScope::All, query));
    }
    let keys: Vec<&str> = legend().iter().map(|(key, _)| *key).collect();
    assert_eq!(keys, ["#", "@", ">"]);
    assert_eq!(placeholder_key(), "palette.placeholder_no_ai");
}

/// The bank screen, the GST screen and the two screens of the other features act as with AI off,
/// even for a company whose tier is on.
#[test]
fn the_other_features_stay_off_for_a_company_with_ai_on() {
    only_bills();
    let on = Some(AiTier::Local);
    assert_eq!(tier_for(AiFeature::BillReading, on), on);
    for other in [
        AiFeature::PlainWords,
        AiFeature::Ask,
        AiFeature::BankSuggestion,
        AiFeature::Gstr2bExplanation,
    ] {
        assert_eq!(tier_for(other, on), Some(AiTier::Off), "{other:?}");
    }
    // The two screens show what a release without the assistant shows.
    let shown = || {
        let (_dir, api) = books(true);
        let mut app = AppCtx {
            api: Some(ApiWorker::spawn(api).unwrap()),
            ..AppCtx::default()
        };
        app.ai_tier = on;
        let words = settled(&mut QuickEntryScreen::default(), &mut app);
        (words, AskScreen::default().keys(&app.tr).len())
    };
    let with_bills = shown();
    set_features(&[]);
    let without = shown();
    assert_eq!(with_bills.1, without.1);
    // The gate's words differ (AI is on, or not in the release); neither offers a sentence box.
    for (words, _) in [&with_bills, &without] {
        assert!(!words.contains("Draft it"), "{words}");
    }
}

#[test]
fn ai_and_privacy_lists_bill_reading_alone() {
    only_bills();
    let (_dir, api) = books(true);
    let mut app = AppCtx {
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let text = settled(&mut AiSettingsScreen::default(), &mut app);
    assert!(text.contains("Bill photo to draft purchase"), "{text}");
    for other in [
        "Plain words to draft voucher",
        "Bank line suggestions",
        "Ask your books",
        "2B mismatch explanations",
    ] {
        assert!(!text.contains(other), "{other}: {text}");
    }
}

#[test]
fn a_company_starts_with_no_tier_and_a_bill_is_not_read_until_one_is_chosen() {
    only_bills();
    let dir = tempfile::tempdir().unwrap();
    let mut api = Api::create(
        &dir.path().join("new.ledgerly"),
        &company(true),
        Clock::Fixed(datetime!(2026-11-21 10:00 UTC)),
    )
    .unwrap();
    assert_eq!(api.ai_tier().unwrap(), None);
    let read = api.read_bill_photo(b"a bill", "bill.png", &CancelToken::new());
    assert_eq!(read.unwrap(), BillRead::Refused(AiGate::NotChosen));
    assert_eq!(api.ai_activity().unwrap().len(), 0);
}
