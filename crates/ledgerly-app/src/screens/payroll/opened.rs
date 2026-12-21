//! What a payroll master was when its form opened (round s110). Each is kept as one whole setting,
//! so a save from a form opened before another user's change would undo that change; the save goes
//! through only while the books still hold what the form showed.

use ledgerly_api::payroll::masters::{PayrollConfig, PayrollMasters};
use ledgerly_api::payroll::rules::masters::{
    AttendanceType, Employee, EmployeeGroup, PayHead, PayrollUnit, SalaryDetails,
};
use ledgerly_api::{Api, ApiError};
use ledgerly_core::{GroupId, LedgerId, Outcome};

use super::masters_tab::RowId;
use super::pay_head_form::PayHeadBooks;
use crate::shell::submit::save_opened_as;

/// One master as it is stored.
#[derive(Debug, Clone, PartialEq)]
enum Record {
    Settings(PayrollConfig),
    Unit(PayrollUnit),
    Group(EmployeeGroup),
    Type(AttendanceType),
    Employee(Box<Employee>),
    /// With its ledger's name and Under, which the form alters too.
    PayHead(Box<PayHead>, Option<String>, Option<GroupId>),
    Salary(SalaryDetails),
}

/// The master `id` in `m`; `ledger` gives a pay head's ledger's name and group.
fn record(
    m: &PayrollMasters,
    id: RowId,
    ledger: impl FnOnce(LedgerId) -> (Option<String>, Option<GroupId>),
) -> Option<Record> {
    match id {
        RowId::Settings => m.config.clone().map(Record::Settings),
        RowId::Unit(id) => m.units.get(&id).cloned().map(Record::Unit),
        RowId::Group(id) => m.groups.get(&id).cloned().map(Record::Group),
        RowId::Type(id) => m.attendance_types.get(&id).cloned().map(Record::Type),
        RowId::Employee(id) => m
            .employees
            .get(&id)
            .cloned()
            .map(|e| Record::Employee(Box::new(e))),
        RowId::PayHead(id) => m.pay_heads.get(&id).cloned().map(|h| {
            let (name, under) = ledger(id);
            Record::PayHead(Box::new(h), name, under)
        }),
        RowId::Salary(owner, from) => m
            .salary
            .iter()
            .find(|d| d.owner == owner && d.from == from)
            .cloned()
            .map(Record::Salary),
    }
}

/// The master `id` as it is stored now.
fn record_now(api: &Api, id: RowId) -> Result<Option<Record>, ApiError> {
    let m = api.payroll_masters()?;
    let books = match id {
        RowId::PayHead(_) => match api.books()? {
            Outcome::Value(books) => Some(books),
            // The save says itself why it is not made on such books.
            Outcome::Unsupported(_) => None,
        },
        RowId::Settings
        | RowId::Unit(_)
        | RowId::Group(_)
        | RowId::Type(_)
        | RowId::Employee(_)
        | RowId::Salary(..) => None,
    };
    Ok(record(&m, id, |id| {
        let ledger = books.as_ref().and_then(|b| b.masters.ledgers.get(&id));
        (ledger.map(|l| l.name.clone()), ledger.and_then(|l| l.group))
    }))
}

/// A master as the screen showed it; `None` in it when there was none.
#[derive(Debug, Clone)]
pub(super) struct Opened {
    pub(super) id: RowId,
    record: Option<Record>,
}

impl Opened {
    /// The master `id` of the masters and ledgers on show.
    pub(super) fn of(id: RowId, m: &PayrollMasters, books: &PayHeadBooks) -> Self {
        let ledger = |id: LedgerId| {
            (
                books.names.get(&id).cloned(),
                books.ledger_groups.get(&id).copied(),
            )
        };
        Self {
            id,
            record: record(m, id, ledger),
        }
    }

    /// The payroll settings shown.
    pub(super) fn settings(config: Option<&PayrollConfig>) -> Self {
        Self {
            id: RowId::Settings,
            record: config.cloned().map(Record::Settings),
        }
    }
}

/// Runs `save` of the master called `name`, only while it is still as `opened`; a new master has
/// none.
///
/// # Errors
/// The words to show when it was changed since.
pub(super) fn save_over<R>(
    api: &mut Api,
    name: &str,
    opened: Option<&Opened>,
    save: impl FnOnce(&mut Api) -> R,
) -> Result<R, String> {
    let Some(opened) = opened else {
        return Ok(save(api));
    };
    let now = |api: &Api| record_now(api, opened.id);
    save_opened_as(api, name, &opened.record, now, |api| Ok(save(api)))
}
