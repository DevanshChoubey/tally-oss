//! The GSTR-9 working (annual return tables 4, 5 and 17) over the open company file, and its
//! text export. The rows and what is not worked out are in [`ledgerly_gst::gstr9`].

use ledgerly_core::{Date, FinancialYear, Gstin, Outcome, Paise, Unsupported};
use ledgerly_gst::gstr9::{
    Gstr9Amounts, Gstr9Working, Table4Row, Table5Row, build_gstr9_with_facts,
};

use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::bundled_pack;

impl Api {
    /// GSTR-9 tables 4, 5 and 17 of `year` for `gstin`, worked out from the books with the
    /// bundled rule pack. `today` decides whether the year has ended; before then, and for a year
    /// the books do not wholly hold or a month GSTR-1 cannot place, the answer is `Unsupported`.
    /// Row 4G1 needs the answer of [`Api::pays_as_operator`].
    ///
    /// # Errors
    /// [`ApiError::Gst`] when the GSTIN is not the company's, or on a malformed master or
    /// overflow; [`ApiError::Stale`] after a saved change whose reload failed.
    pub fn gstr9(
        &self,
        gstin: &Gstin,
        year: FinancialYear,
        today: Date,
    ) -> Result<Outcome<Gstr9Working>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::GstReports,
            crate::security::Action::Display,
        )?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let facts = self.return_facts(gstin)?;
        Ok(build_gstr9_with_facts(
            books,
            gstin,
            year,
            today,
            &bundled_pack()?,
            &facts,
        )?)
    }
}

/// The parts of the working that are missing because of something in this year's books, each with
/// its reason; empty when nothing but what no company's books can give is missing.
///
/// Four parts are worked out for some years and not for others: 4G and 5C1, held back by a voucher
/// of a month; 4G1, until the company says whether it pays tax as an e-commerce operator
/// ([`Api::pays_as_operator`]), and when it does; and table 17, short of an HSN or unit code. The
/// amendment rows and the totals that take them in (4K to 4N, 5J to 5N) are missing for every
/// company alike. A total (4H, 5G) that is missing for a row above it is named by that row.
#[must_use]
pub fn gstr9_to_put_right(w: &Gstr9Working) -> Vec<String> {
    let say =
        |code: &str, u: &Unsupported| format!("{code} not worked out: {}: {}", u.what, u.reason);
    let mut out = Vec::new();
    for (row, value) in &w.table4 {
        let of_this_year = match row {
            Table4Row::G | Table4Row::G1 => true,
            Table4Row::A
            | Table4Row::B
            | Table4Row::C
            | Table4Row::D
            | Table4Row::E
            | Table4Row::F
            | Table4Row::H
            | Table4Row::I
            | Table4Row::J
            | Table4Row::K
            | Table4Row::L
            | Table4Row::M
            | Table4Row::N => false,
        };
        if let (true, Outcome::Unsupported(u)) = (of_this_year, value) {
            out.push(say(row.code(), u));
        }
    }
    for (row, value) in &w.table5 {
        if let (Table5Row::C1, Outcome::Unsupported(u)) = (row, value) {
            out.push(say(row.code(), u));
        }
    }
    if let Outcome::Unsupported(u) = &w.table17 {
        out.push(say("17", u));
    }
    out
}

/// The GSTR-9 working as `row<TAB>column<TAB>rupees` lines, then table 17 as
/// `17 <HSN> <UQC> <rate>%<TAB>column<TAB>amount` lines. A row the engine did not work out is a
/// `#` line with the reason, never a figure. Credit notes (4I, 5H) are positive figures; the
/// form's (-) says how they count. Not a filing format.
#[must_use]
pub fn gstr9_text(w: &Gstr9Working) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let mut skipped = Vec::new();
    let _ = writeln!(out, "# GSTR-9 {} for {}", w.year.label(), w.gstin);
    let mut line = |row: &str, column: &str, amount: Paise| {
        let _ = writeln!(out, "{row}\t{column}\t{}", amount.to_rupees());
    };
    for (row, value) in &w.table4 {
        match value {
            Outcome::Value(a) => amounts(&mut line, row.code(), a),
            Outcome::Unsupported(u) => skipped.push(format!(
                "# {} not worked out: {}: {}",
                row.code(),
                u.what,
                u.reason
            )),
        }
    }
    for (row, value) in &w.table5 {
        match value {
            Outcome::Value(p) => line(row.code(), "taxable value", *p),
            Outcome::Unsupported(u) => skipped.push(format!(
                "# {} not worked out: {}: {}",
                row.code(),
                u.what,
                u.reason
            )),
        }
    }
    match &w.table17 {
        Outcome::Value(rows) => {
            for r in rows {
                let row = format!("17 {} {} {}%", r.hsn.as_str(), r.uqc, r.rate.0.normalize());
                let _ = writeln!(out, "{row}\tquantity\t{}", r.qty.0.normalize());
                for (column, p) in [
                    ("taxable value", r.taxable),
                    ("central tax", r.central),
                    ("state/UT tax", r.state_ut),
                    ("integrated tax", r.integrated),
                    ("cess", r.cess),
                ] {
                    let _ = writeln!(out, "{row}\t{column}\t{}", p.to_rupees());
                }
            }
        }
        Outcome::Unsupported(u) => {
            skipped.push(format!("# 17 not worked out: {}: {}", u.what, u.reason));
        }
    }
    skipped.push(
        "# tables 6 to 16, 18 and 19 are not in this working: they are figures of returns already filed, of the next year, of demands and refunds, or optional (table 18)".to_owned(),
    );
    for s in skipped {
        out.push_str(&s);
        out.push('\n');
    }
    out
}

fn amounts(line: &mut dyn FnMut(&str, &str, Paise), row: &str, a: &Gstr9Amounts) {
    line(row, "taxable value", a.taxable);
    line(row, "central tax", a.central);
    line(row, "state/UT tax", a.state_ut);
    line(row, "integrated tax", a.integrated);
    line(row, "cess", a.cess);
}
