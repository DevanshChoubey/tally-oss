//! A company with several GSTINs (round s110): adding a registration, recording which one the
//! vouchers so far belong to, and what the entry screens and documents ask.
//!
//! Which registration a voucher belongs to is answered by
//! [`ledgerly_model::voucher_registration::registration_for`] and nowhere else.

use ledgerly_core::{Date, Gstin, Outcome, VoucherId};
use ledgerly_engine::registration::record_registration;
use ledgerly_gst::GstError;
use ledgerly_gst::registration::{needs_registration, own_registration_party, own_supply_reason};
use ledgerly_model::{
    Books, Company, GstRegistration, Voucher, registration_for, registrations_for,
};

use crate::error::ApiError;
use crate::facade::Api;

/// The registration a document of `v` is issued under, whose address the company's record holds;
/// `None` when the company has none, or why it cannot be shown, in words.
///
/// Rule 46(a) and the e-invoice and e-way bill need the issuer's address, and the company keeps
/// one address, the first registration's (its State is held to be the company's State, see
/// `company_details`). A document of another registration is refused, naming it.
///
/// # Errors
/// The reason, naming the voucher or the GSTIN.
pub(crate) fn document_registration<'a>(
    books: &'a Books,
    v: &Voucher,
) -> Result<Option<&'a GstRegistration>, String> {
    let company = &books.company;
    let own = registrations_for(company, v)
        .map_err(|e| e.to_string())?
        .first();
    let Some(own) = own.filter(|_| company.registrations.len() > 1) else {
        return Ok(own);
    };
    if let Some(party) = own_registration_party(v, &books.masters, company) {
        return Err(own_supply_reason(v, party));
    }
    if company.registrations.first() != Some(own) {
        return Err(format!(
            "the company's address on record is of its first GSTIN; the address of {} is not kept, \
             and the document must show it",
            own.gstin
        ));
    }
    Ok(Some(own))
}

/// What stops a voucher a user enters in a company with several GSTINs, or `None`: a supply
/// between two of its registrations, or a registration not in force on the date. One that records
/// none is let through, as the returns name it; the screens ask with [`registration_question`].
///
/// # Errors
/// [`GstError::NotFound`] when the voucher type is missing.
pub(crate) fn entry_refusal(v: &Voucher, books: &Books) -> Result<Option<String>, GstError> {
    let company = &books.company;
    if company.registrations.len() < 2
        || !company.features.gst
        || !needs_registration(v, &books.masters)?
    {
        return Ok(None);
    }
    if let Some(own) = own_registration_party(v, &books.masters, company) {
        return Ok(Some(own_supply_reason(v, own)));
    }
    let Ok(own) = registration_for(company, v) else {
        return Ok(None);
    };
    Ok((own.effective_from > v.date).then(|| {
        format!(
            "GSTIN {} takes effect on {}, after the voucher's date {}",
            own.gstin, own.effective_from, v.date
        )
    }))
}

/// Whether the user still has to say which of the company's GSTINs `v` belongs to.
///
/// # Errors
/// [`GstError::NotFound`] when the voucher type is missing.
pub fn registration_question(v: &Voucher, books: &Books) -> Result<bool, GstError> {
    Ok(books.company.features.gst
        && books.company.registrations.len() > 1
        && v.rare.gst_registration.is_none()
        && needs_registration(v, &books.masters)?)
}

/// Whether vouchers `a` and `b` are of the same registration, as far as they say. Always so in a
/// company with one GSTIN.
pub(crate) fn same_registration(company: &Company, a: &Voucher, b: &Voucher) -> bool {
    company.registrations.len() < 2 || a.rare.gst_registration == b.rare.gst_registration
}

/// The voucher among `found`, which share a number, that an e-invoice or e-way bill can be of. Two
/// GSTINs may each have the number, and only the company's first has its documents made here
/// ([`document_registration`]), so with several found those that record another are left out.
pub(crate) fn with_documents(books: &Books, mut found: Vec<VoucherId>) -> Vec<VoucherId> {
    let company = &books.company;
    if let (true, [first, _, ..]) = (found.len() > 1, company.registrations.as_slice()) {
        found.retain(|id| {
            let own = books
                .vouchers
                .get(id)
                .and_then(|v| v.rare.gst_registration.as_ref());
            own.is_none_or(|own| *own == first.gstin)
        });
    }
    found
}

