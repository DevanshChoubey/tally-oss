//! The AI activity log as its screen and its export show it.

use ledgerly_assist::Proposal;
use ledgerly_core::{EventSeq, Outcome};
use ledgerly_model::{AiActivityKind, AiFeature, Books};
use time::OffsetDateTime;

use super::{AiActivityEntry, parse_proposal};
use crate::error::ApiError;
use crate::facade::Api;

/// What an assistant event produced, as the AI activity log's Output column names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiOutput {
    /// A draft voucher of this kind.
    DraftVoucher(ledgerly_model::BaseVoucherKind),
    /// A bank-match suggestion.
    MatchSuggestion,
    /// A report query (the engine runs it).
    ReportQuery,
    /// A column-mapping suggestion.
    MappingSuggestion,
    /// A 2B difference explanation (a cause; the figures are the engine's).
    ReconExplanation,
    /// An answer, as stored JSON.
    Answered,
    /// Nothing was read; the reason.
    ReadFailed(String),
    /// The provider answered but the engine could not run it; the reason.
    NotRun(String),
    /// A cloud consent, granted or not.
    CloudConsent(bool),
}

/// What the person decided about an assistant event, as the log's last column says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiDecision {
    /// A draft still open in the review queue.
    Waiting,
    /// Accepted; the engine posted this voucher (its number, or its id when it has none).
    Accepted(Option<String>),
    /// Rejected, with the reason given.
    Rejected(Option<String>),
    /// Nothing to decide (an answer, a failed read, a consent).
    NoDecision,
}

/// One row of the AI activity log: an assistant event and what became of it. Accept and reject
/// events are folded into the row of the draft they decide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiLogRow {
    /// When the event was recorded.
    pub at: OffsetDateTime,
    /// The feature that produced it.
    pub feature: AiFeature,
    /// The provider's name and model version.
    pub provider: String,
    /// The input's name (a file name or the typed words).
    pub input_label: String,
    /// SHA-256 of the input, hex.
    pub input_hash: String,
    /// What it produced.
    pub output: AiOutput,
    /// What the person decided.
    pub decision: AiDecision,
}

impl Api {
    /// The AI activity log as rows, oldest first: one per draft, answer, failed read or consent,
    /// each with the decision taken on it.
    ///
    /// # Errors
    /// - [`ApiError::Store`] when the audit log cannot be read.
    /// - [`ApiError::AiDraftUnreadable`] when a stored proposal is not one this build can read.
    pub fn ai_log_rows(&self) -> Result<Vec<AiLogRow>, ApiError> {
        let entries = self.ai_activity()?;
        let books = match self.books()? {
            Outcome::Value(b) => Some(b),
            Outcome::Unsupported(_) => None,
        };
        let mut rows = Vec::new();
        for entry in &entries {
            let output = match &entry.activity.kind {
                AiActivityKind::DraftStored { proposal_json, .. } => {
                    match parse_proposal(entry.seq, proposal_json)? {
                        Proposal::VoucherDraft(d) => AiOutput::DraftVoucher(d.kind),
                        Proposal::MatchSuggestion(_) => AiOutput::MatchSuggestion,
                        Proposal::ReportQuery(_) => AiOutput::ReportQuery,
                        Proposal::MappingSuggestion(_) => AiOutput::MappingSuggestion,
                        Proposal::ReconExplanation(_) => AiOutput::ReconExplanation,
                    }
                }
                AiActivityKind::Answered { .. } => AiOutput::Answered,
                AiActivityKind::ReadFailed { reason } => AiOutput::ReadFailed(reason.clone()),
                AiActivityKind::CloudConsent { granted } => AiOutput::CloudConsent(*granted),
                AiActivityKind::NotRun { reason } => AiOutput::NotRun(reason.clone()),
                AiActivityKind::DraftAccepted { .. } | AiActivityKind::DraftRejected { .. } => {
                    continue;
                }
            };
            let decision = match &output {
                AiOutput::DraftVoucher(_)
                | AiOutput::MatchSuggestion
                | AiOutput::ReportQuery
                | AiOutput::MappingSuggestion
                | AiOutput::ReconExplanation => decision_on(&entries, entry.seq, books.as_ref()),
                AiOutput::Answered
                | AiOutput::ReadFailed(_)
                | AiOutput::NotRun(_)
                | AiOutput::CloudConsent(_) => AiDecision::NoDecision,
            };
            rows.push(AiLogRow {
                at: entry.at,
                feature: entry.activity.feature,
                provider: format!(
                    "{} {}",
                    entry.activity.provider, entry.activity.model_version
                ),
                input_label: entry.activity.input_label.clone(),
                input_hash: entry.activity.input_hash.clone(),
                output,
                decision,
            });
        }
        Ok(rows)
    }
}

