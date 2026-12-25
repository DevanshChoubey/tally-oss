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
//! * CGST Act s.37(3): the tax is paid "in case there is a short payment of tax on account of such
//!   error or omission" (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>).
//!
//! What the GSTR-3B of the documents' own month held is no short payment: that return is worked
//! out from the books by date, so it has a document entered before it was filed although its GSTR-1
//! did not. [`settle`] takes that off, and refuses, naming the document, when it is not known.
//!
//! So [`earlier_returns`] adds up amended less as filed, and the whole of a late document, apart
//! for zero-rated supplies, and [`add_earlier`] puts the sums in tables 3.1(a) and 3.1(b). Table 3.2
//! is `Unsupported` when an inter-State change may belong in it: a filed document does not say
//! whether its recipient is a composition taxpayer. The interest due on tax reported late (CGST Act
//! s.50) is not worked out.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Outcome, Paise, Period, Unsupported, VoucherId};
use ledgerly_gst_formats::gstr3b::Gstr3bTaxAmounts;

use crate::GstError;
use crate::gstr1::filed::{
    Amounts, DocumentKind, DocumentTable, FiledDocument, PeriodTables, RateAmounts, RowTable,
};
use crate::gstr1_amend::{
    AmendedDocument, AmendedPlace, AmendmentIssue, Amendments, LateDocument, document_liability,
    total,
};
use crate::gstr3b::{Gstr3bWorking, NEGATIVE_3_1_FROM, add_amounts};

/// What a return takes over from earlier periods.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EarlierReturns {
    /// The change in table 3.1(a).
    pub outward: Amounts,
    /// The change in table 3.1(b).
    pub zero_rated: Amounts,
    /// Corrections the GSTR-1 of the period carries.
    pub listed: usize,
    /// Those that change table 3.1.
    pub entries: usize,
    /// Those whose tax the GSTR-3B of their own month had, which are not added again.
    pub paid_there: usize,
    /// Why GSTR-3B is refused, when it is not known whether a correction belongs in it.
    pub refused: Option<String>,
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
        self.listed == 0 && self.left_out == 0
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

    /// These returns with nothing added, and GSTR-3B refused for `reason`.
    #[must_use]
    pub fn refused_for(self, reason: String) -> EarlierReturns {
        EarlierReturns {
            listed: self.listed,
            left_out: self.left_out,
            first_left_out: self.first_left_out,
            refused: Some(reason),
            ..EarlierReturns::default()
        }
    }

    fn document(&mut self, d: &FiledDocument, amended: bool) -> Result<(), GstError> {
        let change = document_liability(d)?;
        let zero_rated = is_zero_rated(d.kind);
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

/// How many corrections `amendments` hold.
#[must_use]
pub fn count(amendments: &Amendments) -> usize {
    amendments
        .documents
        .len()
        .saturating_add(amendments.rows.len())
        .saturating_add(amendments.late.len())
}

/// What is known of the GSTR-3B of a period that corrections belong to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnGstr3b {
    /// It was filed, with the books as they were then.
    Filed {
        /// The documents and rows of the period as the books gave them when it was filed.
        tables: Box<PeriodTables>,
        /// The vouchers the books now have in the totals of Table 7 for the period.
        small_now: BTreeSet<VoucherId>,
        /// The amendments that returns between it and the one asked for made after it was filed.
        since: Vec<Amendments>,
    },
    /// It is not known what it had, for this reason.
    Unknown(String),
}

/// The corrections of a return, set against the GSTR-3B of their own months.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Settled {
    /// Those with tax still to declare, `filed` being what was declared already.
    pub amendments: Amendments,
    /// How many have none.
    pub paid_there: usize,
    /// Why it is not known, for the first one it is not known for.
    pub refused: Option<String>,
}

/// Whether the two change table 3.1 alike.
fn same_effect(a: Option<&FiledDocument>, b: &FiledDocument) -> Result<bool, GstError> {
    let now = document_liability(b)?;
    Ok(match a {
        None => now == Amounts::default(),
        Some(a) => is_zero_rated(a.kind) == is_zero_rated(b.kind) && document_liability(a)? == now,
    })
}

const fn is_zero_rated(kind: DocumentKind) -> bool {
    match kind {
        DocumentKind::Regular | DocumentKind::DeemedExport | DocumentKind::B2cLarge => false,
        DocumentKind::SezWithPayment
        | DocumentKind::SezWithoutPayment
        | DocumentKind::ExportWithPayment
        | DocumentKind::ExportWithoutPayment => true,
    }
}

