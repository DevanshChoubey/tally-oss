//! The migration check: the books against the other program's own figures (blocker 1).
//!
//! [`Api::check_tally_http`] asks the other program, for every financial year from the start of
//! the books through the current one (or the last year chosen for the import,
//! [`Api::set_import_last_year`]), for its Trial Balance, every ledger's closing balance and
//! every stock item's closing quantity and value, keeps each raw answer in the capture folder beside the
//! company file, and compares them with the books (`ledgerly_tally_bridge::migration_check` has
//! the sources and the rules). Nothing is changed in the books. [`Api::print_migration_check`]
//! prints the result, every line with both figures, and what is not compared with the reason.

use std::io::Read;

use ledgerly_core::{CancelToken, Outcome};
use ledgerly_model::Books;
use ledgerly_print::pdf::{
    ColumnAlign, PrintedDocument, ReportPage, RowStyle, render_report_pages_with,
};
use ledgerly_print::setup::PrintSetup;
use ledgerly_print::template::PrintError;
use ledgerly_stock::{ProvisionalReason, ValuationStatus};
use ledgerly_tally_bridge::TallyTransport;
use ledgerly_tally_bridge::import::import_range_through;
use ledgerly_tally_bridge::migration_check::{
    CheckError, FileCheck, MigrationCheck, OurStockValues, PeriodCheck, amount_text,
    check_masters_file, check_period, check_periods, fetch_figures, line_status_text, qty_text,
    section_incomplete_text, section_status_text, stock_status_text,
};
use ledgerly_tally_bridge::transport::HttpTransport;

use crate::error::ApiError;
use crate::facade::Api;

impl Api {
    /// Checks the books against the other program running at `host:port`, which has `company`
    /// open. See the module documentation.
    ///
    /// # Errors
    /// As [`Api::check_tally_with`].
    pub fn check_tally_http(
        &mut self,
        host: &str,
        port: u16,
        company: &str,
    ) -> Result<Outcome<MigrationCheck>, ApiError> {
        let transport = HttpTransport::new(host, port);
        self.check_tally_with(&transport, company, &CancelToken::new())
    }

    /// [`Api::check_tally_http`] over any transport, with a cancel token checked before every
    /// request.
    ///
    /// # Errors
    /// [`ApiError::Check`] when the other program cannot be reached, refuses, or answers with
    /// something that cannot be read (the raw answers are in the capture folder), or on a
    /// cancel; [`ApiError::Import`] when the periods cannot be formed; store errors from loading
    /// the books.
    pub fn check_tally_with(
        &mut self,
        transport: &dyn TallyTransport,
        company: &str,
        cancel: &CancelToken,
    ) -> Result<Outcome<MigrationCheck>, ApiError> {
        let today = self.clock().now().date();
        self.guard_kept_here("check the other program")?;
        let capture = self.capture_dir();
        let books = match self.loaded_books()? {
            Outcome::Value(books) => books.clone(),
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        };
        let range = import_range_through(books.company.books_begin, today, self.import_last_year)?;
        let mut periods = Vec::new();
        for period in check_periods(range.from(), range.to())? {
            let theirs = fetch_figures(transport, company, period, &capture, cancel)?;
            let check = check_period(&books, &theirs, period);
            let values = stock_values(&books, period.to());
            periods.push(check.with_stock_values(&books, &theirs, &values));
        }
        Ok(Outcome::Value(MigrationCheck {
            company: company.to_owned(),
            periods,
        }))
    }

    /// Checks the books' closing balances as of `as_of` against the masters file at `path`,
    /// which the other program exported with "Export closing balance as opening balance". The
    /// file does not state the date of its balances, so `as_of` is the user's: the last day of
    /// the period they exported. Nothing is changed in the books
    /// (`ledgerly_tally_bridge::migration_check::check_masters_file` has the sources).
    ///
    /// # Errors
    /// [`ApiError::FileImport`] when the file cannot be read; [`ApiError::Check`] when it is not a
    /// readable XML document of masters or `as_of` is before the books begin; store errors from
    /// loading the books.
    pub fn check_masters_file(
        &mut self,
        path: &std::path::Path,
        as_of: ledgerly_core::Date,
    ) -> Result<Outcome<FileCheck>, ApiError> {
        self.check_masters_file_with(path, as_of, &CancelToken::new())
    }

    /// [`Api::check_masters_file`] with a cancel token, looked at while the file is read from the
    /// disk and between the steps of the check.
    ///
    /// # Errors
    /// As [`Api::check_masters_file`], and [`ApiError::Check`] saying so once `cancel` is set.
    pub fn check_masters_file_with(
        &mut self,
        path: &std::path::Path,
        as_of: ledgerly_core::Date,
        cancel: &CancelToken,
    ) -> Result<Outcome<FileCheck>, ApiError> {
        let bytes = read_whole(path, cancel)?;
        let books = match self.loaded_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(refusal) => return Ok(Outcome::Unsupported(refusal)),
        };
        Ok(Outcome::Value(check_masters_file(
            books, &bytes, as_of, cancel,
        )?))
    }

    /// The migration check as a printed report: one table per period, every line with both
    /// figures, then what is not compared. It is laid out and cut as `setup` says (the print
    /// preview's paper, pages and copies).
    ///
    /// # Errors
    /// [`ApiError::Print`] when the report cannot be laid out or `setup` cannot be used; a
    /// layout the renderer does not support is `Unsupported` with its reason.
    pub fn print_migration_check(
        &self,
        check: &MigrationCheck,
        setup: &PrintSetup,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
        match render_report_pages_with(&check_page(check), setup) {
            Ok(doc) => Ok(Outcome::Value(doc)),
            Err(PrintError::Unsupported { reason }) => {
                Ok(Outcome::unsupported("print the migration check", reason))
            }
            Err(other) => Err(ApiError::Print(other)),
        }
    }
}

