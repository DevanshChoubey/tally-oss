//! A bill read by the user's cloud provider, one confirmed document at a time (round s21;
//! coordinator decision of 2026-11-27).
//!
//! On the cloud tier [`Api::read_bill_photo`] sends nothing: it returns
//! [`BillRead::NeedsConsent`] with a [`CloudBillConsent`] that names the provider, the endpoint
//! and the model, and shows exactly what would be sent. The person chooses one of two things:
//!
//! * **the read text** ([`CloudBillChoice::Text`]): the lines the local `ocrs` reader read from
//!   the photo, with every identifier redacted; the default whenever the local reader could read
//!   them;
//! * **the file itself** ([`CloudBillChoice::File`]), which cannot be redacted.
//!
//! [`Api::send_bill_to_cloud`] logs the consent (`CloudConsent { granted: true }`), sends, and
//! reads the reply back as OCR lines that each still need review; the bill reader then drafts
//! from them as it does from a local read. [`Api::decline_cloud_bill`] logs
//! `CloudConsent { granted: false }` and sends nothing. Nothing is sent before a consent is
//! logged, and a consent covers the one document it was shown for.

use ledgerly_assist::cloud::{
    BILL_PROMPT_TEMPLATE_VERSION, BillToSend, CloudClient, CloudProvider, media_type_of,
};
use ledgerly_assist::ocr::{OcrOutput, read_bill_for};
use ledgerly_assist::provider::{AiProvider, ProviderStatus};
use ledgerly_assist::redact::RedactionKind;
use ledgerly_assist::{AssistError, Proposal};
use ledgerly_core::{CancelToken, Outcome};
use ledgerly_model::{AiActivity, AiActivityKind, AiFeature};

use crate::ai_drafts::NewAiDraft;
use crate::ai_features::{AiGate, BillRead, confidence_of, own_gstins};
use crate::error::ApiError;
use crate::facade::Api;

/// What goes to the provider for one bill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudBillChoice {
    /// The lines the local reader read, redacted.
    Text,
    /// The file itself, unredacted.
    File,
}

/// The read text as it would be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudBillText {
    /// The text part of the request exactly as it would be sent: numbered lines, redacted.
    pub message: String,
    /// Each identifier replaced in it: what kind it is and the placeholder sent instead. The
    /// originals stay on this computer.
    pub redactions: Vec<(RedactionKind, String)>,
    /// The local reader's lines the message was built from.
    lines: OcrOutput,
}

/// The per-document confirmation: where the bill would go and what would be sent. Built without
/// reading the key or sending anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudBillConsent {
    /// The file name the log keeps.
    pub label: String,
    /// The request format the person chose in AI and privacy.
    pub format: CloudProvider,
    /// The full URL the request goes to.
    pub endpoint: String,
    /// The model the request names.
    pub model: String,
    /// The file's media type, `None` when it is none a provider takes.
    pub media_type: Option<&'static str>,
    /// The file's size in bytes.
    pub file_bytes: usize,
    /// Why the file cannot go to this provider; `None` when it can.
    pub file_refused: Option<String>,
    /// The read text, or why the local reader could not give it.
    pub text: Result<CloudBillText, String>,
    /// The choice selected when the confirmation opens: the read text whenever there is one,
    /// else the file; `None` when neither can be sent.
    pub default: Option<CloudBillChoice>,
    /// The SHA-256 of the file, as the log keeps it.
    pub input_hash: String,
    /// The file. It stays in memory and goes to the provider only on [`CloudBillChoice::File`].
    bytes: Vec<u8>,
}

impl CloudBillConsent {
    /// Whether `choice` can be sent.
    pub fn can_send(&self, choice: CloudBillChoice) -> bool {
        match choice {
            CloudBillChoice::Text => self.text.is_ok(),
            CloudBillChoice::File => self.file_refused.is_none(),
        }
    }
}