/// The vouchers that need a registration and record none, dated in `from..=to`.
fn unrecorded(books: &Books, from: Date, to: Date) -> Result<Vec<VoucherId>, GstError> {
    let mut out = Vec::new();
    if books.company.registrations.len() < 2 {
        return Ok(out);
    }
    for v in books.vouchers.values() {
        if v.rare.gst_registration.is_none()
            && from <= v.date
            && v.date <= to
            && needs_registration(v, &books.masters)?
        {
            out.push(v.id);
        }
    }
    Ok(out)
}

impl Api {
    /// Adds a GST registration to the company, as one audited change ([`Api::alter_company`]).
    /// The State is the GSTIN's own. `Unsupported` when the company has GST off, holds the GSTIN
    /// already, or has no registration yet (the first is entered with the company's details).
    ///
    /// # Errors
    /// As [`Api::alter_company`].
    pub fn add_gst_registration(
        &mut self,
        gstin: &Gstin,
        effective_from: Date,
        composition: bool,
    ) -> Result<Outcome<()>, ApiError> {
        const WHAT: &str = "Another GSTIN";
        let mut company = match self.cached_books()? {
            Outcome::Value(books) => books.company.clone(),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if !company.features.gst || company.registrations.is_empty() {
            return Ok(Outcome::unsupported(
                WHAT,
                "enter the company's first GSTIN in its details",
            ));
        }
        if company.registrations.iter().any(|r| r.gstin == *gstin) {
            return Ok(Outcome::unsupported(
                WHAT,
                format!("{gstin} is a registration of the company already"),
            ));
        }
        let Some(state) = gstin.state() else {
            return Ok(Outcome::unsupported(
                WHAT,
                format!("{gstin} has no State code"),
            ));
        };
        company.registrations.push(GstRegistration {
            gstin: gstin.clone(),
            state,
            effective_from,
            composition,
            type_changes: Vec::new(),
        });
        self.alter_company(&company)
    }

    /// Whether `v` cannot be entered yet because it does not say which of the company's GSTINs it
    /// belongs to ([`registration_question`]). `false` for a company with one.
    ///
    /// # Errors
    /// [`ApiError::Gst`] when the voucher type is missing; [`ApiError::Stale`] after a saved change
    /// whose reload failed.
    pub fn asks_registration(&self, v: &Voucher) -> Result<Outcome<bool>, ApiError> {
        match self.cached_books()? {
            Outcome::Value(books) => Ok(Outcome::Value(registration_question(v, books)?)),
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }

    /// How many vouchers dated in `from..=to` carry GST and do not record which of the company's
    /// GSTINs they belong to. None for a company with one.
    ///
    /// # Errors
    /// [`ApiError::Gst`] when a voucher type is missing; [`ApiError::Stale`] after a saved change
    /// whose reload failed.
    pub fn vouchers_without_registration(
        &self,
        from: Date,
        to: Date,
    ) -> Result<Outcome<usize>, ApiError> {
        match self.cached_books()? {
            Outcome::Value(books) => Ok(Outcome::Value(unrecorded(books, from, to)?.len())),
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }

    /// Records `gstin` on every voucher dated in `from..=to` that needs a registration and
    /// records none, cancelled ones included, as one audited change; gives how many. This is the
    /// user's statement that they belong to it: a voucher that records another is left as it is.
    /// All or nothing: a voucher in the locked period stops it.
    ///
    /// # Errors
    /// [`ApiError::Engine`] when the GSTIN is not the company's or a voucher is in the locked
    /// period; [`ApiError::AccessDenied`] when the user may not alter vouchers;
    /// [`ApiError::Store`] when the change cannot be committed.
    pub fn record_registration_between(
        &mut self,
        gstin: &Gstin,
        from: Date,
        to: Date,
    ) -> Result<Outcome<usize>, ApiError> {
        let lock = self.lock();
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let mut events = Vec::new();
        for id in unrecorded(books, from, to)? {
            events.extend(record_registration(id, gstin, books, lock)?);
        }
        let count = events.len();
        if count > 0 {
            let actor = self.actor().clone();
            self.commit_as(&events, &actor)?;
        }
        Ok(Outcome::Value(count))
    }
}
