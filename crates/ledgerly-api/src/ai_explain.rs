//! A GSTR-2B value difference explained by the assistant (round s23; coordinator decision of
//! 2026-11-27).
//!
//! The provider is asked only which way each figure differs and is offered only the causes the
//! engine found consistent with the row ([`DifferenceCause::fits`]). It answers one cause with no
//! payload. The draft keeps which record it explains and the cause, never an amount: every figure
//! shown with it comes from [`Api::explanation_view`], which reconciles the books and the 2B file
//! again. An explanation whose row no longer differs, or whose cause no longer fits, is stale.
//! Accepting one records that the person agrees; nothing in the books changes.

use ledgerly_assist::cloud::EXPLAIN_PROMPT_TEMPLATE_VERSION;
use ledgerly_assist::{AssistError, DifferenceQuestion, Direction, Proposal, ReconExplanation};
use ledgerly_core::{CancelToken, EventSeq, Gstin, Outcome, Period, VoucherId};
use ledgerly_gst::recon2b::{
    DifferenceCause, DifferenceGaps, DocAmounts, ReconState, difference_gaps,
};
use ledgerly_model::{AiActivity, AiActivityKind, AiFeature};
use ledgerly_store::Event;
use sha2::{Digest, Sha256};

use crate::ai_drafts::{NewAiDraft, draft_activity};
use crate::ai_features::{AiGate, hex};
use crate::error::ApiError;
use crate::facade::Api;
use crate::recon::same_gstin;

/// What asking for an explanation gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExplainRead {
    /// An explanation, stored as a draft waiting for the person.
    Drafted {
        /// The stored draft's id.
        id: EventSeq,
        /// The explanation as stored.
        explanation: ReconExplanation,
    },
    /// The gate refused; nothing ran and nothing was logged.
    Refused(AiGate),
    /// The record has no value difference the engine can describe; nothing was sent.
    NotExplainable(String),
    /// The provider ran and gave no usable cause; logged as a failed read.
    Failed(String),
    /// The person cancelled; nothing was kept.
    Cancelled,
}

/// The engine's figures for an explanation, recomputed each time it is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplanationFigures {
    /// The supplier's name in the books, or as the 2B file writes it.
    pub supplier_name: String,
    /// The supplier's GSTIN as the 2B file writes it.
    pub supplier_gstin: String,
    /// The document number as the 2B file writes it.
    pub doc_number: String,
    /// The purchase voucher the record matched.
    pub voucher: Option<VoucherId>,
    /// That voucher's number, when it has one.
    pub voucher_number: Option<String>,
    /// The record's figures in the 2B file.
    pub portal: DocAmounts,
    /// The voucher's figures in the books.
    pub books: DocAmounts,
    /// 2B less the books, per figure.
    pub gaps: DifferenceGaps,
    /// The cause the assistant named, which fits these gaps.
    pub cause: DifferenceCause,
}

/// An explanation as it stands now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExplanationView {
    /// The record still differs and the cause still fits.
    Current(Box<ExplanationFigures>),
    /// The explanation no longer applies; the text says why.
    Stale(String),
}

/// The question for `gaps`: the direction of each figure and the causes that fit, in the order
/// [`DifferenceCause::ALL`] lists them.
fn question_for(gaps: &DifferenceGaps) -> DifferenceQuestion {
    DifferenceQuestion {
        taxable: Direction::of(gaps.taxable),
        tax: Direction::of(gaps.tax),
        causes: DifferenceCause::ALL
            .into_iter()
            .filter(|c| c.fits(gaps))
            .collect(),
    }
}

/// A record with a value difference: its figures and gaps.
struct Differing {
    supplier_name: String,
    voucher: Option<VoucherId>,
    portal: DocAmounts,
    books: DocAmounts,
    gaps: DifferenceGaps,
}

