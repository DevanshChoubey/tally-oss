//! A voucher's rarely used fields, held together behind one pointer, and no pointer while all are
//! empty (round s65, memory at 1,000,000 vouchers). Most vouchers have no series, no separate
//! supply or payment date, no price level, no additional costs, no foreign currency amounts and no
//! unknown imported fields; held in line these take eight words in every voucher, held here one.
//!
//! The fields keep their own names and places in the stored form (the voucher writes and reads
//! them one by one, see `voucher.rs`), so nothing stored changes. Two sets are equal when their
//! fields are, so all-empty is one value however it was made.

use std::fmt;
use std::ops::{Deref, DerefMut};

use ledgerly_core::{Date, Gstin};

use crate::currency::LineForex;
use crate::delivery_purpose::DeliveryPurpose;
use crate::ecommerce::EcommerceSupply;
use crate::extra_fields::ExtraFields;
use crate::thin_vec::ThinVec;
use crate::voucher::AdditionalCost;

/// The rarely used fields of a voucher. Read them through [`VoucherRare`], which every voucher
/// holds as `rare`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RareFields {
    /// Numbering series, when the type has several.
    pub series: Option<Box<str>>,
    /// Date the goods or services were supplied, when different (GST time of supply).
    pub supply_date: Option<Date>,
    /// Date payment was received or made, when known (GST time of supply).
    pub payment_date: Option<Date>,
    /// Unknown imported fields, kept unchanged (rule A9).
    pub extra: ExtraFields,
    /// The Price Level selected on a sales voucher (round s25; the sales with price list page,
    /// <https://help.tallysolutions.com/sales-with-price-list/>, read 2026-11-29), kept so the
    /// invoice shows it and an alteration keeps it.
    pub price_level: Option<Box<str>>,
    /// The additional costs of a manufacturing journal (round s25).
    pub additional_costs: ThinVec<AdditionalCost>,
    /// The amounts entered in a foreign currency, each with its rate (round s26). Empty on every
    /// voucher kept wholly in the company's currency.
    pub forex: ThinVec<LineForex>,
    /// Why the goods of a delivery note move (round s94): the row of GSTR-1 Table 13 its challan
    /// is counted in. `None` on every other voucher and on a note nobody has said it for.
    pub delivery_purpose: Option<DeliveryPurpose>,
    /// The e-commerce operator a sale went through and the section that decides who pays its
    /// tax (round s99). `None` on every other voucher; a credit note takes its invoice's.
    pub ecommerce: Option<EcommerceSupply>,
    /// Whether a debit note was raised on a customer's invoice, so that it is an outward
    /// document and not a purchase return (round s105). The user states it; it is never guessed
    /// from the party. `false` on every other voucher, and on every purchase return.
    pub customer_debit_note: bool,
    /// The company's own registration the voucher belongs to (round s110). `None` when nobody
    /// has said it, which a company with one GSTIN reads as its only one. Read it through
    /// [`crate::voucher_registration::registration_for`], never on its own.
    pub gst_registration: Option<Gstin>,
    /// The day the goods or services of a purchase bill were accepted, where it is not the
    /// supplier's invoice date (round s110): the day MSMED Act s.15 counts from, which s.2(b)
    /// makes the day of actual delivery, or the day the supplier removed an objection made in
    /// writing within fifteen days of it. `None` on every other voucher, and on a bill accepted
    /// on its invoice date.
    pub acceptance_date: Option<Date>,
}

impl RareFields {
    /// All fields empty.
    pub const EMPTY: RareFields = RareFields {
        series: None,
        supply_date: None,
        payment_date: None,
        extra: ExtraFields::new(),
        price_level: None,
        additional_costs: ThinVec::new(),
        forex: ThinVec::new(),
        delivery_purpose: None,
        ecommerce: None,
        customer_debit_note: false,
        gst_registration: None,
        acceptance_date: None,
    };

    /// Whether every field is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self == &RareFields::EMPTY
    }
}

/// What every voucher without rare fields reads as.
static EMPTY: RareFields = RareFields::EMPTY;

/// A voucher's rarely used fields behind one pointer, null while all are empty. Read a field as
/// `voucher.rare.series`; setting one (`voucher.rare.series = ...`) makes the pointer when there
/// is none.
#[derive(Clone, Default)]
pub struct VoucherRare(Option<Box<RareFields>>);

impl VoucherRare {
    /// No rare fields, which holds no memory.
    #[must_use]
    pub const fn new() -> Self {
        VoucherRare(None)
    }

    /// The fields, empty ones included.
    #[must_use]
    pub fn fields(&self) -> &RareFields {
        self.0.as_deref().unwrap_or(&EMPTY)
    }

    /// Gives the memory back when every field has been emptied.
    pub fn shrink(&mut self) {
        if self.0.as_deref().is_some_and(RareFields::is_empty) {
            self.0 = None;
        }
    }
}

impl From<RareFields> for VoucherRare {
    fn from(fields: RareFields) -> Self {
        if fields.is_empty() {
            VoucherRare(None)
        } else {
            VoucherRare(Some(Box::new(fields)))
        }
    }
}

impl Deref for VoucherRare {
    type Target = RareFields;
    fn deref(&self) -> &RareFields {
        self.fields()
    }
}

impl DerefMut for VoucherRare {
    fn deref_mut(&mut self) -> &mut RareFields {
        self.0.get_or_insert_with(Box::default)
    }
}

impl fmt::Debug for VoucherRare {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.fields().fmt(f)
    }
}

impl PartialEq for VoucherRare {
    fn eq(&self, other: &Self) -> bool {
        self.fields() == other.fields()
    }
}

impl Eq for VoucherRare {}
