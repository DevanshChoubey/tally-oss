//! A company with several GSTINs (round s110): adding a registration, recording which one the
//! vouchers so far belong to, and what the entry screens and documents ask.
//!
//! Which registration a voucher belongs to is answered by
//! [`ledgerly_model::voucher_registration::registration_for`] and nowhere else.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, Gstin, Outcome, Unsupported, VoucherId};
use ledgerly_engine::registration::record_registration;
use ledgerly_gst::GstError;
use ledgerly_gst::own_supply::own_supply_refusal;
use ledgerly_gst::pack::RulePack;
use ledgerly_gst::posted_tax::{posted_tax_difference, stored_tax_difference};
use ledgerly_gst::registration::needs_registration;
use ledgerly_model::voucher_registration::voucher_name;
use ledgerly_model::{
    Address, Books, Company, GstRegistration, Voucher, VoucherStatus, registration_address,
    registration_for, registrations_for,
};
use ledgerly_store::{AuditRecord, Event};

use crate::command::Command;
use crate::composition::COMPOSITION_CATEGORY_KEY;
use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::bundled_pack;
use crate::gst_filing::GST_FILING_KEY;
use crate::registration_address::kept;
use crate::security::{Action, ReportFacility};
use crate::voucher_gst::{compute_for, tax_side};

const RECORDING: &str = "recording the GSTIN of saved vouchers";

/// The registration a document of `v` is issued under; `None` when the company has none, or why it
/// cannot be told, in words. Its address is [`ledgerly_model::registration_address`]'s to give.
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
    if let Some(reason) = own_supply_refusal(v, &books.masters, company) {
        return Err(reason);
    }
    Ok(Some(own))
}

/// What stops a voucher a user enters in a company with several GSTINs, or `None`: a supply
/// between two of its registrations that is not settled ([`ledgerly_gst::own_supply`]), or a registration not in force on the date while another is
/// ([`is_too_early`]). One that records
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
    if let Some(reason) = own_supply_refusal(v, &books.masters, company) {
        return Ok(Some(reason));
    }
    let Ok(own) = registration_for(company, v) else {
        return Ok(None);
    };
    Ok(is_too_early(company, own, v.date).then(|| {
        format!(
            "GSTIN {} takes effect on {}, after the voucher's date {}",
            own.gstin, own.effective_from, v.date
        )
    }))
}

/// Whether a document of `on` cannot be of `own`, which takes effect later, while another of the
/// company's GSTINs is in force. When none is, the document is from before the company was
/// registered: it has to be recorded under one of them all the same, or no return could be made,
/// and the return says that the registration was not in force.
fn is_too_early(company: &Company, own: &GstRegistration, on: Date) -> bool {
    let in_force = |r: &GstRegistration| r.effective_from <= on;
    !in_force(own) && company.registrations.iter().any(in_force)
}

/// How the tax a voucher posts stands to the tax its registration's State gives.
enum TaxFit {
    /// The same.
    Fits,
    /// Another: the head and both amounts, in words.
    Differs(String),
    /// Not known: the voucher posts no tax of its own, or its tax is not worked out (the returns
    /// then say why).
    Unknown,
}

fn tax_fit(books: &Books, v: &Voucher, pack: &RulePack) -> Result<TaxFit, GstError> {
    let live = match v.status {
        VoucherStatus::Regular | VoucherStatus::PostDated => true,
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    };
    let base = books.masters.voucher_types.get(&v.type_id).map(|t| t.base);
    if !live || v.reverse_charge || base.and_then(tax_side).is_none() {
        return Ok(TaxFit::Unknown);
    }
    let Outcome::Value(tax) = compute_for(books, v, pack)? else {
        return Ok(TaxFit::Unknown);
    };
    let differs = match posted_tax_difference(v, &books.masters, &tax)? {
        Some(d) => Some(d),
        None => stored_tax_difference(v, &tax)?,
    };
    Ok(differs.map_or(TaxFit::Fits, |d| {
        TaxFit::Differs(format!(
            "it posts {} of Rs {} and that GSTIN's State gives Rs {}",
            d.head,
            d.posted.to_rupees(),
            d.computed.to_rupees()
        ))
    }))
}

