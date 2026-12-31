//! The assistant's features through one gate (round s21, plan round C; spec 6.8).
//!
//! [`Api::ai_gate`] decides whether a feature may run now: the company's tier, the feature's
//! switch, and the provider's own status. The provider is the one attached for the session
//! ([`Api::attach_assistant`]); else, for bill reading on the local tier, the attached `ocrs`
//! reader ([`Api::attach_bill_ocr`]); else the local model at the chosen file, which this build
//! cannot run. Every feature screen asks the gate first and shows its refusal as a typed state.
//!
//! A read that runs is always logged: a draft as `DraftStored` (it then waits in the review
//! queue), a failure as `ReadFailed`. A refused read runs nothing and logs nothing.

use std::collections::BTreeMap;

use ledgerly_assist::bill_file::{BillFileError, PageContent, PageTurn, open_bill, read_turned};
use ledgerly_assist::cloud::media_type_of;
use ledgerly_assist::nl_entry::MasterLedger;
use ledgerly_assist::ocr::{OcrLine, OcrOutput, OcrReading, RejectedField, read_bill_on};
use ledgerly_assist::provider::{AiProvider, ProviderInfo, ProviderPlace, ProviderStatus};
use ledgerly_assist::{AssistError, Proposal};
use ledgerly_core::{CancelToken, EventSeq, Outcome};
use ledgerly_model::{AiActivity, AiActivityKind, AiFeature};
use sha2::{Digest, Sha256};

use crate::ai::AiTier;
use crate::ai_cloud_bill::CloudBillConsent;
use crate::ai_drafts::NewAiDraft;
use crate::ai_purchase::EarlierRead;
use crate::error::ApiError;
use crate::facade::Api;

/// The prompt template version the plain-words reader records.
const WORDS_TEMPLATE: &str = ledgerly_assist::nl_entry::PROMPT_TEMPLATE_VERSION;

/// The version the bill reader records in place of a prompt template: OCR lines are read by
/// `ledgerly_assist::ocr::read_bill`, a fixed rule set, not a prompt.
const BILL_READER: &str = "ocr/1";

/// Who the log names for a PDF read from its own words, and the version it gives: no model ran.
const PDF_READER: &str = "PDF text layer";
const NO_MODEL: &str = "no model ran";

/// What reading a bill photo gave.
#[derive(Debug, Clone, PartialEq)]
pub enum BillRead {
    /// A purchase draft, stored and waiting for the person's decision.
    Drafted {
        /// The stored draft's id.
        id: EventSeq,
        /// The draft as read.
        proposal: Proposal,
        /// Fields found on the bill but not used, and why.
        rejected: Vec<RejectedField>,
    },
    /// The gate refused; nothing ran and nothing was logged.
    Refused(AiGate),
    /// The provider or the reader could not read the photo; logged as a failed read.
    Failed(String),
    /// The provider is the user's cloud provider: nothing is sent until the person confirms
    /// this one document ([`Api::send_bill_to_cloud`]) or refuses it
    /// ([`Api::decline_cloud_bill`]). Nothing ran and nothing was logged.
    NeedsConsent(Box<CloudBillConsent>),
    /// The person cancelled the read before the provider ran: nothing ran, nothing is stored and
    /// nothing is logged. A cancel that comes later is the provider's to honour; a draft read
    /// in full is stored and waits in the review queue.
    Cancelled,
    /// The very same file was read before: its draft still waits, or became a voucher. Nothing ran
    /// and nothing was logged; [`Api::read_bill_again`] reads it all the same.
    ReadBefore(EarlierRead),
}

/// Whether a feature may run now, and if not, why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiGate {
    /// It may run, with this provider.
    Ready(ProviderInfo),
    /// No AI tier is chosen for the company.
    NotChosen,
    /// AI is off for the company.
    Off,
    /// The feature is switched off in AI and privacy.
    FeatureOff,
    /// No model or runtime is installed; the text says what is missing.
    NotInstalled(String),
    /// The provider is not set up; the text says what is missing.
    NotConfigured(String),
}

/// What reading a sentence gave.
#[derive(Debug, Clone, PartialEq)]
pub enum WordsRead {
    /// A draft, stored and waiting for the person's decision.
    Drafted {
        /// The stored draft's id.
        id: EventSeq,
        /// The draft as read.
        proposal: Proposal,
    },
    /// The gate refused; nothing ran and nothing was logged.
    Refused(AiGate),
    /// The provider ran and could not read the sentence; logged as a failed read.
    Failed(String),
}

