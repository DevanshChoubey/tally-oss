//! Which registration of the company a reverse-charge document is issued by, and its address
//! (rounds s110 and s111).
//!
//! CGST Act s.25(4): each registration of one person is a distinct person, so the recipient of a
//! supply, who owes the tax and issues the invoice of s.31(3)(f) and the payment voucher of
//! s.31(3)(g), is the registration the purchase belongs to
//! (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-21). Rule 46(d) and
//! Rule 52(d) ask for its address and GSTIN, and Rule 46(b) and Rule 52(b) for its own serial
//! numbers.

use ledgerly_core::{Date, Gstin};
use ledgerly_model::{Address, Company, GstRegistration, Voucher};

/// The registration a reverse-charge document is issued by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recipient<'a> {
    /// Its GSTIN.
    pub gstin: &'a Gstin,
    /// Its address, as the document shows it.
    pub address: &'a Address,
}

/// The address the company keeps for `own`; `None` when it keeps none. The company's own address is
/// of its first GSTIN.
fn address_of<'a>(company: &'a Company, own: &GstRegistration) -> Option<&'a Address> {
    (company.registrations.first() == Some(own)).then_some(&company.address)
}

/// The registration `purchase` belongs to: the one it records, or, when it records none, the only
/// one of the company in force that day, so a GSTIN taken later leaves the documents of earlier
/// purchases as they were.
///
/// # Errors
/// The words that say why no single GSTIN can be named, or that its address is not kept. They
/// follow "the books do not hold".
pub fn recipient_of<'a>(company: &'a Company, purchase: &Voucher) -> Result<Recipient<'a>, String> {
    let on = purchase.date;
    let Some(recorded) = &purchase.rare.gst_registration else {
        return only_one_on(company, on);
    };
    let Some(own) = company.registrations.iter().find(|r| r.gstin == *recorded) else {
        return Err(format!(
            "GSTIN {recorded}, which the purchase records, among the company's registrations"
        ));
    };
    if own.effective_from > on {
        return Err(format!(
            "a GSTIN of the company in force on {on} ({recorded}, which the purchase records, \
             takes effect on {})",
            own.effective_from
        ));
    }
    match address_of(company, own) {
        Some(address) => Ok(Recipient {
            gstin: &own.gstin,
            address,
        }),
        None => Err(format!(
            "the address of {recorded}, one of the company's several GSTINs, which the document \
             must show"
        )),
    }
}

fn only_one_on(company: &Company, on: Date) -> Result<Recipient<'_>, String> {
    let in_force: Vec<_> = company
        .registrations
        .iter()
        .filter(|r| r.effective_from <= on)
        .collect();
    match in_force.as_slice() {
        [] => Err(format!(
            "a GSTIN of the company in force on {on} (none is, or the date it takes effect is later)"
        )),
        [only] => match address_of(company, only) {
            Some(address) => Ok(Recipient {
                gstin: &only.gstin,
                address,
            }),
            None => Err(format!(
                "the address of {}, one of the company's several GSTINs, which the document must \
                 show",
                only.gstin
            )),
        },
        [_, _, ..] => Err(
            "which of the company's several GSTINs the purchase belongs to; record it on the \
             purchase"
                .to_owned(),
        ),
    }
}

/// The GSTIN of the only registration of the company in force on `on`, for a caller that has no
/// purchase to read one from.
///
/// # Errors
/// The words that say why no single GSTIN can be named.
pub fn registration_on(company: &Company, on: Date) -> Result<String, String> {
    only_one_on(company, on).map(|own| own.gstin.to_string())
}
