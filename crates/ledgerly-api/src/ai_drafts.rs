//! The assistant's draft store and activity log (round s21, plan round A; spec 6.6 and 6.8).
//!
//! The assistant never posts. What it proposes is stored as a draft: an
//! `Event::AiActivityRecorded` whose kind is `DraftStored`, with the proposal as JSON. The draft's
//! id is that event's sequence number. A draft stays open until a person accepts it (the engine
//! posts the voucher, in the same commit as the `DraftAccepted` event that names it) or rejects
//! it (`DraftRejected`, nothing posted). Every one of these is an audited event, so the AI activity
//! log is simply the list of them ([`Api::ai_activity`]).
//!
//! Figures. A draft carries only what the assistant transcribed. Its amount in the review queue,
//! and every figure a screen shows for it, comes from [`Api::check_ai_draft`], which validates the
//! draft through `ledgerly_assist::validate` (the engine and GST crates recompute it). A draft the
//! engine blocks has no amount; the block's reason is shown instead.

use std::collections::BTreeMap;

use ledgerly_assist::bill_file::PageTurn;
use ledgerly_assist::validate::{DraftCheck, validate_draft_with_place};
use ledgerly_assist::{Proposal, SourceRef, Transcribed, VoucherDraft};
use ledgerly_core::{Date, DrCr, EventSeq, LedgerId, Outcome, StateCode, VoucherId};
use ledgerly_model::{AiActivity, AiActivityKind, AiFeature, BaseVoucherKind, Books, Voucher};
use ledgerly_store::{AuditRecord, Event};
use time::OffsetDateTime;

use crate::ai_purchase::BillEdits;
use crate::books_changed::BooksChange;
use crate::command::{Command, CommandResult};
use crate::error::ApiError;
use crate::facade::Api;

mod log;
use log::decision_on;
pub use log::{AiDecision, AiLogRow, AiOutput};

/// The least confidence, in per-mille, at which a transcribed value is kept. A value read with
/// less is blank and the person types it (spec 6.8: "below threshold → blank"). This is the
/// product's own setting, not a figure from any law or help page.
pub const AI_CONFIDENCE_THRESHOLD_PERMILLE: u16 = 700;

/// A proposal to store as a draft, with what produced it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAiDraft {
    /// The feature that produced it.
    pub feature: AiFeature,
    /// The provider's name for itself.
    pub provider: String,
    /// The provider's version.
    pub model_version: String,
    /// The prompt template version.
    pub prompt_template_version: String,
    /// A short label of the input: a file name or the typed sentence.
    pub input_label: String,
    /// SHA-256 of the input, hex.
    pub input_hash: String,
    /// The proposal.
    pub proposal: Proposal,
    /// The provider's confidence in per-mille (0..=1000).
    pub confidence_permille: u16,
}

/// An open draft: stored, and neither accepted nor rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiDraft {
    /// The draft's id: the sequence number of the event that stored it.
    pub id: EventSeq,
    /// When it was stored.
    pub at: OffsetDateTime,
    /// The feature that produced it.
    pub feature: AiFeature,
    /// The provider's name for itself.
    pub provider: String,
    /// The provider's version.
    pub model_version: String,
    /// The prompt template version.
    pub prompt_template_version: String,
    /// The input label.
    pub input_label: String,
    /// SHA-256 of the input, hex.
    pub input_hash: String,
    /// The proposal, as stored.
    pub proposal: Proposal,
    /// The provider's confidence in per-mille.
    pub confidence_permille: u16,
}

/// What the person changed or supplied before accepting. Each value is recorded with the accept
/// as the person's edit; none is a transcription.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DraftEdits {
    /// The voucher date, when the draft has none or the person changed it (the voucher form
    /// offers today's date, as it does for any new voucher).
    pub date: Option<Date>,
    /// The place of supply the person confirmed, for a draft that needs GST.
    pub place_of_supply: Option<StateCode>,
    /// The ledgers the person chose for draft lines, by the line's index in the draft. A bill's
    /// taxable value names no purchase ledger, so the person chooses it; a choice for a line the
    /// reader matched replaces the reader's ledger (it is a human edit and is logged as one).
    pub line_ledgers: Vec<(usize, LedgerId)>,
    /// The read fields the person confirmed against the document. A value that needs review
    /// (read by ocrs, which gives no confidence) is kept only once confirmed; while any such
    /// field is unconfirmed the draft is blocked on it. Logged as a human edit.
    pub confirmed: Vec<ledgerly_assist::review::DraftField>,
    /// The rest of what a supplier's bill needs from the person (round s112).
    pub bill: BillEdits,
}