/// What of a file is a PDF's own words.
enum OwnWords {
    /// Every page: nothing in the file is a picture.
    All,
    /// All but these pages, which are pictures.
    Except(Vec<u32>),
    /// It is a photo, or does not open.
    NotAPdf,
}

fn own_words(bytes: &[u8], cancel: &CancelToken) -> OwnWords {
    if media_type_of(bytes) != Some("application/pdf") {
        return OwnWords::NotAPdf;
    }
    let Ok(pages) = open_bill(bytes, cancel) else {
        return OwnWords::NotAPdf;
    };
    let pictures: Vec<u32> = pages
        .iter()
        .filter(|p| matches!(p.content, PageContent::Picture { .. }))
        .map(|p| p.number)
        .collect();
    if pictures.is_empty() {
        OwnWords::All
    } else {
        OwnWords::Except(pictures)
    }
}

/// Why a PDF with pages that are pictures is not read without the OCR reader: a draft from the
/// other pages would pass for the whole bill.
fn pages_need_ocr(pages: &[u32], reason: &str) -> String {
    let numbers: Vec<String> = pages.iter().map(ToString::to_string).collect();
    let which = if numbers.len() == 1 {
        format!("page {} is a picture", numbers.join(", "))
    } else {
        format!("pages {} are pictures", numbers.join(", "))
    };
    format!(
        "{which}, which only the OCR reader can read, so nothing of the file was read; {reason}"
    )
}

/// The lines of a bill's file: a PDF's own words, and what `read_png` reads of every picture,
/// turned the way it reads ([`read_turned`]); with them, the pages so turned. A file that is no PNG, JPEG or PDF, or a PNG that does not open,
/// goes to `read_png` as it is: it is the reader's to refuse.
pub(crate) fn lines_of(
    read_png: impl Fn(&[u8]) -> Result<OcrOutput, AssistError>,
    bytes: &[u8],
    sha256: &str,
    cancel: &CancelToken,
) -> Result<(OcrOutput, BTreeMap<u32, PageTurn>), AssistError> {
    let kind = media_type_of(bytes);
    let pages = match open_bill(bytes, cancel) {
        Ok(pages) => pages,
        Err(BillFileError::Cancelled) => return Err(AssistError::Cancelled),
        Err(_) if kind.is_none() || kind == Some("image/png") => {
            return Ok((read_png(bytes)?, BTreeMap::new()));
        }
        Err(e) => return Err(e.into()),
    };
    let mut lines = Vec::new();
    let mut turns = BTreeMap::new();
    for page in pages {
        if cancel.is_cancelled() {
            return Err(AssistError::Cancelled);
        }
        match page.content {
            PageContent::Text(words) => lines.extend(words),
            PageContent::Picture { png } => {
                let (read, turn) = read_turned(&png, &read_png, cancel)?;
                match turn {
                    PageTurn::Unturned => {}
                    PageTurn::Right | PageTurn::Half | PageTurn::Left => {
                        turns.insert(page.number, turn);
                    }
                }
                let read = read.lines.into_iter();
                lines.extend(read.map(|line| OcrLine {
                    page: page.number,
                    ..line
                }));
            }
        }
    }
    let output = OcrOutput {
        doc_hash: sha256.to_owned(),
        lines,
    };
    Ok((output, turns))
}

impl Api {
    /// Whether `feature` may run now (see the module documentation).
    ///
    /// # Errors
    /// [`ApiError::Store`] when the audit log cannot be read.
    pub fn ai_gate(&self, feature: AiFeature) -> Result<AiGate, ApiError> {
        let tier = match self.ai_tier()? {
            None => return Ok(AiGate::NotChosen),
            Some(AiTier::Off) => return Ok(AiGate::Off),
            Some(tier @ (AiTier::Local | AiTier::Cloud)) => tier,
        };
        if !self.ai_feature_on(feature)? {
            return Ok(AiGate::FeatureOff);
        }
        let status = match (self.assistant(), tier) {
            (Some(provider), AiTier::Local | AiTier::Cloud) => {
                return Ok(status_gate(provider.status(), provider.info()));
            }
            (None, AiTier::Local) => match (feature, self.bill_ocr()) {
                (AiFeature::BillReading, Some(reader)) => {
                    return Ok(status_gate(reader.status(), reader.info()));
                }
                (
                    AiFeature::BillReading
                    | AiFeature::PlainWords
                    | AiFeature::BankSuggestion
                    | AiFeature::Ask
                    | AiFeature::Gstr2bExplanation,
                    _,
                ) => self.local_model()?.status(),
            },
            (None, AiTier::Cloud) => ProviderStatus::NotConfigured {
                reason: "this build has no connection to a cloud provider; nothing is sent"
                    .to_owned(),
            },
            (_, AiTier::Off) => return Ok(AiGate::Off),
        };
        Ok(match status {
            ProviderStatus::Ready => AiGate::NotInstalled(
                "this build links no model runtime, so nothing can answer".to_owned(),
            ),
            ProviderStatus::NotInstalled { reason } => AiGate::NotInstalled(reason),
            ProviderStatus::NotConfigured { reason } => AiGate::NotConfigured(reason),
        })
    }

