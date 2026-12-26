//! Round s21: on the cloud tier a bill goes to the user's provider only after the person confirms
//! that one document (coordinator decision of 2026-11-27): the confirmation names the provider
//! and shows what would be sent; the read text (redacted) is the default when the local reader
//! read it; the reply comes back as lines that each still need review. No test opens a
//! connection: the transport is a recording double that answers as the provider would.
//!
//! Provenance (derived). The bill lines are the five of `s21_local_ocr`, at the needs-review
//! confidence ocrs gives; "Total 68,000.00" is 6,800,000 paise. The Messages envelope
//! `{"content":[{"type":"text","text":...}]}` is Anthropic's documented reply shape, read
//! 2026-11-28 at platform.claude.com/docs/en/api/messages. The bill model `claude-sonnet-5-5` is
//! the owner's default for bill reading (2026-11-27).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap, panic and index"
)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ledgerly_api::{
    AiActivityKind, AiFeature, AiTier, Api, ApiError, BillOcr, BillRead, CloudBillChoice,
    CloudRequest, CloudResponse, CloudSettings, CloudTransport, Command, CommandResult,
    KEY_SERVICE, MemoryVault, OCRS_VERSION, OcrLine, OcrOutput, Proposal, ProviderInfo,
    ProviderPlace, ProviderStatus,
};
use ledgerly_assist::AssistError;
use ledgerly_assist::cloud::CloudProvider;
use ledgerly_assist::review::{DraftField, NEEDS_REVIEW_PERMILLE, needs_review};
use ledgerly_core::{
    CancelToken, Clock, CompanyId, GroupId, LedgerId, Outcome, Paise, SignedAmount, StateCode,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, Company, EntityKind, Features, Ledger, NegativeStockPolicy, ReservedGroup,
};
use serde_json::json;
use time::macros::{date, datetime};

const KEY: &str = "fictional-key-cloud-bill-s21";
const ACCOUNT: &str = "company-1-Fictional Traders";
/// A PNG signature and stand-in pixels: the recorded reader never decodes them.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfictional bill pixels";
const GSTIN: &str = "29ABCDE1234F1ZW";

fn line(text: &str, top: u32) -> OcrLine {
    OcrLine {
        page: 1,
        text: text.to_owned(),
        bbox: [40, top, 400, 18],
        confidence_permille: NEEDS_REVIEW_PERMILLE,
        tilt_permille: None,
    }
}

fn bill(hash: &str) -> OcrOutput {
    OcrOutput {
        doc_hash: hash.to_owned(),
        lines: vec![
            line("Supplier: Rupa Polymers", 20),
            line(&format!("GSTIN: {GSTIN}"), 40),
            line("Invoice No: RP/5521", 60),
            line("Date: 17/11/2026", 80),
            line("Total 68,000.00", 360),
        ],
    }
}

/// The provider's answer for that bill, citing the numbered lines it copied.
const ANSWER: &str = r#"{"BillLines": [
 {"text": "Supplier Rupa Polymers", "from": [1]},
 {"text": "GSTIN [GSTIN_1]", "from": [2]},
 {"text": "Invoice No RP/5521", "from": [3]},
 {"text": "Date 17/11/2026", "from": [4]},
 {"text": "Total 68,000.00", "from": [5]}]}"#;

/// Records each request and answers with the Messages envelope around [`ANSWER`].
#[derive(Clone, Default)]
struct Provider {
    sent: Arc<Mutex<Vec<CloudRequest>>>,
}

impl CloudTransport for Provider {
    fn post(&self, request: &CloudRequest) -> Result<CloudResponse, AssistError> {
        self.sent.lock().unwrap().push(request.clone());
        Ok(CloudResponse {
            status: 200,
            body: json!({"content": [{"type": "text", "text": ANSWER}]}).to_string(),
        })
    }
}

/// A local reader that answers with [`bill`] and counts its reads.
#[derive(Debug)]
struct Reader {
    status: ProviderStatus,
    reads: AtomicUsize,
}

