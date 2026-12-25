//! The GSTR-1 section table: one row per table of the return, with how many records it holds, the
//! taxable value and tax in it, and whether it is ready (design mock `gst.gstr1`).
//!
//! Tables, from the GSTR-1 form as the portal's offline tool lays it out: 4A (supplies to
//! registered persons, B2B), 5 (B2C large, inter-state), 7 (B2C others), 9B (credit and debit
//! notes), 12 (HSN summary) and 13 (documents issued). Tables 6A (exports) and 8 (nil-rated,
//! exempt and non-GST supplies) get a row only when the return holds something in them, so a
//! figure the return carries is never left out of the list because the mock had no row for it.
//!
//! Source for the table list: the offline tool's worksheets b2b (4A), b2cl (5), b2cs (7), cdnr (9B),
//! hsn (12) and docs (13), per the GSTN offline tool user manual as mirrored at
//! <https://gstzen.in/a/gst-manuals-user-manuals-downloading-installing-and-uploading-invoices-in-gstr-1-taking-actions-in-gstr-2.html>
//! (read 2026-11-25); the worksheet-to-table numbering is the form's, which that page does not
//! print, so the numbers are the mock's. Table 13's mandatory status is noted in
//! <https://help.tallysolutions.com/file-gstr-1-using-offline-tool/> (read 2026-11-25).
//!
//! A voucher held back whole (`NeedsCorrection` or `Mismatch`, not `in_tables`) is in no table. It
//! is listed as its own last row, `held`, with the number of vouchers and the status the worst of
//! them has, so the other rows are never read as the whole return. A voucher that is
//! `NeedsCorrection` only because an item has no HSN is in its tables and only Table 12 is short:
//! that row is `NeedsCorrection` with the engine's reason as its note (GSTN has the HSN field in
//! Table 12 only, GSTR-1 user guide read 2026-11-25). In the same way a credit note with exempt,
//! nil-rated or non-GST lines holds only the Table 8 row (round s111). The other rows are `Ready` when they hold a
//! record and `NotRelevant` when they hold none.

use ledgerly_core::{MoneyError, Outcome, Paise};
use ledgerly_gst::gstr1::Bucket;

use crate::gst::{HsnGap, HsnSplit};
use ledgerly_gst_formats::gstr1::{
    B2bInvoice, B2bInvoiceType, B2clInvoice, CdnurType, HsnRow, ItemTax, LineItem, NoteKind,
};

use crate::gst::{Gstr1, Gstr1Return};
use ledgerly_gst::advance_book::{AdvanceRow, AdvanceTables};
use ledgerly_gst::gstr1::{EcoRow, EcoTables};

/// One row of the section table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gstr1Section {
    /// The table's number on the form: `4A`, `5`, `7`, `9B`, `12`, `13`, `6A`, `8`; `held` for
    /// the vouchers held back.
    pub code: &'static str,
    /// The table's name as the screen shows it after its number.
    pub name: &'static str,
    /// Documents or rows the table holds, as the form counts them (table 12 counts HSN rows,
    /// table 13 counts documents including cancelled ones).
    pub records: u64,
    /// Taxable value in the table, `None` where the table has no such figure (13, held).
    pub taxable: Option<Paise>,
    /// Tax in the table, `None` where the table has no such figure (12, 13, held).
    pub tax: Option<Paise>,
    /// `Ready`, `NotRelevant` (the table is empty), or the worst bucket of the held vouchers.
    pub status: Bucket,
    /// Why the status is not `Ready`, in the engine's words (the first voucher's reason), when a
    /// voucher in this table needs correction.
    pub note: Option<String>,
}

/// GSTR-1's taxable value against GSTR-3B table 3.1(a), from the same books.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaxableAgreement {
    /// Taxable value of the regular invoices in tables 4A, 5 and 7.
    pub gstr1: Paise,
    /// Taxable value of table 3.1(a) of the GSTR-3B working.
    pub gstr3b: Paise,
}

impl TaxableAgreement {
    /// Whether the two figures are equal.
    #[must_use]
    pub fn agrees(&self) -> bool {
        self.gstr1 == self.gstr3b
    }
}

fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

fn line_tax(line: &LineItem) -> Result<Paise, MoneyError> {
    match line.tax {
        ItemTax::Igst(igst) => igst,
        ItemTax::CgstSgst { cgst, sgst } => cgst.checked_add(sgst)?,
    }
    .checked_add(line.cess)
}

