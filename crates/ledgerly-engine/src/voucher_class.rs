//! Voucher classes of the Journal voucher type (round s26).
//!
//! The help's "Account for Forex Gain or Loss"
//! (<https://help.tallysolutions.com/account-for-forex-gain-or-loss/>, read 2026-11-30): alter
//! the Journal voucher type, give a voucher class a name, set "Class for Forex Gain/Loss
//! Adjustments" to Yes and select the forex gain or loss ledger, which is under Indirect Expenses
//! or Indirect Income. Rules kept here:
//!
//! - classes belong to a voucher type whose base is Journal;
//! - each class has a name, and no two classes of the type share one;
//! - a forex class's ledger exists, is under Indirect Expenses or Indirect Incomes and is kept in
//!   the company's own currency (the adjustment is a value in rupees).

use std::collections::BTreeSet;

use ledgerly_core::{GroupId, Outcome, VoucherTypeId};
use ledgerly_model::{
    BaseVoucherKind, Books, Ledger, MasterSnapshot, ReservedGroup, VoucherClass, VoucherClasses,
};
use ledgerly_store::Event;

use crate::EngineError;

fn invalid(field: impl Into<String>, reason: impl Into<String>) -> EngineError {
    EngineError::Invalid {
        field: field.into(),
        reason: reason.into(),
    }
}

/// Saves the voucher classes of `voucher_type`, replacing those it had. No classes removes them.
///
/// # Errors
/// [`EngineError::NotFound`] for an unknown voucher type or ledger; [`EngineError::Invalid`] for
/// a type that is not a Journal, a class with no name, or a forex ledger that is not under
/// Indirect Expenses or Indirect Incomes or is kept in a foreign currency;
/// [`EngineError::Duplicate`] for a name given twice.
pub fn set_voucher_classes(
    voucher_type: VoucherTypeId,
    classes: Vec<VoucherClass>,
    books: &Books,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    let vt = books
        .masters
        .voucher_types
        .get(&voucher_type)
        .ok_or_else(|| EngineError::NotFound {
            what: format!("voucher type id {}", voucher_type.0),
        })?;
    let before = books.masters.voucher_classes.get(&voucher_type);
    if classes.is_empty() {
        return Ok(Outcome::Value(
            before
                .map(|b| Event::MasterDeleted(MasterSnapshot::VoucherClasses(b.clone())))
                .into_iter()
                .collect(),
        ));
    }
    if vt.base != BaseVoucherKind::Journal {
        return Err(invalid(
            format!("voucher type '{}'", vt.name),
            "a class for forex gain/loss adjustments belongs to a Journal voucher type",
        ));
    }
    let mut names = BTreeSet::new();
    let mut kept = Vec::with_capacity(classes.len());
    for c in classes {
        let name = c.name.trim().to_owned();
        if name.is_empty() {
            return Err(invalid(
                format!("voucher classes of '{}'", vt.name),
                "a class needs a name",
            ));
        }
        if !names.insert(name.to_lowercase()) {
            return Err(EngineError::Duplicate {
                what: format!("voucher class '{name}' of '{}'", vt.name),
            });
        }
        if let Some(id) = c.forex_gain_loss {
            let ledger = books
                .masters
                .ledgers
                .get(&id)
                .ok_or_else(|| EngineError::NotFound {
                    what: format!("ledger id {}", id.0),
                })?;
            check_forex_ledger(&name, ledger, books)?;
        }
        kept.push(VoucherClass {
            name,
            forex_gain_loss: c.forex_gain_loss,
        });
    }
    let after = VoucherClasses {
        voucher_type,
        classes: kept,
    };
    Ok(Outcome::Value(match before {
        None => vec![Event::MasterCreated(MasterSnapshot::VoucherClasses(after))],
        Some(b) if *b == after => Vec::new(),
        Some(b) => vec![Event::MasterAltered {
            before: MasterSnapshot::VoucherClasses(b.clone()),
            after: MasterSnapshot::VoucherClasses(after),
        }],
    }))
}

/// The forex ledger is under Indirect Expenses or Indirect Incomes and kept in rupees.
fn check_forex_ledger(class: &str, ledger: &Ledger, books: &Books) -> Result<(), EngineError> {
    let field = format!("voucher class '{class}'");
    if books.masters.ledger_currencies.contains_key(&ledger.id) {
        return Err(invalid(
            field,
            format!(
                "'{}' is kept in a foreign currency; the forex gain or loss is a value in the \
                 company's currency",
                ledger.name
            ),
        ));
    }
    if !under_indirect(ledger.group, books)? {
        return Err(invalid(
            field,
            format!(
                "'{}' is not under Indirect Expenses or Indirect Incomes, where the forex gain or \
                 loss ledger belongs",
                ledger.name
            ),
        ));
    }
    Ok(())
}

/// Whether `group` or one of its parents is Indirect Expenses or Indirect Incomes.
fn under_indirect(group: Option<GroupId>, books: &Books) -> Result<bool, EngineError> {
    let mut at = group;
    for _ in 0..=books.masters.groups.len() {
        let Some(id) = at else {
            return Ok(false);
        };
        let g = books
            .masters
            .groups
            .get(&id)
            .ok_or_else(|| EngineError::NotFound {
                what: format!("group id {}", id.0),
            })?;
        if matches!(
            g.reserved,
            Some(ReservedGroup::IndirectExpenses | ReservedGroup::IndirectIncomes)
        ) {
            return Ok(true);
        }
        at = g.parent;
    }
    Err(invalid("group", "the ledger's groups form a cycle"))
}
