//! Credit limits at saving (round s110). What counts against a limit is in
//! [`ledgerly_engine::credit_limit`]; this module decides what a change that passes one does.
//!
//! The company chooses ([`Api::set_credit_policy`]): **warn** (the default, and the setting of a
//! company that never chose) or **refuse**. The vendor's older page describes both kinds of
//! behaviour: the message comes up while the voucher is accepted, and "enter a lower value or get
//! the credit limit raised"
//! (<https://help.tallysolutions.com/docs/te9rel53/Advanced_Features/Advanced_Accounting_Features/Exceeding_Credit_Limits.htm>,
//! read 2026-12-21).
//!
//! - Under **warn** nothing is written the first time: the change comes back as
//!   [`ApiError::CreditLimit`] and the question is kept for the screen
//!   ([`Api::take_credit_question`]). Saved again with that answer
//!   ([`Api::with_credit_accepted`]), it goes in, and the audit record of the change carries the
//!   figures as its reason. When the figures moved in between (another computer posted a sale),
//!   the question is asked again with the new ones.
//! - Under **refuse** nothing is written, and there is no answer that changes it.
//! - **Imports** and the **command line** have nobody to ask. Under warn the voucher goes in, the
//!   import names it in its notes (the command line prints it), and the audit record has the
//!   reason; under refuse it is not taken, and it is listed with the figures like any other
//!   refused row. A pull from the other program copies books as they are and is never stopped: it
//!   ends by naming the parties past their terms.
//!
//! When the overdue bills of a party cannot be read, that is asked about too, under either choice:
//! it is not known to break the terms, so it is not refused, and it is never passed in silence.

use std::collections::BTreeSet;
use std::fmt;

use ledgerly_core::{DrCr, LedgerId, Outcome, Paise, SignedAmount, format::format_inr};
use ledgerly_engine::credit_limit::{
    CreditExcess, CreditPosition, OverdueBill, check_events_counting, positions_counting,
    takes_credit_terms,
};
use ledgerly_model::{CreditTerms, Masters};
use ledgerly_store::{Actor, Event};

use crate::error::ApiError;
use crate::facade::Api;

/// The setting of what a change past a credit limit does: `warn` or `refuse`.
pub const CREDIT_POLICY_KEY: &str = "credit_limit.policy";

/// The start of the setting of a party whose post-dated receipts count against its limit before
/// their date: `credit_limit.post_dated.<ledger id>` (round s111). Kept only for a party that has
/// the choice on.
pub const CREDIT_POST_DATED_PREFIX: &str = "credit_limit.post_dated.";

/// The value of that setting; empty takes it back.
pub(crate) const POST_DATED_COUNT: &str = "count";

/// What a change that passes a party's credit limit, or gives credit to a party with overdue
/// bills, does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CreditPolicy {
    /// The user is asked once and may save it all the same.
    #[default]
    Warn,
    /// It is not saved.
    Refuse,
}

/// Why a change was held back for its parties' credit terms. Nothing was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditRefusal {
    /// The parties whose terms it would break.
    pub parties: Vec<CreditExcess>,
    /// `true` when the company refuses it; `false` when it may be saved once confirmed.
    pub refused: bool,
}

impl fmt::Display for CreditRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&credit_text(&self.parties))?;
        f.write_str(if self.refused {
            " The company does not allow this, so it was not saved."
        } else {
            " It was not saved."
        })
    }
}

/// One party ledger on the Credit Limits screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditTermsRow {
    /// The terms it has; no limit and no check when it has none.
    pub terms: CreditTerms,
    /// The ledger's name.
    pub party: String,
    /// The name of its group.
    pub group: String,
    /// Whether its overdue bills can be checked (it keeps balances bill by bill).
    pub bill_wise: bool,
}

