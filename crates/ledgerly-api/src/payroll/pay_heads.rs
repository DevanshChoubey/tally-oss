//! A pay head with its ledger, as the pay head screen creates, alters and deletes it.
//!
//! The help's pay head screen (Alt+G > Create Master > Pay Head) creates the ledger itself, with
//! its Name and Under, and Ctrl+A saves both
//! (<https://help.tallysolutions.com/earnings-pay-head-with-calculation-type-as-attendance-payroll/>,
//! <https://help.tallysolutions.com/professional-tax-deduction-pay-head-tally/>,
//! <https://help.tallysolutions.com/payroll-create-loans-and-advances-pay-head-tally/>,
//! <https://help.tallysolutions.com/payroll-employers-eps-contribution-pay-head/> and
//! <https://help.tallysolutions.com/payroll-create-gratuity-pay-head-tally/>, read 2026-11-30).
//! Here the ledger is created, altered or deleted by the engine's ledger command, and the pay
//! head's payroll settings are written in the same audited commit, so a refused pay head leaves
//! no ledger and a refused ledger leaves no pay head.

use ledgerly_core::{GroupId, LedgerId, Outcome, Paise, SignedAmount, Unsupported};
use ledgerly_model::{Books, Ledger};
use ledgerly_payroll::check_pay_head;
use ledgerly_payroll::masters::PayHead;
use ledgerly_store::Event;

use super::masters::{Needs, PAY_HEAD_PREFIX, refuse, to_json};
use crate::command::{self, Command};
use crate::error::ApiError;
use crate::facade::Api;

/// The ledger side of a pay head, as its screen edits it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayHeadLedger {
    /// "Name": the ledger's name, which is the pay head's.
    pub name: String,
    /// "Under": the account group the ledger is under.
    pub under: GroupId,
}

