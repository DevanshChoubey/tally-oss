//! The Review queue's list (mock `review`, `SCREENS.review`): the proposals waiting for a
//! decision, from every source the engine can list, and the sources it cannot list yet.
//!
//! Frozen interface:
//!
//! ```text
//! impl Api { pub fn review_queue(&self) -> Result<ReviewQueue, ApiError>; }
//! ```
//!
//! The Home card and the Review screen both call [`Api::review_queue`], so they show the same
//! items. Nothing here is confirmed: a bank match is accepted through `Api::confirm_bank_match`.
//! The list uses the same suggestions as the bank screen (newest stored statement per bank
//! ledger, no match rules), so the two agree.

use std::collections::BTreeMap;

use ledgerly_assist::validate::DraftCheck;
use ledgerly_bank::matcher::Candidate;
use ledgerly_bank::statement::BankStatement;
use ledgerly_bankfmt::RawLine;
use ledgerly_core::{BankStatementId, Date, DrCr, LedgerId, Outcome, Paise, VoucherId};
use ledgerly_model::Voucher;

use crate::ai_drafts::{AiDraft, DraftEdits};
use crate::bank_overlap::VoucherTitle;
use crate::error::ApiError;
use crate::facade::Api;
use crate::nudges::DuplicatePayment;

/// A source of proposals that the Review queue names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewSource {
    /// A draft purchase or sale read from a bill photo.
    BillDraft,
    /// A draft voucher written in plain words.
    PlainWordsDraft,
    /// A bank match suggested by the matcher (connected).
    BankSuggestion,
    /// A new ledger suggested for an unexplained bank line.
    NewLedgerSuggestion,
    /// A possible duplicate voucher (rule D-02).
    DuplicateCheck,
    /// A GSTR-2B mismatch explained for a purchase record.
    Gstr2bExplanation,
}

/// A source the queue does not list, with the reason the engine gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnlistedSource {
    /// The source that is not listed.
    pub source: ReviewSource,
    /// Why it is not listed, in words the screen shows as they are.
    pub reason: String,
}

/// One open proposal in the queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewItem {
    /// The stored statement the proposal came from.
    pub statement: BankStatementId,
    /// The bank ledger of that statement.
    pub ledger: LedgerId,
    /// The matcher's suggestion, unchanged.
    pub candidate: Candidate,
    /// The statement line text (joined with " + " for a multi-line suggestion).
    pub description: String,
    /// The amount of the statement line, when the suggestion covers exactly one line.
    pub amount: Option<Paise>,
    /// True when the one covered line is a deposit (money in), false for a withdrawal.
    pub money_in: bool,
    /// The number of each of the candidate's vouchers, in the same order; `None` for a voucher
    /// without one.
    pub numbers: Vec<Option<String>>,
    /// The name of the candidate's suggested ledger; `None` when it suggests none or the books no
    /// longer have it.
    pub suggested_name: Option<String>,
    /// How long the suggestion has waited: since its statement was stored, by the company's
    /// clock (round s32; the mock's "2 min ago"). `None` when the clock reads earlier than the
    /// statement's record.
    pub waiting: Option<Waiting>,
}

/// How long a queue item has waited, rounded down to the largest whole unit that fits: minutes
/// under an hour, hours under a day, then days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waiting {
    /// Whole minutes, 0 to 59.
    Minutes(i64),
    /// Whole hours, 1 to 23.
    Hours(i64),
    /// Whole days, 1 or more.
    Days(i64),
}

impl Waiting {
    /// `elapsed`, rounded down to its largest whole unit; `None` when it is negative.
    #[must_use]
    pub fn of(elapsed: time::Duration) -> Option<Self> {
        if elapsed.is_negative() {
            return None;
        }
        let minutes = elapsed.whole_minutes();
        Some(if minutes < 60 {
            Waiting::Minutes(minutes)
        } else if minutes < 24 * 60 {
            Waiting::Hours(elapsed.whole_hours())
        } else {
            Waiting::Days(elapsed.whole_days())
        })
    }
}

/// What vouchers are called on screen, by id.
pub type VoucherFacts = BTreeMap<VoucherId, VoucherTitle>;

/// The Review queue: the listed proposals and the sources that are not listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewQueue {
    /// The proposals, grouped by bank ledger in ledger order, then in the matcher's order.
    pub items: Vec<ReviewItem>,
    /// The possible duplicate payments rule D-02 finds, oldest second payment first. Empty both
    /// when there are none and when D-02 could not run (then `unlisted` names it).
    pub duplicates: Vec<DuplicatePayment>,
    /// The assistant's open drafts (bill photos, plain-words entries), oldest first, each with
    /// the engine's figure. Listed whenever the company file holds one.
    pub drafts: Vec<ReviewDraft>,
    /// The sources the engine cannot list, each with its reason. Empty only when every source is
    /// connected.
    pub unlisted: Vec<UnlistedSource>,
}

/// An open assistant draft as the queue lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewDraft {
    /// The draft, as stored.
    pub draft: AiDraft,
    /// The engine's check of the draft as it stands, with no edits (a draft with no date read
    /// is blocked on the date, as accepting it from the queue would be): the voucher total when
    /// it passes, or why there is none.
    pub engine: DraftFigure,
}