impl Api {
    /// The record's figures when it has a value difference, else why not.
    fn differing_row(
        &self,
        gstin: &Gstin,
        period: Period,
        supplier_gstin: &str,
        doc_number: &str,
    ) -> Result<Result<Differing, String>, ApiError> {
        let rec = match self.gstr2b_reconciliation(gstin, period)? {
            Outcome::Value(rec) => rec,
            Outcome::Unsupported(u) => return Ok(Err(u.reason)),
        };
        let Some(row) = rec
            .rows
            .into_iter()
            .find(|r| same_gstin(&r.supplier_gstin, supplier_gstin) && r.doc_number == doc_number)
        else {
            return Ok(Err(
                "the 2B file for this period no longer has this record".to_owned()
            ));
        };
        match row.state {
            ReconState::ValueDiffers => {}
            ReconState::Matched => {
                return Ok(Err("the record now matches the books".to_owned()));
            }
            ReconState::DateDiffers => {
                return Ok(Err(
                    "the amounts match the books; only the date differs".to_owned()
                ));
            }
            ReconState::NotInBooks => {
                return Ok(Err("the record has no purchase in the books".to_owned()));
            }
            ReconState::PossibleDuplicate => {
                return Ok(Err(
                    "more than one voucher fits the record, so none is compared".to_owned(),
                ));
            }
            ReconState::NotComparable => {
                return Ok(Err(
                    "a side has no split into taxable value and tax, so the engine cannot compare them"
                        .to_owned(),
                ));
            }
        }
        let Some(books) = row.books else {
            return Ok(Err("the record has no purchase in the books".to_owned()));
        };
        let Some(gaps) = difference_gaps(&row.portal, &books)? else {
            return Ok(Err(
                "a side has no split into taxable value and tax, so the engine cannot compare them"
                    .to_owned(),
            ));
        };
        Ok(Ok(Differing {
            supplier_name: row.supplier_name,
            voucher: row.voucher,
            portal: row.portal,
            books,
            gaps,
        }))
    }

    /// Asks the assistant which cause most likely explains the value difference of the 2B record
    /// `doc_number` from `supplier_gstin`. A cause that fits is stored as a draft waiting for the
    /// person; a failure is logged; a refusal, or a record with nothing to explain, sends nothing.
    ///
    /// # Errors
    /// [`ApiError`] when the books, the 2B file or the log cannot be read, or the log entry cannot
    /// be committed.
    pub fn explain_2b_difference(
        &mut self,
        gstin: &Gstin,
        period: Period,
        supplier_gstin: &str,
        doc_number: &str,
        cancel: &CancelToken,
    ) -> Result<ExplainRead, ApiError> {
        let info = match self.ai_gate(AiFeature::Gstr2bExplanation)? {
            AiGate::Ready(info) => info,
            refused @ (AiGate::NotChosen
            | AiGate::Off
            | AiGate::FeatureOff
            | AiGate::NotInstalled(_)
            | AiGate::NotConfigured(_)) => return Ok(ExplainRead::Refused(refused)),
        };
        let row = match self.differing_row(gstin, period, supplier_gstin, doc_number)? {
            Ok(row) => row,
            Err(reason) => return Ok(ExplainRead::NotExplainable(reason)),
        };
        let question = question_for(&row.gaps);
        if cancel.is_cancelled() {
            return Ok(ExplainRead::Cancelled);
        }
        let read = match self.assistant() {
            Some(provider) => provider.explain_difference(&question, cancel),
            None => Err(AssistError::Output {
                reason: "no provider is attached".to_owned(),
            }),
        };
        let question_json =
            serde_json::to_string(&question).map_err(|e| ApiError::AiDraftUnreadable {
                id: 0,
                reason: e.to_string(),
            })?;
        let input_label = format!("{supplier_gstin} {doc_number}");
        let input_hash = hex(&Sha256::digest(question_json.as_bytes()));
        let failed = |reason: String| AiActivity {
            feature: AiFeature::Gstr2bExplanation,
            provider: info.name.clone(),
            model_version: info.version.clone(),
            prompt_template_version: EXPLAIN_PROMPT_TEMPLATE_VERSION.to_owned(),
            input_label: input_label.clone(),
            input_hash: input_hash.clone(),
            kind: AiActivityKind::ReadFailed { reason },
        };
        let cause = match read {
            Ok(cause) if question.causes.contains(&cause) => cause,
            Ok(cause) => {
                let reason = format!(
                    "the cause \"{}\" does not fit the figures the engine compared",
                    cause.name()
                );
                self.record_ai_activity(failed(reason.clone()))?;
                return Ok(ExplainRead::Failed(reason));
            }
            Err(AssistError::Cancelled) => return Ok(ExplainRead::Cancelled),
            Err(e) => {
                let reason = e.to_string();
                self.record_ai_activity(failed(reason.clone()))?;
                return Ok(ExplainRead::Failed(reason));
            }
        };
        if cancel.is_cancelled() {
            return Ok(ExplainRead::Cancelled);
        }
        let explanation = ReconExplanation {
            gstin: gstin.as_str().to_owned(),
            period,
            supplier_gstin: supplier_gstin.to_owned(),
            doc_number: doc_number.to_owned(),
            cause,
        };
        let id = self.record_ai_draft(NewAiDraft {
            feature: AiFeature::Gstr2bExplanation,
            provider: info.name,
            model_version: info.version,
            prompt_template_version: EXPLAIN_PROMPT_TEMPLATE_VERSION.to_owned(),
            input_label,
            input_hash,
            proposal: Proposal::ReconExplanation(explanation.clone()),
            // The provider gives no confidence, so the queue shows it as low.
            confidence_permille: 0,
        })?;
        Ok(ExplainRead::Drafted { id, explanation })
    }

