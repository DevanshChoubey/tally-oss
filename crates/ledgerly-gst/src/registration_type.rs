//! What a change of the registration's type (regular, or composition under s.10) does to the
//! returns and the vouchers around it (round s110).
//!
//! The type itself is [`ledgerly_model::GstRegistration::composition_on`] for a day and
//! [`ledgerly_model::GstRegistration::type_over`] for a period; every reader in this crate asks
//! one of the two.
//!
//! # Sources
//!
//! All read 2026-12-21. The Rules are CBIC's consolidated copy as amended to 18 May 2021
//! (<https://cbic-gst.gov.in/pdf/18052021-CGST-Rules-2017-Part-A-Rules.pdf>) and the Act its copy
//! of 31 August 2021 (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>); later
//! amendments were not read, except Rule 62's due dates (see [`crate::composition`]).
//!
//! * Rule 3(3): the option for composition is filed "prior to the commencement of the financial
//!   year for which the option ... is exercised"; Rule 4(1): it is "effective from the beginning
//!   of the financial year". So a change to composition is on 1 April. (Rule 3(3A) let a person
//!   opt from the first of a month, on an intimation up to 31 March 2018; not built.)
//! * Rule 6(2): a person who stops meeting the conditions pays tax under s.9(1) "from the day he
//!   ceases to satisfy any of the conditions" and "shall issue tax invoice for every taxable supply
//!   made thereafter"; Rule 6(3) is the voluntary withdrawal. The effective date is the one the
//!   taxpayer gives (Circular 77/51/2018-GST para 5,
//!   <https://gstcouncil.gov.in/sites/default/files/2024-06/circular-no-77.pdf>), "at any time of
//!   the financial year"
//!   (<https://tutorial.gst.gov.in/userguide/compositionpoc/withdrawcomposition.htm>, FAQ 1). So a
//!   change to regular is on any day.
//! * Rule 62(5): a person who withdraws furnishes "a statement in FORM GST CMP-08 for the period
//!   for which he has paid tax under the composition scheme till the 18th day of the month
//!   succeeding the quarter in which the date of withdrawal falls". So a quarter that starts under
//!   composition is worked out up to the day before the change.
//! * s.37(1) and s.39(1): a person paying tax under s.10 furnishes neither GSTR-1 nor GSTR-3B.
//! * GST portal FAQ on GSTR-9, questions 5 and 8
//!   (<https://tutorial.gst.gov.in/userguide/returns/FAQs_gstr9.htm>): who was composition for a
//!   part of the year files GSTR-9 "for the period they paid the tax at normal rates".
//!
//! # Refused, naming the date
//!
//! * GSTR-1 and GSTR-3B of a period with a change inside it. CGST Act s.39(1) speaks of a return
//!   for "every calendar month or part thereof", but no page read says how the portal's first
//!   return after a withdrawal is opened or what it leaves out.
//! * CMP-08 of a quarter that starts regular and turns composition, or that changes twice.
//! * The Rule 42(2) working of a year with a change in it: no text read says whether the turnover
//!   of the composition months counts.
//! * A credit note or customer's debit note on a supply made under the other type, an invoice set
//!   against an advance received under the other type, and the 180-day rule on a purchase whose
//!   credit was held when the company turned to composition (s.18(4) takes that credit back).
//!
//! # Not worked out
//!
//! The credit on stock and capital goods when composition ends (s.18(1)(c), Rule 40, FORM GST
//! ITC-01, within thirty days) and the amount payable on them when it begins (s.18(4), Rule 44, FORM GST ITC-03).

use ledgerly_core::{Date, LedgerId, Outcome, Period};
use ledgerly_model::{
    BaseVoucherKind, BillRefKind, Books, Company, GstRegistration, TypeOver, Voucher,
    VoucherStatus, registrations_for,
};

/// The word for a type.
#[must_use]
pub fn type_word(composition: bool) -> &'static str {
    if composition {
        "composition"
    } else {
        "regular"
    }
}