impl Api {
    /// Creates a pay head with its ledger in one audited commit and returns the ledger's id. The
    /// pay head is checked first, with the rules of [`Api::put_pay_head`]; a refused pay head
    /// writes nothing, nor does a ledger the engine refuses. `head.ledger` is ignored: the new
    /// ledger's id is used.
    ///
    /// # Errors
    /// [`ApiError::Engine`] when the engine refuses the ledger (nothing is written);
    /// [`ApiError::Store`] or [`ApiError::BadSetting`].
    pub fn create_pay_head(
        &mut self,
        ledger: &PayHeadLedger,
        head: &PayHead,
    ) -> Result<Outcome<LedgerId>, ApiError> {
        let books = match self.checked_books(head)? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let new = Ledger {
            ineligible_itc: None,
            id: LedgerId(0),
            name: ledger.name.clone(),
            aliases: Vec::new(),
            group: Some(ledger.under),
            opening: SignedAmount::dr(Paise::ZERO),
            bill_wise: None,
            cost_centres_applicable: false,
            party: None,
            bank: None,
            tax: None,
            gst: None,
            reserved: None,
            tally: None,
            closing_values: Vec::new(),
        };
        let cmd = Command::CreateLedger(new);
        let taken = self.taken_id(&cmd, &books)?;
        let cmd = command::assign_ids(cmd, &books, taken)?;
        let Command::CreateLedger(new) = &cmd else {
            return Ok(Outcome::unsupported(
                "Pay head",
                "the ledger was not given an id",
            ));
        };
        let id = new.id;
        let mut head = head.clone();
        head.ledger = id;
        let event = self.head_event(&head)?;
        match self.execute_with(cmd, None, |_| vec![event.clone()])? {
            Outcome::Value(_) => Ok(Outcome::Value(id)),
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }

    /// Alters a pay head and its ledger's name and Under in one audited commit. The ledger keeps
    /// every other field. The pay head is checked first, with the rules of
    /// [`Api::put_pay_head`].
    ///
    /// # Errors
    /// As [`Api::create_pay_head`].
    pub fn alter_pay_head(
        &mut self,
        ledger: &PayHeadLedger,
        head: &PayHead,
    ) -> Result<Outcome<()>, ApiError> {
        let books = match self.checked_books(head)? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(stored) = books.masters.ledgers.get(&head.ledger) else {
            return refuse(
                "Pay head",
                format!("there is no ledger with id {}", head.ledger.0),
            );
        };
        let mut altered = stored.clone();
        altered.name.clone_from(&ledger.name);
        altered.group = Some(ledger.under);
        if altered == *stored {
            let (key, value) = head_setting(head)?;
            self.change_setting(&key, &value)?;
            return Ok(Outcome::Value(()));
        }
        let event = self.head_event(head)?;
        match self.execute_with(Command::AlterLedger(altered), None, |_| vec![event.clone()])? {
            Outcome::Value(_) => Ok(Outcome::Value(())),
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }

    /// Deletes a pay head and its ledger in one audited commit. A pay head listed in salary
    /// details, in another pay head's formula or in a posted payroll voucher is not deleted, and
    /// the refusal says what uses it.
    ///
    /// # Errors
    /// [`ApiError::Engine`] when the engine refuses to delete the ledger (nothing is written);
    /// [`ApiError::Store`] or [`ApiError::BadSetting`].
    pub fn delete_pay_head(&mut self, ledger: LedgerId) -> Result<Outcome<()>, ApiError> {
        let m = self.payroll_masters()?;
        let Some((what, name, uses)) = self.pay_head_uses(&m, ledger)? else {
            return refuse(
                "Pay head",
                format!("there is no pay head with id {}", ledger.0),
            );
        };
        if !uses.is_empty() {
            return refuse(what, format!("{name} is in use: {}", uses.join("; ")));
        }
        let key = format!("{PAY_HEAD_PREFIX}{}", ledger.0);
        let event = Event::SettingChanged {
            before: self.setting(&key)?.unwrap_or_default(),
            key,
            after: String::new(),
        };
        match self.execute_with(Command::DeleteLedger(ledger), None, |_| vec![event.clone()])? {
            Outcome::Value(_) => Ok(Outcome::Value(())),
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }

    /// The refusal of a ledger's deletion when it is a pay head's: that would leave the pay head,
    /// and the salary details and formulas that list it, naming a ledger that is gone.
    /// [`Api::delete_pay_head`] looks at those and deletes both (round s110).
    ///
    /// # Errors
    /// [`ApiError::Store`] when the audit log cannot be read; [`ApiError::SignInRequired`].
    pub(crate) fn pay_head_ledger_guard(
        &self,
        cmd: &Command,
    ) -> Result<Option<Unsupported>, ApiError> {
        let Command::DeleteLedger(id) = cmd else {
            return Ok(None);
        };
        let kept = self.setting(&format!("{PAY_HEAD_PREFIX}{}", id.0))?;
        Ok(kept.filter(|head| !head.is_empty()).map(|_| Unsupported {
            what: "Deleting a pay head's ledger".to_owned(),
            reason: "it is a pay head; delete the pay head under Payroll, Masters, which deletes \
                     its ledger with it when nothing uses it"
                .to_owned(),
        }))
    }

    /// The books, once the pay head passes the checks of [`Api::put_pay_head`] that do not need
    /// its ledger.
    fn checked_books(&self, head: &PayHead) -> Result<Outcome<Books>, ApiError> {
        if head.statutory.is_some()
            && let Outcome::Unsupported(u) = self.payroll_gate("Pay head", Needs::Statutory)?
        {
            return Ok(Outcome::Unsupported(u));
        }
        if let Outcome::Unsupported(u) = check_pay_head(head) {
            return Ok(Outcome::Unsupported(u));
        }
        if let Outcome::Unsupported(u) = self.pay_head_references(head)? {
            return Ok(Outcome::Unsupported(u));
        }
        self.books()
    }

    /// The setting event that stores `head` under its ledger's key.
    fn head_event(&self, head: &PayHead) -> Result<Event, ApiError> {
        let (key, after) = head_setting(head)?;
        Ok(Event::SettingChanged {
            before: self.setting(&key)?.unwrap_or_default(),
            key,
            after,
        })
    }
}

/// The setting key and JSON value that store `head`.
fn head_setting(head: &PayHead) -> Result<(String, String), ApiError> {
    let key = format!("{PAY_HEAD_PREFIX}{}", head.ledger.0);
    let value = to_json(&key, head)?;
    Ok((key, value))
}
