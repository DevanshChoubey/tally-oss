//! The credit limit and the MSME details of a party on its own ledger form (round s111): the fields
//! as typed, what they come to, and the read of what is stored.
//!
//! They are the same facts the Credit limits and MSME suppliers screens keep, read and written by
//! the same rules, and saved with the ledger in one commit
//! ([`ledgerly_api::Api::save_party_ledger`]). The help has the limit and its options in the party's
//! ledger (<https://help.tallysolutions.com/set-up-receivables-and-payables-tracking-in-tallyprime/>,
//! read 2026-12-25). The form shows the newest MSME entry: another date makes a new entry, and the
//! older ones stay. A form whose stored facts are not read yet saves the ledger alone.

use ledgerly_api::{Api, PartyTerms};
use ledgerly_core::{FinancialYear, GroupId, LedgerId, Outcome};
use ledgerly_model::{Books, Masters, MsmeHistory, ReservedGroup};

use super::MasterError;
use super::check::invalid;
use crate::i18n::t;
use crate::screens::msme_suppliers::{EntryForm, fact_of, form_of_fact};

/// Where the stored facts of the ledger on the form stand.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Stored {
    /// The ledger is new: nothing is stored.
    #[default]
    New,
    /// They are being read.
    Reading,
    /// They were read.
    Read(PartyTerms),
    /// They could not be read, with the reason; they are left as they are.
    Unread(String),
}

/// The fields of the section.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TermsDraft {
    /// The credit limit as typed; empty is no limit.
    pub limit: String,
    /// Whether overdue bills are checked.
    pub check_overdue: bool,
    /// Whether post-dated receipts count against the limit before their date.
    pub count_post_dated: bool,
    /// The newest MSME entry; its supplier and what it alters are not used here.
    pub msme: EntryForm,
    /// What is stored.
    pub stored: Stored,
}

/// The terms a save is to leave, with those the form was opened with (`None` for a new ledger).
pub(super) type TermsChange = (Option<PartyTerms>, PartyTerms);

/// Whether a ledger under `group` is a party: under Sundry Debtors or Sundry Creditors.
pub(super) fn is_party(masters: &Masters, group: Option<GroupId>) -> bool {
    let mut at = group;
    // The hop bound stops a cyclic chart.
    for _ in 0..=masters.groups.len() {
        let Some(g) = at.and_then(|id| masters.groups.get(&id)) else {
            return false;
        };
        if matches!(
            g.reserved,
            Some(ReservedGroup::SundryDebtors | ReservedGroup::SundryCreditors)
        ) {
            return true;
        }
        at = g.parent;
    }
    false
}

/// Reads what is stored for `ledger`, what other programs saved included.
pub(super) fn read(api: &mut Api, ledger: LedgerId) -> Result<PartyTerms, String> {
    if api.catch_up().map_err(|e| e.to_string())? {
        crate::shell::submit::note_changed();
    }
    match api.party_terms(ledger).map_err(|e| e.to_string())? {
        Outcome::Value(terms) => Ok(terms),
        Outcome::Unsupported(u) => Err(u.reason),
    }
}

/// The fields of the newest entry of `history`.
fn newest(history: &MsmeHistory) -> EntryForm {
    history
        .facts()
        .last()
        .map_or_else(EntryForm::default, form_of_fact)
}

impl TermsDraft {
    /// The fields of `terms`.
    pub(super) fn of(terms: PartyTerms) -> Self {
        Self {
            limit: terms.limit.map_or_default(crate::ui::format::amount),
            check_overdue: terms.check_overdue,
            count_post_dated: terms.count_post_dated,
            msme: newest(&terms.msme),
            stored: Stored::Read(terms),
        }
    }

    /// Whether the fields can be typed in.
    pub(super) fn is_open(&self) -> bool {
        matches!(self.stored, Stored::New | Stored::Read(_))
    }

    /// Whether a field holds something.
    pub(super) fn in_use(&self) -> bool {
        !self.limit.trim().is_empty()
            || self.check_overdue
            || self.count_post_dated
            || self.msme != EntryForm::default()
    }

    /// What the fields change of a ledger under `group`; `None` when they change nothing, the
    /// ledger is no party, or what is stored was not read.
    ///
    /// # Errors
    /// The field that cannot be read, with the reason.
    pub(super) fn change(
        &self,
        books: &Books,
        group: Option<GroupId>,
    ) -> Result<Option<TermsChange>, MasterError> {
        let opened = match &self.stored {
            Stored::New => None,
            Stored::Read(terms) => Some(terms.clone()),
            Stored::Reading | Stored::Unread(_) => return Ok(None),
        };
        if !is_party(&books.masters, group) {
            return Ok(None);
        }
        let limit = if self.limit.trim().is_empty() {
            None
        } else {
            Some(super::parse_rupees(&t("ledger.terms.limit"), &self.limit)?)
        };
        let before = opened.clone().unwrap_or_default();
        let to = PartyTerms {
            limit,
            check_overdue: self.check_overdue,
            count_post_dated: self.count_post_dated,
            msme: self.history(&before.msme, books)?,
        };
        Ok((to != before).then_some((opened, to)))
    }

    /// `stored` with the entry typed: in place of the newest one when it has its date, beside it
    /// otherwise.
    fn history(&self, stored: &MsmeHistory, books: &Books) -> Result<MsmeHistory, MasterError> {
        if self.msme == newest(stored) {
            return Ok(stored.clone());
        }
        let field = t("msme.title");
        if self.msme == EntryForm::default() {
            return Err(invalid(&field, t("ledger.terms.msme_cleared")));
        }
        let fy = FinancialYear::containing(books.company.fy_start)
            .map_err(|e| invalid(&field, e.to_string()))?;
        let typed = EntryForm {
            // The entry is read as the MSME suppliers screen reads it; whose it is is known.
            supplier: Some(LedgerId(0)),
            ..self.msme.clone()
        };
        let (_, fact) = fact_of(&typed, fy).map_err(|why| invalid(&field, why))?;
        let mut facts = stored.facts().to_vec();
        if facts.last().is_some_and(|f| f.from == fact.from) {
            facts.pop();
        }
        facts.push(fact);
        MsmeHistory::new(facts).map_err(|why| invalid(&field, why))
    }
}