/// Why a return that is for one type cannot be split at a change on `on`.
pub(crate) fn change_reason(registration: &GstRegistration, period: Period, on: Date) -> String {
    format!(
        "the registration changes from {} to {} on {on}, inside the period from {} to {}; no \
         source read says how this return is split, so it is not worked out",
        type_word(registration.composition_on(period.from())),
        type_word(registration.composition_on(on)),
        period.from(),
        period.to()
    )
}

/// `Unsupported` unless the registration is regular over the whole of `period`: `composition` is
/// the reason for a period wholly under composition.
pub(crate) fn regular_over(
    registration: &GstRegistration,
    period: Period,
    what: &str,
    composition: &str,
) -> Outcome<()> {
    match registration.type_over(period) {
        TypeOver::Regular => Outcome::Value(()),
        TypeOver::Composition => Outcome::unsupported(
            format!("{what} for a composition registration"),
            composition,
        ),
        TypeOver::Changes { on } => {
            Outcome::unsupported(what, change_reason(registration, period, on))
        }
    }
}

/// The part of `quarter` CMP-08 covers: all of it under composition, or its first days up to the
/// day before a withdrawal (Rule 62(5)).
///
/// # Errors
/// The reason there is no such part.
pub(crate) fn composition_part(
    registration: &GstRegistration,
    quarter: Period,
) -> Result<Period, String> {
    let on = match registration.type_over(quarter) {
        TypeOver::Composition => return Ok(quarter),
        TypeOver::Regular => {
            return Err(
                "the registration is not a composition one in the quarter; CMP-08 is furnished \
                 under section 10"
                    .to_owned(),
            );
        }
        TypeOver::Changes { on } => on,
    };
    if !registration.composition_on(quarter.from()) {
        return Err(change_reason(registration, quarter, on));
    }
    let after = Period::new(on, quarter.to()).map_err(|e| e.to_string())?;
    if let TypeOver::Changes { on: again } = registration.type_over(after) {
        return Err(change_reason(registration, after, again));
    }
    on.previous_day()
        .ok_or_else(|| "the date is outside the supported calendar".to_owned())
        .and_then(|last| Period::new(quarter.from(), last).map_err(|e| e.to_string()))
}

/// The registrations of `company` whose type changed at some time. For the books of one
/// registration ([`crate::registration::registration_books`]) that is the registration itself.
fn changed(company: &Company) -> impl Iterator<Item = &GstRegistration> {
    company
        .registrations
        .iter()
        .filter(|r| !r.type_changes.is_empty())
}

/// Why a credit note, or a debit note raised on a customer, cannot be worked out because the
/// company changed type between the supply it corrects and the note; `None` when it did not. A
/// bill of supply carries no tax to take off, and CGST Act s.34 gives notes on a tax invoice.
#[must_use]
pub fn note_across_change(books: &Books, note: &Voucher) -> Option<String> {
    changed(&books.company).next()?;
    let base = books.masters.voucher_types.get(&note.type_id)?.base;
    // The note's own registration decides, not another of the company's (round s110).
    let own = match registrations_for(&books.company, note) {
        Ok(own) => own,
        Err(e) => return Some(e.to_string()),
    };
    let outward = base == BaseVoucherKind::CreditNote
        || (base == BaseVoucherKind::DebitNote && note.rare.customer_debit_note);
    if !outward {
        return None;
    }
    let day = note.rare.supply_date.unwrap_or(note.date);
    let original = crate::gstr1::note_original_date(books, note);
    own.iter().find_map(|r| {
        let latest = r
            .type_changes
            .iter()
            .map(|c| c.from)
            .filter(|from| *from <= day)
            .max()?;
        match original {
            None => Some(format!(
                "the registration changed to {} on {latest}, and the note does not say which \
                 invoice it corrects: enter the invoice number as its reference, or the invoice's \
                 date as its reference date",
                type_word(r.composition_on(day))
            )),
            Some(d) if r.composition_on(d) != r.composition_on(day) => Some(format!(
                "it corrects a supply of {d}, when the registration was {}, and the registration \
                 has been {} since {latest}; a note on a supply made under the other type is not \
                 worked out",
                type_word(r.composition_on(d)),
                type_word(r.composition_on(day))
            )),
            Some(_) => None,
        }
    })
}

