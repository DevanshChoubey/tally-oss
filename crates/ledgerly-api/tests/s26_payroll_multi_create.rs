//! S26 cp7: Multi Create of employee groups and employees, all rows in one commit.
//!
//! Provenance: `derived` from help.tallysolutions.com/payroll-create-employee-group-master-tally/
//! and /payroll-create-employees-tally/ (read 2026-11-30): Multi Create (Alt+H) takes several
//! groups (Name of Employee Group, Under) or employees (Employee Name, Under, Date of joining)
//! in one screen and Ctrl+A saves them. Ledgerly saves the rows together or not at all: a row
//! the API refuses names its row and saves nothing.
//!
//! Seen failing (cp7, `$TMPDIR/cp7-fail-3.log`) against a stub that saved row by row, so the
//! rows before a refused one stayed saved.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_payroll_fixture;

use ledgerly_api::payroll::rules::masters::{EmployeeGroup, EmployeeGroupId, EmployeeId};
use ledgerly_core::Outcome;
use s26_payroll_fixture::*;

fn group(name: &str, under: Option<EmployeeGroupId>) -> EmployeeGroup {
    // The id is the API's to give: whatever is sent is not kept.
    EmployeeGroup {
        id: EmployeeGroupId(0),
        name: name.to_owned(),
        under,
    }
}

#[test]
fn several_groups_are_saved_with_ids_from_the_api() {
    let (_dir, mut api) = payroll_file();
    let out = api
        .create_employee_groups(&[group("Assembly", None), group("Night shift", Some(FACTORY))])
        .unwrap();
    // provenance: derived: the fixture records groups 1 (Factory) and 2 (Office), so the next
    // ids are 3 and 4, in the rows' order.
    assert_eq!(
        out,
        Outcome::Value(vec![EmployeeGroupId(3), EmployeeGroupId(4)])
    );
    let m = api.payroll_masters().unwrap();
    assert_eq!(m.groups[&EmployeeGroupId(3)].name, "Assembly");
    assert_eq!(m.groups[&EmployeeGroupId(3)].under, None);
    assert_eq!(m.groups[&EmployeeGroupId(4)].name, "Night shift");
    assert_eq!(m.groups[&EmployeeGroupId(4)].under, Some(FACTORY));
}

#[test]
fn a_refused_group_row_saves_no_row() {
    let (_dir, mut api) = payroll_file();
    let before = api.payroll_masters().unwrap();
    // Row 2 repeats row 1's name, in another case.
    let out = api
        .create_employee_groups(&[group("Assembly", None), group("ASSEMBLY", None)])
        .unwrap();
    assert_eq!(api.payroll_masters().unwrap(), before, "a row was saved");
    // provenance: derived: put_employee_group's refusal of a repeated name, naming the row.
    assert_eq!(
        out,
        Outcome::unsupported("Employee group", "row 2: a group named ASSEMBLY exists")
    );
    // Row 2 names a group that does not exist.
    let out = api
        .create_employee_groups(&[
            group("Assembly", None),
            group("Packing", Some(EmployeeGroupId(9))),
        ])
        .unwrap();
    assert_eq!(api.payroll_masters().unwrap(), before, "a row was saved");
    // provenance: derived: put_employee_group's refusal of a missing parent, naming the row.
    assert_eq!(
        out,
        Outcome::unsupported(
            "Employee group",
            "row 2: there is no employee group with id 9"
        )
    );
}

#[test]
fn several_employees_are_saved_and_a_refused_row_saves_none() {
    let (_dir, mut api) = payroll_file();
    let before = api.payroll_masters().unwrap();
    let next = match api.next_employee_id().unwrap() {
        Outcome::Value(id) => id,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let first = employee(EmployeeId(0), "Sunita Kale", FACTORY);
    let missing = employee(EmployeeId(0), "Kiran Joshi", EmployeeGroupId(9));
    let out = api.create_employees(&[first.clone(), missing]).unwrap();
    assert_eq!(api.payroll_masters().unwrap(), before, "a row was saved");
    // provenance: derived: put_employee's refusal of a missing group, naming the row.
    assert_eq!(
        out,
        Outcome::unsupported("Employee", "row 2: there is no employee group with id 9")
    );
    // A PF number is one member's: the second employee has another.
    let mut second = employee(EmployeeId(0), "Kiran Joshi", OFFICE);
    second.pf.pf_number = "MH/PUN/0012345/000/0000002".to_owned();
    let out = api.create_employees(&[first, second]).unwrap();
    // provenance: derived: the ids follow the largest recorded, in the rows' order.
    let ids = vec![next, EmployeeId(next.0 + 1)];
    assert_eq!(out, Outcome::Value(ids.clone()));
    let m = api.payroll_masters().unwrap();
    assert_eq!(m.employees[&ids[0]].name, "Sunita Kale");
    assert_eq!(m.employees[&ids[0]].group, Some(FACTORY));
    assert_eq!(m.employees[&ids[1]].name, "Kiran Joshi");
    assert_eq!(m.employees[&ids[1]].group, Some(OFFICE));
}

#[test]
fn an_empty_batch_is_refused() {
    let (_dir, mut api) = payroll_file();
    // provenance: derived: Multi Create with no row has nothing to save.
    assert_eq!(
        api.create_employee_groups(&[]).unwrap(),
        Outcome::unsupported("Employee group", "enter at least one row")
    );
    assert_eq!(
        api.create_employees(&[]).unwrap(),
        Outcome::unsupported("Employee", "enter at least one row")
    );
}

#[test]
fn two_rows_with_one_name_are_refused_and_save_nothing() {
    let (_dir, mut api) = payroll_file();
    let before = api.payroll_masters().unwrap();
    let rows = [
        employee(EmployeeId(0), "Sunita Kale", FACTORY),
        employee(EmployeeId(0), "sunita kale", OFFICE),
    ];
    let out = api.create_employees(&rows).unwrap();
    // provenance: derived: put_employee refuses a name recorded in any case; the second row
    // meets the first one's name, so it is refused, naming its row.
    assert_eq!(
        out,
        Outcome::unsupported("Employee", "row 2: an employee named sunita kale exists")
    );
    assert_eq!(api.payroll_masters().unwrap(), before, "a row was saved");
}