impl Api {
    /// The confirmation for sending `bytes` to the cloud provider `client`.
    pub(crate) fn cloud_bill_consent(
        &self,
        client: &CloudClient,
        bytes: &[u8],
        label: &str,
        input_hash: &str,
        cancel: &CancelToken,
    ) -> CloudBillConsent {
        let media_type = media_type_of(bytes);
        let file_refused = match media_type {
            Some(media_type) => client
                .preview_bill(&BillToSend::File { bytes, media_type })
                .err()
                .map(|e| reason_of(&e)),
            None => Some("the file is not a PNG, JPEG or PDF".to_owned()),
        };
        let text = self
            .local_lines(bytes, media_type, input_hash, cancel)
            .and_then(|lines| {
                client
                    .preview_bill(&BillToSend::Text { lines: &lines })
                    .map(|preview| CloudBillText {
                        message: preview.message,
                        redactions: preview
                            .redactions
                            .into_iter()
                            .map(|r| (r.kind, r.placeholder))
                            .collect(),
                        lines,
                    })
                    .map_err(|e| reason_of(&e))
            });
        let default = match (&text, &file_refused) {
            (Ok(_), _) => Some(CloudBillChoice::Text),
            (Err(_), None) => Some(CloudBillChoice::File),
            (Err(_), Some(_)) => None,
        };
        let config = client.config();
        CloudBillConsent {
            label: label.to_owned(),
            format: config.provider,
            endpoint: config.endpoint.clone(),
            model: config.model.clone(),
            media_type,
            file_bytes: bytes.len(),
            file_refused,
            text,
            default,
            input_hash: input_hash.to_owned(),
            bytes: bytes.to_vec(),
        }
    }

    /// The local reader's lines of a PNG, or why there are none.
    fn local_lines(
        &self,
        bytes: &[u8],
        media_type: Option<&str>,
        input_hash: &str,
        cancel: &CancelToken,
    ) -> Result<OcrOutput, String> {
        let Some(reader) = self.bill_ocr() else {
            return Err("the local text reader (ocrs) is not installed".to_owned());
        };
        match reader.status() {
            ProviderStatus::Ready => {}
            ProviderStatus::NotInstalled { reason } | ProviderStatus::NotConfigured { reason } => {
                return Err(reason);
            }
        }
        if media_type != Some("image/png") {
            return Err("the local text reader reads PNG images only".to_owned());
        }
        reader
            .read_png(bytes, input_hash, cancel)
            .map_err(|e| reason_of(&e))
    }

