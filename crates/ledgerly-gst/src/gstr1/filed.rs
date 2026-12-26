//! The documents and rows of one GSTR-1 period, each document with the voucher it came from, in a
//! form the company file can keep (round s110).
//!
//! The return's own data shapes ([`ledgerly_gst_formats::gstr1`]) carry no voucher id, and an
//! amendment must recognise an invoice whose number was changed. So this is a second reading of
//! the same evaluated vouchers as [`super::build_gstr1`]: the figures are the ones that return
//! holds. Tables 12 and 13 are not kept: no amendment table exists for them.

use ledgerly_core::{Date, Gstin, Paise, Period, Rate, StateCode, VoucherId};
use ledgerly_gst_formats::gstr1::{CdnurType, ExpItem, ItemTax, LineItem, NoteKind};
use serde::{Deserialize, Serialize};

use super::{
    B2bInvoiceType, Bucket, EcoRow, Outcome, Placement, assemble, ecommerce_tables, evaluate_period,
};
use crate::GstError;
use crate::advance_book::{AdvanceRow, advance_tables};
use crate::pack::RulePack;
use crate::registration::registration_books;
use crate::voucher_label::voucher_name;
use ledgerly_model::Books;

/// Taxable value and tax by head.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Amounts {
    /// Taxable value.
    pub taxable: Paise,
    /// Integrated tax.
    pub igst: Paise,
    /// Central tax.
    pub cgst: Paise,
    /// State or union territory tax.
    pub sgst: Paise,
    /// Compensation cess.
    pub cess: Paise,
}

impl Amounts {
    /// The sum of the two, head by head.
    ///
    /// # Errors
    /// [`GstError::Money`] on overflow.
    pub fn plus(self, o: Amounts) -> Result<Amounts, GstError> {
        Ok(Amounts {
            taxable: self.taxable.checked_add(o.taxable)?,
            igst: self.igst.checked_add(o.igst)?,
            cgst: self.cgst.checked_add(o.cgst)?,
            sgst: self.sgst.checked_add(o.sgst)?,
            cess: self.cess.checked_add(o.cess)?,
        })
    }

    /// `self` less `o`, head by head.
    ///
    /// # Errors
    /// [`GstError::Money`] on overflow.
    pub fn minus(self, o: Amounts) -> Result<Amounts, GstError> {
        Ok(Amounts {
            taxable: self.taxable.checked_sub(o.taxable)?,
            igst: self.igst.checked_sub(o.igst)?,
            cgst: self.cgst.checked_sub(o.cgst)?,
            sgst: self.sgst.checked_sub(o.sgst)?,
            cess: self.cess.checked_sub(o.cess)?,
        })
    }

    fn of_line(line: &LineItem) -> Amounts {
        let (igst, cgst, sgst) = match line.tax {
            ItemTax::Igst(i) => (i, Paise::ZERO, Paise::ZERO),
            ItemTax::CgstSgst { cgst, sgst } => (Paise::ZERO, cgst, sgst),
        };
        Amounts {
            taxable: line.taxable,
            igst,
            cgst,
            sgst,
            cess: line.cess,
        }
    }
}

/// The amounts of one rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RateAmounts {
    /// The rate in percent.
    pub rate: Rate,
    /// The amounts at it.
    pub amounts: Amounts,
}

/// The table a document was reported in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DocumentTable {
    /// Table 4 (with 6B and 6C): invoices to registered persons.
    B2b,
    /// Table 5: large inter-State invoices to unregistered persons.
    B2cl,
    /// Table 6A: exports.
    Export,
    /// Table 9B: notes to registered persons.
    NoteRegistered,
    /// Table 9B: notes to unregistered persons.
    NoteUnregistered,
}

/// What kind of supply the document is on, as the return states it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DocumentKind {
    /// A regular invoice, or a note on one.
    Regular,
    /// Supply to an SEZ with payment of tax.
    SezWithPayment,
    /// Supply to an SEZ without payment of tax.
    SezWithoutPayment,
    /// Deemed export.
    DeemedExport,
    /// A large invoice to an unregistered person, or a note on one.
    B2cLarge,
    /// Export with payment of tax, or a note on one.
    ExportWithPayment,
    /// Export without payment of tax, or a note on one.
    ExportWithoutPayment,
}