impl BillOcr for Reader {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: "ocrs".to_owned(),
            version: OCRS_VERSION.to_owned(),
            place: ProviderPlace::ThisComputer,
        }
    }
    fn status(&self) -> ProviderStatus {
        self.status.clone()
    }
    fn read_png(
        &self,
        _png: &[u8],
        sha256: &str,
        _cancel: &CancelToken,
    ) -> Result<OcrOutput, AssistError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(bill(sha256))
    }
}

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

/// Books on the cloud tier with the Messages format, the key saved, and `local` as the local
/// reader when given.
fn cloud_books(name: &str, local: Option<Arc<Reader>>) -> (Api, Provider) {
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
    for l in [
        ledger(1, "Cash", ReservedGroup::CashInHand),
        ledger(4, "Purchases", ReservedGroup::PurchaseAccounts),
    ] {
        committed(api.execute(Command::CreateLedger(l)));
    }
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
    api.attach_key_vault(Box::new(MemoryVault::with_key(KEY_SERVICE, ACCOUNT, KEY)));
    let settings = CloudSettings {
        format: Some("messages".to_owned()),
        ..CloudSettings::default()
    };
    assert_eq!(
        api.set_cloud_settings(&settings).unwrap(),
        Outcome::Value(())
    );
    assert_eq!(api.set_ai_tier(AiTier::Cloud).unwrap(), Outcome::Value(()));
    if let Some(local) = local {
        api.attach_bill_ocr(local);
    }
    let provider = Provider::default();
    let Outcome::Value(cloud) = api.cloud_assistant(Box::new(provider.clone())).unwrap() else {
        panic!("a cloud assistant");
    };
    api.attach_assistant(Box::new(cloud));
    (api, provider)
}

fn ready_reader() -> Arc<Reader> {
    Arc::new(Reader {
        status: ProviderStatus::Ready,
        reads: AtomicUsize::new(0),
    })
}

fn consent_kinds(api: &Api) -> Vec<AiActivityKind> {
    api.ai_activity()
        .unwrap()
        .into_iter()
        .map(|e| e.activity.kind)
        .collect()
}

#[test]
fn reading_on_the_cloud_tier_sends_nothing_and_asks_for_this_one_document() {
    let reader = ready_reader();
    let (mut api, provider) = cloud_books("s21-cloud-bill-ask.ledgerly", Some(reader.clone()));
    let BillRead::NeedsConsent(consent) = api
        .read_bill_photo(PNG, "IMG_2041.png", &CancelToken::new())
        .unwrap()
    else {
        panic!("the cloud tier asks first");
    };
    assert!(provider.sent.lock().unwrap().is_empty(), "nothing was sent");
    assert!(consent_kinds(&api).is_empty(), "nothing was logged");
    assert_eq!(consent.format, CloudProvider::Anthropic);
    assert_eq!(consent.endpoint, "https://api.anthropic.com/v1/messages");
    assert_eq!(consent.model, "claude-sonnet-5-5");
    assert_eq!(consent.media_type, Some("image/png"));
    assert_eq!(consent.file_bytes, PNG.len());
    assert_eq!(consent.file_refused, None);
    // The local reader read the photo for the preview; its text is the default.
    assert_eq!(reader.reads.load(Ordering::SeqCst), 1);
    assert_eq!(consent.default, Some(CloudBillChoice::Text));
    let text = consent.text.as_ref().unwrap();
    assert!(
        text.message.contains("L2: GSTIN: [GSTIN_1]"),
        "{}",
        text.message
    );
    assert!(!text.message.contains(GSTIN));
    assert_eq!(text.redactions.len(), 1);
    assert_eq!(text.redactions[0].1, "[GSTIN_1]");
}

#[test]
fn without_the_local_reader_the_file_is_the_only_choice() {
    let (mut api, provider) = cloud_books("s21-cloud-bill-file.ledgerly", None);
    let BillRead::NeedsConsent(consent) = api
        .read_bill_photo(PNG, "IMG_2041.png", &CancelToken::new())
        .unwrap()
    else {
        panic!("the cloud tier asks first");
    };
    assert!(consent.text.is_err());
    assert_eq!(consent.default, Some(CloudBillChoice::File));
    assert!(!consent.can_send(CloudBillChoice::Text));
    assert!(consent.can_send(CloudBillChoice::File));
    assert!(provider.sent.lock().unwrap().is_empty());
}