    /// Reads `text` (plain words) into a draft voucher through the gate. A draft is stored and
    /// waits for the person; a failure is logged; a refusal runs and logs nothing.
    ///
    /// # Errors
    /// - [`ApiError::Store`] when the audit log cannot be read or the log entry cannot be
    ///   committed.
    /// - [`ApiError::AiBooksBlocked`] when the books are blocked and give no ledgers.
    pub fn read_words(&mut self, text: &str, cancel: &CancelToken) -> Result<WordsRead, ApiError> {
        let info = match self.ai_gate(AiFeature::PlainWords)? {
            AiGate::Ready(info) => info,
            refused @ (AiGate::NotChosen
            | AiGate::Off
            | AiGate::FeatureOff
            | AiGate::NotInstalled(_)
            | AiGate::NotConfigured(_)) => return Ok(WordsRead::Refused(refused)),
        };
        let ledgers = self.master_ledgers()?;
        let read = match self.assistant() {
            Some(provider) => provider.read_text(text, &ledgers, cancel),
            None => Err(AssistError::Output {
                reason: "no provider is attached".to_owned(),
            }),
        };
        let input_hash = hex(&Sha256::digest(text.as_bytes()));
        match read {
            Ok(proposal) => {
                let confidence_permille = confidence_of(&proposal);
                let id = self.record_ai_draft(NewAiDraft {
                    feature: AiFeature::PlainWords,
                    provider: info.name,
                    model_version: info.version,
                    prompt_template_version: WORDS_TEMPLATE.to_owned(),
                    input_label: text.to_owned(),
                    input_hash,
                    proposal: proposal.clone(),
                    confidence_permille,
                })?;
                Ok(WordsRead::Drafted { id, proposal })
            }
            Err(e) => {
                let reason = e.to_string();
                self.record_ai_activity(AiActivity {
                    feature: AiFeature::PlainWords,
                    provider: info.name,
                    model_version: info.version,
                    prompt_template_version: WORDS_TEMPLATE.to_owned(),
                    input_label: text.to_owned(),
                    input_hash,
                    kind: AiActivityKind::ReadFailed {
                        reason: reason.clone(),
                    },
                })?;
                Ok(WordsRead::Failed(reason))
            }
        }
    }

    /// Reads a bill photo through the gate for bill reading: the provider's OCR lines, then the
    /// bill reader against the company's masters. The image bytes go to the provider only; the
    /// log keeps `label` (the file name) and the SHA-256 of the bytes. A draft is stored and
    /// waits in the review queue; a failure is logged; a refusal runs nothing. On the cloud
    /// tier nothing is sent: the answer is [`BillRead::NeedsConsent`].
    ///
    /// # Errors
    /// [`ApiError`] when the books cannot be read or the log cannot be written.
    pub fn read_bill_photo(
        &mut self,
        bytes: &[u8],
        label: &str,
        cancel: &CancelToken,
    ) -> Result<BillRead, ApiError> {
        self.read_bill_file(bytes, label, cancel, false)
    }

    /// [`Api::read_bill_photo`] for a file the person asks to read again after
    /// [`BillRead::ReadBefore`]. It makes a second draft; the first is untouched.
    ///
    /// # Errors
    /// As [`Api::read_bill_photo`].
    pub fn read_bill_again(
        &mut self,
        bytes: &[u8],
        label: &str,
        cancel: &CancelToken,
    ) -> Result<BillRead, ApiError> {
        self.read_bill_file(bytes, label, cancel, true)
    }

