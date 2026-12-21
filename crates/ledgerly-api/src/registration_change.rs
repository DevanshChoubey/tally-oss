//! Recording a change of a registration's type in the middle of the books (round s110): regular to
//! composition, or composition to regular, from a day. Every return, tax and refusal then takes
//! the type of its own period or voucher date (see [`ledgerly_gst::registration_type`], which also
//! gives the sources of the rules below).
//!
//! - A change to composition is on 1 April: the option takes effect from the beginning of a
//!   financial year (CGST Rules 3(3) and 4(1)).
//! - A change to regular is on any day (Rule 6).
//! - Changes are recorded in date order, each after the books begin; the type on the day the books
//!   begin is the registration's own, in the company details.
//! - No sale, purchase or note of the registration, or with no GSTIN recorded, may be dated, or supplied, on or after the change: it was entered
//!   under the other type, with or without tax accordingly. The change is recorded first.
//!
//! Only the last change can be removed, under the last rule.

use ledgerly_core::{Date, Gstin, Outcome};
use ledgerly_gst::registration_type::type_word;
use ledgerly_model::{Books, Company, GstTypeChange, Voucher, VoucherStatus, registration_for};
use time::Month;

use crate::error::ApiError;
use crate::facade::Api;

const WHAT: &str = "Change of registration type";

/// What the law asks for beside the change itself, which the books do not work out.
#[must_use]
pub fn registration_change_duty(composition: bool) -> &'static str {
    if composition {
        "Credit held on stock and capital goods is payable on this change (CGST Act s.18(4), Rules \
         3(3) and 44, FORM GST ITC-03 within sixty days). Ledgerly does not work it out."
    } else {
        "Credit on stock and capital goods held the day before this change can be claimed within \
         thirty days (CGST Act s.18(1)(c), Rule 40(1), FORM GST ITC-01). Ledgerly does not work it \
         out."
    }
}

impl Api {
    /// Records that the registration `gstin` is composition (or, with `false`, regular) from
    /// `from`, as one audited change of the company's record. `Unsupported`, with the reason, when
    /// the module's rules do not allow it.
    ///
    /// # Errors
    /// [`ApiError::AccessDenied`] when the signed-in user may not alter the company;
    /// [`ApiError::Store`] when the change cannot be committed.
    pub fn record_registration_change(
        &mut self,
        gstin: &Gstin,
        from: Date,
        composition: bool,
    ) -> Result<Outcome<()>, ApiError> {
        self.change_types(gstin, |books, types, starts_as| {
            record_refusal(books, gstin, types, starts_as, (from, composition))?;
            types.push(GstTypeChange { from, composition });
            Ok(())
        })
    }

    /// Removes the last recorded change of the registration `gstin`, which must be the one from
    /// `from`. `Unsupported`, with the reason, when it is not or when a voucher rests on it.
    ///
    /// # Errors
    /// As [`Api::record_registration_change`].
    pub fn remove_registration_change(
        &mut self,
        gstin: &Gstin,
        from: Date,
    ) -> Result<Outcome<()>, ApiError> {
        self.change_types(gstin, |books, types, _| {
            match types.last() {
                Some(last) if last.from == from => {}
                Some(last) => {
                    return Err(format!(
                        "only the last change, from {}, can be removed",
                        last.from
                    ));
                }
                None => return Err("no change is recorded for this registration".to_owned()),
            }
            voucher_refusal(books, gstin, from)?;
            types.pop();
            Ok(())
        })
    }

    /// Commits the company with the changes of `gstin` edited by `edit`, which also gets the type
    /// the registration started as.
    fn change_types(
        &mut self,
        gstin: &Gstin,
        edit: impl FnOnce(&Books, &mut Vec<GstTypeChange>, bool) -> Result<(), String>,
    ) -> Result<Outcome<()>, ApiError> {
        let books = match self.books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut company: Company = books.company.clone();
        let Some(registration) = company.registrations.iter_mut().find(|r| r.gstin == *gstin)
        else {
            return Ok(Outcome::unsupported(
                WHAT,
                format!("{gstin} is not a registration of this company"),
            ));
        };
        let starts_as = registration.composition;
        if let Err(reason) = edit(&books, &mut registration.type_changes, starts_as) {
            return Ok(Outcome::unsupported(WHAT, reason));
        }
        self.commit_company(&books.company, &company)?;
        Ok(Outcome::Value(()))
    }
}

/// Why a change from `from` cannot follow `types`.
fn record_refusal(
    books: &Books,
    gstin: &Gstin,
    types: &[GstTypeChange],
    starts_as: bool,
    (from, composition): (Date, bool),
) -> Result<(), String> {
    if !books.company.features.gst {
        return Err("GST is not enabled for this company".to_owned());
    }
    if from <= books.company.books_begin {
        return Err(format!(
            "the books begin on {}; the type from that day is the registration's own, set in the \
             company details",
            books.company.books_begin
        ));
    }
    let now = match types.last() {
        Some(last) if from <= last.from => {
            return Err(format!(
                "a change from {} is already recorded; the next one must be after it",
                last.from
            ));
        }
        Some(last) => last.composition,
        None => starts_as,
    };
    if now == composition {
        return Err(format!(
            "the registration is already {} on {from}",
            type_word(composition)
        ));
    }
    if composition && (from.month() != Month::April || from.day() != 1) {
        return Err(format!(
            "a regular taxpayer's option for composition takes effect from the beginning of a \
             financial year (CGST Rules 3(3) and 4(1)), so the change is on 1 April, not {from}"
        ));
    }
    voucher_refusal(books, gstin, from)
}

/// Why no change can be made from `from`: a voucher entered under the type there was.
fn voucher_refusal(books: &Books, gstin: &Gstin, from: Date) -> Result<(), String> {
    // A voucher of another GSTIN does not rest on this one's type; one that records none may.
    let of_this = |v: &Voucher| match registration_for(&books.company, v) {
        Ok(own) => own.gstin == *gstin,
        Err(_) => true,
    };
    match books
        .vouchers
        .values()
        .find(|v| of_this(v) && rests_on(books, v, from))
    {
        Some(v) => Err(format!(
            "voucher {} dated {} is on or after {from} and was entered under the other type; \
             cancel it, or move it before that day, then enter it again after the change",
            v.number
                .as_deref()
                .map_or_else(|| format!("id {}", v.id.0), str::to_owned),
            v.date
        )),
        None => Ok(()),
    }
}

/// Whether `v` is a live sale, purchase or note, or carries GST, on or after `from`.
fn rests_on(books: &Books, v: &Voucher, from: Date) -> bool {
    let live = match v.status {
        VoucherStatus::Cancelled => false,
        VoucherStatus::Regular | VoucherStatus::Optional | VoucherStatus::PostDated => true,
    };
    let taxed = v.gst.is_some()
        || books
            .masters
            .voucher_types
            .get(&v.type_id)
            .is_some_and(|t| crate::voucher_gst::tax_side(t.base).is_some());
    live && taxed && (v.date >= from || v.rare.supply_date.is_some_and(|d| d >= from))
}