#[derive(Default)]
struct Sum {
    taxable: Paise,
    tax: Paise,
}

impl Sum {
    fn lines(&mut self, items: &[LineItem]) -> Result<(), MoneyError> {
        for line in items {
            self.taxable = self.taxable.checked_add(line.taxable)?;
            self.tax = self.tax.checked_add(line_tax(line)?)?;
        }
        Ok(())
    }
}

impl Sum {
    /// One note's lines: taken off for a credit note, added for a debit note.
    fn note_lines(&mut self, kind: NoteKind, items: &[LineItem]) -> Result<(), MoneyError> {
        let mut lines = Sum::default();
        lines.lines(items)?;
        match kind {
            NoteKind::Credit => {
                self.taxable = self.taxable.checked_sub(lines.taxable)?;
                self.tax = self.tax.checked_sub(lines.tax)?;
            }
            NoteKind::Debit => {
                self.taxable = self.taxable.checked_add(lines.taxable)?;
                self.tax = self.tax.checked_add(lines.tax)?;
            }
        }
        Ok(())
    }

    /// Nets the notes on regular, deemed export and B2CL invoices, which are in table 3.1(a); a
    /// note on an SEZ invoice is in 3.1(b), so it is not here.
    fn take_notes(&mut self, r: &Gstr1) -> Result<(), MoneyError> {
        for party in &r.cdnr {
            for note in &party.notes {
                match note.inv_type {
                    // GSTR-3B help: 3.1(a) holds the notes "pertaining to invoices declared in
                    // Tables-4, 5, 6C and 15", and 6C is the deemed exports (read 2026-12-20).
                    B2bInvoiceType::Regular | B2bInvoiceType::DeemedExport => {
                        self.note_lines(note.kind, &note.items)?;
                    }
                    B2bInvoiceType::SezWithPayment | B2bInvoiceType::SezWithoutPayment => {}
                }
            }
        }
        for note in &r.cdnur {
            match note.ur_type {
                CdnurType::B2cl { .. } => self.note_lines(note.kind, &note.items)?,
                CdnurType::ExportWithPayment | CdnurType::ExportWithoutPayment => {}
            }
        }
        Ok(())
    }
}

fn row(
    code: &'static str,
    name: &'static str,
    records: u64,
    sum: Option<Sum>,
    with_tax: bool,
) -> Gstr1Section {
    Gstr1Section {
        code,
        name,
        records,
        taxable: sum.as_ref().map(|s| s.taxable),
        tax: sum.filter(|_| with_tax).map(|s| s.tax),
        status: if records == 0 {
            Bucket::NotRelevant
        } else {
            Bucket::Ready
        },
        note: None,
    }
}

type Rows = Result<Gstr1Section, MoneyError>;

/// Tables 11A and 11B. A table with no row is left out unless an advance entry of the period
/// could not be worked out; that makes both rows show, marked as needing correction, with the
/// first entry's reason on 11A.
fn advance_rows(tables: &AdvanceTables) -> Result<Vec<Gstr1Section>, MoneyError> {
    let stuck = !tables.issues.is_empty();
    let mut out = Vec::new();
    let table =
        |code: &'static str, name: &'static str, rows: &[AdvanceRow], note: Option<String>| {
            let (mut taxable, mut tax) = (Paise::ZERO, Paise::ZERO);
            for r in rows {
                taxable = taxable.checked_add(r.taxable)?;
                tax = tax.checked_add(r.tax.total()?)?;
            }
            Ok::<Gstr1Section, MoneyError>(Gstr1Section {
                code,
                name,
                records: count(rows.len()),
                taxable: Some(taxable),
                tax: Some(tax),
                status: if stuck {
                    Bucket::NeedsCorrection
                } else {
                    Bucket::Ready
                },
                note,
            })
        };
    if stuck || !tables.received.is_empty() {
        let note = tables.issues.first().map(|i| i.reason.clone());
        out.push(table(
            "11A",
            "Tax on advances received",
            &tables.received,
            note,
        )?);
    }
    if stuck || !tables.adjusted.is_empty() {
        out.push(table(
            "11B",
            "Advances adjusted against invoices",
            &tables.adjusted,
            None,
        )?);
    }
    Ok(out)
}