/// What the later events decide about the draft stored at `draft`.
pub(super) fn decision_on(
    entries: &[AiActivityEntry],
    draft: EventSeq,
    books: Option<&Books>,
) -> AiDecision {
    let id = draft;
    entries
        .iter()
        .find_map(|e| match &e.activity.kind {
            AiActivityKind::DraftAccepted { draft, voucher, .. } if *draft == id => {
                let number = voucher.map(|id| {
                    books
                        .and_then(|b| b.vouchers.get(&id))
                        .and_then(|v| v.number.as_deref().map(str::to_owned))
                        .unwrap_or_else(|| id.0.to_string())
                });
                Some(AiDecision::Accepted(number))
            }
            AiActivityKind::DraftRejected { draft, reason } if *draft == id => {
                Some(AiDecision::Rejected(reason.clone()))
            }
            AiActivityKind::DraftAccepted { .. }
            | AiActivityKind::DraftRejected { .. }
            | AiActivityKind::DraftStored { .. }
            | AiActivityKind::Answered { .. }
            | AiActivityKind::ReadFailed { .. }
            | AiActivityKind::CloudConsent { .. }
            | AiActivityKind::NotRun { .. } => None,
        })
        .unwrap_or(AiDecision::Waiting)
}

impl Api {
    /// Writes the assistant's activity log to `path` as CSV: a header, then one line per
    /// [`AiLogRow`] with the time, feature, provider, input, full input hash, output and decision.
    /// Nothing is written when there is no row.
    ///
    /// # Errors
    /// - As [`Api::ai_log_rows`].
    /// - [`ApiError::AiLogWrite`] when the file cannot be written.
    pub fn export_ai_activity(&self, path: &std::path::Path) -> Result<Outcome<()>, ApiError> {
        use std::io::Write as _;
        self.guard_report(
            crate::security::ReportFacility::EditLog,
            crate::security::Action::Print,
        )?;
        let rows = self.ai_log_rows()?;
        if rows.is_empty() {
            return Ok(Outcome::unsupported(
                "AI activity log export",
                "no assistant event has been recorded for this company yet",
            ));
        }
        let write_err = |source| ApiError::AiLogWrite {
            path: path.to_path_buf(),
            source,
        };
        let when = time::macros::format_description!("[year]-[month]-[day] [hour]:[minute]");
        let mut out = String::from("When,Feature,Provider,Input,Input hash,Output,Your decision\n");
        for row in &rows {
            let at = row
                .at
                .format(&when)
                .map_err(|e| write_err(std::io::Error::other(e)))?;
            let cells = [
                at,
                feature_words(row.feature).to_owned(),
                row.provider.clone(),
                row.input_label.clone(),
                row.input_hash.clone(),
                output_words(&row.output),
                decision_words(&row.decision),
            ];
            let line: Vec<String> = cells.iter().map(|c| crate::ai::csv_field(c)).collect();
            out.push_str(&line.join(","));
            out.push('\n');
        }
        std::fs::File::create(path)
            .and_then(|mut file| file.write_all(out.as_bytes()))
            .map_err(write_err)?;
        Ok(Outcome::Value(()))
    }
}

/// The export's word for a feature (the AI settings log's words).
fn feature_words(feature: AiFeature) -> &'static str {
    match feature {
        AiFeature::BillReading => "Bill reader",
        AiFeature::PlainWords => "Plain words",
        AiFeature::BankSuggestion => "Bank matching",
        AiFeature::Ask => "Ask your books",
        AiFeature::Gstr2bExplanation => "2B assistant",
    }
}

/// The export's words for what an event produced.
fn output_words(output: &AiOutput) -> String {
    match output {
        AiOutput::DraftVoucher(kind) => format!("Draft {}", kind_word(*kind)),
        AiOutput::MatchSuggestion => "Match suggestion".to_owned(),
        AiOutput::ReportQuery => "Report query, run by the engine".to_owned(),
        AiOutput::MappingSuggestion => "Column mapping".to_owned(),
        AiOutput::ReconExplanation => "2B explanation".to_owned(),
        AiOutput::Answered => "Answer".to_owned(),
        AiOutput::ReadFailed(reason) => format!("Not read: {reason}"),
        AiOutput::NotRun(reason) => format!("Not run: {reason}"),
        AiOutput::CloudConsent(true) => "Sending allowed".to_owned(),
        AiOutput::CloudConsent(false) => "Sending refused".to_owned(),
    }
}

/// The voucher kind in lower-case words, for the export.
fn kind_word(kind: ledgerly_model::BaseVoucherKind) -> &'static str {
    use ledgerly_model::BaseVoucherKind as K;
    match kind {
        K::Purchase => "purchase",
        K::Payment => "payment",
        K::Receipt => "receipt",
        K::Sales => "sales",
        K::Contra => "contra",
        K::Journal => "journal",
        K::CreditNote => "credit note",
        K::DebitNote => "debit note",
        K::Memorandum => "memorandum",
        K::ReversingJournal => "reversing journal",
        K::ReceiptNote => "receipt note",
        K::DeliveryNote => "delivery note",
        K::RejectionIn => "rejection in",
        K::RejectionOut => "rejection out",
        K::StockJournal => "stock journal",
        K::PhysicalStock => "physical stock",
        K::SalesOrder => "sales order",
        K::PurchaseOrder => "purchase order",
    }
}

/// The export's words for a decision.
fn decision_words(decision: &AiDecision) -> String {
    match decision {
        AiDecision::Waiting => "Waiting in review".to_owned(),
        AiDecision::Accepted(Some(number)) => format!("Accepted as {number}"),
        AiDecision::Accepted(None) => "Accepted".to_owned(),
        AiDecision::Rejected(Some(reason)) => format!("Rejected: {reason}"),
        AiDecision::Rejected(None) => "Rejected".to_owned(),
        AiDecision::NoDecision => "Nothing to decide".to_owned(),
    }
}
