//! Altering a voucher type: its name, abbreviation and numbering (prefix, suffix, width,
//! restart, method).
//!
//! Model: TallyPrime gives a voucher type a numbering method, Prefix Details and Suffix Details,
//! a Starting Number and a Width of Numerical Part with "Prefill with zero"
//! (<https://help.tallysolutions.com/use-voucher-numbering-methods/>, fetched 2026-11-25). Voucher
//! types are seeded with the company; an alter keeps the id and the base kind (the base kind is
//! the type's behaviour). Round s32: a type is also created, made from one of the base kinds
//! ("Select type of voucher", <https://help.tallysolutions.com/voucher-types-tally/>, read
//! 2026-12-06), by an import of a masters file. There is no delete. Vouchers already posted keep
//! their numbers; a number that no longer fits the new prefix is simply not counted by the
//! allocator (see [`crate::numbering`]).

use ledgerly_core::Outcome;
use ledgerly_model::{BaseVoucherKind, Books, MasterSnapshot, NumberingMethod, VoucherType};
use ledgerly_store::Event;

use crate::EngineError;

/// The longest number a GST invoice may carry (CGST Rules 2017, rule 46(b)).
const GST_NUMBER_MAX: usize = 16;

fn invalid(field: &str, reason: impl Into<String>) -> EngineError {
    EngineError::Invalid {
        field: field.to_owned(),
        reason: reason.into(),
    }
}

/// Alter a voucher type.
///
/// # Errors
/// [`EngineError::NotFound`] when the type does not exist; [`EngineError::Invalid`] when the base
/// kind changes, the name is empty, or a sales-side type's prefix, width and suffix could make a
/// number longer than 16 characters or use a character rule 46(b) forbids.
pub fn alter_voucher_type(
    vt: VoucherType,
    books: &Books,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    let before = books
        .masters
        .voucher_types
        .get(&vt.id)
        .ok_or_else(|| EngineError::NotFound {
            what: format!("voucher type {}", vt.id.0),
        })?;
    if before.base != vt.base {
        return Err(invalid(
            "base",
            "the base kind is the behaviour of a voucher type and cannot change",
        ));
    }
    check(&vt)?;
    check_gst_sales_numbered(&vt, books)?;
    if *before == vt {
        return Ok(Outcome::Value(Vec::new()));
    }
    Ok(Outcome::Value(vec![Event::MasterAltered {
        before: MasterSnapshot::VoucherType(before.clone()),
        after: MasterSnapshot::VoucherType(vt),
    }]))
}

/// Create a voucher type (round s32).
///
/// # Errors
/// [`EngineError::Invalid`] when the id is taken, another type has the name, the name is empty, or
/// a sales-side type's numbering breaks rule 46(b), as for [`alter_voucher_type`].
pub fn create_voucher_type(
    vt: VoucherType,
    books: &Books,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    if books.masters.voucher_types.contains_key(&vt.id) {
        return Err(invalid(
            "id",
            format!("voucher type id {} is taken", vt.id.0),
        ));
    }
    if books
        .masters
        .voucher_types
        .values()
        .any(|t| t.name.eq_ignore_ascii_case(vt.name.trim()))
    {
        return Err(invalid(
            "name",
            format!("there is already a voucher type named {}", vt.name.trim()),
        ));
    }
    check(&vt)?;
    check_gst_sales_numbered(&vt, books)?;
    Ok(Outcome::Value(vec![Event::MasterCreated(
        MasterSnapshot::VoucherType(vt),
    )]))
}

/// The rules every voucher type meets: a name, and a GST number rule 46(b) allows.
fn check(vt: &VoucherType) -> Result<(), EngineError> {
    if vt.name.trim().is_empty() {
        return Err(invalid("name", "a voucher type needs a name"));
    }
    if gst_series(vt.base) {
        let cfg = &vt.numbering;
        let affixes = format!("{}{}", cfg.prefix, cfg.suffix);
        if !affixes
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '/')
        {
            return Err(invalid(
                "numbering",
                "a GST invoice number may use only letters, digits, hyphen and slash \
                 (CGST Rules, rule 46(b))",
            ));
        }
        if affixes.chars().count() + usize::from(cfg.width) > GST_NUMBER_MAX {
            return Err(invalid(
                "numbering",
                "prefix, number and suffix together may not exceed 16 characters \
                 (CGST Rules, rule 46(b))",
            ));
        }
    }
    Ok(())
}

/// A GST company's Sales type keeps a number: a tax invoice is "serially numbered not exceeding
/// sixteen characters, in one or multiple series" (CGST Rules 2017, rule 46(b), as the CBIC
/// sectoral FAQ, Food Processing Q10(vii), states it; read 2026-12-06). Manual numbering keeps
/// one (typed); None would post invoices without one.
fn check_gst_sales_numbered(vt: &VoucherType, books: &Books) -> Result<(), EngineError> {
    let none = match vt.numbering.method {
        NumberingMethod::None => true,
        NumberingMethod::Automatic
        | NumberingMethod::AutomaticManualOverride
        | NumberingMethod::MultiUserAuto
        | NumberingMethod::Manual => false,
    };
    if none && books.company.features.gst && vt.base == BaseVoucherKind::Sales {
        return Err(invalid(
            "numbering",
            "a GST tax invoice needs a serial number (CGST Rules, rule 46(b)); choose Automatic \
             or Manual",
        ));
    }
    Ok(())
}

/// Whether numbers of this base kind are GST document numbers (sales-side).
const fn gst_series(kind: BaseVoucherKind) -> bool {
    match kind {
        BaseVoucherKind::Sales | BaseVoucherKind::CreditNote | BaseVoucherKind::DebitNote => true,
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => false,
    }
}
