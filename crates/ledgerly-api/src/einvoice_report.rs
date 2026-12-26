//! The e-invoice status report and the company's "e-invoicing applicable from" date (round s23).
//!
//! The accounting product's e-Invoice report sorts the period's e-invoice documents into
//! sections (<https://help.tallysolutions.com/how-to-view-e-invoice-report/>, read 2026-11-27).
//! Ledgerly lists the ones its records can decide, in the product's order:
//!
//! 1. Missing/Invalid Information: the voucher does not map to the e-invoice schema (the reason);
//! 2. Pending for Exchange with e-Invoice System: it maps and has no IRN yet;
//! 3. Exported: it was exported for IRN generation and still reads as exported
//!    (`einvoice_exported`, round s111);
//! 4. Voucher Information Mismatch with QR Code: it was changed after its IRN;
//! 5. IRN Generated;
//! 6. IRN Cancelled.
//!
//! A sale to an unregistered buyer is outside e-invoicing (Notification 13/2020-Central Tax as
//! amended; [`ledgerly_gst::einvoice_scope`]) and is not listed. Vouchers dated before the
//! applicable-from date are not listed, and without that date there is no report. From 1 January
//! 2027 reverse-charge purchases from unregistered suppliers are listed too (`rcm_einvoice`).
//!
//! The date is kept as a `SettingChanged` event under `einvoice.applicable_from` (ISO date, empty
//! for none); the last one is in force.

use ledgerly_core::{Outcome, VoucherId};
use ledgerly_gst::einvoice_scope::{EInvoiceCase, in_scope};
use ledgerly_model::{BaseVoucherKind, Books, RegistrationType, Voucher, VoucherStatus};
use ledgerly_store::Event;
use time::Date;

use crate::einvoice_exported::waiting_section;
use crate::error::ApiError;
use crate::facade::Api;

/// The setting key of the applicable-from date.
const APPLICABLE_FROM_KEY: &str = "einvoice.applicable_from";

/// A section of the e-invoice report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EInvoiceSection {
    /// The voucher does not map to the e-invoice schema.
    MissingInformation,
    /// Mapped, no IRN yet, and not exported as it now reads.
    Pending,
    /// Exported for IRN generation as it now reads, no IRN yet.
    Exported,
    /// Changed after its IRN.
    Mismatch,
    /// Has an active IRN.
    IrnGenerated,
    /// Its IRN was cancelled.
    IrnCancelled,
}

impl EInvoiceSection {
    /// The section's title, as the accounting product names it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::MissingInformation => "Missing/Invalid Information",
            Self::Pending => "Pending for Exchange with e-Invoice System",
            Self::Exported => "Exported",
            Self::Mismatch => "Voucher Information Mismatch with QR Code",
            Self::IrnGenerated => "IRN Generated",
            Self::IrnCancelled => "IRN Cancelled",
        }
    }

    /// Every section, in report order.
    pub const ALL: [Self; 6] = [
        Self::MissingInformation,
        Self::Pending,
        Self::Exported,
        Self::Mismatch,
        Self::IrnGenerated,
        Self::IrnCancelled,
    ];
}

/// One voucher of the report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EInvoiceRow {
    /// The voucher.
    pub voucher: VoucherId,
    /// Its number (of the recipient's invoice, once one is issued for a reverse-charge purchase).
    pub number: String,
    /// Its date (likewise).
    pub date: Date,
    /// The party's name.
    pub party: String,
    /// `INV`, `CRN` or `DBN`; `INV RCM` for the recipient's invoice of a reverse-charge purchase.
    pub doc_type: &'static str,
    /// The section.
    pub section: EInvoiceSection,
    /// The reason (missing information), when and to which file it was exported (exported, or
    /// pending again after a change), the IRN (generated, cancelled) or the mismatched fields.
    pub detail: String,
}

/// The e-invoice report of a period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EInvoiceReport {
    /// The applicable-from date in force.
    pub applicable_from: Date,
    /// The vouchers, by section, then date and number.
    pub rows: Vec<EInvoiceRow>,
    /// How many sales in the period went to unregistered buyers (not e-invoices).
    pub not_applicable: usize,
}

impl EInvoiceReport {
    /// How many rows fall in `section`.
    #[must_use]
    pub fn count(&self, section: EInvoiceSection) -> usize {
        self.rows.iter().filter(|r| r.section == section).count()
    }
}

/// The notification's case for a sale, credit note or debit note to `v`'s party.
fn case_of(books: &Books, v: &Voucher) -> EInvoiceCase {
    let reg = books.masters.party_of_document(v).map(|p| p.registration);
    match reg {
        Some(RegistrationType::Regular | RegistrationType::Composition | RegistrationType::Sez) => {
            EInvoiceCase::SupplyToRegistered
        }
        Some(RegistrationType::Overseas) => EInvoiceCase::Export,
        Some(
            RegistrationType::Unregistered | RegistrationType::Consumer | RegistrationType::Uin,
        )
        | None => EInvoiceCase::SupplyToUnregistered,
    }
}

/// The e-invoice document type of `v` (`INV`, `CRN` or `DBN`), or `None` when it is not such a
/// document.
pub(crate) fn doc_type_word(books: &Books, v: &Voucher) -> Option<&'static str> {
    match books.masters.voucher_types.get(&v.type_id).map(|t| t.base) {
        Some(BaseVoucherKind::Sales) => Some("INV"),
        Some(BaseVoucherKind::CreditNote) => Some("CRN"),
        Some(BaseVoucherKind::DebitNote) if v.rare.customer_debit_note => Some("DBN"),
        Some(_) | None => None,
    }
}