/// How a change past a party's terms is answered.
#[derive(Debug, Default)]
enum Consent {
    /// Nobody answered yet: the question is raised.
    #[default]
    Ask,
    /// The user saw these figures and said yes.
    Accepted(Vec<CreditExcess>),
    /// Nobody is there to ask; each party is told with this.
    Unattended(fn(&str)),
}

/// What the save checks keep between calls.
#[derive(Debug, Default)]
pub(crate) struct CreditGate {
    consent: Consent,
    question: Option<Vec<CreditExcess>>,
    notes: Vec<String>,
}

/// `amount` with its side, as the reports write a balance.
fn sided(amount: SignedAmount) -> String {
    let side = match amount.side {
        DrCr::Dr => "Dr",
        DrCr::Cr => "Cr",
    };
    if amount.amount.is_zero() {
        format_inr(amount.amount)
    } else {
        format!("{} {side}", format_inr(amount.amount))
    }
}

/// What a balance with post-dated receipts already taken off says of them.
fn less_post_dated(receipts: Paise) -> String {
    if receipts.is_zero() {
        String::new()
    } else {
        format!(" after post-dated receipts of {}", format_inr(receipts))
    }
}

/// The bills past their due date in words: how many, and the oldest.
fn overdue_text(bills: &[OverdueBill]) -> Option<String> {
    let oldest = bills.first()?;
    Some(format!(
        "{} overdue {}, the oldest '{}' for {} due on {}",
        bills.len(),
        if bills.len() == 1 { "bill" } else { "bills" },
        oldest.name,
        format_inr(oldest.open),
        oldest.due
    ))
}

/// What is wrong with each party's credit, one sentence or more for each: the balance, this
/// voucher, the limit and the excess, then the overdue bills.
#[must_use]
pub fn credit_text(parties: &[CreditExcess]) -> String {
    let mut out = Vec::new();
    for p in parties {
        if let (Some(limit), false) = (p.limit, p.excess.is_zero()) {
            out.push(format!(
                "{} would be over its credit limit by {}: balance {}{}, this voucher {}, new \
                 balance {}, limit {}.",
                p.party,
                format_inr(p.excess),
                sided(p.balance),
                less_post_dated(p.post_dated),
                sided(p.voucher),
                sided(p.after),
                format_inr(limit)
            ));
        }
        match &p.overdue {
            Outcome::Value(bills) => {
                out.extend(overdue_text(bills).map(|t| format!("{} has {t}.", p.party)));
            }
            Outcome::Unsupported(u) => out.push(format!(
                "The overdue bills of {} could not be checked: {}.",
                p.party, u.reason
            )),
        }
    }
    out.join(" ")
}

impl CreditGate {
    /// What the change found past `parties`' terms does under `policy`, for `actor`: `Ok` with
    /// the reason for its audit record, or the error that holds it back.
    fn decide(
        &mut self,
        parties: Vec<CreditExcess>,
        policy: CreditPolicy,
        actor: &Actor,
    ) -> Result<String, ApiError> {
        let text = credit_text(&parties);
        let refused =
            policy == CreditPolicy::Refuse && parties.iter().any(CreditExcess::breaks_terms);
        if refused {
            return Err(ApiError::CreditLimit(CreditRefusal {
                parties,
                refused: true,
            }));
        }
        if matches!(actor, Actor::Import { .. }) {
            self.notes.push(text.clone());
            return Ok(format!("Imported without a question. {text}"));
        }
        match &self.consent {
            Consent::Unattended(tell) => {
                tell(&text);
                Ok(format!("Saved without a question. {text}"))
            }
            Consent::Accepted(seen) if *seen == parties => {
                Ok(format!("Saved after the credit warning. {text}"))
            }
            Consent::Accepted(_) | Consent::Ask => {
                self.question = Some(parties.clone());
                Err(ApiError::CreditLimit(CreditRefusal {
                    parties,
                    refused: false,
                }))
            }
        }
    }
}