/// Why sale `v` has no document here: it is dated on the other side of a change of type from the
/// supply it is for; `None` for any other voucher.
///
/// The tax follows the day of the supply. A supply made under composition carries none, and the
/// tax invoice is for the supplies made after the withdrawal (Rule 6(2): "shall issue tax invoice
/// for every taxable supply made thereafter"), so its document is a bill of supply (s.31(3)(c)). A
/// supply made while regular bears tax under s.9, and s.31(1) has its tax invoice issued "before
/// or at the time of" removal or delivery of the goods; for one issued after the option for
/// composition took effect, s.31(3)(c) has whoever is "paying tax under the provisions of section
/// 10" issue a bill of supply, and no text read says which of the two it then is.
#[must_use]
pub fn invoice_across_change(books: &Books, v: &Voucher) -> Option<String> {
    let base = books.masters.voucher_types.get(&v.type_id)?.base;
    let supplied = v.rare.supply_date.filter(|d| *d != v.date)?;
    if base != BaseVoucherKind::Sales {
        return None;
    }
    // One whose registration is not known is refused where the registration is read.
    let r = ledgerly_model::registration_for(&books.company, v).ok()?;
    if r.composition_on(supplied) == r.composition_on(v.date) {
        return None;
    }
    Some(if r.composition_on(supplied) {
        format!(
            "it is for a supply of {supplied}, when the registration was composition, so it is a \
             bill of supply with no tax: a tax invoice is for the supplies made after the change \
             to regular (CGST Rules, rule 6(2)). A composition taxpayer's bill of supply is not \
             made here"
        )
    } else {
        format!(
            "it is dated {}, when the registration is composition, for a supply of {supplied}, \
             when it was regular: the supply bears tax, but whoever pays tax under section 10 \
             issues a bill of supply (CGST Act s.31(3)(c)), and no source read says which document \
             this is. The tax invoice for goods is due by their removal or delivery (s.31(1)): \
             if it was issued then, give it that date",
            v.date
        )
    })
}

/// Why a sale under composition cannot be counted: it is set against an advance received while
/// the company was regular, on which tax may have been paid already; `None` when it is not.
pub(crate) fn sale_against_regular_advance(books: &Books, sale: &Voucher) -> Option<String> {
    changed(&books.company).next()?;
    let names: Vec<(LedgerId, &str)> = sale
        .ledger_lines
        .iter()
        .flat_map(|l| l.bills.iter().map(move |b| (l.ledger, b)))
        .filter(|(_, b)| b.kind == BillRefKind::Against)
        .map(|(ledger, b)| (ledger, b.name.as_str()))
        .collect();
    if names.is_empty() {
        return None;
    }
    let advance = books.vouchers.values().find(|v| {
        matches!(v.status, VoucherStatus::Regular | VoucherStatus::PostDated)
            && changed(&books.company).any(|r| !r.composition_on(v.date))
            && books
                .masters
                .voucher_types
                .get(&v.type_id)
                .is_some_and(|t| t.base == BaseVoucherKind::Receipt)
            && v.ledger_lines.iter().any(|l| {
                l.bills.iter().any(|b| {
                    b.kind == BillRefKind::Advance && names.contains(&(l.ledger, b.name.as_str()))
                })
            })
    })?;
    Some(format!(
        "it is set against an advance received on {}, when the registration was regular; how the \
         tax paid on that advance counts in CMP-08 is not worked out",
        advance.date
    ))
}

/// The day the registration turned to composition after `bought` and on or before `today`, when
/// it did: the credit held then went back under CGST Act s.18(4), so the 180-day rule no longer
/// has it to reverse.
pub(crate) fn turned_composition_after(
    company: &Company,
    bought: Date,
    today: Date,
) -> Option<Date> {
    changed(company)
        .flat_map(|r| &r.type_changes)
        .filter(|c| c.composition && c.from > bought && c.from <= today)
        .map(|c| c.from)
        .min()
}
