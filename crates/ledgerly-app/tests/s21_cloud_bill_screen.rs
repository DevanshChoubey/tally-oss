//! Round s21: on the cloud tier the bill photo screen asks before a bill leaves this computer
//! (mock states `ai.purchase-bill.cloud-send`, `.cloud-reading` and `.cloud-declined`;
//! coordinator decision 2026-11-27). The confirmation names the format, the URL and the model,
//! shows the redacted text exactly as it would be sent, and offers the image instead; Enter sends
//! the chosen one, Esc sends nothing. No test opens a connection: the transport is a recording
//! double that answers as the provider would.
//!
//! Provenance (derived). The stand-in bill and its five recorded lines are `s21_bill_review`'s.
//! The Messages URL and the bill model `claude-sonnet-5-5` are the defaults pinned by
//! `ledgerly-api`'s `s21_cloud_provider`; the format's name is AI and privacy's
//! (`ai.settings.cloud.format_messages`). The reply envelope is Anthropic's documented Messages
//! shape, read 2026-11-28 at platform.claude.com/docs/en/api/messages.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap, panic and index"
)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui::epaint::{ClippedShape, Shape};
use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{
    AiActivityKind, AiTier, Api, ApiError, AssistError, BillOcr, CloudRequest, CloudResponse,
    CloudSettings, CloudTransport, Command, CommandResult, KEY_SERVICE, MemoryVault, OCRS_VERSION,
    OcrLine, OcrOutput, ProviderInfo, ProviderPlace, ProviderStatus,
};
use ledgerly_app::screens::purchase_bill::PurchaseBillScreen;
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    CancelToken, Clock, CompanyId, GroupId, LedgerId, Outcome, Paise, SignedAmount, StateCode,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, Company, EntityKind, Features, Ledger, NegativeStockPolicy, ReservedGroup,
};
use time::macros::{date, datetime};

fn group(kind: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

fn ledger(id: u64, name: &str, kind: ReservedGroup) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id: LedgerId(id),
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group(kind)),
        opening: SignedAmount::dr(Paise::new(100_000_000)),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn committed(out: Result<Outcome<CommandResult>, ApiError>) {
    match out {
        Ok(Outcome::Value(_)) => {}
        other => panic!("expected a committed value, got {other:?}"),
    }
}

/// A stand-in bill photo: a small white PNG written under the test's temporary directory.
fn bill_png(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let img = image::RgbImage::from_pixel(56, 76, image::Rgb([250, 247, 240]));
    img.save(&path).unwrap();
    path
}

fn line(text: &str, top: u32) -> OcrLine {
    OcrLine {
        page: 1,
        text: text.to_owned(),
        bbox: [3, top, 40, 2],
        confidence_permille: ledgerly_api::NEEDS_REVIEW_PERMILLE,
        tilt_permille: None,
    }
}

/// The local reader: the five lines of the stand-in bill.
#[derive(Debug)]
struct Reader;

impl BillOcr for Reader {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: "ocrs".to_owned(),
            version: OCRS_VERSION.to_owned(),
            place: ProviderPlace::ThisComputer,
        }
    }
    fn status(&self) -> ProviderStatus {
        ProviderStatus::Ready
    }
    fn read_png(
        &self,
        _png: &[u8],
        sha256: &str,
        _cancel: &CancelToken,
    ) -> Result<OcrOutput, AssistError> {
        Ok(OcrOutput {
            doc_hash: sha256.to_owned(),
            lines: vec![
                line("Supplier: Rupa Polymers", 10),
                line("Invoice No: RP/5521", 16),
                line("Date: 17/11/2026", 20),
                line("Taxable Value 68,000.00", 50),
                line("Total 68,000.00", 60),
            ],
        })
    }
}

/// The provider's answer for those lines, each citing the line it copied, in the Messages
/// envelope (`\"` inside the JSON string that carries the answer).
const REPLY: &str = r#"{"content":[{"type":"text","text":"{\"BillLines\":[{\"text\":\"Supplier Rupa Polymers\",\"from\":[1]},{\"text\":\"Invoice No RP/5521\",\"from\":[2]},{\"text\":\"Date 17/11/2026\",\"from\":[3]},{\"text\":\"Taxable Value 68,000.00\",\"from\":[4]},{\"text\":\"Total 68,000.00\",\"from\":[5]}]}"}]}"#;

