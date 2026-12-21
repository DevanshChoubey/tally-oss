//! The dated GST registration of a party (round s110).
//!
//! A customer registers in the middle of a year, cancels, joins the composition scheme or moves to
//! another State. The product the app follows dates each change: "you can specify the Effective
//! Date for any change in the party details, and also view the history of the registration details"
//! (<https://help.tallysolutions.com/tally-prime/gst-master-setup/india-gst-start-using-gst-compliance-tally/>,
//! page of 20 July 2026, read 2026-12-21), so that a change has no impact on "the transactions
//! recorded earlier" or "the Returns filed in the previous months" (the Release 3.0 notes,
//! <https://help.tallysolutions.com/tally-prime/release-notes-tally-prime/release-notes-tallyprime-3/>,
//! read the same day).
//!
//! The fields of [`PartyDetails`] are the registration the party starts with, in force from the
//! beginning; each [`PartyRegistration`] replaces it from its first day. What a document needs is
//! asked for by a day, never read from the fields:
//!
//! - [`Masters::party_of_document`]: the party on the date of the document itself. An invoice or a
//!   note carries the recipient's GSTIN "if registered" (CGST Rules 46(d) and 53(1)(f)), so this
//!   decides the number that is printed, the e-invoice's buyer and the table of GSTR-1.
//! - [`Masters::party_of_supply`]: the party on the date of the supply a document is about. A note
//!   corrects the tax "charged in that tax invoice" (CGST Act s.34(1) and (3)), and credit is taken
//!   on the invoice a registered supplier issued (s.16(2)(a)), however late it is entered. So a
//!   note, and a purchase, go by the original document's date when the voucher gives it.

use std::borrow::Cow;

use ledgerly_core::{Date, Gstin, StateCode, Uin};
use serde::{Deserialize, Serialize};

use crate::company::Address;
use crate::ledger::{Ledger, PartyDetails, RegistrationType};
use crate::masters::Masters;
use crate::voucher::Voucher;
use crate::voucher_type::BaseVoucherKind;

/// A party's registration from a day on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartyRegistration {
    /// The first day it is in force.
    pub from: Date,
    /// Registration type.
    pub registration: RegistrationType,
    /// GSTIN, for a registered party.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gstin: Option<Gstin>,
    /// UIN, for a UIN holder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uin: Option<Uin>,
    /// State.
    pub state: Option<StateCode>,
    /// The address from this day; `None` when it stays as it was. A change to another State with
    /// no address leaves the party with none, since the old one is in the other State.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<Address>,
}

impl PartyDetails {
    /// The details in force on `day`, with no dated changes left in them. They are for reading:
    /// stored in place of these, they would lose the history.
    #[must_use]
    pub fn on(&self, day: Date) -> Cow<'_, PartyDetails> {
        self.after(|c| c.from <= day)
    }

    /// The details after every recorded change, as a list or a letter shows them.
    #[must_use]
    pub fn latest(&self) -> Cow<'_, PartyDetails> {
        self.after(|_| true)
    }

    fn after(&self, counts: impl Fn(&PartyRegistration) -> bool) -> Cow<'_, PartyDetails> {
        if self.registration_changes.is_empty() {
            return Cow::Borrowed(self);
        }
        let mut changes: Vec<_> = self
            .registration_changes
            .iter()
            .filter(|c| counts(c))
            .collect();
        changes.sort_by_key(|c| c.from);
        let mut out = PartyDetails {
            registration_changes: Vec::new(),
            ..self.clone()
        };
        for c in changes {
            out.address = match &c.address {
                Some(address) => address.clone(),
                None if c.state == out.state => out.address,
                None => Address {
                    lines: Vec::new(),
                    pincode: None,
                    state: c.state,
                    country: out.address.country,
                },
            };
            out.registration = c.registration;
            out.gstin.clone_from(&c.gstin);
            out.uin.clone_from(&c.uin);
            out.state = c.state;
        }
        Cow::Owned(out)
    }

    /// Every GSTIN the party has had, the first one first.
    pub fn gstins(&self) -> impl Iterator<Item = &Gstin> {
        self.gstin.iter().chain(
            self.registration_changes
                .iter()
                .filter_map(|c| c.gstin.as_ref()),
        )
    }

    /// The PAN the books hold for the party: the one typed, else the one inside its GSTIN.
    ///
    /// CGST Rules, rule 10(1)(b): characters 3 to 12 of a GSTIN are "ten characters for the
    /// Permanent Account Number or the Tax Deduction and Collection Account Number"; a [`Gstin`]
    /// is read only when they are shaped as a PAN. `None` when neither is recorded.
    #[must_use]
    pub fn pan_on_record(&self) -> Option<&str> {
        self.pan
            .as_ref()
            .map(ledgerly_core::Pan::as_str)
            .or_else(|| self.gstins().next().map(Gstin::pan_str))
    }

    /// What is wrong with the dated changes, in words; `None` when they can be kept.
    ///
    /// A GSTIN's third to twelfth characters are its holder's PAN, so a GSTIN of another PAN is
    /// another person, and a party that goes abroad or comes from there keeps no part of its
    /// registration: each is a ledger of its own.
    #[must_use]
    pub fn changes_problem(&self) -> Option<String> {
        let mut last: Option<Date> = None;
        for c in &self.registration_changes {
            let from = c.from;
            if last.is_some_and(|d| d >= from) {
                return Some(format!(
                    "two changes are from {from}, or they are out of date order; keep one for a day"
                ));
            }
            last = Some(from);
            if let Some(why) = number_problem(c) {
                return Some(format!("the change from {from}: {why}"));
            }
            let abroad = RegistrationType::Overseas;
            if (c.registration == abroad) != (self.registration == abroad)
                || c.address
                    .as_ref()
                    .is_some_and(|a| country(a) != country(&self.address))
            {
                return Some(format!(
                    "the change from {from} moves the party into or out of India or to another \
                     country; create another ledger for it"
                ));
            }
        }
        if self.registration_changes.is_empty() {
            return None;
        }
        let mut pans = self
            .pan
            .iter()
            .map(ledgerly_core::Pan::as_str)
            .chain(self.gstins().map(Gstin::pan_str));
        let first = pans.next()?;
        pans.find(|p| *p != first).map(|other| {
            format!(
                "one GSTIN or PAN is of {first} and another of {other}, which are two persons; \
                 create another ledger for the second"
            )
        })
    }
}

