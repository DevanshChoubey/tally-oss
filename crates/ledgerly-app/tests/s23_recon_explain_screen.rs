//! Round s23: on the 2B and IMS tab, X asks the assistant to explain a record whose value differs
//! (mock state `ai.gst.recon-explain`; coordinator decision 2026-11-27). The provider can only
//! name a cause: every number on the card is the engine's, in sentences that are templates. The
//! provider here answers with a cause wrapped in prose full of its own numbers; none of them may
//! reach the screen. No test opens a connection: the transport is a recording double.
//!
//! Provenance (derived, hand arithmetic). The sample's G2, Nilgiri Steel Traders NST/1145
//! (supplier 29ZZZZZ0002Z1ZK): 2B 1,02,500.00 + 18,450.00 = 1,20,950.00 against PB/0144's
//! 1,00,000.00 + 18,000.00 = 1,18,000.00 (the mock's `G2B` and the seed), so 2B is higher by
//! 2,950.00: taxable value by 2,500.00 and tax by 450.00. The card's sentences are the mock's
//! `recon-explain` text (index.html, `SCREENS.gst`). The vault account is the capture tool's
//! (`company-1-<sample name>`); the Messages envelope is Anthropic's documented reply shape
//! (platform.claude.com/docs/en/api/messages, read 2026-11-28).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap, panic and index"
)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui::epaint::{ClippedShape, Shape};
use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{
    AiActivityKind, AiFeature, AiTier, Api, AssistError, CloudRequest, CloudResponse,
    CloudSettings, CloudTransport, KEY_SERVICE, MemoryVault,
};
use ledgerly_app::screens::gst::{GstScreen, GstTab};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Gstin, Outcome, Period};
use time::OffsetDateTime;
use time::macros::date;

/// A number the provider writes that no figure of the books or the 2B file holds.
const SENTINEL: &str = "31,337";

/// The provider's answer in the Messages envelope: the cause, inside prose carrying its own
/// numbers (`\"` and `\n` inside the JSON string that carries the answer).
const REPLY: &str = r#"{"content":[{"type":"text","text":"The 2B value is higher by 31,337.00 because of freight of 31,337.00.\n{\"cause\": \"line_missing_from_voucher\"}\nTotal 31,337.00 and 9,999.99"}]}"#;

#[derive(Clone, Default)]
struct Provider {
    sent: Arc<Mutex<Vec<CloudRequest>>>,
}

impl CloudTransport for Provider {
    fn post(&self, request: &CloudRequest) -> Result<CloudResponse, AssistError> {
        self.sent.lock().unwrap().push(request.clone());
        Ok(CloudResponse {
            status: 200,
            body: REPLY.to_owned(),
        })
    }
}

