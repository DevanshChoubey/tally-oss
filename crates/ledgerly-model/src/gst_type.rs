//! The dated type of a GST registration: regular, or composition under CGST Act s.10.
//!
//! A registration starts as one type ([`GstRegistration::composition`]) and keeps the changes
//! recorded since ([`GstRegistration::type_changes`]). Everything that depends on the type asks
//! [`GstRegistration::composition_on`] for a day or [`GstRegistration::type_over`] for a period.

use ledgerly_core::{Date, Period};
use serde::{Deserialize, Serialize};

use crate::company::GstRegistration;

/// One change of a registration's type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GstTypeChange {
    /// The first day of the new type.
    pub from: Date,
    /// Whether the new type is composition (`false`: regular).
    pub composition: bool,
}

/// The type of a registration over a period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeOver {
    /// Regular on every day of the period.
    Regular,
    /// Composition on every day of the period.
    Composition,
    /// The type changes inside the period: `on` is the first day of the first new type, after
    /// the period's first day.
    Changes {
        /// The first day of the new type.
        on: Date,
    },
}

impl GstRegistration {
    /// Whether the registration is composition on `day`: the last change on or before the day
    /// decides, and with none the type it started as.
    #[must_use]
    pub fn composition_on(&self, day: Date) -> bool {
        self.type_changes
            .iter()
            .filter(|c| c.from <= day)
            .max_by_key(|c| c.from)
            .map_or(self.composition, |c| c.composition)
    }

    /// Whether the registration is composition after every change recorded.
    #[must_use]
    pub fn latest_composition(&self) -> bool {
        self.type_changes
            .iter()
            .max_by_key(|c| c.from)
            .map_or(self.composition, |c| c.composition)
    }

    /// The type over `period`. A change on the period's first day is not inside it.
    #[must_use]
    pub fn type_over(&self, period: Period) -> TypeOver {
        let at_start = self.composition_on(period.from());
        let first = self
            .type_changes
            .iter()
            .filter(|c| c.from > period.from() && c.from <= period.to())
            .map(|c| c.from)
            .filter(|day| self.composition_on(*day) != at_start)
            .min();
        match (first, at_start) {
            (Some(on), true | false) => TypeOver::Changes { on },
            (None, true) => TypeOver::Composition,
            (None, false) => TypeOver::Regular,
        }
    }
}