/// The figure the queue shows for a draft. Never a number the assistant gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftFigure {
    /// The engine recomputed the draft; this is the voucher total (the debit sum).
    Total(Paise),
    /// The engine blocks the draft as it stands; no total. The reason is the engine's.
    Blocked(String),
    /// The draft is not a voucher, or the engine cannot check it. The reason is the engine's.
    Unsupported(String),
}

impl ReviewQueue {
    /// The number of open proposals, when every source is listed. `None` while any source is
    /// unlisted: the count would then be a partial number, and the queue never shows one.
    #[must_use]
    pub fn count(&self) -> Option<usize> {
        if self.unlisted.is_empty() {
            Some(self.items.len() + self.duplicates.len() + self.drafts.len())
        } else {
            None
        }
    }
}

/// The reason each source that the engine cannot list gives. Each is a fact about the engine,
/// not a guess about the user's data.
fn not_connected(source: ReviewSource) -> &'static str {
    match source {
        ReviewSource::BillDraft => {
            "bill photos are not read yet, so no draft purchase is stored to list"
        }
        ReviewSource::PlainWordsDraft => {
            "plain-words entry needs the assistant, which is not built, so no draft is stored"
        }
        ReviewSource::BankSuggestion => {
            "the matcher's suggestions could not be read for the bank statements"
        }
        ReviewSource::NewLedgerSuggestion => {
            "the engine does not suggest new ledgers for unexplained bank lines yet"
        }
        ReviewSource::DuplicateCheck => {
            "rule D-02 could not be run over the books, so no possible duplicate payments are listed"
        }
        ReviewSource::Gstr2bExplanation => {
            "the queue does not list 2B explanations yet: they are asked for and decided on a differing \
             2B record in GST returns (X)"
        }
    }
}

/// The sources listed in the queue's fixed order when they are not connected.
const NOT_CONNECTED: [ReviewSource; 4] = [
    ReviewSource::BillDraft,
    ReviewSource::PlainWordsDraft,
    ReviewSource::NewLedgerSuggestion,
    ReviewSource::Gstr2bExplanation,
];

/// The newest stored statement of each bank ledger, with its id.
type NewestStatements<'a> = BTreeMap<LedgerId, (BankStatementId, &'a BankStatement)>;

impl Api {
    /// The Review queue: the open bank-match proposals of the newest stored statement of each
    /// bank ledger, and the sources the engine cannot list yet.
    ///
    /// Nothing is confirmed here. A source whose suggestions the books cannot give is named in
    /// `unlisted` with the engine's reason; its rows are not made up.
    ///
    /// # Errors
    /// Whatever [`Api::bank_suggestions`] returns as an error (the stored statements cannot be
    /// read, or the session no longer holds a statement).
    pub fn review_queue(&self) -> Result<ReviewQueue, ApiError> {
        self.review_queue_on(self.clock_date())
    }

    /// [`Api::review_queue`] as it stands on `today`: rule D-02 counts a post-dated payment only
    /// from its own date, so it needs the day.
    ///
    /// # Errors
    /// The same as [`Api::review_queue`].
    pub fn review_queue_on(&self, today: Date) -> Result<ReviewQueue, ApiError> {
        let (newest, bank_refused) = self.newest_statements()?;
        let mut items = Vec::new();
        let mut unlisted: Vec<UnlistedSource> = NOT_CONNECTED
            .iter()
            .map(|source| UnlistedSource {
                source: *source,
                reason: not_connected(*source).to_owned(),
            })
            .collect();
        let mut bank_unlisted = bank_refused.is_some();
        unlisted.extend(bank_refused);
        let now = self.clock_now();
        let stored_at = self.statements_stored_at()?;
        for (ledger, (id, statement)) in &newest {
            let waiting = stored_at.get(id).and_then(|at| Waiting::of(now - *at));
            match self.bank_suggestions(*id, &[])? {
                Outcome::Value(candidates) => {
                    for candidate in candidates {
                        let facts = self.voucher_facts(&candidate.vouchers)?;
                        let numbers = candidate
                            .vouchers
                            .iter()
                            .map(|v| facts.get(v).and_then(|title| title.number.clone()))
                            .collect();
                        let suggested_name = self.ledger_name(candidate.suggested_ledger)?;
                        items.push(ReviewItem {
                            numbers,
                            suggested_name,
                            waiting,
                            ..item_of(*id, *ledger, statement.lines(), candidate)
                        });
                    }
                }
                Outcome::Unsupported(u) => {
                    if !bank_unlisted {
                        bank_unlisted = true;
                        unlisted.push(UnlistedSource {
                            source: ReviewSource::BankSuggestion,
                            reason: u.reason,
                        });
                    }
                }
            }
        }
        let duplicates = match self.duplicate_payments_on(today)? {
            Outcome::Value(found) => found,
            Outcome::Unsupported(u) => {
                unlisted.push(UnlistedSource {
                    source: ReviewSource::DuplicateCheck,
                    reason: format!(
                        "{}: {}",
                        not_connected(ReviewSource::DuplicateCheck),
                        u.reason
                    ),
                });
                Vec::new()
            }
        };
        let drafts = self.review_drafts()?;
        if self.assistant_attached() {
            unlisted.retain(|u| {
                !matches!(
                    u.source,
                    ReviewSource::BillDraft | ReviewSource::PlainWordsDraft
                )
            });
        }
        Ok(ReviewQueue {
            items,
            duplicates,
            drafts,
            unlisted,
        })
    }