fn gstin() -> Gstin {
    Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap()
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

/// The sample company on the cloud tier with the Messages format and the recording provider.
fn api(dir: &std::path::Path, provider: &Provider) -> Api {
    let path = dir.join("sample.ledgerly");
    let mut api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    api.attach_key_vault(Box::new(MemoryVault::with_key(
        KEY_SERVICE,
        &format!("company-1-{}", ledgerly_sample::NAME),
        "fictional-key-explain-s23",
    )));
    let settings = CloudSettings {
        format: Some("messages".to_owned()),
        model: Some("model-explain".to_owned()),
        ..CloudSettings::default()
    };
    assert_eq!(
        api.set_cloud_settings(&settings).unwrap(),
        Outcome::Value(())
    );
    assert_eq!(api.set_ai_tier(AiTier::Cloud).unwrap(), Outcome::Value(()));
    api.attach_cloud_transport(Box::new(provider.clone()))
        .unwrap();
    api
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
    screen: GstScreen,
    app: AppCtx,
}

impl Harness {
    fn new(provider: &Provider) -> Self {
        ledgerly_app::release::set_ai_enabled(true);
        let dir = tempfile::tempdir().unwrap();
        let api = api(dir.path(), provider);
        let mut screen = GstScreen::new("November 2026", Some(gstin()));
        screen.switch_tab(GstTab::Reconciliation);
        screen.request_load(gstin(), november());
        Self {
            _dir: dir,
            ctx: egui::Context::default(),
            screen,
            app: AppCtx {
                api: Some(ApiWorker::spawn(api).unwrap()),
                ai_tier: Some(AiTier::Cloud),
                ..AppCtx::default()
            },
        }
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
            if text.contains(wanted) {
                return text;
            }
            std::thread::sleep(Duration::from_millis(2));
            text = self.frame(Vec::new());
        }
        panic!("never drew {wanted:?}; last frame:\n{text}");
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let _ = self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }]);
    }

    fn explanation_log(&self) -> Vec<AiActivityKind> {
        let mut ticket = self.app.api.as_ref().unwrap().run(|api: &mut Api| {
            api.ai_activity()
                .unwrap()
                .into_iter()
                .filter(|e| e.activity.feature == AiFeature::Gstr2bExplanation)
                .map(|e| e.activity.kind)
                .collect::<Vec<_>>()
        });
        loop {
            if let ledgerly_app::worker::Poll::Ready(kinds) = ticket.poll() {
                return kinds;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

/// Every run of digits (with the separators inside it) in `text`.
fn digit_runs(text: &str) -> Vec<String> {
    let mut runs = Vec::new();
    let mut run = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        let inner = (*c == ',' || *c == '.')
            && !run.is_empty()
            && chars.get(i + 1).is_some_and(char::is_ascii_digit);
        if c.is_ascii_digit() || inner {
            run.push(*c);
        } else if !run.is_empty() {
            runs.push(std::mem::take(&mut run));
        }
    }
    if !run.is_empty() {
        runs.push(run);
    }
    runs
}

/// Opens G2's explanation and returns the frame showing it.
fn explained(h: &mut Harness) -> String {
    let _ = h.settle_on("Nilgiri Steel Traders");
    h.key(Key::J, Modifiers::NONE);
    let _ = h.settle_on("Explain");
    h.key(Key::X, Modifiers::NONE);
    h.settle_on("Possible cause")
}

#[test]
fn the_card_says_the_engines_figures_in_the_mocks_sentences() {
    let provider = Provider::default();
    let mut h = Harness::new(&provider);
    let text = explained(&mut h);
    for wanted in [
        "Explanation",
        "2B record NST/1145",
        "PB/0144",
        "Your cloud provider",
        "The 2B value is higher by 2,950.00: taxable value by 2,500.00 and tax by 450.00.",
        "Possible cause: the supplier's invoice has a line, such as freight, that PB/0144 lacks.",
        "The cause fits the figures: 2B is higher on both taxable value and tax (engine).",
        "Low: the assistant gives no confidence",
    ] {
        assert!(text.contains(wanted), "{wanted:?} not drawn:\n{text}");
    }
    assert_eq!(provider.sent.lock().unwrap().len(), 1);
}

#[test]
fn no_number_the_provider_wrote_reaches_the_screen() {
    let provider = Provider::default();
    let mut h = Harness::new(&provider);
    let text = explained(&mut h);
    assert!(
        !text.contains(SENTINEL),
        "the provider's number is drawn:\n{text}"
    );
    assert!(
        !text.contains("9,999.99"),
        "the provider's number is drawn:\n{text}"
    );
    // Every digit run on the screen is a figure of the books or the 2B file, worked by hand
    // above, or a number the table and the head already carry (GSTINs, document and voucher
    // numbers, dates, the period, the 2B and GSTR names, the tab keys and the key bar).
    let allowed = [
        // G2's figures and its explanation.
        "1,20,950.00",
        "1,18,000.00",
        "2,950.00",
        "2,500.00",
        "450.00",
        "1145",
        "0144",
        // The other three rows: G1 Kaveri KP/2231 (64,000 + 11,520), G3 Vardhaman VL/889
        // (12,000 + 1,080 + 1,080), G4 Rupa RP/5521 (68,000 + 12,240).
        "75,520.00",
        "14,160.00",
        "80,240.00",
        "2231",
        "889",
        "5521",
        // The 2B and return names, the tabs and the period.
        "2",
        "1",
        "3",
        "3B",
        "2026",
        "11",
        "08",
        "10",
        "05",
        "14",
        "17",
        "15",
        "12",
        // The digit runs of the GSTINs: the company 27ZZZZZ0000Z1ZQ and the suppliers
        // 29ZZZZZ0001Z1ZL, 29ZZZZZ0002Z1ZK, 27ZZZZZ0003Z1ZN, 24ZZZZZ0004Z1ZS.
        "0000",
        "0001",
        "0002",
        "0003",
        "0004",
    ];
    for run in digit_runs(&text) {
        assert!(
            allowed.contains(&run.as_str()) || run.len() <= 2 || run.starts_with("2026"),
            "{run:?} is not an engine figure:\n{text}"
        );
    }
}

#[test]
fn accepting_records_the_decision_and_changes_nothing() {
    let provider = Provider::default();
    let mut h = Harness::new(&provider);
    let _ = explained(&mut h);
    h.key(Key::A, Modifiers::CTRL);
    let text = h.settle_on("Explanation accepted. Nothing changed in the books.");
    assert!(!text.contains("Possible cause"), "{text}");
    let mut accepted = false;
    for _ in 0..1000 {
        accepted = h
            .explanation_log()
            .iter()
            .any(|k| matches!(k, AiActivityKind::DraftAccepted { voucher: None, .. }));
        if accepted {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(accepted, "{:?}", h.explanation_log());
}

#[test]
fn alt_d_rejects_and_esc_only_closes_the_card() {
    let provider = Provider::default();
    let mut h = Harness::new(&provider);
    let _ = explained(&mut h);
    h.key(Key::Escape, Modifiers::NONE);
    let text = h.frame(Vec::new());
    assert!(!text.contains("Possible cause"), "{text}");
    assert!(
        text.contains("Nilgiri Steel Traders"),
        "still on the screen:\n{text}"
    );
    h.key(Key::X, Modifiers::NONE);
    let _ = h.settle_on("Possible cause");
    h.key(Key::D, Modifiers::ALT);
    let _ = h.settle_on("Explanation dismissed. Nothing changed.");
    let mut rejected = false;
    for _ in 0..1000 {
        rejected = h
            .explanation_log()
            .iter()
            .any(|k| matches!(k, AiActivityKind::DraftRejected { .. }));
        if rejected {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(rejected);
}

#[test]
fn a_matched_record_offers_no_explain() {
    let provider = Provider::default();
    let mut h = Harness::new(&provider);
    let _ = h.settle_on("Kaveri Packaging Pvt Ltd");
    // G1 is selected first and matches the books.
    h.key(Key::X, Modifiers::NONE);
    let text = h.frame(Vec::new());
    assert!(
        text.contains("Explain is for a record whose value differs."),
        "{text}"
    );
    assert!(provider.sent.lock().unwrap().is_empty());
}