/// The credit terms of `ledger`: no limit and no check when none are kept.
pub(crate) fn terms_of(masters: &Masters, ledger: LedgerId) -> CreditTerms {
    masters
        .credit_terms
        .get(&ledger)
        .copied()
        .unwrap_or(CreditTerms {
            ledger,
            limit: None,
            check_overdue: false,
        })
}

impl Api {
    /// What a change past a credit limit does in this company.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the audit log cannot be read; [`ApiError::BadSetting`] when the
    /// stored word is not one of the two (it is not guessed).
    pub fn credit_policy(&self) -> Result<CreditPolicy, ApiError> {
        match self.setting(CREDIT_POLICY_KEY)?.as_deref() {
            None | Some("warn") => Ok(CreditPolicy::Warn),
            Some("refuse") => Ok(CreditPolicy::Refuse),
            Some(other) => Err(ApiError::BadSetting {
                key: CREDIT_POLICY_KEY.to_owned(),
                value: other.to_owned(),
            }),
        }
    }

    /// Stores what a change past a credit limit does, as an audited setting change.
    ///
    /// # Errors
    /// [`ApiError::AccessDenied`] when the user's level may not alter company settings;
    /// [`ApiError::Store`] when the change cannot be written.
    pub fn set_credit_policy(&mut self, policy: CreditPolicy) -> Result<(), ApiError> {
        if self.credit_policy().is_ok_and(|now| now == policy) {
            return Ok(());
        }
        self.change_setting(
            CREDIT_POLICY_KEY,
            match policy {
                CreditPolicy::Warn => "warn",
                CreditPolicy::Refuse => "refuse",
            },
        )
    }

    /// Runs `save` with the user's answer that the parties in `seen` may go past their terms.
    /// The answer holds for these figures and this call only.
    pub fn with_credit_accepted<T>(
        &mut self,
        seen: Vec<CreditExcess>,
        save: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let before = std::mem::replace(&mut self.credit.consent, Consent::Accepted(seen));
        let done = save(self);
        self.credit.consent = before;
        done
    }

    /// Says that nobody can answer a credit question in this session (the command line): under
    /// warn a change goes in, and `tell` is given what it passed.
    pub fn save_credit_unattended(&mut self, tell: fn(&str)) {
        self.credit.consent = Consent::Unattended(tell);
    }

    /// The question the last change raised, if it raised one; asked for once.
    pub fn take_credit_question(&mut self) -> Option<Vec<CreditExcess>> {
        self.credit.question.take()
    }

