//! What the books record of a supplier under the Micro, Small and Medium Enterprises Development
//! Act, 2006 (round s110): dated facts the user states from the supplier's Udyam certificate and
//! the written terms. Nothing here is worked out from the ledger, and nothing is guessed when a
//! fact is missing.
//!
//! The facts are kept apart from [`crate::PartyDetails`], one history per supplier ledger, so a
//! change of class is a new entry with its own date and never rewrites an older one.
//!
//! What each is for, from the Act as reproduced in ICAI's exposure draft of the Guidance Note on
//! Tax Audit, paragraphs 42.6 to 42.9
//! (<https://resource.cdn.icai.org/93172dtc-aps5776-exposure-draft.pdf>, read 2026-12-21; a
//! reproduction, the official copies could not be opened):
//!
//! * s.15 protects a "supplier", which s.2(n) defines as "a micro or small enterprise, which has
//!   filed a memorandum with the authority referred to in sub-section (1) of section 8": the
//!   class and the Udyam number.
//! * A retail or wholesale trader is registered for priority sector lending only (Ministry of
//!   MSME office memorandum of 1 September 2021, paragraph 42.9): whether it is a trader.
//! * s.15 lets the buyer pay by "the date agreed upon between him and the supplier in writing":
//!   the days agreed in writing.

use ledgerly_core::{Date, Decimal};
use serde::{Deserialize, Serialize};

/// The class of an enterprise on its Udyam certificate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnterpriseClass {
    /// Micro.
    Micro,
    /// Small.
    Small,
    /// Medium. Not a "supplier" under s.2(n), so s.15 does not protect it.
    Medium,
    /// Not registered as a micro, small or medium enterprise.
    None,
}

impl EnterpriseClass {
    /// Every class, in the order the forms list them.
    pub const ALL: [EnterpriseClass; 4] = [
        EnterpriseClass::Micro,
        EnterpriseClass::Small,
        EnterpriseClass::Medium,
        EnterpriseClass::None,
    ];

    /// The word the command line and the stored text use.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            EnterpriseClass::Micro => "micro",
            EnterpriseClass::Small => "small",
            EnterpriseClass::Medium => "medium",
            EnterpriseClass::None => "none",
        }
    }

    /// The class `word` names, in any letter case.
    #[must_use]
    pub fn from_word(word: &str) -> Option<EnterpriseClass> {
        let word = word.trim();
        EnterpriseClass::ALL
            .into_iter()
            .find(|c| c.word().eq_ignore_ascii_case(word))
    }
}

/// What is true of a supplier from a date until the next entry's date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MsmeFact {
    /// The first day this entry is true for.
    pub from: Date,
    /// The enterprise class.
    pub class: EnterpriseClass,
    /// The Udyam registration number, when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub udyam: Option<String>,
    /// Whether the supplier is a retail or wholesale trader; `None` while not answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trader: Option<bool>,
    /// The days to pay in, agreed in writing and counted from the day of acceptance; `None` when
    /// nothing is agreed in writing. Kept as agreed: a longer period is capped where it is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agreed_days: Option<u32>,
}

/// One supplier's facts, in date order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MsmeHistory(Vec<MsmeFact>);

impl MsmeHistory {
    /// The history of `facts`, put in date order.
    ///
    /// # Errors
    /// The reason, in words, when two entries start on one day, or a Udyam number is blank, has
    /// characters other than letters, digits and hyphens, or is given with the class none.
    pub fn new(mut facts: Vec<MsmeFact>) -> Result<Self, String> {
        facts.sort_by_key(|f| f.from);
        for pair in facts.windows(2) {
            if let [a, b] = pair
                && a.from == b.from
            {
                return Err(format!(
                    "two entries start on {}; keep one for each date",
                    a.from
                ));
            }
        }
        for f in &facts {
            let Some(udyam) = &f.udyam else { continue };
            if f.class == EnterpriseClass::None {
                return Err(
                    "a supplier with no enterprise class has no Udyam number; choose micro, small \
                     or medium, or clear the number"
                        .to_owned(),
                );
            }
            // The number's exact pattern was not read in an official source, so only what cannot
            // be a number at all is refused.
            if udyam.is_empty()
                || !udyam
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-')
            {
                return Err(format!(
                    "'{udyam}' is not a Udyam number: it has only capital letters, digits and \
                     hyphens"
                ));
            }
        }
        Ok(MsmeHistory(facts))
    }

    /// The entries, in date order.
    #[must_use]
    pub fn facts(&self) -> &[MsmeFact] {
        &self.0
    }