/// Our closing value of every stock item on `as_of`, as the stock summary shows it.
fn stock_values(books: &Books, as_of: ledgerly_core::Date) -> OurStockValues {
    crate::report::valuations_by_item(books, as_of).map(|all| {
        let refused = all
            .refused
            .into_iter()
            .map(|(id, why)| (id, Err(why.reason)));
        let valued = all.valued.into_iter().map(|v| {
            let value = match v.status {
                ValuationStatus::Final => Ok(v.value),
                ValuationStatus::Provisional(ProvisionalReason::NegativeStock { .. }) => {
                    Err("our value is provisional: the item's stock went below zero".to_owned())
                }
            };
            (v.item, value)
        });
        refused.chain(valued).collect()
    })
}

/// How much of a file is read between two looks at the cancel token.
const READ_PART: u64 = 1024 * 1024;

/// The bytes of the file at `path`, read in parts so that a cancel stops a long read.
fn read_whole(path: &std::path::Path, cancel: &CancelToken) -> Result<Vec<u8>, ApiError> {
    let unread = |e: std::io::Error| ApiError::FileImport {
        path: path.to_owned(),
        reason: e.to_string(),
    };
    let mut file = std::fs::File::open(path).map_err(unread)?;
    let mut bytes = Vec::new();
    loop {
        if cancel.is_cancelled() {
            return Err(CheckError::Cancelled.into());
        }
        let read = (&mut file)
            .take(READ_PART)
            .read_to_end(&mut bytes)
            .map_err(unread)?;
        if read == 0 {
            return Ok(bytes);
        }
    }
}

fn dmy(d: ledgerly_core::Date) -> String {
    format!("{:02}-{:02}-{}", d.day(), u8::from(d.month()), d.year())
}

fn band(rows: &mut Vec<Vec<String>>, styles: &mut Vec<RowStyle>, text: String) {
    rows.push(vec![text, String::new(), String::new(), String::new()]);
    styles.push(RowStyle::Band);
}

fn period_rows(p: &PeriodCheck, rows: &mut Vec<Vec<String>>, styles: &mut Vec<RowStyle>) {
    band(rows, styles, p.heading());
    for (name, section) in p.sections() {
        if section.lines.is_empty() && section_status_text(&section.status).is_none() {
            continue;
        }
        band(rows, styles, name.to_owned());
        if let Some(text) =
            section_status_text(&section.status).or_else(|| section_incomplete_text(section))
        {
            rows.push(vec![text, String::new(), String::new(), String::new()]);
            styles.push(RowStyle::Plain);
        }
        for l in &section.lines {
            rows.push(vec![
                l.label.clone(),
                l.ours.map_or_else(|| "-".to_owned(), amount_text),
                l.theirs.map_or_else(|| "-".to_owned(), amount_text),
                line_status_text(&l.status),
            ]);
            styles.push(RowStyle::Plain);
        }
    }
    band(rows, styles, "Stock quantities".to_owned());
    if let Some(text) = section_status_text(&p.stock.status) {
        rows.push(vec![text, String::new(), String::new(), String::new()]);
        styles.push(RowStyle::Plain);
    }
    for l in &p.stock.lines {
        rows.push(vec![
            l.label.clone(),
            qty_text(l.ours, l.unit.as_deref()),
            qty_text(l.theirs, l.unit.as_deref()),
            stock_status_text(&l.status),
        ]);
        styles.push(RowStyle::Plain);
    }
}

fn check_page(check: &MigrationCheck) -> ReportPage {
    let mut rows = Vec::new();
    let mut styles = Vec::new();
    for p in &check.periods {
        period_rows(p, &mut rows, &mut styles);
    }
    let period = match (check.periods.first(), check.periods.last()) {
        (Some(first), Some(last)) => {
            format!("{} to {}", dmy(first.period.from()), dmy(last.period.to()))
        }
        (None, _) | (_, None) => String::new(),
    };
    let mut notes: Vec<String> = check
        .not_compared()
        .iter()
        .map(|(what, why)| format!("{what}: not compared, because {why}."))
        .collect();
    for p in &check.periods {
        notes.extend(p.not_compared.iter().map(|u| {
            format!(
                "{} to {}: {}: not compared, because {}.",
                dmy(p.period.from()),
                dmy(p.period.to()),
                u.what,
                u.reason
            )
        }));
        notes.extend(
            p.warnings
                .iter()
                .map(|w| format!("Set aside while reading: {w}")),
        );
    }
    ReportPage {
        company: check.company.clone(),
        title: "Check against the other program".to_owned(),
        period,
        headings: vec![
            "Particulars".to_owned(),
            "Ours".to_owned(),
            "Theirs".to_owned(),
            "Result".to_owned(),
        ],
        rows,
        notes,
        aligns: vec![
            ColumnAlign::Left,
            ColumnAlign::Right,
            ColumnAlign::Right,
            ColumnAlign::Left,
        ],
        styles,
    }
}
