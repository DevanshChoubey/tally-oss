//! The Rule 42 reversal of input credit for a tax period and for a financial year (round s95).
//!
//! The working is [`ledgerly_gst::rule42_report`]; its sources are there. What the books cannot
//! know, the credit on inputs used for one purpose only, is typed by the user and kept in the
//! company file as one audited setting per tax period ([`Api::set_rule42_marks`]).

use std::collections::BTreeMap;

use ledgerly_core::{Date, FinancialYear, Gstin, Outcome, Period};
use ledgerly_gst::rule42_report::{
    Rule42Marks, Rule42Month, Rule42Year, rule42_month_with_facts, rule42_year_with_facts,
};
use ledgerly_store::Event;
use time::macros::format_description;

use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::{blocked_credit_rules, bundled_pack};

/// The start of the setting key: the tax period's first day follows it.
const KEY_PREFIX: &str = "gst.rule42.";

fn key_of(period_from: Date) -> String {
    format!("{KEY_PREFIX}{period_from}")
}

/// The refusal for marks kept in the company file that this build cannot read.
fn unreadable_marks<T>() -> Outcome<T> {
    Outcome::unsupported(
        "the Rule 42 reversal of input credit",
        "the credit marked for this period, as kept in the company file, cannot be read; mark it again",
    )
}

impl Api {
    /// Every set of marks kept, by the first day of its tax period. A stored text this build
    /// cannot read is left out here; [`Api::rule42_unreadable`] names those periods, and the
    /// working refuses them.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read.
    pub fn rule42_all_marks(&self) -> Result<BTreeMap<Date, Rule42Marks>, ApiError> {
        Ok(self.rule42_scan()?.0)
    }

    /// The first days of the tax periods whose kept marks cannot be read.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read.
    pub fn rule42_unreadable(&self) -> Result<Vec<Date>, ApiError> {
        Ok(self.rule42_scan()?.1)
    }

    /// The readable marks, and the periods whose latest stored text cannot be read.
    fn rule42_scan(&self) -> Result<(BTreeMap<Date, Rule42Marks>, Vec<Date>), ApiError> {
        let records = self.journal()?;
        let mut out = BTreeMap::new();
        let mut bad: Vec<Date> = Vec::new();
        for record in records.iter() {
            let Event::SettingChanged { key, after, .. } = &record.event else {
                continue;
            };
            let Some(day) = key.strip_prefix(KEY_PREFIX) else {
                continue;
            };
            let Ok(from) = Date::parse(day, &format_description!("[year]-[month]-[day]")) else {
                continue;
            };
            bad.retain(|d| *d != from);
            if let Some(marks) = Rule42Marks::from_text(after) {
                out.insert(from, marks);
            } else {
                out.remove(&from);
                bad.push(from);
            }
        }
        Ok((out, bad))
    }

    /// The marks kept for the tax period that starts on `period_from`; none marked when none
    /// were kept.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read.
    pub fn rule42_marks(&self, period_from: Date) -> Result<Rule42Marks, ApiError> {
        Ok(self
            .rule42_all_marks()?
            .get(&period_from)
            .copied()
            .unwrap_or_default())
    }

    /// Keeps `marks` for the tax period that starts on `period_from`, as an audited setting
    /// change. Keeping what is already kept writes nothing.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read or the change cannot be committed.
    pub fn set_rule42_marks(
        &mut self,
        period_from: Date,
        marks: Rule42Marks,
    ) -> Result<Outcome<()>, ApiError> {
        let before = self.rule42_marks(period_from)?;
        if before == marks {
            return Ok(Outcome::Value(()));
        }
        let event = Event::SettingChanged {
            key: key_of(period_from),
            before: before.to_text(),
            after: marks.to_text(),
        };
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(Outcome::Value(()))
    }

    /// Rule 42(1) for the tax period `period` of `gstin`, with the marks kept for it: each step
    /// of the rule per tax head, and what Rule 42 journals of the period already reverse.
    ///
    /// # Errors
    /// [`ApiError::Gst`] as [`rule42_month_with_facts`]; [`ApiError::UnknownGstFiling`] for a stored
    /// frequency this build does not know; [`ApiError::Stale`] after a saved change whose reload
    /// failed.
    pub fn rule42_month(
        &self,
        gstin: &Gstin,
        period: Period,
    ) -> Result<Outcome<Rule42Month>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::GstReports,
            crate::security::Action::Display,
        )?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let pack = bundled_pack()?;
        if let Outcome::Unsupported(u) = blocked_credit_rules(books, period, &pack) {
            return Ok(Outcome::Unsupported(u));
        }
        if self.rule42_unreadable()?.contains(&period.from()) {
            return Ok(unreadable_marks());
        }
        let marks = self.rule42_marks(period.from())?;
        let facts = self.return_facts(gstin)?;
        Ok(rule42_month_with_facts(
            books, gstin, period, &facts, &pack, marks,
        )?)
    }

    /// Rule 42(2) for the financial year `fy` of `gstin`: the year's credit worked out again as
    /// one, set against what the months' Rule 42 journals reversed, the difference, and the last
    /// return that can carry it.
    ///
    /// # Errors
    /// As [`Api::rule42_month`].
    pub fn rule42_year(
        &self,
        gstin: &Gstin,
        fy: FinancialYear,
    ) -> Result<Outcome<Rule42Year>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::GstReports,
            crate::security::Action::Display,
        )?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let pack = bundled_pack()?;
        let whole = fy.period().map_err(ledgerly_gst::GstError::from)?;
        if let Outcome::Unsupported(u) = blocked_credit_rules(books, whole, &pack) {
            return Ok(Outcome::Unsupported(u));
        }
        let (marks, bad) = self.rule42_scan()?;
        let end = fy.end().map_err(ledgerly_gst::GstError::from)?;
        if bad.iter().any(|d| fy.start <= *d && *d <= end) {
            return Ok(unreadable_marks());
        }
        let facts = self.return_facts(gstin)?;
        let today = self.clock_date();
        Ok(rule42_year_with_facts(
            books, gstin, fy, &facts, &pack, &marks, today,
        )?)
    }
}