impl From<B2bInvoiceType> for DocumentKind {
    fn from(t: B2bInvoiceType) -> Self {
        match t {
            B2bInvoiceType::Regular => DocumentKind::Regular,
            B2bInvoiceType::SezWithPayment => DocumentKind::SezWithPayment,
            B2bInvoiceType::SezWithoutPayment => DocumentKind::SezWithoutPayment,
            B2bInvoiceType::DeemedExport => DocumentKind::DeemedExport,
        }
    }
}

/// Which way a note goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteSide {
    /// A credit note: it lowers the tax.
    Credit,
    /// A debit note: it raises it.
    Debit,
}

impl From<NoteKind> for NoteSide {
    fn from(k: NoteKind) -> Self {
        match k {
            NoteKind::Credit => NoteSide::Credit,
            NoteKind::Debit => NoteSide::Debit,
        }
    }
}

/// One invoice or note as the return reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiledDocument {
    /// The voucher it came from. It stays when the number is changed.
    pub voucher: VoucherId,
    /// The table.
    pub table: DocumentTable,
    /// The kind of supply.
    pub kind: DocumentKind,
    /// Credit or debit, for a note.
    pub note: Option<NoteSide>,
    /// The recipient's GSTIN or UIN, when registered.
    pub recipient: Option<String>,
    /// The document number.
    pub number: String,
    /// The document date.
    pub date: Date,
    /// The document value, tax included.
    pub value: Paise,
    /// The place of supply; an export has none.
    pub place: Option<StateCode>,
    /// Tax payable by the recipient.
    pub reverse_charge: bool,
    /// The rate-wise lines.
    pub lines: Vec<RateAmounts>,
    /// Port code of an export.
    #[serde(default)]
    pub port_code: Option<String>,
    /// Shipping bill number and date of an export.
    #[serde(default)]
    pub shipping_bill: Option<(String, Date)>,
}

impl FiledDocument {
    /// The document's lines added up.
    ///
    /// # Errors
    /// [`GstError::Money`] on overflow.
    pub fn total(&self) -> Result<Amounts, GstError> {
        self.lines
            .iter()
            .try_fold(Amounts::default(), |sum, l| sum.plus(l.amounts))
    }
}

/// A table whose rows are totals, not documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RowTable {
    /// Table 7: other supplies to unregistered persons.
    SmallConsumers,
    /// Table 11A: advances received.
    AdvancesReceived,
    /// Table 11B: advances adjusted.
    AdvancesAdjusted,
}

/// One row of Table 7, 11A or 11B.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiledRow {
    /// The table.
    pub table: RowTable,
    /// The place of supply.
    pub place: StateCode,
    /// Inter-State supply.
    pub inter: bool,
    /// The rate and its amounts.
    pub line: RateAmounts,
}

/// A row of Table 8, or an operator's row of Table 14: figures that no amendment worked out here
/// can carry, kept so that a change in them is seen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixedRow {
    /// Which row.
    pub row: String,
    /// Its amounts, in the order the table has them.
    pub amounts: Vec<Paise>,
}

/// Everything of one period that an amendment is compared with.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PeriodTables {
    /// The invoices and notes, by voucher.
    pub documents: Vec<FiledDocument>,
    /// The rows of Tables 7, 11A and 11B.
    pub rows: Vec<FiledRow>,
    /// The vouchers that make up Table 7.
    pub small: Vec<VoucherId>,
    /// Table 8, and below zero in a row of its own each credit note whose exempt, nil-rated or
    /// non-GST lines have no settled table.
    pub nil: Vec<FixedRow>,
    /// Table 14.
    pub ecommerce: Vec<FixedRow>,
}