/// One row of the AI activity log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiActivityEntry {
    /// The sequence number of the event.
    pub seq: EventSeq,
    /// When it was recorded.
    pub at: OffsetDateTime,
    /// The event as stored.
    pub activity: AiActivity,
}

impl Api {
    /// Every assistant event of the company file, in the order it was recorded.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the audit log cannot be read.
    pub fn ai_activity(&self) -> Result<Vec<AiActivityEntry>, ApiError> {
        let records = self.journal()?;
        Ok(records
            .into_owned()
            .into_iter()
            .filter_map(activity_of)
            .collect())
    }

    /// The open drafts, oldest first.
    ///
    /// # Errors
    /// - [`ApiError::Store`] when the audit log cannot be read.
    /// - [`ApiError::AiDraftUnreadable`] when a stored proposal is not one this build can read.
    pub fn ai_drafts(&self) -> Result<Vec<AiDraft>, ApiError> {
        let entries = self.ai_activity()?;
        let decided: Vec<EventSeq> = entries
            .iter()
            .filter_map(|e| decided_draft(&e.activity.kind))
            .collect();
        let mut out = Vec::new();
        for entry in entries {
            let AiActivityKind::DraftStored {
                proposal_json,
                confidence_permille,
            } = &entry.activity.kind
            else {
                continue;
            };
            if decided.contains(&entry.seq) {
                continue;
            }
            let proposal = parse_proposal(entry.seq, proposal_json)?;
            out.push(AiDraft {
                id: entry.seq,
                at: entry.at,
                feature: entry.activity.feature,
                provider: entry.activity.provider.clone(),
                model_version: entry.activity.model_version.clone(),
                prompt_template_version: entry.activity.prompt_template_version.clone(),
                input_label: entry.activity.input_label.clone(),
                input_hash: entry.activity.input_hash.clone(),
                proposal,
                confidence_permille: *confidence_permille,
            });
        }
        Ok(out)
    }

    /// The open draft `id`.
    ///
    /// # Errors
    /// - [`ApiError::UnknownAiDraft`] when no open draft has that id (never stored, or decided).
    /// - As [`Api::ai_drafts`].
    pub fn ai_draft(&self, id: EventSeq) -> Result<AiDraft, ApiError> {
        self.ai_drafts()?
            .into_iter()
            .find(|d| d.id == id)
            .ok_or(ApiError::UnknownAiDraft { id: id.0 })
    }

    /// Stores `draft` as an open draft, as an audited assistant event. Nothing is posted.
    ///
    /// # Errors
    /// - [`ApiError::AiDraftUnreadable`] when the proposal cannot be written as JSON.
    /// - [`ApiError::Store`] when the commit fails.
    pub fn record_ai_draft(&mut self, draft: NewAiDraft) -> Result<EventSeq, ApiError> {
        self.record_turned_draft(draft, &BTreeMap::new())
    }

    /// [`Api::record_ai_draft`] for a bill some of whose pictures were turned before they were
    /// read: the boxes of the draft's values are in the turned pictures.
    pub(crate) fn record_turned_draft(
        &mut self,
        draft: NewAiDraft,
        turns: &BTreeMap<u32, PageTurn>,
    ) -> Result<EventSeq, ApiError> {
        let proposal_json = proposal_json(&draft.proposal, turns)?;
        let event = Event::AiActivityRecorded(AiActivity {
            feature: draft.feature,
            provider: draft.provider,
            model_version: draft.model_version,
            prompt_template_version: draft.prompt_template_version,
            input_label: draft.input_label,
            input_hash: draft.input_hash,
            kind: AiActivityKind::DraftStored {
                proposal_json,
                confidence_permille: draft.confidence_permille,
            },
        });
        let actor = self.actor().clone();
        let receipt = self.commit_as(&[event], &actor)?;
        receipt
            .and_then(|r| r.seqs.first().copied())
            .ok_or(ApiError::Stale)
    }

