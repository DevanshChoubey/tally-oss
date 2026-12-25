//! The record that a GSTR-1 was filed, and the amendment tables worked out from it (round s110).
//!
//! # What is stored
//!
//! Audited settings, as the reverse-charge documents are (the last value in force; one this build
//! cannot read is [`ApiError::BadSetting`]):
//!
//! * `gstr1.filed.<GSTIN>.<first day of the period>`: the return as filed, a
//!   [`FiledGstr1`] as JSON: its documents (each with its voucher), its rows of Tables 7, 8, 11A,
//!   11B and 14, and the amendments of earlier periods filed in it. Empty after a withdrawal;
//! * `gstr9.filed.<GSTIN>.<first calendar year of the financial year>`: the day the annual return
//!   was filed, which ends the time to correct that year (CGST Act s.37(3)).
//!
//! The record is a copy of the books on the day it is made, so it is made when the return is
//! filed. A company file without any such setting works as before.
//!
//! The rules of the amendment tables and their sources are in [`ledgerly_gst::gstr1_amend`].

use std::collections::BTreeMap;
use std::fmt::Write as _;

use ledgerly_core::{Date, FinancialYear, Gstin, Outcome, Paise, Period};
use ledgerly_gst::gstr1_amend::{
    AmendmentRequest, AmendmentTables, Amendments, Amounts, FiledDocument, FiledGstr1, RateAmounts,
    amendment_tables, period_tables,
};
use ledgerly_store::Event;

use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::bundled_pack;

const FILED_PREFIX: &str = "gstr1.filed.";
const ANNUAL_PREFIX: &str = "gstr9.filed.";

pub(crate) fn filed_key(gstin: &Gstin, period: Period) -> String {
    format!("{FILED_PREFIX}{gstin}.{}", period.from())
}

fn annual_key(gstin: &Gstin, year: i32) -> String {
    format!("{ANNUAL_PREFIX}{gstin}.{year}")
}

fn bad(key: &str, value: &str) -> ApiError {
    ApiError::BadSetting {
        key: key.to_owned(),
        value: value.to_owned(),
    }
}

fn refused<T>(reason: String) -> Outcome<T> {
    Outcome::unsupported("the record of a filed GSTR-1", reason)
}

impl Api {
    /// The settings in force whose key starts with `prefix`, by key.
    fn settings_under(&self, prefix: &str) -> Result<BTreeMap<String, String>, ApiError> {
        let mut found = BTreeMap::new();
        for record in self.journal()?.iter() {
            if let Event::SettingChanged { key, after, .. } = &record.event
                && key.starts_with(prefix)
            {
                found.insert(key.clone(), after.clone());
            }
        }
        found.retain(|_, value| !value.is_empty());
        Ok(found)
    }

    /// Every GSTR-1 recorded as filed, of all registrations.
    pub(crate) fn all_gstr1_filed(&self) -> Result<Vec<FiledGstr1>, ApiError> {
        self.settings_under(FILED_PREFIX)?
            .iter()
            .map(|(key, value)| serde_json::from_str(value).map_err(|_| bad(key, value)))
            .collect()
    }