/// Why `v`, which records no GSTIN, is not `gstin`'s: its tax differs from what that GSTIN's State
/// gives and is what another GSTIN of the company gives. `None` when `gstin`'s fits, and when none
/// does: the tax is then wrong whoever's the voucher is.
fn fits_another(
    books: &Books,
    v: &Voucher,
    gstin: &Gstin,
    pack: &RulePack,
) -> Result<Option<String>, GstError> {
    let mut tried = v.clone();
    tried.rare.gst_registration = Some(gstin.clone());
    let TaxFit::Differs(why) = tax_fit(books, &tried, pack)? else {
        return Ok(None);
    };
    for other in books.company.registrations.iter().map(|r| &r.gstin) {
        tried.rare.gst_registration = Some(other.clone());
        if matches!(tax_fit(books, &tried, pack)?, TaxFit::Fits) {
            return Ok(Some(format!(
                "{}: {why}; its tax is that of GSTIN {other}",
                voucher_name(v)
            )));
        }
    }
    Ok(None)
}

/// The refusal of recording vouchers whose tax is that of another GSTIN, naming the first few.
fn taxed_for_another(gstin: &Gstin, named: &[String]) -> String {
    const LISTED: usize = 5;
    let more = match named.len().saturating_sub(LISTED) {
        0 => String::new(),
        n => format!("; and {n} more"),
    };
    let shown: Vec<&str> = named.iter().take(LISTED).map(String::as_str).collect();
    format!(
        "nothing was recorded: {} voucher(s) of these dates do not have the tax of GSTIN {gstin}. \
         {}{more}. A document keeps the GSTIN recorded on it, so open each of these and choose its \
         own GSTIN, or cancel it and enter it again with the right tax; then record the rest",
        named.len(),
        shown.join("; ")
    )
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

/// The refusal of a voucher made without an entry screen and with no GSTIN given; `None` when it
/// needs none.
///
/// # Errors
/// [`GstError::NotFound`] when the voucher type is missing.
pub(crate) fn unasked(v: &Voucher, books: &Books) -> Result<Option<Unsupported>, GstError> {
    Ok(registration_question(v, books)?.then(|| Unsupported {
        what: "a voucher with GST of a company with several GSTINs".to_owned(),
        reason: "it carries GST and does not say which GSTIN of the company it belongs to; choose \
                 the GSTIN and save again"
            .to_owned(),
    }))
}

/// Whether vouchers `a` and `b` are of the same registration, as far as they say. Always so in a
/// company with one GSTIN.
pub(crate) fn same_registration(company: &Company, a: &Voucher, b: &Voucher) -> bool {
    company.registrations.len() < 2 || a.rare.gst_registration == b.rare.gst_registration
}

/// The vouchers among `found`, which share a number, that an e-invoice or e-way bill can be of.
/// Each GSTIN may have the number (Rule 46(b)): those of the GSTIN `own` when it is given, else
/// those whose GSTIN has an address to put on the document ([`registration_address`]).
pub(crate) fn with_documents(
    books: &Books,
    found: Vec<VoucherId>,
    own: Option<&str>,
) -> Vec<VoucherId> {
    let company = &books.company;
    if company.registrations.len() < 2 || (found.len() < 2 && own.is_none()) {
        return found;
    }
    let can = |id: &VoucherId| {
        let Some(v) = books.vouchers.get(id) else {
            return false;
        };
        let Ok(of) = registration_for(company, v) else {
            // It records none: the document itself says so.
            return own.is_none();
        };
        own.map_or_else(
            || registration_address(company, of).is_ok(),
            |own| crate::recon::same_gstin(own, of.gstin.as_str()),
        )
    };
    found.into_iter().filter(can).collect()
}

/// The vouchers that need a registration and record none, dated in `from..=to`.
fn unrecorded(books: &Books, from: Date, to: Date) -> Result<Vec<VoucherId>, GstError> {
    let mut out = Vec::new();
    if books.company.registrations.len() < 2 || !books.company.features.gst {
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

/// What the company file holds of `gstin`'s returns, in words that follow "it cannot be removed:",
/// or `None`. The filing frequency or composition category chosen for it is no such record.
fn return_record(records: &[AuditRecord], gstin: &Gstin) -> Option<String> {
    let its = |text: &str| crate::recon::same_gstin(text, gstin.as_str());
    let mut settings: BTreeMap<&str, &str> = BTreeMap::new();
    for record in records {
        match &record.event {
            Event::Gstr3bFiled {
                gstin,
                period_start,
                ..
            } if its(gstin) => {
                return Some(format!(
                    "GSTR-3B from {period_start} is marked filed for it"
                ));
            }
            Event::Gstr2bImported {
                gstin,
                period_start,
                ..
            }
            | Event::ImsActionRecorded {
                gstin,
                period_start,
                ..
            } if its(gstin) => {
                return Some(format!(
                    "a GSTR-2B file from {period_start} was imported for it"
                ));
            }
            Event::SettingChanged { key, after, .. }
                if key.split('.').any(its)
                    && !key.starts_with(GST_FILING_KEY)
                    && !key.starts_with(COMPOSITION_CATEGORY_KEY) =>
            {
                settings.insert(key, after);
            }
            Event::SettingChanged { .. }
            | Event::Gstr3bFiled { .. }
            | Event::Gstr2bImported { .. }
            | Event::ImsActionRecorded { .. }
            | Event::MasterCreated(_)
            | Event::MasterAltered { .. }
            | Event::MasterDeleted(_)
            | Event::VoucherPosted(_)
            | Event::VoucherAltered { .. }
            | Event::VoucherCancelled { .. }
            | Event::VoucherDeleted { .. }
            | Event::PeriodLocked { .. }
            | Event::StatementImported(_)
            | Event::MatchConfirmed(_)
            | Event::MatchRemoved(_)
            | Event::AiProposalRecorded(_)
            | Event::BankStatementStored { .. }
            | Event::DuplicateDismissed { .. }
            | Event::AiActivityRecorded(_)
            | Event::EDocRecorded(_) => {}
        }
    }
    let in_force = |(_, value): &(&&str, &&str)| !matches!(**value, "" | "[]");
    let (key, _) = settings.iter().find(in_force)?;
    Some(
        if key.starts_with("gstr1.filed.") {
            "a GSTR-1 is recorded as filed for it; withdraw that record first if it was not filed"
        } else if key.starts_with("gstr9.filed.") {
            "an annual return is recorded as filed for it; take that record back first if it was \
             not filed"
        } else if key.starts_with("gst.cancellations.") {
            "a cancellation is recorded for it; take that record back first"
        } else {
            "answers or documents for its returns are recorded"
        }
        .to_owned(),
    )
}

/// What the portals hold of the saved vouchers, read once for many.
struct OnPortals {
    /// The vouchers an e-invoice or e-way bill was recorded for at any time.
    documents: BTreeSet<VoucherId>,
    /// The documents of the GSTR-1 returns recorded as filed, with the GSTIN that filed each.
    filed: BTreeMap<VoucherId, Gstin>,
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
        let none = Address::default();
        self.add_gst_registration_at(gstin, effective_from, composition, &none)
    }

    /// As [`Api::add_gst_registration`], with the address of its principal place of business, which
    /// its invoices, challans, e-invoices and e-way bills show ([`Api::set_registration_address`]).
    /// A blank one is entered later.
    ///
    /// # Errors
    /// As [`Api::alter_company`].
    pub fn add_gst_registration_at(
        &mut self,
        gstin: &Gstin,
        effective_from: Date,
        composition: bool,
        address: &Address,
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
            address: kept(address, state),
        });
        self.alter_company(&company)
    }

    /// Takes a GSTIN added by mistake off the company, as one audited change. `Unsupported`, in
    /// words, for the company's first GSTIN, whose State and address are the company's, and when
    /// something names it: a voucher, a change of its type, a return marked filed, a GSTR-2B file
    /// or IMS action, a cancellation, or an answer for its returns.
    ///
    /// # Errors
    /// [`ApiError::AccessDenied`] when the user may not see the GST reports or alter the company;
    /// otherwise as [`Api::alter_company`].
    pub fn remove_gst_registration(&mut self, gstin: &Gstin) -> Result<Outcome<()>, ApiError> {
        const WHAT: &str = "Removing a GSTIN";
        self.guard_report(ReportFacility::GstReports, Action::Display)?;
        let mut company = match self.cached_books()? {
            Outcome::Value(books) => books.company.clone(),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let place = company.registrations.iter().position(|r| r.gstin == *gstin);
        let changed = |at: usize| {
            let held = company.registrations.get(at);
            held.is_some_and(|r| !r.type_changes.is_empty())
        };
        let why = match place {
            None => Some(format!("{gstin} is not a registration of the company")),
            Some(0) => Some(format!(
                "{gstin} is the company's first GSTIN, and the company's State and address are \
                 its; correct it in the company details"
            )),
            Some(at) if changed(at) => Some(format!(
                "{gstin} cannot be removed: a change of its registration type is recorded; remove \
                 that first"
            )),
            Some(_) => return_record(&self.journal()?, gstin)
                .map(|why| format!("{gstin} cannot be removed: {why}")),
        };
        if let Some(why) = why {
            return Ok(Outcome::unsupported(WHAT, why));
        }
        company.registrations.retain(|r| r.gstin != *gstin);
        // A voucher that records it is refused, by name, with the other rules of the details.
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
    /// [`ApiError::AccessDenied`] for a user without the GST reports, which name these vouchers;
    /// [`ApiError::Gst`] when a voucher type is missing; [`ApiError::Stale`] after a saved change
    /// whose reload failed.
    pub fn vouchers_without_registration(
        &self,
        from: Date,
        to: Date,
    ) -> Result<Outcome<usize>, ApiError> {
        self.guard_report(ReportFacility::GstReports, Action::Display)?;
        match self.cached_books()? {
            Outcome::Value(books) => Ok(Outcome::Value(unrecorded(books, from, to)?.len())),
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }

    /// How many saved vouchers of any date carry GST and record no GSTIN of the several the company
    /// has; none when the books cannot be read. An import counts them before and after itself.
    pub(crate) fn without_gstin(&self) -> Result<usize, ApiError> {
        match self.cached_books() {
            Ok(Outcome::Value(books)) => Ok(unrecorded(books, Date::MIN, Date::MAX)?.len()),
            Ok(Outcome::Unsupported(_)) | Err(ApiError::Stale) => Ok(0),
            Err(e) => Err(e),
        }
    }

    /// What an import says when it leaves more vouchers with no GSTIN recorded than the `before`
    /// there were: the returns refuse until each has one.
    pub(crate) fn note_without_gstin(&self, before: usize) -> Result<Option<String>, ApiError> {
        let more = self.without_gstin()?.saturating_sub(before);
        Ok((more > 0).then(|| {
            format!(
                "{more} voucher(s) of this import carry GST and do not say which of the company's \
                 GSTINs they belong to, so no return can be made until that is recorded, on the \
                 screen GSTINs of the company"
            )
        }))
    }

    /// The vouchers dated in `from..=to` that record `gstin` and post another tax than that
    /// GSTIN's State gives, each named with the difference. A sale entered with CGST and SGST
    /// belongs to the State it was entered for: recorded under a GSTIN of another State its tax is
    /// IGST (IGST Act s.7 and s.8). None for a company with one GSTIN.
    ///
    /// # Errors
    /// [`ApiError::AccessDenied`] for a user without the GST reports; [`ApiError::Gst`] when a
    /// master is missing; [`ApiError::Stale`] after a saved change whose reload failed.
    pub fn vouchers_taxed_otherwise(
        &self,
        gstin: &Gstin,
        from: Date,
        to: Date,
    ) -> Result<Outcome<Vec<String>>, ApiError> {
        self.guard_report(ReportFacility::GstReports, Action::Display)?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let pack = bundled_pack()?;
        let mut out = Vec::new();
        for v in books.vouchers.values() {
            if v.rare.gst_registration.as_ref() != Some(gstin) || v.date < from || v.date > to {
                continue;
            }
            if let TaxFit::Differs(why) = tax_fit(books, v, &pack)? {
                out.push(format!("{}: {why}", voucher_name(v)));
            }
        }
        Ok(Outcome::Value(out))
    }

    /// Records `gstin` on every voucher dated in `from..=to` that needs a registration and
    /// records none, cancelled ones included, as one audited change; gives how many. This is the
    /// user's statement that they belong to it: a voucher that records another is left as it is.
    /// All or nothing: a voucher in the locked period stops it, and `Unsupported` names one dated
    /// before the GSTIN took effect while another was in force, one filed in another GSTIN's
    /// GSTR-1, one whose IRN or e-way bill was
    /// given under another GSTIN, and those whose tax is what another GSTIN's State
    /// gives and this one's does not: a document's GSTIN is not changed later.
    /// [`Api::vouchers_taxed_otherwise`] names those recorded whose tax is no GSTIN's.
    ///
    /// # Errors
    /// [`ApiError::Engine`] when the GSTIN is not the company's or a voucher is in the locked
    /// period; [`ApiError::AccessDenied`] when the user may not see the GST reports or alter the
    /// vouchers;
    /// [`ApiError::Store`] when the change cannot be committed.
    pub fn record_registration_between(
        &mut self,
        gstin: &Gstin,
        from: Date,
        to: Date,
    ) -> Result<Outcome<usize>, ApiError> {
        self.guard_report(ReportFacility::GstReports, Action::Display)?;
        let lock = self.lock();
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let held = self.on_portals()?;
        let pack = bundled_pack()?;
        let (mut events, mut anothers) = (Vec::new(), Vec::new());
        for id in unrecorded(books, from, to)? {
            if let Some(v) = books.vouchers.get(&id) {
                if let Some(reason) = self.recording_refusal(books, v, gstin, &held)? {
                    return Ok(Outcome::unsupported(RECORDING, reason));
                }
                anothers.extend(fits_another(books, v, gstin, &pack)?);
            }
            events.extend(record_registration(id, gstin, books, lock)?);
        }
        if !anothers.is_empty() {
            let reason = taxed_for_another(gstin, &anothers);
            return Ok(Outcome::unsupported(RECORDING, reason));
        }
        let count = events.len();
        if count > 0 {
            let actor = self.actor().clone();
            self.commit_as(&events, &actor)?;
        }
        Ok(Outcome::Value(count))
    }

    /// Why the saved voucher `v` cannot be recorded as `gstin`'s. `held` is what the portals hold.
    fn recording_refusal(
        &self,
        books: &Books,
        v: &Voucher,
        gstin: &Gstin,
        held: &OnPortals,
    ) -> Result<Option<String>, ApiError> {
        let company = &books.company;
        let own = company.registrations.iter().find(|r| r.gstin == *gstin);
        if let Some(own) = own.filter(|own| is_too_early(company, own, v.date)) {
            return Ok(Some(format!(
                "GSTIN {gstin} takes effect on {}, after {}; record that one under the GSTIN it \
                 was issued by",
                own.effective_from,
                voucher_name(v)
            )));
        }
        if let Some(filed_by) = held.filed.get(&v.id).filter(|by| *by != gstin) {
            return Ok(Some(format!(
                "{} was filed in GSTR-1 of {filed_by}, and the return of {gstin} would report it a \
                 second time; record it under {filed_by}",
                voucher_name(v)
            )));
        }
        if held.documents.contains(&v.id) {
            self.document_of_another(books, v, gstin)
        } else {
            Ok(None)
        }
    }

    fn on_portals(&self) -> Result<OnPortals, ApiError> {
        let mut documents = BTreeSet::new();
        for record in self.journal()?.iter() {
            if let Event::EDocRecorded(event) = &record.event {
                documents.insert(event.voucher());
            }
        }
        let mut filed = BTreeMap::new();
        for f in self.all_gstr1_filed()? {
            filed.extend(
                f.tables
                    .documents
                    .iter()
                    .map(|d| (d.voucher, f.gstin.clone())),
            );
        }
        Ok(OnPortals { documents, filed })
    }

    /// Why `v` cannot be `gstin`'s: its IRN or e-way bill is active, and the portal holds the GSTIN
    /// it was made under as the supplier. That is the one `v` records; one that records none was
    /// made while the company had only its first.
    fn document_of_another(
        &self,
        books: &Books,
        v: &Voucher,
        gstin: &Gstin,
    ) -> Result<Option<String>, ApiError> {
        let first = || books.company.registrations.first().map(|r| &r.gstin);
        let recorded = v.rare.gst_registration.as_ref();
        let Some(made_under) = recorded.or_else(first).filter(|own| *own != gstin) else {
            return Ok(None);
        };
        let status = self.edoc_events_of(v.id)?;
        let held = if let Some(irn) = status.irn.as_ref().filter(|_| status.irn_active()) {
            format!("IRN {}", irn.irn)
        } else if let Some(ewb) = status.active_ewb() {
            format!("e-way bill {}", ewb.ewb_no)
        } else {
            return Ok(None);
        };
        Ok(Some(format!(
            "{} has the active {held}, made under GSTIN {made_under}, so it cannot be of {gstin}; \
             cancel it on the portal and record that first",
            voucher_name(v)
        )))
    }

    /// The refusal of an alteration that gives a voucher with an active IRN or e-way bill another
    /// GSTIN of the company than the one they were made under.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the audit log cannot be read.
    pub(crate) fn document_gstin_guard(
        &self,
        cmd: &Command,
        books: &Books,
    ) -> Result<Option<Unsupported>, ApiError> {
        let Command::AlterVoucher(after) = cmd else {
            return Ok(None);
        };
        let (Some(before), Some(gstin)) =
            (books.vouchers.get(&after.id), &after.rare.gst_registration)
        else {
            return Ok(None);
        };
        if before.rare.gst_registration.as_ref() == Some(gstin) {
            return Ok(None);
        }
        let reason = self.document_of_another(books, before, gstin)?;
        Ok(reason.map(|reason| Unsupported {
            what: "changing the GSTIN of a voucher".to_owned(),
            reason,
        }))
    }
}
