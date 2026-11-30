//! The Journal voucher class form of the currencies screen (Alt+V): a class of the Journal voucher
//! type for forex gain/loss adjustments.
//!
//! The help's "Account for Forex Gain or Loss"
//! (<https://help.tallysolutions.com/account-for-forex-gain-or-loss/>, read 2026-11-30) alters
//! the Journal voucher type: a voucher class name, "Class for Forex Gain/Loss Adjustments" set to
//! Yes, and the forex gain or loss ledger. Voucher types are not altered on a screen of their own
//! here, so the class is made on this form (mock state `currencies.voucher-class`). Saving keeps
//! the type's other classes and replaces one of the same name.

use egui::Ui;
use ledgerly_api::{Api, Command, CurrencyCommand};
use ledgerly_core::Outcome;
use ledgerly_model::{BaseVoucherKind, VoucherClass};

use crate::i18n::{t, tf};
use crate::screens::home::draw::title;

use super::{field, refusal};

/// The voucher class form's typed text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClassForm {
    /// Name of class.
    pub name: String,
    /// Class for Forex Gain/Loss Adjustments: Yes or No.
    pub forex: String,
    /// The forex gain/loss ledger, by name; empty when the class is not for forex adjustments.
    pub ledger: String,
}

/// The class as typed: its name, and whether it is for forex adjustments with the ledger's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TypedClass {
    pub(super) name: String,
    ledger: Option<String>,
}

/// Reads the form.
///
/// # Errors
/// The reason when the name is empty, Yes or No is neither, a forex class has no ledger or a
/// class that is not for forex adjustments names one.
pub(super) fn parse_class(f: &ClassForm) -> Result<TypedClass, String> {
    let name = f.name.trim();
    if name.is_empty() {
        return Err(tf(
            "currencies.err.empty",
            &[("field", &t("currencies.class.name"))],
        ));
    }
    let ledger = f.ledger.trim();
    let forex = match f.forex.trim().to_ascii_lowercase().as_str() {
        "yes" => true,
        "no" => false,
        _other => {
            return Err(tf(
                "currencies.err.yes_no",
                &[("field", &t("currencies.class.forex"))],
            ));
        }
    };
    let ledger = match (forex, ledger.is_empty()) {
        (true, true) => {
            return Err(tf(
                "currencies.err.empty",
                &[("field", &t("currencies.adjust.ledger"))],
            ));
        }
        (true, false) => Some(ledger.to_owned()),
        (false, true) => None,
        (false, false) => return Err(t("currencies.err.class_ledger")),
    };
    Ok(TypedClass {
        name: name.to_owned(),
        ledger,
    })
}

/// Saves the class on the company's Journal voucher type through the engine, keeping the type's
/// other classes. Returns the type's name.
///
/// # Errors
/// The reason when the company has no Journal type, the ledger is not found or named twice, or
/// the engine refuses the class.
pub(super) fn save_class(api: &mut Api, typed: &TypedClass) -> Result<String, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    let journal = books
        .masters
        .voucher_types
        .values()
        .find(|v| v.base == BaseVoucherKind::Journal && v.active)
        .ok_or_else(|| t("currencies.err.no_journal"))?;
    let forex_gain_loss = match &typed.ledger {
        None => None,
        Some(name) => {
            let named: Vec<_> = books
                .masters
                .ledgers
                .values()
                .filter(|l| l.name == *name)
                .collect();
            match named.as_slice() {
                [one] => Some(one.id),
                [] => return Err(tf("currencies.err.no_ledger", &[("name", name)])),
                [_, _, ..] => {
                    return Err(tf(
                        "currencies.err.many_ledgers",
                        &[("count", &named.len().to_string()), ("name", name)],
                    ));
                }
            }
        }
    };
    let mut classes: Vec<VoucherClass> = books
        .masters
        .voucher_classes
        .get(&journal.id)
        .map_or_else(Vec::new, |c| c.classes.clone());
    let class = VoucherClass {
        name: typed.name.clone(),
        forex_gain_loss,
    };
    match classes
        .iter_mut()
        .find(|c| c.name.eq_ignore_ascii_case(&typed.name))
    {
        Some(same) => *same = class,
        None => classes.push(class),
    }
    let (voucher_type, type_name) = (journal.id, journal.name.clone());
    refusal(
        api.execute(Command::Currency(CurrencyCommand::SetVoucherClasses {
            voucher_type,
            classes,
        })),
    )?;
    Ok(type_name)
}

/// The voucher class form's fields, in the help's order.
pub(super) fn draw_class_fields(ui: &mut Ui, f: &mut ClassForm, focus: bool) {
    title(ui, &t("currencies.class.title"));
    field(
        ui,
        &t("currencies.class.name"),
        &mut f.name,
        &t("currencies.hint.class_name"),
        focus,
    );
    field(
        ui,
        &t("currencies.class.forex"),
        &mut f.forex,
        &t("currencies.hint.yes_no"),
        false,
    );
    field(
        ui,
        &t("currencies.adjust.ledger"),
        &mut f.ledger,
        &t("currencies.hint.class_ledger"),
        false,
    );
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

    use super::*;

    fn form(name: &str, forex: &str, ledger: &str) -> ClassForm {
        ClassForm {
            name: name.to_owned(),
            forex: forex.to_owned(),
            ledger: ledger.to_owned(),
        }
    }

    #[test]
    fn a_forex_class_needs_its_ledger_and_a_plain_class_names_none() {
        let typed = parse_class(&form(" Forex Gain Or Loss ", "yes", "Forex Gain/Loss")).unwrap();
        assert_eq!(typed.name, "Forex Gain Or Loss");
        assert_eq!(typed.ledger.as_deref(), Some("Forex Gain/Loss"));
        assert!(parse_class(&form("Forex Gain Or Loss", "Yes", "")).is_err());
        assert!(parse_class(&form("Plain", "No", "Forex Gain/Loss")).is_err());
        assert!(parse_class(&form("Plain", "maybe", "")).is_err());
        assert!(parse_class(&form("", "Yes", "Forex Gain/Loss")).is_err());
        assert_eq!(parse_class(&form("Plain", "No", "")).unwrap().ledger, None);
    }
}