/// The documents and rows of `period` as the books give them now. `Unsupported` where GSTR-1 is,
/// and when a voucher of the period is left out of the tables, an advance is not worked out or a
/// Table 14 row cannot be written: the tables would be short. A missing HSN code does not stop it
/// (it affects Table 12 only).
///
/// # Errors
/// As [`super::build_gstr1`].
pub fn period_tables(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    pack: &RulePack,
) -> Result<Outcome<PeriodTables>, GstError> {
    // One registration's vouchers (round s110): every table below reads the same ones.
    let view = match registration_books(books, gstin)? {
        Outcome::Value(view) => view,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let books = view.as_ref();
    let evals = match evaluate_period(books, gstin, period, pack)? {
        Outcome::Value(e) => e,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let what = format!("GSTR-1 of {} to {}", period.from(), period.to());
    let left_out = evals.iter().find(|e| match e.bucket {
        Bucket::Ready | Bucket::NotRelevant => false,
        Bucket::Mismatch | Bucket::NeedsCorrection => !e.in_tables,
    });
    if let Some(e) = left_out {
        return Ok(Outcome::unsupported(
            what,
            format!(
                "{} is not in the tables and must be fixed first: {}",
                voucher_name(books, e.id),
                e.reason.as_deref().unwrap_or("no reason was given")
            ),
        ));
    }
    let advances = advance_tables(books, gstin, period, pack)?;
    if let Some(u) = advances.refusal(&what) {
        return Ok(Outcome::Unsupported(u));
    }
    let eco = match ecommerce_tables(books, gstin, period, pack)? {
        Outcome::Value(t) => t,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    if let Some(issue) = eco.issues.first() {
        return Ok(Outcome::unsupported(
            what,
            format!("{}: {}", voucher_name(books, issue.voucher), issue.reason),
        ));
    }
    let ret = assemble(gstin, period, &evals)?;
    let mut tables = PeriodTables::default();
    for e in &evals {
        match e.part.as_ref().map(|p| &p.placement) {
            None | Some(Placement::NilOnly | Placement::OperatorPays) => {}
            Some(Placement::B2cs { .. }) => tables.small.push(e.id),
            Some(placement) => tables.documents.extend(document(e.id, placement)),
        }
    }
    tables.rows.extend(ret.b2cs.iter().map(|r| FiledRow {
        table: RowTable::SmallConsumers,
        place: r.pos,
        inter: !r.intra_state,
        line: RateAmounts {
            rate: r.line.rate,
            amounts: Amounts::of_line(&r.line),
        },
    }));
    for (table, rows) in [
        (RowTable::AdvancesReceived, &advances.received),
        (RowTable::AdvancesAdjusted, &advances.adjusted),
    ] {
        tables.rows.extend(rows.iter().map(|r| advance(table, r)));
    }
    tables.nil = ret
        .nil
        .iter()
        .map(|r| FixedRow {
            row: format!("{:?}", r.kind),
            amounts: vec![r.nil_rated, r.exempt, r.non_gst],
        })
        .collect();
    tables.nil.extend(untaxed_notes(&evals)?);
    for (row, rows) in [("14(a)", &eco.collects_52), ("14(b)", &eco.pays_95)] {
        tables
            .ecommerce
            .extend(rows.iter().map(|r| operator(row, r)));
    }
    Ok(Outcome::Value(tables))
}

/// The untaxed lines of the credit notes, which have no settled table (module `nil_notes`), below
/// zero in rows of their own: a change in one after filing is a change in Table 8 or 9B.
fn untaxed_notes(evals: &[super::Eval]) -> Result<Vec<FixedRow>, GstError> {
    let mut out = Vec::new();
    for e in evals {
        let Some(u) = e.part.as_ref().and_then(|p| p.unsettled.as_ref()) else {
            continue;
        };
        let mut amounts = Vec::with_capacity(u.amounts.len());
        for p in u.amounts {
            amounts.push(p.checked_neg()?);
        }
        out.push(FixedRow {
            row: format!("{:?} note {}", u.key.kind(), e.id.0),
            amounts,
        });
    }
    Ok(out)
}

fn advance(table: RowTable, r: &AdvanceRow) -> FiledRow {
    FiledRow {
        table,
        place: r.place,
        inter: r.inter,
        line: RateAmounts {
            rate: Rate(r.rate),
            amounts: Amounts {
                taxable: r.taxable,
                igst: r.tax.integrated,
                cgst: r.tax.central,
                sgst: r.tax.state_ut,
                cess: Paise::ZERO,
            },
        },
    }
}

fn operator(row: &str, r: &EcoRow) -> FixedRow {
    FixedRow {
        row: format!("{row} {}", r.operator),
        amounts: vec![r.net_value, r.integrated, r.central, r.state_ut, r.cess],
    }
}

fn lines_of(items: &[LineItem]) -> Vec<RateAmounts> {
    items
        .iter()
        .map(|i| RateAmounts {
            rate: i.rate,
            amounts: Amounts::of_line(i),
        })
        .collect()
}

fn export_lines(items: &[ExpItem]) -> Vec<RateAmounts> {
    items
        .iter()
        .map(|i| RateAmounts {
            rate: i.rate,
            amounts: Amounts {
                taxable: i.taxable,
                igst: i.igst,
                cess: i.cess,
                ..Amounts::default()
            },
        })
        .collect()
}

/// The document a placement holds; `None` for one that is not a document row.
#[expect(
    clippy::too_many_lines,
    reason = "one arm per table, each naming every field of the document"
)]
fn document(voucher: VoucherId, placement: &Placement) -> Option<FiledDocument> {
    let export_kind = |with_payment: bool| {
        if with_payment {
            DocumentKind::ExportWithPayment
        } else {
            DocumentKind::ExportWithoutPayment
        }
    };
    Some(match placement {
        Placement::NilOnly | Placement::OperatorPays | Placement::B2cs { .. } => return None,
        Placement::B2b(to, i) => FiledDocument {
            voucher,
            table: DocumentTable::B2b,
            kind: i.inv_type.into(),
            note: None,
            recipient: Some(to.as_str().to_owned()),
            number: i.num.clone(),
            date: i.date,
            value: i.value,
            place: Some(i.pos),
            reverse_charge: i.reverse_charge,
            lines: lines_of(&i.items),
            port_code: None,
            shipping_bill: None,
        },
        Placement::B2cl(pos, i) => FiledDocument {
            voucher,
            table: DocumentTable::B2cl,
            kind: DocumentKind::B2cLarge,
            note: None,
            recipient: None,
            number: i.num.clone(),
            date: i.date,
            value: i.value,
            place: Some(*pos),
            reverse_charge: false,
            lines: lines_of(&i.items),
            port_code: None,
            shipping_bill: None,
        },
        Placement::Cdnr(to, n) => FiledDocument {
            voucher,
            table: DocumentTable::NoteRegistered,
            kind: n.inv_type.into(),
            note: Some(n.kind.into()),
            recipient: Some(to.as_str().to_owned()),
            number: n.num.clone(),
            date: n.date,
            value: n.value,
            place: Some(n.pos),
            reverse_charge: n.reverse_charge,
            lines: lines_of(&n.items),
            port_code: None,
            shipping_bill: None,
        },
        Placement::Cdnur(n) => {
            let (kind, place) = match n.ur_type {
                CdnurType::B2cl { pos } => (DocumentKind::B2cLarge, Some(pos)),
                CdnurType::ExportWithPayment => (DocumentKind::ExportWithPayment, None),
                CdnurType::ExportWithoutPayment => (DocumentKind::ExportWithoutPayment, None),
            };
            FiledDocument {
                voucher,
                table: DocumentTable::NoteUnregistered,
                kind,
                note: Some(n.kind.into()),
                recipient: None,
                number: n.num.clone(),
                date: n.date,
                value: n.value,
                place,
                reverse_charge: false,
                lines: lines_of(&n.items),
                port_code: None,
                shipping_bill: None,
            }
        }
        Placement::Exp { with_payment, inv } => FiledDocument {
            voucher,
            table: DocumentTable::Export,
            kind: export_kind(*with_payment),
            note: None,
            recipient: None,
            number: inv.num.clone(),
            date: inv.date,
            value: inv.value,
            place: None,
            reverse_charge: false,
            lines: export_lines(&inv.items),
            port_code: inv.port_code.clone(),
            shipping_bill: inv.shipping_bill.clone(),
        },
    })
}
