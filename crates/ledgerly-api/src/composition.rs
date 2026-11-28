//! The composition levy over the company file (round s23): the company's Rule 7 category, kept
//! as an audited setting, and the CMP-08 working of a quarter.
//!
//! The category is the one the taxpayer declares in FORM GST CMP-02 Table 5 (CGST Rules as
//! amended by Notification 05/2026-CT para 25, read 2026-11-28): a manufacturer, a supplier of
//! Schedule II para 6(b) supplies, any other s.10(1) supplier, or a person under s.10(2A). The
//! books do not record it otherwise, so with none stored the working is `Unsupported`, never a
//! default.

use ledgerly_core::{Date, Gstin, Outcome};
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