    /// Sends the one bill `consent` was shown for, as `choice`, after logging the consent; then
    /// drafts from the lines read back, every one of which still needs review. A draft is stored
    /// and waits in the review queue; a failed read is logged.
    ///
    /// Nothing is sent, and nothing logged, when the gate now refuses, when `choice` cannot be
    /// sent, or when the person cancelled first.
    ///
    /// # Errors
    /// [`ApiError`] when the books cannot be read or the log cannot be written.
    pub fn send_bill_to_cloud(
        &mut self,
        consent: &CloudBillConsent,
        choice: CloudBillChoice,
        cancel: &CancelToken,
    ) -> Result<BillRead, ApiError> {
        let info = match self.ai_gate(AiFeature::BillReading)? {
            AiGate::Ready(info) => info,
            refused @ (AiGate::NotChosen
            | AiGate::Off
            | AiGate::FeatureOff
            | AiGate::NotInstalled(_)
            | AiGate::NotConfigured(_)) => return Ok(BillRead::Refused(refused)),
        };
        let client = match self.assistant().map(AiProvider::cloud_bill_client) {
            Some(Ok(Some(client))) => client,
            Some(Ok(None)) | None => {
                return Ok(BillRead::Refused(AiGate::NotConfigured(
                    "the provider is no longer a cloud provider".to_owned(),
                )));
            }
            Some(Err(e)) => return Ok(BillRead::Refused(AiGate::NotConfigured(reason_of(&e)))),
        };
        let send = match what_to_send(consent, choice) {
            Ok(send) => send,
            Err(reason) => return Ok(BillRead::Refused(AiGate::NotConfigured(reason))),
        };
        if cancel.is_cancelled() {
            return Ok(BillRead::Cancelled);
        }
        let activity = |kind| AiActivity {
            feature: AiFeature::BillReading,
            provider: info.name.clone(),
            model_version: client.config().model.clone(),
            prompt_template_version: BILL_PROMPT_TEMPLATE_VERSION.to_owned(),
            input_label: consent.label.clone(),
            input_hash: consent.input_hash.clone(),
            kind,
        };
        self.record_ai_activity(activity(AiActivityKind::CloudConsent { granted: true }))?;
        let read = match client.read_bill(&send, &consent.input_hash, cancel) {
            Ok(outcome) => match self.books()? {
                Outcome::Value(books) => {
                    read_bill_for(&outcome.ocr, &books.masters, &own_gstins(&books))
                }
                Outcome::Unsupported(u) => Err(AssistError::Unsupported(u)),
            },
            Err(e) => Err(e),
        };
        match read {
            Ok(reading) => {
                let proposal = Proposal::VoucherDraft(Box::new(reading.draft));
                let confidence_permille = confidence_of(&proposal);
                let id = self.record_ai_draft(NewAiDraft {
                    feature: AiFeature::BillReading,
                    provider: info.name.clone(),
                    model_version: client.config().model.clone(),
                    prompt_template_version: BILL_PROMPT_TEMPLATE_VERSION.to_owned(),
                    input_label: consent.label.clone(),
                    input_hash: consent.input_hash.clone(),
                    proposal: proposal.clone(),
                    confidence_permille,
                })?;
                Ok(BillRead::Drafted {
                    id,
                    proposal,
                    rejected: reading.rejected,
                })
            }
            Err(AssistError::Cancelled) => {
                // The consent is logged and the request may have reached the provider, so the
                // log says why nothing came of it.
                self.record_ai_activity(activity(AiActivityKind::ReadFailed {
                    reason: "cancelled while the provider was reading; its answer was not kept"
                        .to_owned(),
                }))?;
                Ok(BillRead::Cancelled)
            }
            Err(e) => {
                let reason = e.to_string();
                self.record_ai_activity(activity(AiActivityKind::ReadFailed {
                    reason: reason.clone(),
                }))?;
                Ok(BillRead::Failed(reason))
            }
        }
    }

    /// Logs that the person refused to send the bill `consent` was shown for. Nothing is sent.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be written.
    pub fn decline_cloud_bill(&mut self, consent: &CloudBillConsent) -> Result<(), ApiError> {
        let provider = self
            .assistant()
            .map_or_else(|| "cloud".to_owned(), |a| a.info().name);
        self.record_ai_activity(AiActivity {
            feature: AiFeature::BillReading,
            provider,
            model_version: consent.model.clone(),
            prompt_template_version: BILL_PROMPT_TEMPLATE_VERSION.to_owned(),
            input_label: consent.label.clone(),
            input_hash: consent.input_hash.clone(),
            kind: AiActivityKind::CloudConsent { granted: false },
        })
    }
}

/// What `choice` sends for `consent`, or why it cannot be sent.
fn what_to_send(
    consent: &CloudBillConsent,
    choice: CloudBillChoice,
) -> Result<BillToSend<'_>, String> {
    match (choice, &consent.text, consent.media_type) {
        (CloudBillChoice::Text, Ok(text), _) => Ok(BillToSend::Text { lines: &text.lines }),
        (CloudBillChoice::Text, Err(reason), _) => Err(reason.clone()),
        (CloudBillChoice::File, _, Some(media_type)) if consent.file_refused.is_none() => {
            Ok(BillToSend::File {
                bytes: &consent.bytes,
                media_type,
            })
        }
        (CloudBillChoice::File, _, _) => Err(consent
            .file_refused
            .clone()
            .unwrap_or_else(|| "the file is not a PNG, JPEG or PDF".to_owned())),
    }
}

/// An error's reason in the person's words.
fn reason_of(e: &AssistError) -> String {
    match e {
        AssistError::Unsupported(u) => u.reason.clone(),
        AssistError::Output { .. }
        | AssistError::Network { .. }
        | AssistError::Key { .. }
        | AssistError::Cancelled
        | AssistError::Disabled => e.to_string(),
    }
}