    /// `explanation` as it stands now: the engine's figures for its record, or why it is stale.
    ///
    /// # Errors
    /// [`ApiError`] when the books or the 2B file cannot be read.
    pub fn explanation_view(
        &self,
        explanation: &ReconExplanation,
    ) -> Result<ExplanationView, ApiError> {
        let Ok(gstin) = Gstin::parse(&explanation.gstin) else {
            return Ok(ExplanationView::Stale(
                "the explanation names no valid GSTIN".to_owned(),
            ));
        };
        let row = match self.differing_row(
            &gstin,
            explanation.period,
            &explanation.supplier_gstin,
            &explanation.doc_number,
        )? {
            Ok(row) => row,
            Err(reason) => return Ok(ExplanationView::Stale(reason)),
        };
        if !explanation.cause.fits(&row.gaps) {
            return Ok(ExplanationView::Stale(
                "the cause no longer fits the figures".to_owned(),
            ));
        }
        let voucher_number = match (row.voucher, self.books()?) {
            (Some(id), Outcome::Value(books)) => books
                .vouchers
                .get(&id)
                .and_then(|v| v.number.as_deref().map(str::to_owned)),
            (None, _) | (Some(_), Outcome::Unsupported(_)) => None,
        };
        Ok(ExplanationView::Current(Box::new(ExplanationFigures {
            supplier_name: row.supplier_name,
            supplier_gstin: explanation.supplier_gstin.clone(),
            doc_number: explanation.doc_number.clone(),
            voucher: row.voucher,
            voucher_number,
            portal: row.portal,
            books: row.books,
            gaps: row.gaps,
            cause: explanation.cause,
        })))
    }

    /// Records that the person agrees with explanation draft `id`. Nothing in the books changes.
    /// `Unsupported` when the draft is not an explanation or is stale; the draft stays open.
    ///
    /// # Errors
    /// - [`ApiError::UnknownAiDraft`] when no open draft has that id.
    /// - [`ApiError::Store`] when the log cannot be read or the commit fails.
    pub fn accept_2b_explanation(&mut self, id: EventSeq) -> Result<Outcome<()>, ApiError> {
        let draft = self.ai_draft(id)?;
        let explanation = match &draft.proposal {
            Proposal::ReconExplanation(e) => e,
            Proposal::VoucherDraft(_)
            | Proposal::MatchSuggestion(_)
            | Proposal::MappingSuggestion(_)
            | Proposal::ReportQuery(_) => {
                return Ok(Outcome::unsupported(
                    "accepting a 2B explanation",
                    "this draft is not a 2B explanation",
                ));
            }
        };
        if let ExplanationView::Stale(reason) = self.explanation_view(explanation)? {
            return Ok(Outcome::unsupported("accepting a 2B explanation", reason));
        }
        let event = Event::AiActivityRecorded(AiActivity {
            kind: AiActivityKind::DraftAccepted {
                draft: id,
                voucher: None,
                human_edits_json: None,
            },
            ..draft_activity(&draft)
        });
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(Outcome::Value(()))
    }
}