/// Tables 14(a) and 14(b), the supplies made through e-commerce operators (round s99). A table
/// with no row is left out unless a credit note takes a row below zero; both rows then show,
/// marked as needing correction, with the first note's reason on each.
fn ecommerce_rows(tables: &EcoTables) -> Result<Vec<Gstr1Section>, MoneyError> {
    let stuck = !tables.issues.is_empty();
    let table = |code: &'static str, name: &'static str, rows: &[EcoRow]| {
        let (mut taxable, mut tax) = (Paise::ZERO, Paise::ZERO);
        for r in rows {
            taxable = taxable.checked_add(r.net_value)?;
            for part in [r.integrated, r.central, r.state_ut, r.cess] {
                tax = tax.checked_add(part)?;
            }
        }
        Ok::<Gstr1Section, MoneyError>(Gstr1Section {
            code,
            name,
            records: count(rows.len()),
            taxable: Some(taxable),
            tax: Some(tax),
            status: if stuck {
                Bucket::NeedsCorrection
            } else {
                Bucket::Ready
            },
            note: tables.issues.first().map(|i| i.reason.clone()),
        })
    };
    let mut out = Vec::new();
    if stuck || !tables.collects_52.is_empty() {
        out.push(table(
            "14(a)",
            "Supplies through e-commerce operators that collect tax at source",
            &tables.collects_52,
        )?);
    }
    if stuck || !tables.pays_95.is_empty() {
        out.push(table(
            "14(b)",
            "Supplies through e-commerce operators that pay the tax",
            &tables.pays_95,
        )?);
    }
    Ok(out)
}

fn b2b_row(r: &Gstr1) -> Rows {
    let mut sum = Sum::default();
    let mut n = 0_usize;
    for party in &r.b2b {
        for inv in &party.invoices {
            let B2bInvoice { items, .. } = inv;
            sum.lines(items)?;
            n = n.saturating_add(1);
        }
    }
    Ok(row("4A", "B2B invoices", count(n), Some(sum), true))
}

fn b2cl_row(r: &Gstr1) -> Rows {
    let mut sum = Sum::default();
    let mut n = 0_usize;
    for group in &r.b2cl {
        for inv in &group.invoices {
            let B2clInvoice { items, .. } = inv;
            sum.lines(items)?;
            n = n.saturating_add(1);
        }
    }
    let name = "B2C large (inter-state)";
    Ok(row("5", name, count(n), Some(sum), true))
}

fn b2cs_row(r: &Gstr1) -> Rows {
    let mut sum = Sum::default();
    for line in &r.b2cs {
        sum.lines(std::slice::from_ref(&line.line))?;
    }
    let mut section = row("7", "B2C others", count(r.b2cs.len()), Some(sum), true);
    if let Some(why) = b2cs_below_zero(r) {
        section.status = Bucket::NeedsCorrection;
        section.note = Some(why);
    }
    Ok(section)
}

/// Table 9B: one row while the notes are of one kind. With both kinds, a row each: a credit note
/// lowers the tax and a debit note raises it, so one sum of the two would be neither figure.
fn cdn_rows(r: &Gstr1) -> Result<Vec<Gstr1Section>, MoneyError> {
    let of_kind = |kind: NoteKind| {
        let mut sum = Sum::default();
        let mut n = 0_usize;
        let registered = r.cdnr.iter().flat_map(|party| &party.notes);
        for note in registered.filter(|note| note.kind == kind) {
            sum.lines(&note.items)?;
            n = n.saturating_add(1);
        }
        for note in r.cdnur.iter().filter(|note| note.kind == kind) {
            sum.lines(&note.items)?;
            n = n.saturating_add(1);
        }
        Ok::<_, MoneyError>((n, sum))
    };
    let (credits, credit_sum) = of_kind(NoteKind::Credit)?;
    let (debits, debit_sum) = of_kind(NoteKind::Debit)?;
    let both = "Credit and debit notes";
    Ok(match (credits, debits) {
        (_, 0) => vec![row("9B", both, count(credits), Some(credit_sum), true)],
        (0, _) => vec![row("9B", both, count(debits), Some(debit_sum), true)],
        (_, _) => vec![
            row("9B", "Credit notes", count(credits), Some(credit_sum), true),
            row("9B", "Debit notes", count(debits), Some(debit_sum), true),
        ],
    })
}

fn export_row(r: &Gstr1) -> Rows {
    let mut sum = Sum::default();
    let mut n = 0_usize;
    for group in &r.exp {
        for inv in &group.invoices {
            for item in &inv.items {
                sum.taxable = sum.taxable.checked_add(item.taxable)?;
                sum.tax = sum.tax.checked_add(item.igst)?.checked_add(item.cess)?;
            }
            n = n.saturating_add(1);
        }
    }
    Ok(row("6A", "Exports", count(n), Some(sum), true))
}

