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
use ledgerly_model::Company;
use ledgerly_store::Event;
use time::macros::format_description;

use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::{blocked_credit_rules, bundled_pack};

/// The start of the setting key. The tax period's first day follows it, for the company's first
/// GSTIN, which had the only marks before a company could have several. Any other GSTIN stands
/// between them, with a full stop (round s111).
const KEY_PREFIX: &str = "gst.rule42.";

fn prefix_of(company: &Company, gstin: Option<&Gstin>) -> String {
    let first = company.registrations.first().map(|r| &r.gstin);
    match gstin.filter(|g| first != Some(*g)) {
        None => KEY_PREFIX.to_owned(),
        Some(other) => format!("{KEY_PREFIX}{other}."),
    }
}

/// The refusal for marks kept in the company file that this build cannot read.
fn unreadable_marks<T>() -> Outcome<T> {
    Outcome::unsupported(
        "the Rule 42 reversal of input credit",
        "the credit marked for this period, as kept in the company file, cannot be read; mark it again",
    )
}

impl Api {
    /// Every set of marks kept for the company's first GSTIN, by the first day of its tax period.
    /// A stored text this build
    /// cannot read is left out here; [`Api::rule42_unreadable`] names those periods, and the
    /// working refuses them.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read.
    pub fn rule42_all_marks(&self) -> Result<BTreeMap<Date, Rule42Marks>, ApiError> {
        Ok(self.rule42_scan(None)?.0)
    }

    /// The first days of the tax periods whose kept marks cannot be read.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read.
    pub fn rule42_unreadable(&self) -> Result<Vec<Date>, ApiError> {
        Ok(self.rule42_scan(None)?.1)
    }

    /// The start of the setting keys of `gstin`'s marks, of the first GSTIN when none is given.
    fn rule42_prefix(&self, gstin: Option<&Gstin>) -> Result<String, ApiError> {
        let Some(gstin) = gstin else {
            return Ok(KEY_PREFIX.to_owned());
        };
        Ok(match self.cached_books()? {
            Outcome::Value(books) => prefix_of(&books.company, Some(gstin)),
            // Nothing is worked out from books that cannot be read; the first GSTIN's key is no
            // other GSTIN's.
            Outcome::Unsupported(_) => format!("{KEY_PREFIX}{gstin}."),
        })
    }

    /// The readable marks of `gstin` (the first GSTIN's when none is given), and the periods whose
    /// latest stored text cannot be read.
    fn rule42_scan(
        &self,
        gstin: Option<&Gstin>,
    ) -> Result<(BTreeMap<Date, Rule42Marks>, Vec<Date>), ApiError> {
        let prefix = self.rule42_prefix(gstin)?;
        let records = self.journal()?;
        let mut out = BTreeMap::new();
        let mut bad: Vec<Date> = Vec::new();
        for record in records.iter() {
            let Event::SettingChanged { key, after, .. } = &record.event else {
                continue;
            };
            let Some(day) = key.strip_prefix(prefix.as_str()) else {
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
        self.rule42_marks_of(None, period_from)
    }

    /// [`Api::rule42_marks`] of `gstin`; of the company's first GSTIN when none is given.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read.
    pub fn rule42_marks_of(
        &self,
        gstin: Option<&Gstin>,
        period_from: Date,
    ) -> Result<Rule42Marks, ApiError> {
        Ok(self
            .rule42_scan(gstin)?
            .0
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
        self.set_rule42_marks_of(None, period_from, marks)
    }

    /// [`Api::set_rule42_marks`] of `gstin`; of the company's first GSTIN when none is given.
    ///
    /// # Errors
    /// As [`Api::set_rule42_marks`].
    pub fn set_rule42_marks_of(
        &mut self,
        gstin: Option<&Gstin>,
        period_from: Date,
        marks: Rule42Marks,
    ) -> Result<Outcome<()>, ApiError> {
        if gstin.is_some()
            && let Outcome::Unsupported(u) = self.cached_books()?
        {
            return Ok(Outcome::Unsupported(u));
        }
        let before = self.rule42_marks_of(gstin, period_from)?;
        if before == marks {
            return Ok(Outcome::Value(()));
        }
        let event = Event::SettingChanged {
            key: format!("{}{period_from}", self.rule42_prefix(gstin)?),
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
        let (kept, bad) = self.rule42_scan(Some(gstin))?;
        if bad.contains(&period.from()) {
            return Ok(unreadable_marks());
        }
        let marks = kept.get(&period.from()).copied().unwrap_or_default();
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
        let (marks, bad) = self.rule42_scan(Some(gstin))?;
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