    /// The pages (1-based) of draft `id` whose pictures were turned before they were read, and
    /// how. A screen turns a page the same way before it lays the draft's boxes on it. Empty for
    /// a draft with none, decided or not.
    ///
    /// # Errors
    /// - [`ApiError::UnknownAiDraft`] when no draft has that id.
    /// - [`ApiError::AiDraftUnreadable`] when what is stored is not a turn this build knows.
    /// - [`ApiError::Store`] when the audit log cannot be read.
    pub fn draft_page_turns(&self, id: EventSeq) -> Result<BTreeMap<u32, PageTurn>, ApiError> {
        let entry = self.ai_activity()?.into_iter().find(|e| e.seq == id);
        match entry.map(|e| e.activity.kind) {
            Some(AiActivityKind::DraftStored { proposal_json, .. }) => {
                page_turns(id, &proposal_json)
            }
            Some(
                AiActivityKind::DraftAccepted { .. }
                | AiActivityKind::DraftRejected { .. }
                | AiActivityKind::Answered { .. }
                | AiActivityKind::ReadFailed { .. }
                | AiActivityKind::CloudConsent { .. }
                | AiActivityKind::NotRun { .. },
            )
            | None => Err(ApiError::UnknownAiDraft { id: id.0 }),
        }
    }

    /// Records an assistant event that is not a draft (a question answered, a read that failed,
    /// a cloud consent).
    ///
    /// # Errors
    /// [`ApiError::Store`] when the commit fails.
    pub fn record_ai_activity(&mut self, activity: AiActivity) -> Result<(), ApiError> {
        let actor = self.actor().clone();
        self.commit_as(&[Event::AiActivityRecorded(activity)], &actor)?;
        Ok(())
    }

    /// The engine's check of draft `id` with the person's `edits`: the voucher the draft becomes,
    /// with every figure recomputed, or why it is blocked. `Unsupported` for a draft that is not a
    /// voucher, or one the engine cannot check (item lines, GST without a place of supply).
    ///
    /// # Errors
    /// - [`ApiError::UnknownAiDraft`] when no open draft has that id.
    /// - [`ApiError::Gst`] when the bundled rate pack cannot be read.
    /// - [`ApiError::Stale`] after a saved change whose reload failed.
    pub fn check_ai_draft(
        &self,
        id: EventSeq,
        edits: &DraftEdits,
    ) -> Result<Outcome<DraftCheck>, ApiError> {
        let draft = self.ai_draft(id)?;
        self.check_proposal(&draft.proposal, edits)
    }

    /// The engine's check of a proposal that is not stored yet (the screen shows the check
    /// before the person decides). See [`Api::check_ai_draft`].
    ///
    /// # Errors
    /// As [`Api::check_ai_draft`], without the unknown-draft case.
    pub fn check_proposal(
        &self,
        proposal: &Proposal,
        edits: &DraftEdits,
    ) -> Result<Outcome<DraftCheck>, ApiError> {
        let draft = match proposal {
            Proposal::VoucherDraft(d) => d.as_ref(),
            Proposal::MatchSuggestion(_)
            | Proposal::ReportQuery(_)
            | Proposal::MappingSuggestion(_)
            | Proposal::ReconExplanation(_) => {
                return Ok(Outcome::unsupported(
                    "an engine check of this proposal",
                    "only a draft voucher becomes a voucher; bank matches are checked on the bank screen and questions are run as reports",
                ));
            }
        };
        if self.is_bill_entry(draft)? {
            return Ok(self.check_bill(draft, edits)?.outcome);
        }
        self.check_as_read(draft, edits)
    }