    /// The name of `ledger`; `None` for no ledger, or one the books no longer have.
    fn ledger_name(&self, ledger: Option<LedgerId>) -> Result<Option<String>, ApiError> {
        Ok(match (ledger, self.cached_books()?) {
            (Some(id), Outcome::Value(books)) => {
                books.masters.ledgers.get(&id).map(|l| l.name.clone())
            }
            (None, Outcome::Value(_)) | (_, Outcome::Unsupported(_)) => None,
        })
    }

    /// The newest stored statement of each bank ledger; none, with the source to name as not
    /// listed, when the signed-in user's level has no access to banking.
    fn newest_statements(
        &self,
    ) -> Result<(NewestStatements<'_>, Option<UnlistedSource>), ApiError> {
        let mut newest = BTreeMap::new();
        match self.held() {
            Ok(held) => {
                for (id, statement) in held {
                    newest.insert(statement.ledger(), (*id, statement));
                }
                Ok((newest, None))
            }
            Err(ApiError::AccessDenied(why)) => Ok((
                newest,
                Some(UnlistedSource {
                    source: ReviewSource::BankSuggestion,
                    reason: format!("not shown to you: {why}"),
                }),
            )),
            Err(e) => Err(e),
        }
    }

    /// The type, number and date of each of `vouchers` the books hold, to name them on screen.
    ///
    /// # Errors
    /// [`ApiError::Stale`] after a saved change whose reload failed, and the sign-in refusal.
    pub fn voucher_facts(&self, vouchers: &[VoucherId]) -> Result<VoucherFacts, ApiError> {
        Ok(match self.cached_books()? {
            Outcome::Value(books) => vouchers
                .iter()
                .filter_map(|id| books.vouchers.get(id))
                .map(|v| (v.id, VoucherTitle::of(books, v)))
                .collect(),
            Outcome::Unsupported(_) => VoucherFacts::new(),
        })
    }

    /// The open drafts with the engine's figure for each.
    fn review_drafts(&self) -> Result<Vec<ReviewDraft>, ApiError> {
        let mut out = Vec::new();
        for draft in self.ai_drafts()? {
            let engine = match self.check_proposal(&draft.proposal, &DraftEdits::default())? {
                Outcome::Value(DraftCheck::Ok(voucher)) => match debit_total(&voucher) {
                    Some(total) => DraftFigure::Total(total),
                    None => DraftFigure::Unsupported(
                        "the voucher's debit lines do not add up within the money range".to_owned(),
                    ),
                },
                Outcome::Value(DraftCheck::Blocked { reason, .. }) => DraftFigure::Blocked(reason),
                Outcome::Unsupported(u) => DraftFigure::Unsupported(u.reason),
            };
            out.push(ReviewDraft { draft, engine });
        }
        Ok(out)
    }
}

impl Api {
    /// When each stored statement was stored, from its record in the journal.
    fn statements_stored_at(
        &self,
    ) -> Result<BTreeMap<BankStatementId, time::OffsetDateTime>, ApiError> {
        Ok(self
            .journal()?
            .iter()
            .filter_map(|record| {
                if let ledgerly_store::Event::BankStatementStored { id, .. } = &record.event {
                    Some((*id, record.meta.at))
                } else {
                    None
                }
            })
            .collect())
    }
}

/// One queue row for a matcher suggestion, with the text and amount of the lines it covers.
fn item_of(
    statement: BankStatementId,
    ledger: LedgerId,
    lines: &[RawLine],
    candidate: Candidate,
) -> ReviewItem {
    let covered: Vec<&RawLine> = candidate
        .statement_lines
        .iter()
        .filter_map(|row| lines.iter().find(|line| line.row == *row))
        .collect();
    let description = covered
        .iter()
        .map(|line| line.description.as_str())
        .collect::<Vec<_>>()
        .join(" + ");
    let (amount, money_in) = match covered.as_slice() {
        [only] => {
            let money_in = !only.credit.is_zero();
            let amount = if money_in { only.credit } else { only.debit };
            (Some(amount), money_in)
        }
        _ => (None, false),
    };
    ReviewItem {
        statement,
        ledger,
        candidate,
        description,
        amount,
        money_in,
        numbers: Vec::new(),
        suggested_name: None,
        waiting: None,
    }
}

/// The debit sum of a voucher the engine checked (it equals the credit sum). `None` on overflow.
fn debit_total(voucher: &Voucher) -> Option<Paise> {
    let mut total = Paise::ZERO;
    for line in &voucher.ledger_lines {
        match line.amount.side {
            DrCr::Dr => total = total.checked_add(line.amount.amount).ok()?,
            DrCr::Cr => {}
        }
    }
    Some(total)
}