    /// Whether nothing is recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The entry in force on `date`; `None` before the first one.
    #[must_use]
    pub fn on(&self, date: Date) -> Option<&MsmeFact> {
        self.0.iter().rev().find(|f| f.from <= date)
    }
}

/// The bank rate the Reserve Bank notified, from a day until the next entry's day: what MSMED Act
/// s.16 takes three times of for the interest on a late payment (round s111). The user enters it
/// from the Reserve Bank's notification; none comes with the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BankRate {
    /// The first day the rate applies.
    pub from: Date,
    /// The rate, percent a year.
    pub percent: Decimal,
}

/// The bank rates recorded, in date order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BankRates(Vec<BankRate>);

impl BankRates {
    /// The most decimal places a rate is kept with.
    pub const PLACES: u32 = 4;

    /// `rates`, put in date order.
    ///
    /// # Errors
    /// The reason, in words, when two rates start on one day, or a rate is not above zero and
    /// below 100 with at most [`BankRates::PLACES`] decimal places.
    pub fn new(mut rates: Vec<BankRate>) -> Result<Self, String> {
        rates.sort_by_key(|r| r.from);
        for pair in rates.windows(2) {
            if let [a, b] = pair
                && a.from == b.from
            {
                return Err(format!(
                    "two rates start on {}; keep one for each date",
                    a.from
                ));
            }
        }
        for r in &mut rates {
            r.percent = r.percent.normalize();
            if r.percent <= Decimal::ZERO
                || r.percent >= Decimal::ONE_HUNDRED
                || r.percent.scale() > Self::PLACES
            {
                return Err(format!(
                    "{} is not a bank rate: it is a percentage above 0 and below 100, with at most \
                     {} decimal places",
                    r.percent,
                    Self::PLACES
                ));
            }
        }
        Ok(BankRates(rates))
    }

    /// The rates, in date order.
    #[must_use]
    pub fn rates(&self) -> &[BankRate] {
        &self.0
    }

    /// The rate that applies on `day`; `None` before the first one.
    #[must_use]
    pub fn on(&self, day: Date) -> Option<BankRate> {
        self.0.iter().rev().find(|r| r.from <= day).copied()
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]
mod tests {
    use time::macros::date;

    use super::{EnterpriseClass, MsmeFact, MsmeHistory};

    fn fact(from: ledgerly_core::Date, class: EnterpriseClass) -> MsmeFact {
        MsmeFact {
            from,
            class,
            udyam: None,
            trader: None,
            agreed_days: None,
        }
    }

    // Derived: an entry holds from its own date until the day before the next one's.
    #[test]
    fn the_entry_in_force_is_the_last_one_begun() {
        let h = MsmeHistory::new(vec![
            fact(date!(2025 - 10 - 01), EnterpriseClass::Medium),
            fact(date!(2024 - 04 - 01), EnterpriseClass::Small),
        ])
        .unwrap();
        assert_eq!(h.on(date!(2024 - 03 - 31)), None);
        let class = |d| h.on(d).unwrap().class;
        assert_eq!(class(date!(2024 - 04 - 01)), EnterpriseClass::Small);
        assert_eq!(class(date!(2025 - 09 - 30)), EnterpriseClass::Small);
        assert_eq!(class(date!(2025 - 10 - 01)), EnterpriseClass::Medium);
    }

    #[test]
    fn two_entries_on_one_day_and_a_malformed_number_are_refused() {
        let day = date!(2024 - 04 - 01);
        assert!(
            MsmeHistory::new(vec![
                fact(day, EnterpriseClass::Micro),
                fact(day, EnterpriseClass::Small),
            ])
            .is_err()
        );
        for (class, udyam) in [
            (EnterpriseClass::Micro, ""),
            (EnterpriseClass::Micro, "UDYAM 1"),
            (EnterpriseClass::None, "UDYAM-1"),
        ] {
            let mut f = fact(day, class);
            f.udyam = Some(udyam.to_owned());
            assert!(MsmeHistory::new(vec![f]).is_err(), "{udyam:?}");
        }
    }

    #[test]
    fn an_entry_with_only_a_date_and_class_reads() {
        // The stored date is the year and the day of the year: 31 + 29 + 31 + 1 = 92.
        let h: MsmeHistory =
            serde_json::from_str(r#"[{"from":[2024,92],"class":"micro"}]"#).unwrap();
        assert_eq!(h.facts()[0].from, date!(2024 - 04 - 01));
        assert_eq!(h.facts()[0].trader, None);
        assert_eq!(h.facts()[0].agreed_days, None);
    }
}
