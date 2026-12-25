//! The company's scenarios (round s111): a name and the voucher types whose provisional vouchers
//! a statement takes beside the actual ones ([`ledgerly_model::Scenario::WithTypes`]).
//!
//! <https://help.tallysolutions.com/scenarios/>, read 2026-12-25: "Enter a scenario Name";
//! "Ensure Include actuals is set to Yes"; "Select the voucher types to Include"; Exclude takes
//! out types "selected under Include"; "You can alter the Scenarios whenever your business
//! requirements change, and delete them when they are no longer needed". The actual vouchers are
//! always in, so a scenario is its name and the types left after Exclude.
//!
//! All scenarios are kept as one JSON list in a `SettingChanged` event under [`SCENARIOS_KEY`], as
//! the budgets are; the last one is in force, and each change records the list before and after.

use std::collections::BTreeSet;

use ledgerly_core::{Outcome, VoucherTypeId};
use ledgerly_model::Scenario;
use ledgerly_store::{AuditRecord, Event};
use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::facade::Api;

/// The setting key of the scenarios.
pub(crate) const SCENARIOS_KEY: &str = "scenario.masters";

/// A named scenario of the company.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioMaster {
    /// The name, unique among the company's scenarios whatever its capitals.
    pub name: String,
    /// The voucher types it includes, in the order of their ids.
    pub types: Vec<VoucherTypeId>,
}

impl ScenarioMaster {
    /// What a report is run with to be under this scenario.
    #[must_use]
    pub fn scenario(&self) -> Scenario {
        Scenario::WithTypes(self.types.clone())
    }
}

/// The stored text of the last `SettingChanged` under [`SCENARIOS_KEY`], if any.
fn last_text(records: &[AuditRecord]) -> Option<String> {
    records.iter().rev().find_map(|r| {
        if let Event::SettingChanged { key, after, .. } = &r.event
            && key == SCENARIOS_KEY
        {
            Some(after.clone())
        } else {
            None
        }
    })
}

fn scenarios_in(records: &[AuditRecord]) -> Result<Vec<ScenarioMaster>, ApiError> {
    match last_text(records) {
        None => Ok(Vec::new()),
        Some(text) if text.is_empty() => Ok(Vec::new()),
        Some(text) => serde_json::from_str(&text).map_err(|_| ApiError::BadSetting {
            key: SCENARIOS_KEY.to_owned(),
            value: text,
        }),
    }
}

fn no_scenario<T>(name: &str) -> Outcome<T> {
    Outcome::unsupported("scenario", format!("there is no scenario named {name}"))
}

impl Api {
    /// The company's scenarios, in the order they were created.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read; [`ApiError::BadSetting`] when the stored
    /// list cannot be read.
    pub fn scenarios(&self) -> Result<Vec<ScenarioMaster>, ApiError> {
        scenarios_in(&self.journal()?)
    }

    /// Creates a scenario of the provisional vouchers of `types`, as an audited setting change.
    ///
    /// `Unsupported` when the name is empty or already taken (case does not matter), no type is
    /// given, or one of them does not exist.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read or the change cannot be committed;
    /// [`ApiError::BadSetting`] when the stored list cannot be read.
    pub fn add_scenario(
        &mut self,
        name: &str,
        types: &[VoucherTypeId],
    ) -> Result<Outcome<()>, ApiError> {
        let mut all = self.scenarios()?;
        let made = match self.checked_scenario(&all, name, types)? {
            Outcome::Value(made) => made,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        all.push(made);
        self.store_scenarios(&all)
    }

    /// Gives the scenario `old` a name and types anew, as an audited setting change. Its place in
    /// the list stays.
    ///
    /// `Unsupported` when no scenario is named `old`, and as [`Api::add_scenario`].
    ///
    /// # Errors
    /// As [`Api::add_scenario`].
    pub fn alter_scenario(
        &mut self,
        old: &str,
        name: &str,
        types: &[VoucherTypeId],
    ) -> Result<Outcome<()>, ApiError> {
        let mut all = self.scenarios()?;
        let is_old = |s: &ScenarioMaster| s.name.eq_ignore_ascii_case(old.trim());
        let Some(at) = all.iter().position(is_old) else {
            return Ok(no_scenario(old));
        };
        let others: Vec<ScenarioMaster> = all.iter().filter(|s| !is_old(s)).cloned().collect();
        let made = match self.checked_scenario(&others, name, types)? {
            Outcome::Value(made) => made,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Some(slot) = all.get_mut(at) {
            *slot = made;
        }
        self.store_scenarios(&all)
    }

    /// Removes the scenario `name`, as an audited setting change. The vouchers stay as they are.
    ///
    /// `Unsupported` when no scenario has that name.
    ///
    /// # Errors
    /// As [`Api::add_scenario`].
    pub fn remove_scenario(&mut self, name: &str) -> Result<Outcome<()>, ApiError> {
        let mut all = self.scenarios()?;
        let before = all.len();
        all.retain(|s| !s.name.eq_ignore_ascii_case(name.trim()));
        if all.len() == before {
            return Ok(no_scenario(name));
        }
        self.store_scenarios(&all)
    }

    /// The scenario `name` with `types`, checked against the books and `others`.
    fn checked_scenario(
        &self,
        others: &[ScenarioMaster],
        name: &str,
        types: &[VoucherTypeId],
    ) -> Result<Outcome<ScenarioMaster>, ApiError> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(Outcome::unsupported("scenario", "a scenario needs a name"));
        }
        if others.iter().any(|s| s.name.eq_ignore_ascii_case(name)) {
            return Ok(Outcome::unsupported(
                "scenario",
                format!("a scenario named {name} already exists"),
            ));
        }
        let types: BTreeSet<VoucherTypeId> = types.iter().copied().collect();
        if types.is_empty() {
            return Ok(Outcome::unsupported(
                "scenario",
                "a scenario needs at least one voucher type; without one it is the actual books",
            ));
        }
        let books = match self.books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let held = &books.masters.voucher_types;
        if let Some(missing) = types.iter().find(|id| !held.contains_key(id)) {
            return Ok(Outcome::unsupported(
                "scenario",
                format!("there is no voucher type {}", missing.0),
            ));
        }
        Ok(Outcome::Value(ScenarioMaster {
            name: name.to_owned(),
            types: types.into_iter().collect(),
        }))
    }

    fn store_scenarios(&mut self, all: &[ScenarioMaster]) -> Result<Outcome<()>, ApiError> {
        let before = last_text(&self.journal()?).unwrap_or_default();
        let after = serde_json::to_string(all).map_err(|e| ApiError::BadSetting {
            key: SCENARIOS_KEY.to_owned(),
            value: e.to_string(),
        })?;
        let event = Event::SettingChanged {
            key: SCENARIOS_KEY.to_owned(),
            before,
            after,
        };
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(Outcome::Value(()))
    }
}
