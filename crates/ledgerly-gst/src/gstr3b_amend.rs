//! What the amendments and late documents of earlier periods do to GSTR-3B (round s111).
//!
//! GSTR-1 of a period carries the corrections of earlier returns (Tables 9A, 9C, 10 and 11(II)) and
//! the documents they left out, and GSTR-3B is filled from them. Sources, read 2026-12-25:
//!
//! * FORM GSTR-3B, instruction 3: "Amendment in any details to be adjusted and not shown
//!   separately" (CGST Rules Part B, <https://cbic-gst.gov.in/pdf/CGST-Rules-2017-Part-B-Forms.pdf>);
//! * the GSTR-3B help (<https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm>): 3.1(a) takes
//!   GSTR-1 tables "9A, 9B, 9C, 10 A, 10 B ... `11_II`", and 3.1(b) the amendments to "invoices
//!   declared in previous tax periods in Table-6A, 6B" and to the notes on them;
//! * the GSTR-1 user guide
//!   (<https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm>):
//!   "you have to pay the tax in this tax period only on the differential liability".
//!
//! So [`earlier_returns`] adds up amended less as filed, and the whole of a late document, apart
//! for zero-rated supplies, and [`add_earlier`] puts the sums in tables 3.1(a) and 3.1(b). Table 3.2
//! is `Unsupported` when an inter-State change may belong in it: a filed document does not say
//! whether its recipient is a composition taxpayer. The interest due on tax reported late (CGST Act
//! s.50) is not worked out.

use ledgerly_core::{Outcome, Paise, Unsupported};
use ledgerly_gst_formats::gstr3b::Gstr3bTaxAmounts;

use crate::GstError;
use crate::gstr1::filed::{Amounts, DocumentKind, DocumentTable, FiledDocument, RowTable};
use crate::gstr1_amend::{AmendmentIssue, Amendments, document_liability, total};
use crate::gstr3b::{Gstr3bWorking, NEGATIVE_3_1_FROM, add_amounts};

/// What a return takes over from earlier periods.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EarlierReturns {
    /// The change in table 3.1(a).
    pub outward: Amounts,
    /// The change in table 3.1(b).
    pub zero_rated: Amounts,
    /// Documents and places that are amended or late.
    pub entries: usize,
    /// Differences that are in no table, so the change is short of them.
    pub left_out: usize,
    /// The reason of the first of them.
    pub first_left_out: Option<String>,
    /// An inter-State change that table 3.2 may hold.
    touches_3_2: bool,
}

impl EarlierReturns {
    /// Nothing changed and nothing was left out.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries == 0 && self.left_out == 0
    }

    /// Earlier returns that could not be compared with the books, with the reason.
    #[must_use]
    pub fn not_compared(reason: String) -> EarlierReturns {
        EarlierReturns {
            left_out: 1,
            first_left_out: Some(reason),
            ..EarlierReturns::default()
        }
    }

    fn document(&mut self, d: &FiledDocument, amended: bool) -> Result<(), GstError> {
        let change = document_liability(d)?;
        let zero_rated = match d.kind {
            DocumentKind::Regular | DocumentKind::DeemedExport | DocumentKind::B2cLarge => false,
            DocumentKind::SezWithPayment
            | DocumentKind::SezWithoutPayment
            | DocumentKind::ExportWithPayment
            | DocumentKind::ExportWithoutPayment => true,
        };
        let sum = if zero_rated {
            &mut self.zero_rated
        } else {
            &mut self.outward
        };
        *sum = if amended {
            sum.plus(change)?
        } else {
            sum.minus(change)?
        };
        let in_india = match d.table {
            DocumentTable::B2b
            | DocumentTable::B2cl
            | DocumentTable::NoteRegistered
            | DocumentTable::NoteUnregistered => !zero_rated,
            DocumentTable::Export => false,
        };
        self.touches_3_2 |= in_india && !change.igst.is_zero();
        Ok(())
    }
}

/// The change `amendments` make to a return's outward supplies; `issues` are the differences they
/// do not hold.
///
/// # Errors
/// [`GstError::Money`] on overflow.
pub fn earlier_returns(
    amendments: &Amendments,
    issues: &[AmendmentIssue],
) -> Result<EarlierReturns, GstError> {
    let mut out = EarlierReturns {
        left_out: issues.len(),
        first_left_out: issues.first().map(|i| i.reason.clone()),
        entries: amendments
            .documents
            .len()
            .saturating_add(amendments.rows.len())
            .saturating_add(amendments.late.len()),
        ..EarlierReturns::default()
    };
    for d in &amendments.documents {
        out.document(&d.amended, true)?;
        out.document(&d.filed, false)?;
    }
    for l in &amendments.late {
        out.document(&l.document, true)?;
    }
    for r in &amendments.rows {
        let change = total(&r.amended)?.minus(total(&r.filed)?)?;
        out.outward = match r.table {
            RowTable::SmallConsumers | RowTable::AdvancesReceived => out.outward.plus(change)?,
            RowTable::AdvancesAdjusted => out.outward.minus(change)?,
        };
        out.touches_3_2 |= r.inter;
    }
    Ok(out)
}

const fn heads(a: Amounts) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: a.igst,
        central: a.cgst,
        state_ut: a.sgst,
        cess: a.cess,
    }
}

/// `working` with the change of `earlier` in tables 3.1(a) and 3.1(b). `Unsupported` when that takes
/// a figure below zero in a period whose table 3.1 takes none (before September 2024).
///
/// # Errors
/// [`GstError::Money`] on overflow.
pub fn add_earlier(
    mut working: Gstr3bWorking,
    earlier: &EarlierReturns,
) -> Result<Outcome<Gstr3bWorking>, GstError> {
    let (a, b) = (earlier.outward, earlier.zero_rated);
    working.outward_taxable_value = working.outward_taxable_value.checked_add(a.taxable)?;
    working.outward_tax = add_amounts(working.outward_tax, heads(a))?;
    working.zero_rated_value = working.zero_rated_value.checked_add(b.taxable)?;
    working.zero_rated_tax = add_amounts(working.zero_rated_tax, heads(b))?;
    if working.outward_below_zero() && working.period.from() < NEGATIVE_3_1_FROM {
        return Ok(Outcome::unsupported(
            "GSTR-3B table 3.1 with the amendments of earlier periods",
            "the amendments take a figure below zero, and what the portal did with one before September 2024 was not read; enter it in the portal by hand",
        ));
    }
    if earlier.touches_3_2 && matches!(working.inter_state_supplies, Outcome::Value(_)) {
        working.inter_state_supplies = Outcome::Unsupported(Unsupported {
            what: "GSTR-3B table 3.2".to_owned(),
            reason: "an amendment or a late document of an earlier period is an inter-State supply, and a filed document does not say whether its recipient belongs in this table; add the change by hand".to_owned(),
        });
    }
    Ok(Outcome::Value(working))
}

/// The taxable value of table 3.1(a) without the change of earlier periods, which GSTR-1's own
/// tables of the period are compared with.
///
/// # Errors
/// [`GstError::Money`] on overflow.
pub fn outward_value_of_period(
    working: &Gstr3bWorking,
    earlier: &EarlierReturns,
) -> Result<Paise, GstError> {
    Ok(working
        .outward_taxable_value
        .checked_sub(earlier.outward.taxable)?)
}