    /// The GSTR-1 returns of `gstin` recorded as filed, oldest first.
    ///
    /// # Errors
    /// [`ApiError::BadSetting`] for a record this build cannot read; [`ApiError::Store`] when the
    /// log cannot be read; [`ApiError::AccessDenied`] for a user without the GST reports.
    pub fn gstr1_filed(&self, gstin: &Gstin) -> Result<Vec<FiledGstr1>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::GstReports,
            crate::security::Action::Display,
        )?;
        let mut filed = self.all_gstr1_filed()?;
        filed.retain(|f| f.gstin == *gstin);
        filed.sort_by_key(|f| f.period);
        Ok(filed)
    }

    /// The day the annual return of each financial year was filed, by the year it starts in.
    ///
    /// # Errors
    /// As [`Api::gstr1_filed`].
    pub fn annual_returns_filed(&self, gstin: &Gstin) -> Result<BTreeMap<i32, Date>, ApiError> {
        let prefix = format!("{ANNUAL_PREFIX}{gstin}.");
        self.settings_under(&prefix)?
            .iter()
            .map(|(key, value)| {
                let year = key
                    .strip_prefix(&prefix)
                    .and_then(|y| y.parse::<i32>().ok())
                    .ok_or_else(|| bad(key, value))?;
                let day = serde_json::from_str(value).map_err(|_| bad(key, value))?;
                Ok((year, day))
            })
            .collect()
    }

    /// Records that the annual return of the financial year starting in April `year` was filed on
    /// `filed_on`; `None` takes the record back. From that day details of the year can no longer be
    /// corrected in GSTR-1. `Unsupported` for a day that is not after the year or is in the future.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the change cannot be saved; [`ApiError::Gst`] for a year out of
    /// range.
    pub fn record_annual_return_filed(
        &mut self,
        gstin: &Gstin,
        year: i32,
        filed_on: Option<Date>,
    ) -> Result<Outcome<()>, ApiError> {
        let key = annual_key(gstin, year);
        let Some(day) = filed_on else {
            self.change_setting(&key, "")?;
            return Ok(Outcome::Value(()));
        };
        let end = FinancialYear::april(year)
            .and_then(FinancialYear::end)
            .map_err(ledgerly_gst::GstError::from)?;
        if day <= end {
            return Ok(refused(format!(
                "the annual return is filed after the financial year ends on {end}"
            )));
        }
        if self.is_future(day) {
            return Ok(refused(format!("{day} is still to come")));
        }
        let value = serde_json::to_string(&day).map_err(|e| bad(&key, &e.to_string()))?;
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(()))
    }

    /// The clock is UTC and India is ahead of it, so the day after the clock's is still today
    /// for the user.
    fn is_future(&self, day: Date) -> bool {
        self.clock_date()
            .next_day()
            .is_some_and(|tomorrow| day > tomorrow)
    }

    /// Records that GSTR-1 of `gstin` for `period` was filed on `filed_on`, with the tables as the
    /// books give them now. `with_amendments` says whether the amendment tables worked out for
    /// this return ([`Api::gstr1_amendments`]) were filed in it: `Some(true)` keeps them as filed,
    /// `Some(false)` leaves the differences for a later return, and `None` is refused when there
    /// are any.
    ///
    /// `Unsupported` when the return is not complete, its period is already recorded or a later
    /// one is, or the day is not after the period or is in the future. Nothing is written then.
    ///
    /// # Errors
    /// The errors of [`Api::gstr1`], and [`ApiError::Store`] when the change cannot be saved.
    pub fn record_gstr1_filed(
        &mut self,
        gstin: &Gstin,
        period: Period,
        filed_on: Date,
        with_amendments: Option<bool>,
    ) -> Result<Outcome<FiledGstr1>, ApiError> {
        if filed_on <= period.to() {
            return Ok(refused(format!(
                "the return is filed after its period ends on {}",
                period.to()
            )));
        }
        if self.is_future(filed_on) {
            return Ok(refused(format!("{filed_on} is still to come")));
        }
        let before = self.gstr1_filed(gstin)?;
        if let Some(f) = before.iter().find(|f| f.period.to() >= period.from()) {
            return Ok(refused(format!(
                "GSTR-1 of {} to {} is already recorded as filed; returns are recorded oldest first, and a record is changed by withdrawing it",
                f.period.from(),
                f.period.to()
            )));
        }
        let amendments = if before.is_empty() {
            Amendments::default()
        } else {
            let found = match self.gstr1_amendments(gstin, period, filed_on)? {
                Outcome::Value(found) => found.amendments,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
            match with_amendments {
                Some(true) => found,
                Some(false) => Amendments::default(),
                None if found.is_empty() => found,
                None => {
                    return Ok(refused(
                        "the books differ from the returns filed earlier; say whether the amendment tables were filed in this return".to_owned(),
                    ));
                }
            }
        };
        let tables = {
            let books = match self.cached_books()? {
                Outcome::Value(books) => books,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
            match period_tables(books, gstin, period, &bundled_pack()?)? {
                Outcome::Value(tables) => tables,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            }
        };
        let record = FiledGstr1 {
            gstin: gstin.clone(),
            period,
            filed_on,
            recorded_on: self.clock_date(),
            tables,
            amendments,
            tells_late: true,
        };
        let key = filed_key(gstin, period);
        let value = serde_json::to_string(&record).map_err(|e| bad(&key, &e.to_string()))?;
        self.change_setting(&key, &value)?;
        Ok(Outcome::Value(record))
    }

    /// Takes back the record that GSTR-1 for `period` was filed (recorded by mistake, too early, or
    /// followed by a GSTR-1A). The audit log keeps it. Only the last return recorded can be taken
    /// back, because the ones after it were compared with it.
    ///
    /// # Errors
    /// As [`Api::gstr1_filed`], and [`ApiError::Store`] when the change cannot be saved.
    pub fn withdraw_gstr1_filed(
        &mut self,
        gstin: &Gstin,
        period: Period,
    ) -> Result<Outcome<()>, ApiError> {
        let filed = self.gstr1_filed(gstin)?;
        if !filed.iter().any(|f| f.period == period) {
            return Ok(refused(format!(
                "GSTR-1 of {} to {} is not recorded as filed",
                period.from(),
                period.to()
            )));
        }
        if let Some(later) = filed.last().filter(|f| f.period != period) {
            return Ok(refused(format!(
                "GSTR-1 of {} to {} is recorded after it; withdraw that first",
                later.period.from(),
                later.period.to()
            )));
        }
        self.change_setting(&filed_key(gstin, period), "")?;
        Ok(Outcome::Value(()))
    }

    /// The amendment tables (9A, 9C, 10 and 11(II)) of the GSTR-1 of `gstin` for `period`, to be
    /// filed on `on`: what the books now differ by from the earlier returns recorded as filed.
    /// `Unsupported` when no earlier return is recorded, as there is nothing to compare with.
    ///
    /// # Errors
    /// As [`Api::gstr1`] and [`Api::gstr1_filed`].
    pub fn gstr1_amendments(
        &self,
        gstin: &Gstin,
        period: Period,
        on: Date,
    ) -> Result<Outcome<AmendmentTables>, ApiError> {
        let filed = self.gstr1_filed(gstin)?;
        if filed.is_empty() {
            return Ok(Outcome::unsupported(
                "GSTR-1 amendment tables",
                "no earlier GSTR-1 is recorded as filed, so there is nothing to compare the books with; record each return when it is filed",
            ));
        }
        let annual = self.annual_returns_filed(gstin)?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let ask = AmendmentRequest {
            gstin,
            period,
            on,
            filed: &filed,
            annual: &annual,
        };
        match amendment_tables(books, &bundled_pack()?, ask)? {
            Outcome::Value(tables) => Ok(Outcome::Value(self.without_unsure(&filed, tables)?)),
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }
}

/// The cells of `line`, tab-separated: rate, taxable value, integrated, central and state tax, cess.
fn cells(line: &RateAmounts) -> String {
    format!(
        "{}\t{}",
        line.rate.0.normalize(),
        amount_cells(&line.amounts)
    )
}

fn amount_cells(a: &Amounts) -> String {
    [a.taxable, a.igst, a.cgst, a.sgst, a.cess]
        .map(Paise::to_rupees)
        .map(|r| r.to_string())
        .join("\t")
}

/// Text that cannot break a tab-separated line.
fn plain(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

fn document_lines(out: &mut String, head: &str, which: &str, d: &FiledDocument) {
    for line in &d.lines {
        let _ = writeln!(
            out,
            "{head}\t{which}\t{}\t{}\t{}\t{}\t{}\t{}",
            plain(d.recipient.as_deref().unwrap_or("")),
            plain(&d.number),
            d.date,
            d.place.map_or(String::new(), |p| format!("{:02}", p.get())),
            d.value.to_rupees(),
            cells(line)
        );
    }
}

/// The amendment tables as tab-separated text (table, period, filed, amended or late, recipient, number,
/// date, place of supply, document value, rate, taxable value, integrated, central and state tax,
/// cess), then the change in tax, and one line starting `#` for each difference left out and each
/// note. The change in tax is given only when nothing is left out. Not a filing format.
///
/// # Errors
/// [`ApiError::Gst`] on overflow.
pub fn gstr1_amendments_text(t: &AmendmentTables) -> Result<String, ApiError> {
    let mut out = String::from(
        "table\tperiod\tfigures\trecipient\tnumber\tdate\tplace\tvalue\trate\ttaxable\tintegrated\tcentral\tstate\tcess\n",
    );
    let span = |p: Period| format!("{} to {}", p.from(), p.to());
    for d in &t.amendments.documents {
        let head = format!("{}\t{}", d.table(), span(d.period));
        document_lines(&mut out, &head, "as filed", &d.filed);
        document_lines(&mut out, &head, "amended", &d.amended);
    }
    for l in &t.amendments.late {
        let head = format!("{}\t{}", l.table(), span(l.period));
        document_lines(&mut out, &head, "late", &l.document);
    }
    for r in &t.amendments.rows {
        for (which, lines) in [("as filed", &r.filed), ("amended", &r.amended)] {
            for line in lines {
                let _ = writeln!(
                    out,
                    "{}\t{}\t{which}\t\t\t\t{:02}\t\t{}",
                    r.table_code(),
                    span(r.period),
                    r.place.get(),
                    cells(line)
                );
            }
        }
    }
    if t.issues.is_empty() {
        let _ = writeln!(
            out,
            "change\t\tamended less as filed\t\t\t\t\t\t\t{}",
            amount_cells(&t.differential()?)
        );
    }
    for p in &t.compared {
        let _ = writeln!(out, "# compared with GSTR-1 of {}", span(*p));
    }
    for i in &t.issues {
        let _ = writeln!(
            out,
            "# not listed, {}: {}",
            span(i.period),
            plain(&i.reason)
        );
    }
    for n in &t.notes {
        let _ = writeln!(out, "# {}", plain(n));
    }
    Ok(out)
}