/// What GSTR-3B already had of a document, last filed as `filed` and now `now`; or why it is not
/// known.
fn declared(
    own: Option<&OwnGstr3b>,
    period: Period,
    filed: Option<&FiledDocument>,
    now: &FiledDocument,
) -> Result<Result<Option<FiledDocument>, String>, GstError> {
    let (tables, since) = match own {
        Some(OwnGstr3b::Filed { tables, since, .. }) => (tables, since),
        // A correction that leaves the tax alone needs no answer.
        Some(OwnGstr3b::Unknown(_)) | None if same_effect(filed, now)? => {
            return Ok(Ok(filed.cloned()));
        }
        Some(OwnGstr3b::Unknown(why)) => {
            return Ok(Err(format!("document {}: {why}", now.number)));
        }
        None => {
            return Ok(Err(format!(
                "document {}: its return is not known",
                now.number
            )));
        }
    };
    let corrected = since.iter().any(|a| {
        let docs = a.documents.iter().map(|d| (d.period, d.amended.voucher));
        let late = a.late.iter().map(|l| (l.period, l.document.voucher));
        docs.chain(late).any(|k| k == (period, now.voucher))
    });
    if corrected {
        return Ok(Ok(filed.cloned()));
    }
    if tables.small.contains(&now.voucher) {
        return Ok(Err(format!(
            "document {} was in the totals of small consumer sales when the GSTR-3B of its month was filed; enter table 3.1 on the portal by hand",
            now.number
        )));
    }
    Ok(Ok(tables
        .documents
        .iter()
        .find(|d| d.voucher == now.voucher)
        .cloned()))
}

/// What GSTR-3B already had of the row `r`, or why it is not known.
/// `unchanged` says that the row as filed comes to the same amounts.
fn declared_row(
    own: Option<&OwnGstr3b>,
    r: &AmendedPlace,
    unchanged: bool,
) -> Result<Vec<RateAmounts>, String> {
    let key = |r: &AmendedPlace| (r.period, r.table, r.place, r.inter);
    match own {
        Some(OwnGstr3b::Filed {
            tables,
            small_now,
            since,
        }) => {
            if since.iter().flat_map(|a| &a.rows).any(|s| key(s) == key(r)) {
                return Ok(r.filed.clone());
            }
            if r.table == RowTable::SmallConsumers
                && tables
                    .documents
                    .iter()
                    .any(|d| small_now.contains(&d.voucher))
            {
                return Err(format!(
                    "small consumer sales in {}: a document that was on its own when the GSTR-3B of its month was filed is now in their total; enter table 3.1 on the portal by hand",
                    r.place.name()
                ));
            }
            Ok(tables
                .rows
                .iter()
                .filter(|f| (f.table, f.place, f.inter) == (r.table, r.place, r.inter))
                .map(|f| f.line)
                .collect())
        }
        // A correction that leaves the figures alone needs no answer.
        Some(OwnGstr3b::Unknown(_)) if unchanged => Ok(r.filed.clone()),
        Some(OwnGstr3b::Unknown(why)) => Err(format!(
            "small consumer sales or advances in {}: {why}",
            r.place.name()
        )),
        None => Err("the return of a correction is not known".to_owned()),
    }
}

/// `amendments` less what the GSTR-3B of their own months, `own`, already had. `unsure` holds the
/// documents of which it is not known whether a later return took them, each with the reason.
///
/// # Errors
/// [`GstError::Money`] on overflow.
pub fn settle(
    amendments: &Amendments,
    own: &BTreeMap<Period, OwnGstr3b>,
    unsure: &BTreeMap<VoucherId, String>,
) -> Result<Settled, GstError> {
    let mut out = Settled::default();
    let changed = amendments
        .documents
        .iter()
        .map(|d| (d.period, Some(&d.filed), &d.amended));
    let late = amendments
        .late
        .iter()
        .map(|l| (l.period, None, &l.document));
    for (period, filed, now) in changed.chain(late) {
        let before = match declared(own.get(&period), period, filed, now)? {
            Ok(before) => before,
            Err(why) => {
                out.refused.get_or_insert(why);
                continue;
            }
        };
        let same = same_effect(before.as_ref(), now)?;
        if let (false, Some(why)) = (same, unsure.get(&now.voucher)) {
            out.refused.get_or_insert_with(|| why.clone());
            continue;
        }
        match before {
            Some(b) if same && b.recipient == now.recipient => {
                out.paid_there = out.paid_there.saturating_add(1);
            }
            Some(filed) => out.amendments.documents.push(AmendedDocument {
                period,
                filed,
                amended: now.clone(),
            }),
            None => out.amendments.late.push(LateDocument {
                period,
                document: now.clone(),
            }),
        }
    }
    for r in &amendments.rows {
        let unchanged = total(&r.filed)? == total(&r.amended)?;
        match declared_row(own.get(&r.period), r, unchanged) {
            Err(why) => {
                out.refused.get_or_insert(why);
            }
            Ok(before) if total(&before)? == total(&r.amended)? => {
                out.paid_there = out.paid_there.saturating_add(1);
            }
            Ok(filed) => out
                .amendments
                .rows
                .push(AmendedPlace { filed, ..r.clone() }),
        }
    }
    Ok(out)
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
    let entries = count(amendments);
    let mut out = EarlierReturns {
        left_out: issues.len(),
        first_left_out: issues.first().map(|i| i.reason.clone()),
        listed: entries,
        entries,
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

/// `working` with the change of `earlier` in tables 3.1(a) and 3.1(b). `Unsupported` for
/// [`EarlierReturns::refused`], and when the change takes a figure below zero in a period whose table 3.1 takes none (before September 2024).
///
/// # Errors
/// [`GstError::Money`] on overflow.
pub fn add_earlier(
    mut working: Gstr3bWorking,
    earlier: &EarlierReturns,
) -> Result<Outcome<Gstr3bWorking>, GstError> {
    if let Some(why) = &earlier.refused {
        return Ok(Outcome::unsupported(
            "GSTR-3B with the corrections of earlier returns",
            why.clone(),
        ));
    }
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