/// Records each request and answers [`REPLY`].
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

/// Books on the cloud tier with the Messages format, a fictional key, the local reader and the
/// recording provider.
fn api(name: &str, provider: &Provider) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let company = Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Fictional Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(29).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    };
    let mut api = Api::create(
        &path,
        &company,
        Clock::Fixed(datetime!(2026-11-21 10:00 UTC)),
    )
    .unwrap();
    committed(api.execute(Command::CreateLedger(ledger(
        4,
        "Purchases",
        ReservedGroup::PurchaseAccounts,
    ))));
    let mut supplier = ledger(5, "Rupa Polymers", ReservedGroup::SundryCreditors);
    supplier.party = Some(ledgerly_model::PartyDetails {
        registration: ledgerly_model::RegistrationType::Unregistered,
        gstin: None,
        pan: None,
        state: Some(StateCode::new(29).unwrap()),
        address: Address::default(),
        price_level: None,
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    committed(api.execute(Command::CreateLedger(supplier)));
    api.attach_key_vault(Box::new(MemoryVault::with_key(
        KEY_SERVICE,
        "company-1-Fictional Traders",
        "fictional-key-cloud-screen-s21",
    )));
    let settings = CloudSettings {
        format: Some("messages".to_owned()),
        ..CloudSettings::default()
    };
    assert_eq!(
        api.set_cloud_settings(&settings).unwrap(),
        Outcome::Value(())
    );
    assert_eq!(api.set_ai_tier(AiTier::Cloud).unwrap(), Outcome::Value(()));
    api.attach_bill_ocr(Arc::new(Reader));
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
    ctx: egui::Context,
    screen: PurchaseBillScreen,
    app: AppCtx,
}

impl Harness {
    fn new(api: Api) -> Self {
        ledgerly_app::release::set_ai_enabled(true);
        ledgerly_app::shell::navigate::set_clock_override(date!(2026 - 11 - 21), 15);
        Self {
            ctx: egui::Context::default(),
            screen: PurchaseBillScreen::default(),
            app: AppCtx {
                api: Some(ApiWorker::spawn(api).unwrap()),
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
                    egui::vec2(1280.0, 1000.0),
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
        for _ in 0..2000 {
            if text.contains(wanted) {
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

    /// Types the path into the file field and reads it with Enter.
    fn read_file(&mut self, path: &Path) {
        let _ = self.settle_on("Read a bill");
        let _ = self.frame(vec![Event::Text(path.display().to_string())]);
        self.key(Key::Enter);
    }

    fn activity(&self) -> Vec<AiActivityKind> {
        let mut ticket = self.app.api.as_ref().unwrap().run(|api: &mut Api| {
            api.ai_activity()
                .unwrap()
                .into_iter()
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

#[test]
fn reading_on_the_cloud_tier_opens_the_confirmation_and_sends_nothing() {
    let path = bill_png("s21-cloud-screen-ask.png");
    let provider = Provider::default();
    let mut h = Harness::new(api("s21-cloud-screen-ask.ledgerly", &provider));
    h.read_file(&path);
    let text = h.settle_on("Send this bill to your cloud provider?");
    for wanted in [
        "Messages (Anthropic API)",
        "https://api.anthropic.com/v1/messages",
        "claude-sonnet-5-5",
        "The text read on this computer, identifiers replaced (default)",
        "L1: Supplier: Rupa Polymers",
        "L5: Total 68,000.00",
        "The image itself",
        "It cannot be redacted: everything printed on it is sent.",
        "s21-cloud-screen-ask.png is waiting for your answer. Nothing has been sent.",
    ] {
        assert!(text.contains(wanted), "{wanted:?} not drawn:\n{text}");
    }
    assert!(provider.sent.lock().unwrap().is_empty(), "nothing was sent");
    assert_eq!(h.activity(), Vec::<AiActivityKind>::new());
}

#[test]
fn enter_sends_the_read_text_and_the_reply_becomes_a_draft_to_review() {
    let path = bill_png("s21-cloud-screen-send.png");
    let provider = Provider::default();
    let mut h = Harness::new(api("s21-cloud-screen-send.ledgerly", &provider));
    h.read_file(&path);
    let _ = h.settle_on("Send this bill to your cloud provider?");
    h.key(Key::Enter);
    let text = h.settle_on("Draft purchase");
    assert!(text.contains("needs review"), "{text}");
    let sent = provider.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].body.contains("L1: Supplier: Rupa Polymers"));
    assert!(!sent[0].body.contains("base64"), "the image stayed here");
    assert_eq!(
        h.activity()[0],
        AiActivityKind::CloudConsent { granted: true }
    );
}

#[test]
fn down_then_enter_sends_the_image_instead() {
    let path = bill_png("s21-cloud-screen-file.png");
    let provider = Provider::default();
    let mut h = Harness::new(api("s21-cloud-screen-file.ledgerly", &provider));
    h.read_file(&path);
    let _ = h.settle_on("Send this bill to your cloud provider?");
    h.key(Key::ArrowDown);
    h.key(Key::Enter);
    // The reply cites numbered lines, which an image has not got: the read fails, logged.
    let _ = h.settle_on("Could not read");
    let sent = provider.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert!(
        sent[0].body.contains("\"type\":\"image\""),
        "{}",
        sent[0].body
    );
}

#[test]
fn esc_sends_nothing_and_logs_the_refusal() {
    let path = bill_png("s21-cloud-screen-esc.png");
    let provider = Provider::default();
    let mut h = Harness::new(api("s21-cloud-screen-esc.ledgerly", &provider));
    h.read_file(&path);
    let _ = h.settle_on("Send this bill to your cloud provider?");
    h.key(Key::Escape);
    let text = h.settle_on("Not sent. Nothing left this computer.");
    assert!(
        !text.contains("Send this bill to your cloud provider?"),
        "{text}"
    );
    assert!(provider.sent.lock().unwrap().is_empty());
    let mut kinds = h.activity();
    for _ in 0..500 {
        if !kinds.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
        kinds = h.activity();
    }
    assert_eq!(kinds, vec![AiActivityKind::CloudConsent { granted: false }]);
}

/// Says when a request reaches it, holds it until released, then answers [`REPLY`].
#[derive(Clone)]
struct Held {
    entered: std::sync::mpsc::Sender<()>,
    release: Arc<Mutex<std::sync::mpsc::Receiver<()>>>,
}

impl CloudTransport for Held {
    fn post(&self, _request: &CloudRequest) -> Result<CloudResponse, AssistError> {
        let _told = self.entered.send(());
        let _released = self.release.lock().unwrap().recv();
        Ok(CloudResponse {
            status: 200,
            body: REPLY.to_owned(),
        })
    }
}

#[test]
fn esc_while_the_provider_reads_keeps_no_answer_that_arrives_later() {
    let path = bill_png("s21-cloud-screen-late.png");
    let mut api = api("s21-cloud-screen-late.ledgerly", &Provider::default());
    let (release, held) = std::sync::mpsc::channel();
    let (entered, reached) = std::sync::mpsc::channel();
    api.attach_cloud_transport(Box::new(Held {
        entered,
        release: Arc::new(Mutex::new(held)),
    }))
    .unwrap();
    let mut h = Harness::new(api);
    h.read_file(&path);
    let _ = h.settle_on("Send this bill to your cloud provider?");
    h.key(Key::Enter);
    let _ = h.settle_on("Reading with your cloud provider");
    // Esc before the worker sends anything is the earlier test's case; this one presses it while
    // the request is with the provider.
    reached.recv_timeout(Duration::from_secs(60)).unwrap();
    h.key(Key::Escape);
    release.send(()).unwrap();
    let text = h.settle_on("Reading cancelled. Nothing was kept.");
    assert!(!text.contains("Draft purchase"), "{text}");
    let mut kinds = h.activity();
    for _ in 0..500 {
        if kinds.len() >= 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
        kinds = h.activity();
    }
    assert_eq!(kinds[0], AiActivityKind::CloudConsent { granted: true });
    assert!(
        matches!(&kinds[1], AiActivityKind::ReadFailed { reason } if reason.contains("not kept")),
        "{kinds:?}"
    );
    assert_eq!(kinds.len(), 2, "no draft stored: {kinds:?}");
}