    fn read_bill_file(
        &mut self,
        bytes: &[u8],
        label: &str,
        cancel: &CancelToken,
        again: bool,
    ) -> Result<BillRead, ApiError> {
        let own_words = own_words(bytes, cancel);
        let info = match (self.ai_gate(AiFeature::BillReading)?, &own_words) {
            // Nothing in a PDF of words goes through OCR, so it needs no model.
            (AiGate::Ready(_) | AiGate::NotInstalled(_), OwnWords::All) if !self.is_cloud()? => {
                ProviderInfo {
                    name: PDF_READER.to_owned(),
                    version: NO_MODEL.to_owned(),
                    place: ProviderPlace::ThisComputer,
                }
            }
            (AiGate::Ready(info), _) => info,
            (AiGate::NotInstalled(reason), OwnWords::Except(pages)) => {
                return Ok(BillRead::Refused(AiGate::NotInstalled(pages_need_ocr(
                    pages, &reason,
                ))));
            }
            (
                refused @ (AiGate::NotChosen
                | AiGate::Off
                | AiGate::FeatureOff
                | AiGate::NotInstalled(_)
                | AiGate::NotConfigured(_)),
                _,
            ) => return Ok(BillRead::Refused(refused)),
        };
        if cancel.is_cancelled() {
            return Ok(BillRead::Cancelled);
        }
        let input_hash = hex(&Sha256::digest(bytes));
        if !again && let Some(earlier) = self.earlier_read(&input_hash)? {
            return Ok(BillRead::ReadBefore(earlier));
        }
        match self.assistant().map(AiProvider::cloud_bill_client) {
            Some(Ok(Some(client))) => {
                return Ok(BillRead::NeedsConsent(Box::new(self.cloud_bill_consent(
                    &client,
                    bytes,
                    label,
                    &input_hash,
                    cancel,
                ))));
            }
            Some(Err(e)) => {
                return Ok(BillRead::Refused(AiGate::NotConfigured(e.to_string())));
            }
            Some(Ok(None)) | None => {}
        }
        let ocr = self.file_lines(bytes, &input_hash, cancel);
        let mut turns = BTreeMap::new();
        let read = match ocr {
            Ok((ocr, turned)) => match self.books()? {
                Outcome::Value(books) => {
                    turns = turned;
                    read_in(&ocr, &books, self.clock_date())
                }
                Outcome::Unsupported(u) => Err(AssistError::Unsupported(u)),
            },
            Err(e) => Err(e),
        };
        self.store_reading(info, label, input_hash, (read, turns))
    }

    /// [`lines_of`] the file through whatever reads pictures here.
    fn file_lines(
        &self,
        bytes: &[u8],
        input_hash: &str,
        cancel: &CancelToken,
    ) -> Result<(OcrOutput, BTreeMap<u32, PageTurn>), AssistError> {
        match (self.assistant(), self.bill_ocr()) {
            (Some(provider), _) => lines_of(
                |png| provider.ocr(png, input_hash, cancel),
                bytes,
                input_hash,
                cancel,
            ),
            (None, Some(reader)) => lines_of(
                |png| reader.read_png(png, input_hash, cancel),
                bytes,
                input_hash,
                cancel,
            ),
            // Reached for a PDF of words alone: the gate refuses the rest.
            (None, None) => lines_of(
                |_| {
                    Err(AssistError::Output {
                        reason: "no provider is attached".to_owned(),
                    })
                },
                bytes,
                input_hash,
                cancel,
            ),
        }
    }

    fn is_cloud(&self) -> Result<bool, ApiError> {
        Ok(self.ai_tier()? == Some(AiTier::Cloud))
    }

    /// Stores what the bill reader made of a file: the draft, or the failure in the log.
    fn store_reading(
        &mut self,
        info: ProviderInfo,
        label: &str,
        input_hash: String,
        (read, turns): (Result<OcrReading, AssistError>, BTreeMap<u32, PageTurn>),
    ) -> Result<BillRead, ApiError> {
        match read {
            Ok(reading) => {
                let proposal = Proposal::VoucherDraft(Box::new(reading.draft));
                let confidence_permille = confidence_of(&proposal);
                let id = self.record_turned_draft(
                    NewAiDraft {
                        feature: AiFeature::BillReading,
                        provider: info.name,
                        model_version: info.version,
                        prompt_template_version: BILL_READER.to_owned(),
                        input_label: label.to_owned(),
                        input_hash,
                        proposal: proposal.clone(),
                        confidence_permille,
                    },
                    &turns,
                )?;
                Ok(BillRead::Drafted {
                    id,
                    proposal,
                    rejected: reading.rejected,
                })
            }
            Err(e) => {
                let reason = e.to_string();
                self.record_ai_activity(AiActivity {
                    feature: AiFeature::BillReading,
                    provider: info.name,
                    model_version: info.version,
                    prompt_template_version: BILL_READER.to_owned(),
                    input_label: label.to_owned(),
                    input_hash,
                    kind: AiActivityKind::ReadFailed {
                        reason: reason.clone(),
                    },
                })?;
                Ok(BillRead::Failed(reason))
            }
        }
    }