/// Table 8, before the credit notes on its supplies: their table is not settled, so the first of
/// them holds the row open with its reason (`ledgerly_gst::gstr1`, the `nil_notes` module).
fn nil_row(ret: &Gstr1Return) -> Rows {
    let r = &ret.gstr1;
    let mut sum = Sum::default();
    for line in &r.nil {
        sum.taxable = sum
            .taxable
            .checked_add(line.nil_rated)?
            .checked_add(line.exempt)?
            .checked_add(line.non_gst)?;
    }
    let name = "Nil-rated, exempt and non-GST";
    let mut section = row("8", name, count(r.nil.len()), Some(sum), false);
    if let Some(note) = ret.buckets.iter().find_map(|b| b.untaxed_note.as_ref()) {
        section.status = Bucket::NeedsCorrection;
        section.note = Some(note.reason.clone());
    }
    Ok(section)
}

/// Why the first Table 12 row below zero cannot go in the file, `None` when no row is. The notes of
/// the period are then more than its sales of that code. GSTN's "FAQs and User Manual, Returns
/// Offline Tool" (question 29, in
/// <https://tutorial.gst.gov.in/offlineutilities/returns/gst_offline_tool.zip>, read 2026-12-21):
/// "the Offline tool will not allow any negative values for value, taxable value or tax amounts";
/// and an upload with a negative quantity fails, to be entered on the portal by hand
/// (<https://help.tallysolutions.com/file-gstr-1-using-offline-tool/>, page of 24 November 2026).
pub(crate) fn hsn_below_zero(rows: &[HsnRow]) -> Option<String> {
    let row = rows.iter().find(|r| {
        r.qty.0 < ledgerly_core::Decimal::ZERO
            || [r.value, r.taxable, r.igst, r.cgst, r.sgst, r.cess]
                .iter()
                .any(|p| p.is_negative())
    })?;
    Some(format!(
        "Table 12: the credit notes of this period are more than its sales of HSN {} at {}%, so the row is below zero (quantity {} {}, taxable value {}). The row shown is right, but GSTN's offline tool takes no negative value in a file. Enter this return on the portal by hand from the GSTR-1 screen",
        row.hsn.as_str(),
        row.rate.0.normalize(),
        row.qty.0.normalize(),
        row.uqc,
        row.taxable.to_rupees()
    ))
}

/// Why the first Table 7 row below zero cannot go in the file, `None` when no row is: the form
/// takes the row (`ledgerly_gst::gstr1`, *Rules*), the offline tool does not ([`hsn_below_zero`]).
pub(crate) fn b2cs_below_zero(r: &Gstr1) -> Option<String> {
    let row = r.b2cs.iter().find(|row| {
        let line = &row.line;
        let tax = match line.tax {
            ItemTax::Igst(igst) => igst.is_negative(),
            ItemTax::CgstSgst { cgst, sgst } => cgst.is_negative() || sgst.is_negative(),
        };
        line.taxable.is_negative() || tax || line.cess.is_negative()
    })?;
    Some(format!(
        "Table 7: the credit notes of this period are more than its sales to unregistered persons in {} at {}%, so the row is below zero (taxable value {}). The row shown is right, but GSTN's offline tool takes no negative value in a file. Enter this return on the portal by hand from the GSTR-1 screen",
        row.pos.name(),
        row.line.rate.0.normalize(),
        row.line.taxable.to_rupees()
    ))
}

/// Marks the Table 12 `section` for a row below zero, unless a voucher already holds it.
fn note_below_zero(section: &mut Gstr1Section, rows: &[HsnRow]) {
    if section.status != Bucket::NeedsCorrection
        && let Some(why) = hsn_below_zero(rows)
    {
        section.status = Bucket::NeedsCorrection;
        section.note = Some(why);
    }
}

fn hsn_row(ret: &Gstr1Return) -> Rows {
    let mut sum = Sum::default();
    for line in &ret.gstr1.hsn {
        sum.taxable = sum.taxable.checked_add(line.taxable)?;
    }
    let mut section = row(
        "12",
        "HSN summary",
        count(ret.gstr1.hsn.len()),
        Some(sum),
        false,
    );
    let short = ret.buckets.iter().find(|b| b.table_12_short());
    if let Some(b) = short {
        section.status = Bucket::NeedsCorrection;
        section.note.clone_from(&b.reason);
    }
    note_below_zero(&mut section, &ret.gstr1.hsn);
    Ok(section)
}

