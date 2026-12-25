//! What a party ledger's own form keeps beside the ledger (round s111): its credit limit, the check
//! for overdue bills, whether post-dated receipts count, and its details under the MSMED Act.
//!
//! They are stored where the Credit limits and MSME suppliers screens store them, by the same
//! rules. The ledger and all of them are one commit: saved together or not at all.

use ledgerly_core::{LedgerId, Outcome, Paise};
use ledgerly_model::{Books, CreditTerms, Ledger, MasterSnapshot, MsmeHistory};
use ledgerly_store::Event;

use crate::books_changed::BooksChange;
use crate::command::{Command, CommandResult};
use crate::credit_limit::{CREDIT_POST_DATED_PREFIX, POST_DATED_COUNT, terms_of};
use crate::error::ApiError;
use crate::facade::{Api, Committed};
use crate::msme::msme_setting;

/// What is kept beside a party ledger.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartyTerms {
    /// The most the party may owe; `None` is no limit, zero is no credit.
    pub limit: Option<Paise>,
    /// Whether its overdue bills are looked at when a voucher raises what it owes.
    pub check_overdue: bool,
    /// Whether its post-dated receipts count against the limit before their date.
    pub count_post_dated: bool,
    /// Its dated details under the MSMED Act.
    pub msme: MsmeHistory,
}

impl PartyTerms {
    fn credit(&self, ledger: LedgerId) -> CreditTerms {
        CreditTerms {
            ledger,
            limit: self.limit,
            check_overdue: self.check_overdue,
        }
    }
}

/// The ledger the events of a create or an alter leave.
fn ledger_in(events: &[Event]) -> Option<&Ledger> {
    events.iter().find_map(|event| {
        if let Event::MasterCreated(MasterSnapshot::Ledger(l))
        | Event::MasterAltered {
            after: MasterSnapshot::Ledger(l),
            ..
        } = event
        {
            Some(l)
        } else {
            None
        }
    })
}

impl Api {
    /// What is kept beside `ledger`; nothing for one that has none of it.
    ///
    /// # Errors
    /// As [`Api::credit_terms`] and [`Api::msme_suppliers`].
    pub fn party_terms(&self, ledger: LedgerId) -> Result<Outcome<PartyTerms>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let credit = terms_of(&books.masters, ledger);
        Ok(Outcome::Value(PartyTerms {
            limit: credit.limit,
            check_overdue: credit.check_overdue,
            count_post_dated: self.counts_post_dated()?.contains(&ledger),
            msme: self.msme_suppliers()?.remove(&ledger).unwrap_or_default(),
        }))
    }

    /// The events that make what is kept beside `ledger` in `books` be `terms`.
    fn plan_terms(
        &self,
        books: &Books,
        ledger: LedgerId,
        terms: &PartyTerms,
    ) -> Result<Outcome<Vec<Event>>, ApiError> {
        let credit = [terms.credit(ledger)];
        let mut events = match ledgerly_engine::credit_limit::set_credit_terms(&credit, books)? {
            Outcome::Value(events) => events,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut settings = vec![(
            format!("{CREDIT_POST_DATED_PREFIX}{}", ledger.0),
            if terms.count_post_dated {
                POST_DATED_COUNT.to_owned()
            } else {
                String::new()
            },
        )];
        match msme_setting(books, ledger, &terms.msme)? {
            Outcome::Value(setting) => settings.push(setting),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
        for (key, after) in settings {
            let before = self.setting(&key)?.unwrap_or_default();
            if before != after {
                events.push(Event::SettingChanged { key, before, after });
            }
        }
        Ok(Outcome::Value(events))
    }

    /// Creates or alters a party ledger (`cmd`) and makes what is kept beside it be `terms`, in one
    /// commit. For an alteration `opened` is the ledger and its terms as the form showed them, and
    /// it is saved only while the books still hold both. A user whose level may not change one of
    /// the parts saves none of them.
    ///
    /// # Errors
    /// [`ApiError::BooksChanged`] with [`BooksChange::ThisRecord`] when the ledger or its terms were
    /// changed since; [`ApiError::Engine`] when the engine refuses the ledger or its credit terms;
    /// as [`Api::execute`]. Nothing is written then.
    pub fn save_party_ledger(
        &mut self,
        opened: Option<&(MasterSnapshot, PartyTerms)>,
        cmd: &Command,
        terms: &PartyTerms,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        self.reload_if_stale()?;
        let planned = |api: &Api| {
            if let Some((ledger, _)) = opened {
                api.refuse_if_altered(ledger)?;
            }
            let mut events = match api.plan(cmd.clone())? {
                Outcome::Value(events) => events,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
            let mut books = match api.cached_books()? {
                Outcome::Value(books) => books.clone(),
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
            // An alteration of the terms alone leaves the ledger as it was.
            let altered = if let Command::AlterLedger(ledger) = cmd {
                Some(ledger)
            } else {
                None
            };
            let Some(ledger) = ledger_in(&events).or(altered).cloned() else {
                return Ok(Outcome::unsupported(
                    "a party's terms",
                    "they are saved with the ledger being created or altered",
                ));
            };
            if let Some((_, shown)) = opened {
                let now = match api.party_terms(ledger.id)? {
                    Outcome::Value(now) => now,
                    Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
                };
                if now != *shown {
                    return Err(ApiError::BooksChanged(BooksChange::ThisRecord(ledger.name)));
                }
            }
            let id = ledger.id;
            books.masters.ledgers.insert(id, ledger);
            Ok(api.plan_terms(&books, id, terms)?.map(|more| {
                events.extend(more);
                events
            }))
        };
        Ok(
            match self.commit_planned(None, |_| Vec::new(), &[], planned)? {
                Outcome::Value(Committed::Nothing) => Outcome::Value(CommandResult::unchanged()),
                Outcome::Value(Committed::Saved(events, receipt)) => {
                    Outcome::Value(CommandResult::committed(&events, receipt))
                }
                Outcome::Unsupported(u) => Outcome::Unsupported(u),
            },
        )
    }
}
