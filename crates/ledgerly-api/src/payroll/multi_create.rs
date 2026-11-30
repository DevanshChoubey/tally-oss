//! Multi Create of employee groups and employees (help.tallysolutions.com
//! /payroll-create-employee-group-master-tally/ and /payroll-create-employees-tally/, read
//! 2026-11-30: Alt+H, several rows, Ctrl+A saves): the rows are saved in one commit, or none is.
//!
//! Each row gets the next id and is checked as `put_employee_group` or `put_employee` checks
//! one, against the recorded masters and the rows before it, so two rows cannot share a name.
//! A refused row names its place ("row 2: ...") and nothing is saved.

use ledgerly_core::Outcome;
use ledgerly_payroll::check_employee;
use ledgerly_payroll::masters::{Employee, EmployeeGroup, EmployeeGroupId, EmployeeId};
use ledgerly_store::Event;

use super::masters::{
    EMPLOYEE_PREFIX, GROUP_PREFIX, employee_check, group_check, next_id, to_json,
};
use crate::error::ApiError;
use crate::facade::Api;

/// The refusal of row `at` (from 0), naming its place.
fn in_row<T>(at: usize, outcome: Outcome<()>) -> Option<Outcome<T>> {
    match outcome {
        Outcome::Value(()) => None,
        Outcome::Unsupported(u) => Some(Outcome::unsupported(
            u.what,
            format!("row {}: {}", at + 1, u.reason),
        )),
    }
}

impl Api {
    /// Creates every group of `rows` in one commit, with ids the API gives in the rows' order
    /// (the ids in `rows` are not kept). A refused row saves no row.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::BadSetting`].
    pub fn create_employee_groups(
        &mut self,
        rows: &[EmployeeGroup],
    ) -> Result<Outcome<Vec<EmployeeGroupId>>, ApiError> {
        if rows.is_empty() {
            return Ok(Outcome::unsupported(
                "Employee group",
                "enter at least one row",
            ));
        }
        let mut m = self.payroll_masters()?;
        let mut events = Vec::new();
        let mut ids = Vec::new();
        for (at, row) in rows.iter().enumerate() {
            let id = match next_id(m.groups.keys().next_back().map(|i| i.0), "employee group") {
                Outcome::Value(id) => EmployeeGroupId(id),
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
            let group = EmployeeGroup {
                id,
                name: row.name.clone(),
                under: row.under,
            };
            if let Some(refused) = in_row(at, group_check(&m, &group)) {
                return Ok(refused);
            }
            let key = format!("{GROUP_PREFIX}{}", id.0);
            events.push(self.created(&key, &group)?);
            m.groups.insert(id, group);
            ids.push(id);
        }
        let actor = self.actor().clone();
        self.commit_as(&events, &actor)?;
        Ok(Outcome::Value(ids))
    }

    /// Creates every employee of `rows` in one commit, with ids the API gives in the rows'
    /// order (the ids in `rows` are not kept). A refused row saves no row.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::BadSetting`].
    pub fn create_employees(
        &mut self,
        rows: &[Employee],
    ) -> Result<Outcome<Vec<EmployeeId>>, ApiError> {
        if rows.is_empty() {
            return Ok(Outcome::unsupported("Employee", "enter at least one row"));
        }
        let mut m = self.payroll_masters()?;
        let mut events = Vec::new();
        let mut ids = Vec::new();
        for (at, row) in rows.iter().enumerate() {
            let id = match next_id(m.employees.keys().next_back().map(|i| i.0), "employee") {
                Outcome::Value(id) => EmployeeId(id),
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
            let mut employee = row.clone();
            employee.id = id;
            if let Some(refused) = in_row(at, check_employee(&employee)) {
                return Ok(refused);
            }
            if let Some(refused) = in_row(at, employee_check(&m, &employee)) {
                return Ok(refused);
            }
            let key = format!("{EMPLOYEE_PREFIX}{}", id.0);
            events.push(self.created(&key, &employee)?);
            m.employees.insert(id, employee);
            ids.push(id);
        }
        let actor = self.actor().clone();
        self.commit_as(&events, &actor)?;
        Ok(Outcome::Value(ids))
    }

    /// The event that stores `value` under the new master's `key`.
    fn created<T: serde::Serialize>(&self, key: &str, value: &T) -> Result<Event, ApiError> {
        Ok(Event::SettingChanged {
            key: key.to_owned(),
            before: self.setting(key)?.unwrap_or_default(),
            after: to_json(key, value)?,
        })
    }
}