#[test]
fn sending_the_text_logs_the_consent_sends_once_and_drafts_values_that_need_review() {
    let (mut api, provider) = cloud_books("s21-cloud-bill-send.ledgerly", Some(ready_reader()));
    let BillRead::NeedsConsent(consent) = api
        .read_bill_photo(PNG, "IMG_2041.png", &CancelToken::new())
        .unwrap()
    else {
        panic!("the cloud tier asks first");
    };
    let BillRead::Drafted { id, proposal, .. } = api
        .send_bill_to_cloud(&consent, CloudBillChoice::Text, &CancelToken::new())
        .unwrap()
    else {
        panic!("a draft from the reply");
    };
    let sent = provider.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert!(!sent[0].body.contains(GSTIN), "the GSTIN left redacted");
    assert!(
        !sent[0].body.contains("base64"),
        "the text path sends no file"
    );
    let Proposal::VoucherDraft(draft) = proposal else {
        panic!("a voucher draft");
    };
    assert_eq!(
        draft.document_total.as_ref().unwrap().value,
        Paise::new(6_800_000)
    );
    let fields = needs_review(&draft);
    assert!(fields.contains(&DraftField::DocumentTotal), "{fields:?}");
    let log = api.ai_activity().unwrap();
    assert_eq!(
        log[0].activity.kind,
        AiActivityKind::CloudConsent { granted: true }
    );
    assert_eq!(log[0].activity.input_label, "IMG_2041.png");
    assert_eq!(log[0].activity.input_hash, consent.input_hash);
    let draft_entry = log.iter().find(|e| e.seq == id).unwrap();
    assert_eq!(draft_entry.activity.feature, AiFeature::BillReading);
    assert_eq!(draft_entry.activity.model_version, "claude-sonnet-5-5");
    assert_eq!(
        draft_entry.activity.prompt_template_version,
        "cloud-bill-v1"
    );
}

#[test]
fn sending_the_file_sends_the_image_block() {
    let (mut api, provider) = cloud_books("s21-cloud-bill-send-file.ledgerly", None);
    let BillRead::NeedsConsent(consent) = api
        .read_bill_photo(PNG, "IMG_2041.png", &CancelToken::new())
        .unwrap()
    else {
        panic!("the cloud tier asks first");
    };
    // The reply cites lines, which an image path does not have: it is refused and logged.
    let read = api
        .send_bill_to_cloud(&consent, CloudBillChoice::File, &CancelToken::new())
        .unwrap();
    assert!(matches!(read, BillRead::Failed(_)), "{read:?}");
    let sent = provider.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert!(
        sent[0].body.contains("\"type\":\"image\""),
        "{}",
        sent[0].body
    );
    let kinds = consent_kinds(&api);
    assert_eq!(kinds[0], AiActivityKind::CloudConsent { granted: true });
    assert!(matches!(kinds[1], AiActivityKind::ReadFailed { .. }));
}

#[test]
fn refusing_logs_the_refusal_and_sends_nothing() {
    let (mut api, provider) = cloud_books("s21-cloud-bill-refuse.ledgerly", Some(ready_reader()));
    let BillRead::NeedsConsent(consent) = api
        .read_bill_photo(PNG, "IMG_2041.png", &CancelToken::new())
        .unwrap()
    else {
        panic!("the cloud tier asks first");
    };
    api.decline_cloud_bill(&consent).unwrap();
    assert!(provider.sent.lock().unwrap().is_empty());
    assert_eq!(
        consent_kinds(&api),
        vec![AiActivityKind::CloudConsent { granted: false }]
    );
}