    /// The check of a draft whose lines post as they were read: every kind but the bills
    /// [`Api::is_bill_entry`] sends through the purchase form's path.
    pub(crate) fn check_as_read(
        &self,
        draft: &VoucherDraft,
        edits: &DraftEdits,
    ) -> Result<Outcome<DraftCheck>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut draft = match with_edits(draft, edits, books) {
            Outcome::Value(draft) => draft,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let voucher_is_purchase = draft.kind == BaseVoucherKind::Purchase;
        // The bill keeps its own date when the person enters it on another day.
        let bill_date = draft.date.as_ref().map(|d| d.value).or(edits.date);
        if let Some(date) = edits.date {
            draft.date = Some(edited(date));
        }
        if let Some(blocked) = still_to_confirm(&draft) {
            return Ok(Outcome::Value(blocked));
        }
        // With the reverse-charge classes: a bill from an unregistered supplier needs them (s75).
        let pack = crate::gst::bundled_pack()?;
        let rules_date = draft
            .date
            .as_ref()
            .map_or_else(|| self.clock_date(), |d| d.value);
        let rules = match pack.for_time_of_supply(rules_date) {
            Outcome::Value(rules) => rules,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        match validate_draft_with_place(
            &draft,
            books,
            &rules,
            AI_CONFIDENCE_THRESHOLD_PERMILLE,
            edits.place_of_supply,
        ) {
            // Tax at source is worked out here as on any saved voucher; one it would change is
            // refused before the person accepts it (round s110).
            Ok(DraftCheck::Ok(voucher)) if voucher_is_purchase => {
                match self.untaxed_at_source(voucher)? {
                    Outcome::Value(v) => Ok(self.bill_as_read(v, bill_date, &draft, edits, books)),
                    Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
                }
            }
            Ok(DraftCheck::Ok(voucher)) => Ok(self.untaxed_at_source(voucher)?.map(DraftCheck::Ok)),
            Ok(check @ DraftCheck::Blocked { .. }) => Ok(Outcome::Value(check)),
            Err(ledgerly_assist::AssistError::Unsupported(u)) => Ok(Outcome::Unsupported(u)),
            Err(other) => Ok(Outcome::unsupported(
                "an engine check of this draft",
                other.to_string(),
            )),
        }
    }

    /// Accepts draft `id`: the engine checks it again with `edits`, posts the voucher, and the
    /// accept is recorded in the same commit. A blocked draft posts nothing and is returned as
    /// it was blocked; the draft stays open.
    ///
    /// # Errors
    /// - As [`Api::check_ai_draft`].
    /// - [`ApiError::Engine`] when the engine refuses the post (nothing is written).
    /// - [`ApiError::Store`] when the commit fails.
    pub fn accept_ai_draft(
        &mut self,
        id: EventSeq,
        edits: &DraftEdits,
    ) -> Result<Outcome<Accepted>, ApiError> {
        let draft = self.ai_draft(id)?;
        // What the person saw was checked on the books held here; what another program saved since
        // is read first, and a draft that comes out differently is shown again (round s110).
        let shown = self.check_ai_draft(id, edits)?;
        if self.catch_up()? && self.check_ai_draft(id, edits)? != shown {
            return Err(ApiError::BooksChanged(BooksChange::Figures));
        }
        let voucher = match shown {
            // The check numbers the draft past the books; saving gives it its id.
            Outcome::Value(DraftCheck::Ok(voucher)) => Voucher {
                id: VoucherId(0),
                ..voucher
            },
            Outcome::Value(DraftCheck::Blocked { field, reason }) => {
                return Ok(Outcome::Value(Accepted::Blocked { field, reason }));
            }
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let result = self.post_for_draft(&draft, voucher, None, edits_json(edits).as_deref())?;
        match result {
            Outcome::Value(result) => match result.posted {
                Some(voucher) => Ok(Outcome::Value(Accepted::Posted(Box::new(voucher)))),
                None => Ok(Outcome::unsupported(
                    "accepting this draft",
                    "the engine posted nothing for it",
                )),
            },
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }

    /// Posts `voucher` and records in the same commit that `draft` became it.
    pub(crate) fn post_for_draft(
        &mut self,
        draft: &AiDraft,
        voucher: Voucher,
        shown: Option<&str>,
        human_edits_json: Option<&str>,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        let id = draft.id;
        let base = draft_activity(draft);
        self.execute_with(Command::PostVoucher(voucher), shown, |events| {
            let posted = events.iter().find_map(|e| match e {
                Event::VoucherPosted(v) => Some(v.id),
                Event::MasterCreated(_)
                | Event::MasterAltered { .. }
                | Event::MasterDeleted(_)
                | Event::VoucherAltered { .. }
                | Event::VoucherCancelled { .. }
                | Event::VoucherDeleted { .. }
                | Event::SettingChanged { .. }
                | Event::PeriodLocked { .. }
                | Event::StatementImported(_)
                | Event::MatchConfirmed(_)
                | Event::MatchRemoved(_)
                | Event::AiProposalRecorded(_)
                | Event::BankStatementStored { .. }
                | Event::Gstr2bImported { .. }
                | Event::ImsActionRecorded { .. }
                | Event::Gstr3bFiled { .. }
                | Event::DuplicateDismissed { .. }
                | Event::AiActivityRecorded(_)
                | Event::EDocRecorded(_) => None,
            });
            vec![Event::AiActivityRecorded(AiActivity {
                kind: AiActivityKind::DraftAccepted {
                    draft: id,
                    voucher: posted,
                    human_edits_json: human_edits_json.map(str::to_owned),
                },
                ..base.clone()
            })]
        })
    }

    /// What was decided about draft `id`: still waiting, accepted as a voucher, or rejected. `None`
    /// when no draft has that id.
    ///
    /// # Errors
    /// As [`Api::ai_log_rows`].
    pub fn ai_draft_decision(&self, id: EventSeq) -> Result<Option<AiDecision>, ApiError> {
        let entries = self.ai_activity()?;
        let stored = entries
            .iter()
            .any(|e| e.seq == id && matches!(e.activity.kind, AiActivityKind::DraftStored { .. }));
        if !stored {
            return Ok(None);
        }
        let books = match self.books()? {
            Outcome::Value(b) => Some(b),
            Outcome::Unsupported(_) => None,
        };
        Ok(Some(decision_on(&entries, id, books.as_ref())))
    }

    /// Rejects draft `id` with the person's optional `reason`. Nothing is posted.
    ///
    /// # Errors
    /// - [`ApiError::UnknownAiDraft`] when no open draft has that id.
    /// - [`ApiError::Store`] when the commit fails.
    pub fn reject_ai_draft(
        &mut self,
        id: EventSeq,
        reason: Option<String>,
    ) -> Result<(), ApiError> {
        let draft = self.ai_draft(id)?;
        let event = Event::AiActivityRecorded(AiActivity {
            kind: AiActivityKind::DraftRejected { draft: id, reason },
            ..draft_activity(&draft)
        });
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(())
    }

    /// The voucher an accepted draft became, by voucher id: the draft's feature and provider, for
    /// the day book's Origin cell. `None` when the voucher was not posted from a draft.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the audit log cannot be read.
    pub fn ai_origin(&self, voucher: VoucherId) -> Result<Option<AiActivity>, ApiError> {
        Ok(self
            .ai_activity()?
            .into_iter()
            .find_map(|e| match &e.activity.kind {
                AiActivityKind::DraftAccepted {
                    voucher: Some(v), ..
                } if *v == voucher => Some(e.activity),
                AiActivityKind::DraftStored { .. }
                | AiActivityKind::DraftAccepted { .. }
                | AiActivityKind::DraftRejected { .. }
                | AiActivityKind::Answered { .. }
                | AiActivityKind::ReadFailed { .. }
                | AiActivityKind::CloudConsent { .. }
                | AiActivityKind::NotRun { .. } => None,
            }))
    }
}

/// What accepting a draft did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Accepted {
    /// The engine posted this voucher.
    Posted(Box<Voucher>),
    /// The engine blocked the draft; nothing was posted and the draft stays open.
    Blocked {
        /// The draft field at fault.
        field: String,
        /// Why, in words the screen shows.
        reason: String,
    },
}

/// `draft` with the person's values in it: the ledgers chosen for its lines, the supplier's
/// ledger, and the fields confirmed. `Unsupported` for a value the draft has no place for.
pub(crate) fn with_edits(
    draft: &VoucherDraft,
    edits: &DraftEdits,
    books: &Books,
) -> Outcome<VoucherDraft> {
    let mut draft = draft.clone();
    for &field in &edits.confirmed {
        if !ledgerly_assist::review::confirm(&mut draft, field) {
            return Outcome::unsupported(
                "a confirmed draft field",
                format!("the draft has no {}", field.name()),
            );
        }
    }
    if edits.place_of_supply.is_some() {
        // The person's own place stands instead of the printed one, which needs no confirming.
        draft.place_of_supply = None;
    }
    if let Some(party) = edits.bill.party {
        let was = draft.party;
        draft.party = Some(party);
        let name = ledger_words(books, party);
        for line in &mut draft.lines {
            let supplier = line.side == DrCr::Cr && (line.ledger.is_none() || line.ledger == was);
            if supplier {
                line.ledger = Some(party);
                if let Some(name) = &name {
                    line.ledger_name = name.clone();
                }
            }
        }
        draft.party_name = name.or(draft.party_name);
    }
    for &(index, ledger) in &edits.line_ledgers {
        let Some(line) = draft.lines.get_mut(index) else {
            return Outcome::unsupported(
                "a ledger chosen for a draft line",
                format!("the draft has no line {index}"),
            );
        };
        line.ledger = Some(ledger);
        if let Some(name) = ledger_words(books, ledger) {
            line.ledger_name = name;
        }
    }
    Outcome::Value(draft)
}

/// A value the person typed or chose.
pub(crate) fn edited<T>(value: T) -> Transcribed<T> {
    Transcribed {
        value,
        source: SourceRef::Edited,
        confidence_permille: 1000,
    }
}

/// The name of a ledger the person chose, as their edit.
fn ledger_words(books: &Books, ledger: LedgerId) -> Option<Transcribed<String>> {
    books
        .masters
        .ledgers
        .get(&ledger)
        .map(|l| edited(l.name.clone()))
}

/// The block on the first value read from the document that the person has not confirmed.
pub(crate) fn still_to_confirm(draft: &VoucherDraft) -> Option<DraftCheck> {
    first_to_confirm(draft).map(|field| DraftCheck::Blocked {
        field: field.name(),
        reason: "this value was read from the bill and needs review: check it against the bill and confirm it".to_owned(),
    })
}

/// The assistant event of a record, if it is one.
fn activity_of(record: AuditRecord) -> Option<AiActivityEntry> {
    match record.event {
        Event::AiActivityRecorded(activity) => Some(AiActivityEntry {
            seq: record.seq,
            at: record.meta.at,
            activity,
        }),
        Event::MasterCreated(_)
        | Event::MasterAltered { .. }
        | Event::MasterDeleted(_)
        | Event::VoucherPosted(_)
        | Event::VoucherAltered { .. }
        | Event::VoucherCancelled { .. }
        | Event::VoucherDeleted { .. }
        | Event::SettingChanged { .. }
        | Event::PeriodLocked { .. }
        | Event::StatementImported(_)
        | Event::MatchConfirmed(_)
        | Event::MatchRemoved(_)
        | Event::AiProposalRecorded(_)
        | Event::BankStatementStored { .. }
        | Event::Gstr2bImported { .. }
        | Event::ImsActionRecorded { .. }
        | Event::Gstr3bFiled { .. }
        | Event::DuplicateDismissed { .. }
        | Event::EDocRecorded(_) => None,
    }
}

/// The draft a decision names, if the event is a decision.
fn decided_draft(kind: &AiActivityKind) -> Option<EventSeq> {
    match kind {
        AiActivityKind::DraftAccepted { draft, .. }
        | AiActivityKind::DraftRejected { draft, .. } => Some(*draft),
        AiActivityKind::DraftStored { .. }
        | AiActivityKind::Answered { .. }
        | AiActivityKind::ReadFailed { .. }
        | AiActivityKind::CloudConsent { .. }
        | AiActivityKind::NotRun { .. } => None,
    }
}

/// The stored proposal, read back.
/// The key of the turned pages inside a stored voucher draft. A build that does not know it
/// reads the draft as before.
const PAGE_TURNS: &str = "page_turns";

fn proposal_json(proposal: &Proposal, turns: &BTreeMap<u32, PageTurn>) -> Result<String, ApiError> {
    let unwritable = |e: serde_json::Error| ApiError::AiDraftUnreadable {
        id: 0,
        reason: e.to_string(),
    };
    if turns.is_empty() {
        return serde_json::to_string(proposal).map_err(unwritable);
    }
    let mut value = serde_json::to_value(proposal).map_err(unwritable)?;
    let Some(draft) = value
        .get_mut("VoucherDraft")
        .and_then(serde_json::Value::as_object_mut)
    else {
        return Err(ApiError::AiDraftUnreadable {
            id: 0,
            reason: "only a voucher draft has pages".to_owned(),
        });
    };
    let degrees = turns
        .iter()
        .map(|(page, turn)| (page.to_string(), turn.degrees().into()))
        .collect();
    draft.insert(PAGE_TURNS.to_owned(), serde_json::Value::Object(degrees));
    serde_json::to_string(&value).map_err(unwritable)
}

fn page_turns(id: EventSeq, json: &str) -> Result<BTreeMap<u32, PageTurn>, ApiError> {
    let unreadable = |reason: String| ApiError::AiDraftUnreadable { id: id.0, reason };
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| unreadable(e.to_string()))?;
    let Some(stored) = value.get("VoucherDraft").and_then(|d| d.get(PAGE_TURNS)) else {
        return Ok(BTreeMap::new());
    };
    let not_turns = || unreadable("its turned pages do not read".to_owned());
    stored
        .as_object()
        .ok_or_else(not_turns)?
        .iter()
        .map(|(page, degrees)| {
            let page = page.parse().ok().ok_or_else(not_turns)?;
            let turn = degrees.as_u64().and_then(PageTurn::from_degrees);
            Ok((page, turn.ok_or_else(not_turns)?))
        })
        .collect()
}

fn parse_proposal(id: EventSeq, json: &str) -> Result<Proposal, ApiError> {
    serde_json::from_str(json).map_err(|e| ApiError::AiDraftUnreadable {
        id: id.0,
        reason: e.to_string(),
    })
}

/// The fields a decision event repeats from the draft it decides (its kind is set by the caller).
pub(crate) fn draft_activity(draft: &AiDraft) -> AiActivity {
    AiActivity {
        feature: draft.feature,
        provider: draft.provider.clone(),
        model_version: draft.model_version.clone(),
        prompt_template_version: draft.prompt_template_version.clone(),
        input_label: draft.input_label.clone(),
        input_hash: draft.input_hash.clone(),
        kind: AiActivityKind::Answered {
            output_json: String::new(),
        },
    }
}

/// The person's edits as JSON, or `None` when they changed nothing.
fn edits_json(edits: &DraftEdits) -> Option<String> {
    if edits.date.is_none()
        && edits.place_of_supply.is_none()
        && edits.line_ledgers.is_empty()
        && edits.confirmed.is_empty()
        && edits.bill == BillEdits::default()
    {
        return None;
    }
    let mut map = serde_json::Map::new();
    if let Some(date) = edits.date {
        map.insert(
            "date".to_owned(),
            serde_json::Value::String(date.to_string()),
        );
    }
    if let Some(place) = edits.place_of_supply {
        map.insert(
            "place_of_supply".to_owned(),
            serde_json::Value::from(place.get()),
        );
    }
    if !edits.line_ledgers.is_empty() {
        let chosen = edits
            .line_ledgers
            .iter()
            .map(|&(index, ledger)| serde_json::json!({ "line": index, "ledger": ledger.0 }))
            .collect();
        map.insert("line_ledgers".to_owned(), serde_json::Value::Array(chosen));
    }
    if !edits.confirmed.is_empty() {
        let names = edits
            .confirmed
            .iter()
            .map(|f| serde_json::Value::String(f.name()))
            .collect();
        map.insert("confirmed".to_owned(), serde_json::Value::Array(names));
    }
    edits.bill.log(&mut map);
    Some(serde_json::Value::Object(map).to_string())
}

/// The first read value of `draft` still waiting for the person's confirmation. A line that names
/// no ledger has nothing to confirm, only a ledger to choose: the validator's missing-ledger block
/// asks for that choice.
fn first_to_confirm(
    draft: &ledgerly_assist::VoucherDraft,
) -> Option<ledgerly_assist::review::DraftField> {
    use ledgerly_assist::review::DraftField;
    ledgerly_assist::review::needs_review(draft)
        .into_iter()
        .find(|f| match *f {
            DraftField::LineLedger(n) => draft.lines.get(n).is_some_and(|l| l.ledger.is_some()),
            DraftField::Date
            | DraftField::PartyName
            | DraftField::InvoiceNumber
            | DraftField::SupplierGstin
            | DraftField::LineAmount(_)
            | DraftField::DocumentTotal
            | DraftField::DocumentTax
            | DraftField::PlaceOfSupply
            | DraftField::RoundOff
            | DraftField::Item(_) => true,
        })
}