/// One tab of Table 12: its HSN rows, `NeedsCorrection` with the first held voucher's reason
/// when a voucher of its recipients is short of an HSN.
fn hsn_tab_row(name: &'static str, rows: &[HsnRow], gaps: &[HsnGap]) -> Rows {
    let mut sum = Sum::default();
    for line in rows {
        sum.taxable = sum.taxable.checked_add(line.taxable)?;
    }
    let mut section = row("12", name, count(rows.len()), Some(sum), false);
    if let Some(gap) = gaps.first() {
        section.status = Bucket::NeedsCorrection;
        section.note = Some(gap.reason.clone());
    }
    note_below_zero(&mut section, rows);
    Ok(section)
}

fn docs_row(ret: &Gstr1Return) -> Gstr1Section {
    let mut docs = 0_u64;
    for series in &ret.gstr1.doc_issue {
        for range in &series.ranges {
            docs = docs.saturating_add(u64::from(range.total));
        }
    }
    let mut section = row("13", "Documents issued", docs, None, false);
    if !ret.table13_notes.is_empty() {
        section.note = Some(ret.table13_notes.join(" "));
    }
    section
}

impl Gstr1Return {
    /// Compares Table 14(b) of this return with table 3.1.1(ii) of `working`: the taxable value
    /// of the sales on which an e-commerce operator pays the tax under CGST Act s.9(5), net of
    /// credit notes. GSTR-3B fills 3.1.1(ii) from Table 14(b) (GSTR-3B help, read 2026-12-20). The
    /// comparison is refused (`Unsupported`) where either side could not be worked out.
    ///
    /// # Errors
    /// [`MoneyError`] when a sum overflows.
    pub fn operator_pays_vs_gstr3b(
        &self,
        working: &ledgerly_gst::gstr3b::Gstr3bWorking,
    ) -> Result<Outcome<TaxableAgreement>, MoneyError> {
        let Outcome::Value(pays) = &working.ecommerce_pays else {
            return Ok(Outcome::unsupported(
                "comparing GSTR-1 Table 14(b) with GSTR-3B table 3.1.1(ii)",
                "table 3.1.1(ii) of the GSTR-3B working could not be worked out",
            ));
        };
        if !self.ecommerce.issues.is_empty() {
            return Ok(Outcome::unsupported(
                "comparing GSTR-1 Table 14(b) with GSTR-3B table 3.1.1(ii)",
                "a credit note takes a row of Table 14 below zero",
            ));
        }
        let mut gstr1 = Paise::ZERO;
        for row in &self.ecommerce.pays_95 {
            gstr1 = gstr1.checked_add(row.net_value)?;
        }
        Ok(Outcome::Value(TaxableAgreement {
            gstr1,
            gstr3b: pays.taxable_value,
        }))
    }