#[test]
fn a_choice_that_cannot_be_sent_or_a_cancel_sends_and_logs_nothing() {
    let (mut api, provider) = cloud_books("s21-cloud-bill-none.ledgerly", None);
    let BillRead::NeedsConsent(consent) = api
        .read_bill_photo(PNG, "IMG_2041.png", &CancelToken::new())
        .unwrap()
    else {
        panic!("the cloud tier asks first");
    };
    let read = api
        .send_bill_to_cloud(&consent, CloudBillChoice::Text, &CancelToken::new())
        .unwrap();
    assert!(matches!(read, BillRead::Refused(_)), "{read:?}");
    let cancel = CancelToken::new();
    cancel.cancel();
    let read = api
        .send_bill_to_cloud(&consent, CloudBillChoice::File, &cancel)
        .unwrap();
    assert_eq!(read, BillRead::Cancelled);
    assert!(provider.sent.lock().unwrap().is_empty());
    assert_eq!(consent_kinds(&api), Vec::<AiActivityKind>::new());
}

#[test]
fn an_attached_transport_serves_the_cloud_tier_only_and_follows_the_tier() {
    // The app attaches its HTTPS transport when a company opens; the API attaches the cloud
    // provider whenever the tier is the cloud tier, and takes it away when the tier changes.
    let (mut api, _attached) = cloud_books("s21-cloud-bill-transport.ledgerly", None);
    assert_eq!(api.set_ai_tier(AiTier::Local).unwrap(), Outcome::Value(()));
    let provider = Provider::default();
    api.attach_cloud_transport(Box::new(provider.clone()))
        .unwrap();
    assert!(
        !api.assistant_attached(),
        "the local tier sends nothing to the cloud"
    );
    assert_eq!(api.set_ai_tier(AiTier::Cloud).unwrap(), Outcome::Value(()));
    assert!(api.assistant_attached());
    let read = api
        .read_bill_photo(PNG, "IMG_2041.png", &CancelToken::new())
        .unwrap();
    assert!(matches!(read, BillRead::NeedsConsent(_)), "{read:?}");
    assert_eq!(api.set_ai_tier(AiTier::Local).unwrap(), Outcome::Value(()));
    assert!(!api.assistant_attached());
    assert!(provider.sent.lock().unwrap().is_empty());
}

/// Esc pressed while the request is with the provider: the token is cancelled during the post,
/// as the screen cancels it, and the provider's answer then arrives.
struct CancelledInFlight(CancelToken);

impl CloudTransport for CancelledInFlight {
    fn post(&self, _request: &CloudRequest) -> Result<CloudResponse, AssistError> {
        self.0.cancel();
        Ok(CloudResponse {
            status: 200,
            body: json!({"content": [{"type": "text", "text": ANSWER}]}).to_string(),
        })
    }
}

#[test]
fn an_answer_that_arrives_after_a_cancel_is_not_kept_and_the_log_says_so() {
    let (mut api, _unused) = cloud_books("s21-cloud-bill-late.ledgerly", Some(ready_reader()));
    let cancel = CancelToken::new();
    let Outcome::Value(cloud) = api
        .cloud_assistant(Box::new(CancelledInFlight(cancel.clone())))
        .unwrap()
    else {
        panic!("a cloud assistant");
    };
    api.attach_assistant(Box::new(cloud));
    let BillRead::NeedsConsent(consent) = api
        .read_bill_photo(PNG, "IMG_2041.png", &CancelToken::new())
        .unwrap()
    else {
        panic!("the cloud tier asks first");
    };
    let read = api
        .send_bill_to_cloud(&consent, CloudBillChoice::Text, &cancel)
        .unwrap();
    assert_eq!(read, BillRead::Cancelled);
    assert!(api.ai_drafts().unwrap().is_empty(), "no draft was kept");
    let kinds = consent_kinds(&api);
    assert_eq!(kinds.len(), 2, "{kinds:?}");
    assert_eq!(kinds[0], AiActivityKind::CloudConsent { granted: true });
    let AiActivityKind::ReadFailed { reason } = &kinds[1] else {
        panic!("the late answer is logged: {kinds:?}");
    };
    assert!(reason.contains("not kept"), "{reason}");
}
