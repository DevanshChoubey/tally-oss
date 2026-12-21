//! The composition levy over the company file (round s23): the company's Rule 7 category, kept
//! as an audited setting, and the CMP-08 working of a quarter.
//!
//! The category is the one the taxpayer declares in FORM GST CMP-02 Table 5 (CGST Rules as
//! amended by Notification 05/2026-CT para 25, read 2026-11-28): a manufacturer, a supplier of
//! Schedule II para 6(b) supplies, any other s.10(1) supplier, or a person under s.10(2A). The
//! books do not record it otherwise, so with none stored the working is `Unsupported`, never a
//! default.

use ledgerly_core::{Date, Gstin, Outcome, Paise, Unsupported};
use ledgerly_gst::composition::{Cmp08Working, CompositionCategory, build_cmp08};

use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::bundled_pack;

/// The setting key under which the company's composition category is stored.
const COMPOSITION_CATEGORY_KEY: &str = "gst.composition_category";

/// The word a category is stored as in the company file.
#[must_use]
pub fn composition_category_stored(category: CompositionCategory) -> &'static str {
    match category {
        CompositionCategory::Manufacturer => "manufacturer",
        CompositionCategory::ScheduleIIRestaurant => "schedule_ii_6b",
        CompositionCategory::OtherSupplier => "other_supplier",
        CompositionCategory::Section10_2A => "section_10_2a",
    }
}

/// The category a stored word names, or `None` for a word this build does not know.
#[must_use]
pub fn composition_category_from_stored(word: &str) -> Option<CompositionCategory> {
    [
        CompositionCategory::Manufacturer,
        CompositionCategory::ScheduleIIRestaurant,
        CompositionCategory::OtherSupplier,
        CompositionCategory::Section10_2A,
    ]
    .into_iter()
    .find(|c| composition_category_stored(*c) == word)
}

impl Api {
    /// The composition category stored in the company file: `Value(None)` when none was chosen,
    /// `Unsupported` when the stored word is not one this build knows.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read.
    pub fn composition_category(&self) -> Result<Outcome<Option<CompositionCategory>>, ApiError> {
        match self.setting(COMPOSITION_CATEGORY_KEY)? {
            None => Ok(Outcome::Value(None)),
            Some(word) if word.is_empty() => Ok(Outcome::Value(None)),
            Some(word) => match composition_category_from_stored(&word) {
                Some(c) => Ok(Outcome::Value(Some(c))),
                None => Ok(Outcome::unsupported(
                    "the composition category",
                    format!("the company file stores `{word}`, which this build does not know"),
                )),
            },
        }
    }

    /// Stores `category` as an audited setting change; the category already stored writes
    /// nothing.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read or the change cannot be committed.
    pub fn set_composition_category(
        &mut self,
        category: CompositionCategory,
    ) -> Result<(), ApiError> {
        self.change_setting(
            COMPOSITION_CATEGORY_KEY,
            composition_category_stored(category),
        )
    }

    /// The CMP-08 working of `gstin` for the quarter starting on `quarter_start`, for the stored
    /// composition category, using the bundled rule pack. `Unsupported` when no category is
    /// stored.
    ///
    /// # Errors
    /// [`ApiError::Gst`] when `quarter_start` does not start a quarter, the GSTIN is not the
    /// company's, or on a malformed master or overflow; [`ApiError::Stale`] after a saved change
    /// whose reload failed.
    pub fn cmp08(
        &self,
        gstin: &Gstin,
        quarter_start: Date,
    ) -> Result<Outcome<Cmp08Working>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::GstReports,
            crate::security::Action::Display,
        )?;
        let category = match self.composition_category()? {
            Outcome::Value(Some(c)) => c,
            Outcome::Value(None) => {
                return Ok(Outcome::unsupported(
                    "CMP-08 working",
                    "no composition category is recorded for the company; choose the one \
                     declared in CMP-02 in the company's GST details",
                ));
            }
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(build_cmp08(
            books,
            gstin,
            quarter_start,
            category,
            &bundled_pack()?,
        )?)
    }
}

/// Why each part of the CMP-08 working that is not worked out is missing, in the order of the form;
/// empty when the whole statement is worked out. Rows 4 and 5 are never in the working and are not
/// named here.
pub fn cmp08_not_worked_out(w: &Cmp08Working) -> Vec<String> {
    let mut out = Vec::new();
    let mut part = |name: &str, u: &Unsupported| {
        out.push(format!("{name} not worked out: {}: {}", u.what, u.reason));
    };
    match &w.outward {
        Outcome::Value(r) => {
            for (name, o) in [
                ("1 central tax", &r.central),
                ("1 state/UT tax", &r.state_ut),
                ("1 cess", &r.cess),
            ] {
                if let Outcome::Unsupported(u) = o {
                    part(name, u);
                }
            }
        }
        Outcome::Unsupported(u) => part("1", u),
    }
    for (row, o) in [
        ("1(a)", w.services.as_ref()),
        ("1(b)", w.services_eco.as_ref()),
        ("2", Some(&w.inward_reverse_charge)),
        ("3", Some(&w.tax_payable)),
    ] {
        if let Some(Outcome::Unsupported(u)) = o {
            part(row, u);
        }
    }
    if let Outcome::Unsupported(u) = &w.due {
        part("due date", u);
    }
    out
}

/// The CMP-08 working as `row<TAB>column<TAB>rupees` lines, the text the CLI writes and the
/// screen exports, then the due date. A row the engine did not
/// work out is a `#` line with the reason ([`cmp08_not_worked_out`]), never a figure.
pub fn cmp08_text(w: &Cmp08Working) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let mut line = |row: &str, column: &str, amount: Paise| {
        let _ = writeln!(out, "{row}\t{column}\t{}", amount.to_rupees());
    };
    if let Outcome::Value(r) = &w.outward {
        line("1", "value", r.value);
        line("1", "integrated tax", r.integrated);
        for (column, o) in [
            ("central tax", &r.central),
            ("state/UT tax", &r.state_ut),
            ("cess", &r.cess),
        ] {
            if let Outcome::Value(p) = o {
                line("1", column, *p);
            }
        }
    }
    for (row, o) in [
        ("1(a)", w.services.as_ref()),
        ("1(b)", w.services_eco.as_ref()),
        ("2", Some(&w.inward_reverse_charge)),
        ("3", Some(&w.tax_payable)),
    ] {
        if let Some(Outcome::Value(a)) = o {
            line(row, "value", a.value);
            line(row, "integrated tax", a.integrated);
            line(row, "central tax", a.central);
            line(row, "state/UT tax", a.state_ut);
            line(row, "cess", a.cess);
        }
    }
    if let Outcome::Value(d) = &w.due {
        let _ = writeln!(out, "due\t\t{d}");
    }
    for part in cmp08_not_worked_out(w) {
        let _ = writeln!(out, "# {part}");
    }
    if w.covers != w.quarter {
        let _ = writeln!(
            out,
            "# the figures are for {} to {}, the part of the quarter under composition (CGST Rule 62(5))",
            w.covers.from(),
            w.covers.to()
        );
    }
    out.push_str("# rows 4 (interest) and 5 (tax and interest paid) are entered by hand on the portal: the books record neither\n");
    out
}