impl Api {
    /// The date e-invoicing applies to the company from, or `None` when none was set.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read; [`ApiError::BadSetting`] when the stored
    /// value is not a date.
    pub fn einvoice_applicable_from(&self) -> Result<Option<Date>, ApiError> {
        let records = self.journal()?;
        let last = records.iter().rev().find_map(|r| match &r.event {
            Event::SettingChanged { key, after, .. } if key == APPLICABLE_FROM_KEY => Some(after),
            Event::SettingChanged { .. }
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
            | Event::Gstr2bImported { .. }
            | Event::ImsActionRecorded { .. }
            | Event::Gstr3bFiled { .. }
            | Event::DuplicateDismissed { .. }
            | Event::AiActivityRecorded(_)
            | Event::EDocRecorded(_) => None,
        });
        match last.map(String::as_str) {
            None | Some("") => Ok(None),
            Some(text) => parse_iso(text)
                .map(Some)
                .ok_or_else(|| ApiError::BadSetting {
                    key: APPLICABLE_FROM_KEY.to_owned(),
                    value: text.to_owned(),
                }),
        }
    }

    /// Sets (or, with `None`, clears) the date e-invoicing applies to the company from, as an
    /// audited setting change. Setting the date already in force writes nothing.
    ///
    /// # Errors
    /// As [`Api::einvoice_applicable_from`], and [`ApiError::Store`] when the commit fails.
    pub fn set_einvoice_applicable_from(
        &mut self,
        from: Option<Date>,
    ) -> Result<Outcome<()>, ApiError> {
        let before = self.einvoice_applicable_from()?;
        if before == from {
            return Ok(Outcome::Value(()));
        }
        let word = |d: Option<Date>| d.map_or_else(String::new, |d| d.to_string());
        let event = Event::SettingChanged {
            key: APPLICABLE_FROM_KEY.to_owned(),
            before: word(before),
            after: word(from),
        };
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(Outcome::Value(()))
    }

    /// The e-invoice report of sales invoices, credit notes and customer debit notes dated `from`
    /// to `to`, and of the recipient's invoices of reverse-charge purchases (`rcm_einvoice`).
    ///
    /// `Unsupported` when no applicable-from date is set.
    ///
    /// # Errors
    /// [`ApiError::Store`] and the e-invoice mapper's errors.
    pub fn einvoice_report(
        &self,
        from: Date,
        to: Date,
    ) -> Result<Outcome<EInvoiceReport>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::GstReports,
            crate::security::Action::Display,
        )?;
        let Some(applicable_from) = self.einvoice_applicable_from()? else {
            return Ok(Outcome::unsupported(
                "e-invoice report",
                "set the date e-invoicing is applicable from for the company first (Company GST \
                 details)",
            ));
        };
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let start = from.max(applicable_from);
        let mut rows = Vec::new();
        let mut not_applicable = 0usize;
        for v in books.vouchers.values() {
            if v.date < start || v.date > to {
                continue;
            }
            let Some(doc_type) = doc_type_word(books, v) else {
                continue;
            };
            if in_scope(case_of(books, v), v.date).is_err() {
                not_applicable = not_applicable.saturating_add(1);
                continue;
            }
            let status = match self.edoc_status(v.id)? {
                Outcome::Value(s) => s,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
            let (section, detail) = match (&status.irn, status.irn_cancelled_at) {
                (Some(irn), Some(_)) => (EInvoiceSection::IrnCancelled, irn.irn.clone()),
                (Some(_), None) if !status.qr_mismatch.is_empty() => {
                    (EInvoiceSection::Mismatch, status.qr_mismatch.join("; "))
                }
                (Some(irn), None) => (EInvoiceSection::IrnGenerated, irn.irn.clone()),
                // Neither is in the books, so neither is waiting for an IRN.
                (None, _)
                    if matches!(v.status, VoucherStatus::Cancelled | VoucherStatus::Optional) =>
                {
                    continue;
                }
                (None, _) => match self.einvoice_document(v.id)? {
                    Outcome::Value((_, json)) => waiting_section(&status, &json),
                    Outcome::Unsupported(u) => (EInvoiceSection::MissingInformation, u.reason),
                },
            };
            let party = v
                .party
                .and_then(|p| books.masters.ledgers.get(&p))
                .map_or_else(String::new, |l| l.name.clone());
            rows.push(EInvoiceRow {
                voucher: v.id,
                number: v.number.as_deref().unwrap_or_default().to_owned(),
                date: v.date,
                party,
                doc_type,
                section,
                detail,
            });
        }
        rows.extend(self.rcm_report_rows(books, start, to)?);
        rows.sort_by(|a, b| (a.section, a.date, &a.number).cmp(&(b.section, b.date, &b.number)));
        Ok(Outcome::Value(EInvoiceReport {
            applicable_from,
            rows,
            not_applicable,
        }))
    }
}

/// An ISO date, `yyyy-mm-dd`.
fn parse_iso(text: &str) -> Option<Date> {
    let format = time::macros::format_description!("[year]-[month]-[day]");
    Date::parse(text.trim(), &format).ok()
}

/// Whether voucher `v` (a sale, credit note or customer debit note) is a document e-invoicing
/// covers on its date.
pub(crate) fn in_einvoice_scope(books: &Books, v: &Voucher) -> bool {
    in_scope(case_of(books, v), v.date).is_ok()
}