    /// The company's ledgers as the readers resolve names against them.
    fn master_ledgers(&self) -> Result<Vec<MasterLedger>, ApiError> {
        let books = match self.books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Err(ApiError::AiBooksBlocked { reason: u.reason }),
        };
        Ok(books
            .masters
            .ledgers
            .values()
            .map(|l| MasterLedger {
                id: l.id,
                name: l.name.clone(),
                aliases: l.aliases.clone(),
            })
            .collect())
    }
}

/// The gate for an attached provider's status.
fn status_gate(status: ProviderStatus, info: ProviderInfo) -> AiGate {
    match status {
        ProviderStatus::Ready => AiGate::Ready(info),
        ProviderStatus::NotInstalled { reason } => AiGate::NotInstalled(reason),
        ProviderStatus::NotConfigured { reason } => AiGate::NotConfigured(reason),
    }
}

/// Reads a bill's lines for the company of `books`: its own GSTINs are the buyer's on a supplier's
/// bill, and `today`, by the company's clock, tells a two-digit year and a day still to come.
pub(crate) fn read_in(
    ocr: &OcrOutput,
    books: &ledgerly_model::Books,
    today: ledgerly_core::Date,
) -> Result<OcrReading, AssistError> {
    let registrations = &books.company.registrations;
    let own: Vec<_> = registrations.iter().map(|r| r.gstin.clone()).collect();
    read_bill_on(ocr, &books.masters, &own, Some(today))
}

/// A draft's overall confidence: the lowest of the confidences the reader gave its fields.
pub(crate) fn confidence_of(proposal: &Proposal) -> u16 {
    match proposal {
        Proposal::VoucherDraft(d) => d
            .lines
            .iter()
            .flat_map(|l| {
                [
                    l.amount.confidence_permille,
                    l.ledger_name.confidence_permille,
                ]
            })
            .chain(d.document_total.iter().map(|t| t.confidence_permille))
            .chain(d.date.iter().map(|t| t.confidence_permille))
            .min()
            .unwrap_or(0),
        Proposal::MatchSuggestion(_)
        | Proposal::ReportQuery(_)
        | Proposal::MappingSuggestion(_)
        | Proposal::ReconExplanation(_) => 0,
    }
}

/// Lower-case hex of `bytes`.
pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::panic,
        reason = "test code: rule B2 lets tests unwrap and panic"
    )]

    use super::*;
    use crate::facade::Cache;
    use crate::{AiTier, FixedAnswers};
    use ledgerly_core::{CancelToken, Clock, CompanyId, StateCode, Unsupported};
    use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
    use time::macros::{date, datetime};

    #[test]
    fn blocked_books_refuse_a_read_with_their_own_error_not_the_key_account_one() {
        // provenance: derived. `Api::books` returns the store's Unsupported when a voucher cannot
        // be replayed (facade.rs `reload`); the readers then have no ledgers, which is not about
        // the cloud key's keychain account.
        let dir = tempfile::tempdir().unwrap();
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
            &dir.path().join("blocked.ledgerly"),
            &company,
            Clock::Fixed(datetime!(2026-11-21 10:00 UTC)),
        )
        .unwrap();
        api.set_ai_tier(AiTier::Local).unwrap();
        api.attach_assistant(Box::new(FixedAnswers::new()));
        api.cache = Cache::Blocked(Unsupported {
            what: "voucher 7".to_owned(),
            reason: "a stock journal records no side".to_owned(),
        });
        match api.read_words("paid rent 25k", &CancelToken::new()) {
            Err(ApiError::AiBooksBlocked { reason }) => {
                assert_eq!(reason, "a stock journal records no side");
            }
            other => panic!("expected AiBooksBlocked, got {other:?}"),
        }
    }
}