    /// Compares the taxable value of tables 4A, 5 and 7, net of the credit notes of table 9B on
    /// them, with table 3.1(a) of `working`.
    ///
    /// Table 3.1(a) holds the outward taxable supplies other than zero rated, nil rated and
    /// exempted ones, which GSTR-1 reports in 4A, 5 and 7 (regular invoices), less the credit
    /// notes on them: the portal's help fills 3.1(a) from those tables and the notes of table 9
    /// (GSTR-3B help FAQ 6, read 2026-12-20). Table 7 is already net of the notes to unregistered
    /// recipients, so the notes taken off here are the CDNR notes of regular and deemed export
    /// invoices and the CDNUR notes of B2CL invoices. Deemed exports (table 6C) are in 3.1(a), as
    /// the GSTR-3B help has it ("Tables-4, 5, 6C and 15", FAQ 6, read 2026-12-20). The comparison
    /// is refused (`Unsupported`) where the two forms do not line up by construction: SEZ
    /// invoices (zero rated, so 3.1(b) not 3.1(a)). A note on an SEZ or an export supply reduces
    /// 3.1(b) and is not in this comparison.
    ///
    /// # Errors
    /// [`MoneyError`] when a sum overflows.
    pub fn taxable_vs_gstr3b(
        &self,
        working: &ledgerly_gst::gstr3b::Gstr3bWorking,
    ) -> Result<Outcome<TaxableAgreement>, MoneyError> {
        let r = &self.gstr1;
        let mut sum = Sum::default();
        for party in &r.b2b {
            for inv in &party.invoices {
                match inv.inv_type {
                    // Deemed exports are table 6C, which fills 3.1(a) (GSTR-3B help, read
                    // 2026-12-20).
                    B2bInvoiceType::Regular | B2bInvoiceType::DeemedExport => {}
                    B2bInvoiceType::SezWithPayment | B2bInvoiceType::SezWithoutPayment => {
                        return Ok(Outcome::unsupported(
                            "comparing GSTR-1 with GSTR-3B table 3.1(a) when the return has SEZ invoices",
                            "supplies to an SEZ are zero rated, so they belong to table 3.1(b), not 3.1(a)",
                        ));
                    }
                }
                sum.lines(&inv.items)?;
            }
        }
        for group in &r.b2cl {
            for inv in &group.invoices {
                sum.lines(&inv.items)?;
            }
        }
        for line in &r.b2cs {
            sum.lines(std::slice::from_ref(&line.line))?;
        }
        sum.take_notes(r)?;
        // Tables 11A and 11B fill 3.1(a) too: the advance received adds its taxable value, the
        // part set against an invoice (whose own value is above) takes it off again.
        for adv in &self.advances.received {
            sum.taxable = sum.taxable.checked_add(adv.taxable)?;
        }
        for adv in &self.advances.adjusted {
            sum.taxable = sum.taxable.checked_sub(adv.taxable)?;
        }
        Ok(Outcome::Value(TaxableAgreement {
            gstr1: sum.taxable,
            gstr3b: working.outward_taxable_value,
        }))
    }

    /// The section table of this return, in the form's order.
    ///
    /// # Errors
    /// [`MoneyError`] when a sum overflows.
    pub fn sections(&self) -> Result<Vec<Gstr1Section>, MoneyError> {
        let r = &self.gstr1;
        let mut out = vec![b2b_row(r)?, b2cl_row(r)?, b2cs_row(r)?];
        out.extend(cdn_rows(r)?);
        if !r.exp.is_empty() {
            out.push(export_row(r)?);
        }
        if !r.nil.is_empty() || self.buckets.iter().any(|b| b.untaxed_note.is_some()) {
            out.push(nil_row(self)?);
        }
        out.extend(advance_rows(&self.advances)?);
        out.extend(ecommerce_rows(&self.ecommerce)?);
        out.push(hsn_row(self)?);
        out.push(docs_row(self));
        out.extend(self.held_row());
        Ok(out)
    }

    /// As [`Gstr1Return::sections`], with Table 12 as its two tabs, "B2B Supplies" and "B2C
    /// Supplies", when `split` is a value (the engine's `build_gstr1_hsn_split`, from the May
    /// 2025 return period). Otherwise the one Table 12 row of [`Gstr1Return::sections`].
    ///
    /// # Errors
    /// [`MoneyError`] when a sum overflows.
    pub fn sections_with_hsn_split(
        &self,
        split: &Outcome<HsnSplit>,
    ) -> Result<Vec<Gstr1Section>, MoneyError> {
        let mut out = self.sections()?;
        let Outcome::Value(split) = split else {
            return Ok(out);
        };
        let Some(at) = out.iter().position(|s| s.code == "12") else {
            return Ok(out);
        };
        let tabs = [
            hsn_tab_row("HSN summary, B2B supplies", &split.b2b, &split.b2b_gaps)?,
            hsn_tab_row("HSN summary, B2C supplies", &split.b2c, &split.b2c_gaps)?,
        ];
        out.splice(at..=at, tabs);
        Ok(out)
    }

    /// The last row: the vouchers held back, with the worst status among them.
    fn held_row(&self) -> Option<Gstr1Section> {
        let held: Vec<Bucket> = self
            .buckets
            .iter()
            .filter(|b| !b.in_tables)
            .map(|b| b.bucket)
            .filter(|b| matches!(b, Bucket::NeedsCorrection | Bucket::Mismatch))
            .collect();
        if held.is_empty() {
            return None;
        }
        let status = if held.contains(&Bucket::NeedsCorrection) {
            Bucket::NeedsCorrection
        } else {
            Bucket::Mismatch
        };
        Some(Gstr1Section {
            code: "held",
            name: "Vouchers held back",
            records: count(held.len()),
            taxable: None,
            tax: None,
            status,
            note: None,
        })
    }
}
