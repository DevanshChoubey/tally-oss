//! A printable integrity certificate (S23, gap report blocker 7: "a printable integrity
//! certificate from `ledgerly verify`").
//!
//! The certificate prints what the audit-chain verifier found ([`VerifyReport`]) and nothing
//! else: PASS or FAIL, the events checked, the head event and its hash, each daily checkpoint and
//! each problem. It holds no figure from the books, so it needs no sign-in. The date it carries
//! is the one the caller passes (the day the check ran), so the same report and date always print
//! the same pages.

use ledgerly_core::Date;
use ledgerly_print::pdf::{
    ColumnAlign, PrintedDocument, ReportPage, RowStyle, render_report_pages,
};
use ledgerly_store::verify::{LIMIT_NOTE, VerifyReport};

use crate::ApiError;

/// The certificate's title.
pub const CERTIFICATE_TITLE: &str = "Audit Chain Integrity Certificate";

fn dmy(d: Date) -> String {
    format!("{:02}-{:02}-{}", d.day(), u8::from(d.month()), d.year())
}

fn hex(bytes: &[u8; 32]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::with_capacity(64), |mut s, b| {
        // Writing to a String cannot fail.
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// A 64-digit hash split in two halves, so it fits a cell without breaking mid-digit groups.
fn split_hash(h: &[u8; 32]) -> String {
    let s = hex(h);
    let (a, b) = s.split_at(32);
    format!("{a} {b}")
}

/// The certificate for `report`, the check of the file named `file_label`, run on
/// `verified_on`, as an A4 PDF with its pages.
///
/// # Errors
/// [`ApiError::Print`] when the page cannot be laid out, for example a file name with a
/// character no built-in font has.
pub fn print_integrity_certificate(
    report: &VerifyReport,
    file_label: &str,
    verified_on: Date,
) -> Result<PrintedDocument, ApiError> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut styles = Vec::new();
    let mut row = |label: &str, value: String, style: RowStyle| {
        rows.push(vec![label.to_owned(), value]);
        styles.push(style);
    };
    row(
        "Result",
        if report.is_ok() { "PASS" } else { "FAIL" }.to_owned(),
        RowStyle::Total,
    );
    row(
        "Events checked",
        report.events_checked.to_string(),
        RowStyle::Plain,
    );
    match &report.head {
        Some((seq, hash)) => {
            row("Head event", seq.0.to_string(), RowStyle::Plain);
            row("Head hash (SHA-256)", split_hash(hash), RowStyle::Plain);
        }
        None => row(
            "Head event",
            "none (the log is empty)".to_owned(),
            RowStyle::Plain,
        ),
    }
    row(
        "Daily checkpoints",
        report.checkpoints.len().to_string(),
        RowStyle::Plain,
    );
    for c in &report.checkpoints {
        row(
            &format!("Checkpoint {}", c.day),
            format!("event {}, hash {}", c.seq.0, split_hash(&c.hash)),
            RowStyle::Plain,
        );
    }
    row(
        "Events after the last checkpoint",
        report.events_after_checkpoint().to_string(),
        RowStyle::Plain,
    );
    if !report.problems.is_empty() {
        row(
            "Problems",
            report.problems.len().to_string(),
            RowStyle::Band,
        );
    }
    for (n, p) in report.problems.iter().enumerate() {
        row(
            &format!("Problem {}", n.saturating_add(1)),
            p.describe(),
            RowStyle::Plain,
        );
    }
    let page = ReportPage {
        company: format!("Company file: {file_label}"),
        title: CERTIFICATE_TITLE.to_owned(),
        period: format!("Checked on {}", dmy(verified_on)),
        headings: vec!["Check".to_owned(), "Result".to_owned()],
        rows,
        notes: vec![
            "Every event in the file's log was re-read in order: its sequence number, the hash \
             of the event before it, and its own hash recomputed from its bytes. A FAIL names \
             each event that does not match. The database, the company record and the tables of \
             masters, vouchers and postings were checked too. The check repairs nothing."
                .to_owned(),
            "The removal of events after the last checkpoint could not be seen.".to_owned(),
            format!("What a PASS does not prove: {LIMIT_NOTE}"),
        ],
        aligns: vec![ColumnAlign::Left, ColumnAlign::Left],
        styles,
    };
    Ok(render_report_pages(&page)?)
}