/// The country of an address: an empty one is India.
fn country(a: &Address) -> String {
    let name = a.country.trim().to_lowercase();
    if name.is_empty() {
        "india".to_owned()
    } else {
        name
    }
}

/// Why the number of a change does not fit its registration type or State.
fn number_problem(c: &PartyRegistration) -> Option<&'static str> {
    let fits = match c.registration {
        RegistrationType::Regular | RegistrationType::Composition | RegistrationType::Sez => {
            c.gstin.is_some() && c.uin.is_none()
        }
        RegistrationType::Unregistered
        | RegistrationType::Consumer
        | RegistrationType::Overseas => c.gstin.is_none() && c.uin.is_none(),
        RegistrationType::Uin => c.gstin.is_none() && c.uin.is_some(),
    };
    if !fits {
        return Some(
            "a registered party needs its GSTIN, a UIN holder its UIN, and any other party has \
             neither",
        );
    }
    let of_number = c.gstin.as_ref().and_then(Gstin::state);
    (of_number.is_some() && c.state != of_number)
        .then_some("the State is not the one of the first two digits of the GSTIN")
}

impl Ledger {
    /// The party details in force on `day`; `None` for a ledger with none.
    #[must_use]
    pub fn party_on(&self, day: Date) -> Option<Cow<'_, PartyDetails>> {
        self.party.as_ref().map(|p| p.on(day))
    }

    /// The party details after every recorded change; `None` for a ledger with none.
    #[must_use]
    pub fn party_latest(&self) -> Option<Cow<'_, PartyDetails>> {
        self.party.as_ref().map(PartyDetails::latest)
    }
}

impl Masters {
    /// The day of the supply `v` is about (see the module's notes): the original document's date
    /// on a purchase or a note that gives it, else the voucher's own.
    #[must_use]
    pub fn supply_day(&self, v: &Voucher) -> Date {
        let refers = match self.voucher_types.get(&v.type_id).map(|t| t.base) {
            Some(
                BaseVoucherKind::Purchase
                | BaseVoucherKind::DebitNote
                | BaseVoucherKind::CreditNote,
            ) => true,
            Some(
                BaseVoucherKind::Sales
                | BaseVoucherKind::Payment
                | BaseVoucherKind::Receipt
                | BaseVoucherKind::Contra
                | BaseVoucherKind::Journal
                | BaseVoucherKind::StockJournal
                | BaseVoucherKind::Memorandum
                | BaseVoucherKind::ReversingJournal
                | BaseVoucherKind::DeliveryNote
                | BaseVoucherKind::ReceiptNote
                | BaseVoucherKind::RejectionIn
                | BaseVoucherKind::RejectionOut
                | BaseVoucherKind::PhysicalStock
                | BaseVoucherKind::SalesOrder
                | BaseVoucherKind::PurchaseOrder,
            )
            | None => false,
        };
        v.reference_date.filter(|_| refers).unwrap_or(v.date)
    }

    /// The day whose rate of tax `v` carries: the supply date when it is set, else
    /// [`Masters::supply_day`]. A note corrects the tax "charged in that tax invoice" (CGST Act
    /// s.34(1) and (3)), and a purchase has the tax of the supplier's invoice, whose date is the
    /// time of supply when it is issued before a change of rate (s.14(a)(ii)). So neither takes a
    /// rate that came in between that document and its own voucher date. It is not the day that
    /// places the voucher in a return.
    #[must_use]
    pub fn rate_day(&self, v: &Voucher) -> Date {
        v.rare.supply_date.unwrap_or_else(|| self.supply_day(v))
    }

    /// The details of `v`'s party on the date of the document.
    #[must_use]
    pub fn party_of_document(&self, v: &Voucher) -> Option<Cow<'_, PartyDetails>> {
        self.ledgers.get(&v.party?)?.party_on(v.date)
    }

    /// The details of `v`'s party on the date of the supply it is about.
    #[must_use]
    pub fn party_of_supply(&self, v: &Voucher) -> Option<Cow<'_, PartyDetails>> {
        self.ledgers.get(&v.party?)?.party_on(self.supply_day(v))
    }
}
