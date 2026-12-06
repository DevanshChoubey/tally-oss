//! The Voucher no. box of the stock screens (round s40): the stock journal, the delivery and
//! receipt notes and the physical stock, numbered as the accounting voucher screen and the item
//! invoice are (help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-07).
//!
//! Manual: "manually enter the voucher number in each voucher", so the box is there and empty.
//! Automatic (Manual Override): the number is automated and "can be overridden"; the next number
//! is prefilled and a typed one is kept ("The next voucher number that appears prefilled will be
//! 22"). Multi-user Auto: no box; the number "appears as `1<Auto>`" until the voucher is saved.
//! A voucher being altered keeps its number, so it has no box.
//!
//! The screen holds no numbering rule: the next number is the engine's answer, a typed number is
//! checked by the engine when the voucher posts, and an untouched prefill is left to the engine.

use ledgerly_model::NumberingMethod;

/// The box's state on one screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NumberBox {
    method: NumberingMethod,
    /// The box as typed.
    pub(crate) text: String,
    /// The number last put in the box (Automatic (Manual Override)).
    prefill: Option<String>,
}

impl NumberBox {
    /// An empty box for a type numbered by `method`.
    #[must_use]
    pub(crate) fn new(method: NumberingMethod) -> Self {
        NumberBox {
            method,
            text: String::new(),
            prefill: None,
        }
    }

    /// Whether the head has the box: a new voucher of a Manual or Automatic (Manual Override)
    /// type.
    #[must_use]
    pub(crate) fn shows(&self, altering: bool) -> bool {
        let typed = match self.method {
            NumberingMethod::Manual | NumberingMethod::AutomaticManualOverride => true,
            NumberingMethod::Automatic | NumberingMethod::MultiUserAuto | NumberingMethod::None => {
                false
            }
        };
        typed && !altering
    }

    /// Puts the engine's next number in the box of an Automatic (Manual Override) type, unless
    /// the user has typed over the number last put there.
    pub(crate) fn prefill(&mut self, next: Option<&str>, altering: bool) {
        if self.method != NumberingMethod::AutomaticManualOverride || altering {
            return;
        }
        let Some(next) = next else {
            return;
        };
        let untouched = self.text.is_empty() || self.prefill.as_deref() == Some(self.text.as_str());
        if untouched && self.prefill.as_deref() != Some(next) {
            next.clone_into(&mut self.text);
            self.prefill = Some(next.to_owned());
        }
    }

    /// The number typed in the box: none when there is no box, it is blank, or it still holds the
    /// prefilled number (the engine gives that one).
    #[must_use]
    pub(crate) fn typed(&self, altering: bool) -> Option<String> {
        if !self.shows(altering) {
            return None;
        }
        let typed = self.text.trim();
        if typed.is_empty() || self.prefill.as_deref() == Some(typed) {
            return None;
        }
        Some(typed.to_owned())
    }

    /// The line under the box of an Automatic (Manual Override) type, naming the prefilled number
    /// and the voucher type `type_name`.
    #[must_use]
    pub(crate) fn hint(&self, type_name: &str, altering: bool) -> Option<String> {
        if altering || self.method != NumberingMethod::AutomaticManualOverride {
            return None;
        }
        let prefill = self.prefill.as_deref()?;
        Some(crate::i18n::tf(
            "entry.number_hint",
            &[("number", prefill), ("type", type_name)],
        ))
    }

    /// The number the page heading shows for a new voucher, given the engine's next number:
    /// `N<Auto>` for Multi-user Auto, the box's number for a type with the box, the next number
    /// otherwise.
    #[must_use]
    pub(crate) fn heading(&self, next: Option<&str>) -> Option<String> {
        match self.method {
            NumberingMethod::MultiUserAuto => next.map(|n| format!("{n}<Auto>")),
            NumberingMethod::Manual | NumberingMethod::AutomaticManualOverride => {
                let typed = self.text.trim();
                (!typed.is_empty()).then(|| typed.to_owned())
            }
            NumberingMethod::Automatic | NumberingMethod::None => next.map(str::to_owned),
        }
    }

    /// Empties the box after a save, so the next voucher's number is prefilled again.
    pub(crate) fn clear(&mut self) {
        self.text.clear();
        self.prefill = None;
    }
}
