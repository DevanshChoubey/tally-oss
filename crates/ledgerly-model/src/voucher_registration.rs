//! Which of the company's GST registrations a voucher belongs to (round s110).
//!
//! CGST Act s.25(4): a person with more than one registration is, for each of them, a distinct
//! person (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-21). So tax,
//! credit, returns and document numbers are kept apart for each registration.
//!
//! [`registration_for`] is the only place that answers the question. Everything that needs the
//! company's GSTIN or State for a voucher asks it. What the registration *is* on a date (Regular,
//! composition, cancelled) is a property of the registration returned, not decided here.

use std::slice;

use ledgerly_core::{Date, Gstin};
use thiserror::Error;

use crate::company::{Company, GstRegistration};
use crate::voucher::Voucher;
use crate::voucher_type::BaseVoucherKind;

/// Why the registration of a voucher cannot be told.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RegistrationError {
    /// The company has several GSTINs and the voucher records none of them.
    #[error(
        "the company has several GSTINs and {voucher} does not record which of them it belongs \
         to; record it on the voucher"
    )]
    NotRecorded {
        /// The voucher, by number and date.
        voucher: String,
    },
    /// The voucher records a GSTIN that is not one of the company's.
    #[error("{voucher} records GSTIN {gstin}, which is not one of the company's registrations")]
    NotHeld {
        /// The voucher, by number and date.
        voucher: String,
        /// The GSTIN it records.
        gstin: Gstin,
    },
    /// The company has no GST registration.
    #[error("the company has no GST registration")]
    Unregistered,
}

/// How a message names a voucher: its number when it has one, and its date. One being entered has
/// neither a number nor an id.
#[must_use]
pub fn voucher_name(v: &Voucher) -> String {
    named(v.number.as_deref(), v.id.0, v.date)
}

fn named(number: Option<&str>, id: u64, date: Date) -> String {
    match number {
        Some(number) => format!("voucher {number} of {date}"),
        None if id == 0 => format!("this voucher of {date}"),
        None => format!("the voucher with id {id} of {date}"),
    }
}

/// The registration a voucher belongs to: the one it records, or the company's only one when it
/// records none. With several registrations and none recorded the answer is refused, never deduced
/// from the date, the State or the party.
///
/// # Errors
/// [`RegistrationError`], naming the voucher.
pub fn registration_for<'a>(
    company: &'a Company,
    v: &Voucher,
) -> Result<&'a GstRegistration, RegistrationError> {
    if let Some(gstin) = &v.rare.gst_registration {
        return company
            .registrations
            .iter()
            .find(|r| r.gstin == *gstin)
            .ok_or_else(|| RegistrationError::NotHeld {
                voucher: voucher_name(v),
                gstin: gstin.clone(),
            });
    }
    match company.registrations.as_slice() {
        [] => Err(RegistrationError::Unregistered),
        [only] => Ok(only),
        [_, _, ..] => Err(RegistrationError::NotRecorded {
            voucher: voucher_name(v),
        }),
    }
}

/// The registrations to read for a voucher: [`registration_for`] as a list of one, or the empty
/// list of a company that has none, for a caller that goes on to ask which is in force on a date.
///
/// # Errors
/// [`RegistrationError::NotRecorded`] or [`RegistrationError::NotHeld`], naming the voucher.
pub fn registrations_for<'a>(
    company: &'a Company,
    v: &Voucher,
) -> Result<&'a [GstRegistration], RegistrationError> {
    match registration_for(company, v) {
        Ok(registration) => Ok(slice::from_ref(registration)),
        Err(RegistrationError::Unregistered) => Ok(&[]),
        Err(e @ (RegistrationError::NotRecorded { .. } | RegistrationError::NotHeld { .. })) => {
            Err(e)
        }
    }
}

/// Whether documents of this kind are numbered for each registration on its own: the ones the
/// registered person issues under the CGST Rules (tax invoice, Rule 46(b); credit and debit note,
/// Rule 53(1)(d); delivery challan, Rule 55(1);
/// <https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-21).
/// Every other voucher number is the company's own, as before.
#[must_use]
pub fn numbered_per_registration(base: BaseVoucherKind) -> bool {
    match base {
        BaseVoucherKind::Sales
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::DeliveryNote => true,
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => false,
    }
}