    /// What the changes of an import passed, since last asked.
    pub(crate) fn take_credit_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.credit.notes)
    }

    /// The parties whose terms `events` would break, on the books held.
    fn credit_excess(&self, events: &[Event]) -> Result<Vec<CreditExcess>, ApiError> {
        match self.cached_books()? {
            Outcome::Value(books) => Ok(check_events_counting(
                events,
                books,
                self.clock_date(),
                &self.counts_post_dated()?,
            )?),
            // Books that cannot be replayed take no voucher in the first place.
            Outcome::Unsupported(_) => Ok(Vec::new()),
        }
    }

    /// Holds `events` back when they break a party's credit terms and nobody said yes; otherwise
    /// the reason their audit record gives, or `None` when they break nothing.
    pub(crate) fn credit_gate(
        &mut self,
        events: &[Event],
        actor: &Actor,
    ) -> Result<Option<String>, ApiError> {
        self.credit.question = None;
        let parties = self.credit_excess(events)?;
        if parties.is_empty() {
            return Ok(None);
        }
        let policy = self.credit_policy()?;
        self.credit.decide(parties, policy, actor).map(Some)
    }

    /// Why the company refuses `events` for a party's credit terms, for the check that runs while
    /// a voucher is typed. A change that is only asked about can be saved, so it is `None`.
    pub(crate) fn credit_refusal(&self, events: &[Event]) -> Result<Option<String>, ApiError> {
        let parties = self.credit_excess(events)?;
        if !parties.iter().any(CreditExcess::breaks_terms)
            || self.credit_policy()? == CreditPolicy::Warn
        {
            return Ok(None);
        }
        Ok(Some(
            CreditRefusal {
                parties,
                refused: true,
            }
            .to_string(),
        ))
    }

    /// The parties whose post-dated receipts count against their limit as soon as they are saved;
    /// off for a party unless the user chose it ([`ledgerly_engine::credit_limit`] has the source).
    ///
    /// # Errors
    /// [`ApiError::BadSetting`] for a stored word this build cannot read; [`ApiError::Store`] when
    /// the journal cannot be read.
    pub(crate) fn counts_post_dated(&self) -> Result<BTreeSet<LedgerId>, ApiError> {
        let mut out = BTreeSet::new();
        for record in self.journal()?.iter() {
            let Event::SettingChanged { key, after, .. } = &record.event else {
                continue;
            };
            let Some(id) = key.strip_prefix(CREDIT_POST_DATED_PREFIX) else {
                continue;
            };
            let bad = || ApiError::BadSetting {
                key: key.clone(),
                value: after.clone(),
            };
            let ledger = LedgerId(id.parse().map_err(|_| bad())?);
            match after.as_str() {
                POST_DATED_COUNT => {
                    out.insert(ledger);
                }
                "" => {
                    out.remove(&ledger);
                }
                _ => return Err(bad()),
            }
        }
        Ok(out)
    }

    /// Every ledger under Sundry Debtors and Sundry Creditors with its credit terms, by name.
    ///
    /// # Errors
    /// [`ApiError::Stale`] after a saved change whose reload failed;
    /// [`ApiError::SignInRequired`].
    pub fn credit_terms(&self) -> Result<Outcome<Vec<CreditTermsRow>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut rows: Vec<CreditTermsRow> = books
            .masters
            .ledgers
            .values()
            .filter(|ledger| takes_credit_terms(books, ledger))
            .map(|ledger| CreditTermsRow {
                terms: terms_of(&books.masters, ledger.id),
                party: ledger.name.clone(),
                group: ledger
                    .group
                    .and_then(|id| books.masters.groups.get(&id))
                    .map_or_default(|group| group.name.clone()),
                bill_wise: ledger.bill_wise.is_some(),
            })
            .collect();
        rows.sort_by(|a, b| (&a.party, a.terms.ledger).cmp(&(&b.party, b.terms.ledger)));
        Ok(Outcome::Value(rows))
    }

    /// The parties past their terms today, a sentence each: what a pull from the other program
    /// ends with.
    pub(crate) fn credit_standing_notes(&self) -> Result<Vec<String>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(_) => return Ok(Vec::new()),
        };
        Ok(
            positions_counting(books, self.clock_date(), &self.counts_post_dated()?)?
                .iter()
                .filter_map(standing_note)
                .collect(),
        )
    }
}

/// What is wrong with a party's credit as the books stand, or `None` when nothing is.
fn standing_note(p: &CreditPosition) -> Option<String> {
    let mut said = Vec::new();
    if let (Some(limit), false) = (p.terms.limit, p.excess == Paise::ZERO) {
        said.push(format!(
            "over its credit limit by {}: balance {}{}, limit {}",
            format_inr(p.excess),
            sided(p.balance),
            if p.post_dated.is_zero() {
                String::new()
            } else {
                format!(" less post-dated receipts of {}", format_inr(p.post_dated))
            },
            format_inr(limit)
        ));
    }
    match &p.overdue {
        Outcome::Value(bills) => said.extend(overdue_text(bills)),
        Outcome::Unsupported(u) => {
            said.push(format!("overdue bills could not be checked: {}", u.reason));
        }
    }
    (!said.is_empty()).then(|| format!("credit of '{}': {}", p.party, said.join("; ")))
}
