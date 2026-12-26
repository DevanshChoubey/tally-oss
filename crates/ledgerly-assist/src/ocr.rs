//! Reading bills and invoices. **Card A3** implements this module.
//!
//! Frozen interface (plan card A3):
//!
//! ```text
//! pub fn ocr_to_draft(ocr: &OcrOutput, masters: &Masters) -> Result<VoucherDraft, AssistError>;
//! ```
//!
//! An OCR engine (`PaddleOCR` or Tesseract, spec 6.8) turns a bill image into text lines with a
//! bounding box and a confidence each. That output is [`OcrOutput`]. This module reads it into a
//! [`VoucherDraft`]: a purchase bill from a supplier. It is a transcription step, not a
//! computation (rule A10):
//!
//! - Every value is a [`Transcribed`] value with the document hash, page and the bounding box of
//!   the OCR line it came from, and that line's confidence. A value read with low confidence is
//!   kept with its confidence; the validator blanks it against the caller's threshold.
//! - No number is derived. The document total and the document tax are only ever the figures
//!   printed on the bill (`Total`, `Total Tax`); a tax total is never the sum of the tax lines.
//!   The validator recomputes the figures through the engine and blocks a mismatch.
//! - A GSTIN that fails its format or check character is **rejected**: the draft carries no
//!   supplier GSTIN and [`OcrReading::rejected`] says why. Nothing is auto-corrected (rule A1), so
//!   an OCR confusion such as `O` for `0` is rejected, not repaired.
//! - Ledger and party ids are never invented. They are resolved against the masters only when
//!   exactly one ledger fits; a name with no match goes to `create_ledgers`, and an ambiguous one
//!   is left unresolved for the person to choose.
//!
//! # Layout the reader understands
//!
//! The boxes are put into rows first, allowing for a slight tilt (`layout.rs`). A label (`labels.rs`,
//! after rule 46 of the CGST Rules) takes the text after it, else the text to its right on the
//! row, else the text under it (`fields.rs`). Item rows and the tax summary are read under a
//! heading row whose columns are known (`table.rs`).
//!
//! - Two different values for one field are **rejected as ambiguous**; the reader neither picks
//!   one nor adds them up. The tax heads of a bill with several rates come from the total row its
//!   tax table prints, or are left out.
//! - A bare `Total` is the bill's total only when no charge, round-off or first tax line comes
//!   after it.
//! - The block under `Bill to`, `Ship to`, `Consignee` or `Buyer` is never the supplier, and
//!   neither is the company's own GSTIN ([`read_bill_for`]).
//! - With no label, the supplier's name is the first line of the heading, only when no other line
//!   there could be one; it always waits for the person (`supplier.rs`).
//! - Dates are day first (`15/03/2026`, `15-03-2026`, `15.03.2026`, `15 Mar 2026`). A two-digit
//!   year or an impossible date is rejected.
//! - Amounts are rupees with at most two decimals, optional `Rs`, `Rs.`, `INR` or the rupee sign,
//!   and commas only in valid Indian or Western grouping. Anything else is rejected, never
//!   rounded.
//! - Every item row with a figure is counted ([`ItemRows`]). Quantity times rate is compared with
//!   the amount printed only to send a row that does not fit to the person.
//! - A credit note, debit note, proforma invoice, quotation or estimate is
//!   [`AssistError::Unsupported`].

use ledgerly_core::{Date, DrCr, Gstin, LedgerId, Paise, Qty, Rate, Unsupported};
use ledgerly_model::{BaseVoucherKind, Masters};
use serde::{Deserialize, Serialize};

use crate::proposal::{DraftItem, DraftLine, SourceRef, Transcribed, VoucherDraft};
use crate::seam::AssistError;

mod agree;
mod columns;
mod dates;
mod fields;
mod item;
mod label_words;
mod labels;
mod layout;
mod place;
mod resolve;
mod rows;
mod supplier;
mod table;
mod unread;
mod values;

pub use place::state_of;

use fields::{Fields, HEADS, HeadRead};
use item::Cell;
use labels::labels_in;
use layout::Layout;
use resolve::{TaxMatch, add_unique, resolve_item, resolve_party, resolve_tax};
use table::{Tables, read_tables};
use values::commas_for_points;

/// One line of text found by an OCR engine, with where it was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcrLine {
    /// Page (1-based).
    pub page: u32,
    /// The recognised text.
    pub text: String,
    /// Bounding box `[x, y, width, height]` in pixels.
    pub bbox: [u32; 4],
    /// The engine's confidence in per-mille (0..=1000).
    pub confidence_permille: u16,
    /// How far the line leans, in thousandths: positive when its right end is lower. `None` when
    /// the engine does not say, as for lines recorded before round s112.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilt_permille: Option<i32>,
}

/// What an OCR engine returned for one document. Recorded outputs of this shape are the test
/// fixtures; the engine itself sits behind the `Proposer` seam.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcrOutput {
    /// SHA-256 of the document, hex.
    pub doc_hash: String,
    /// Recognised lines, in any order.
    pub lines: Vec<OcrLine>,
}

/// A field that was found on the document but not used, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedField {
    /// Which field of the draft it would have filled, such as `supplier_gstin`.
    pub field: String,
    /// The text on the document.
    pub text: String,
    /// Why it was not used.
    pub reason: String,
}

/// The draft read from a document, with what was rejected on the way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrReading {
    /// The draft to review. Fields that were rejected are absent from it.
    pub draft: VoucherDraft,
    /// Fields found but rejected, in the order they were read, then the item rows with a figure
    /// that was not read.
    pub rejected: Vec<RejectedField>,
    /// How many item rows were seen and read. `None` when no item table was found.
    pub item_rows: Option<ItemRows>,
}

/// The count of a bill's item rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemRows {
    /// Rows the reader saw in the item tables.
    pub seen: u32,
    /// Rows of which every printed cell was read.
    pub read: u32,
}

/// Reads OCR output into a purchase-bill draft, discarding the list of rejected fields. Use
/// [`read_bill`] when the rejections must be shown.
///
/// # Errors
/// [`AssistError::Output`] when the OCR output is malformed (no text, no document hash, or a
/// confidence above 1000 per-mille); [`AssistError::Unsupported`] for a document that is not a
/// tax invoice from a supplier (credit note, debit note, proforma, quotation, estimate).
pub fn ocr_to_draft(ocr: &OcrOutput, masters: &Masters) -> Result<VoucherDraft, AssistError> {
    read_bill(ocr, masters).map(|reading| reading.draft)
}

/// Reads OCR output into a purchase-bill draft and reports every rejected field. Without the
/// company's own GSTINs, a bill that prints only the buyer's GSTIN outside a buyer's block cannot
/// be told from one that prints the supplier's: use [`read_bill_for`] where they are known.
///
/// # Errors
/// As [`ocr_to_draft`].
pub fn read_bill(ocr: &OcrOutput, masters: &Masters) -> Result<OcrReading, AssistError> {
    read_bill_for(ocr, masters, &[])
}

/// Reads OCR output into a purchase-bill draft, knowing the company's own GSTINs: on a purchase
/// they are the buyer's, wherever they are printed, and never the supplier's. Without today's date a
/// two-digit year is refused: use [`read_bill_on`] where the date is known.
///
/// # Errors
/// As [`ocr_to_draft`].
pub fn read_bill_for(
    ocr: &OcrOutput,
    masters: &Masters,
    own: &[Gstin],
) -> Result<OcrReading, AssistError> {
    read_bill_on(ocr, masters, own, None)
}

/// As [`read_bill_for`], knowing today's date, which the caller gives (the reader has no clock). A
/// date with a two-digit year is then read when it falls between the start of GST and today, and
/// waits for the person; a date after today waits too, with the reason.
///
/// # Errors
/// As [`ocr_to_draft`].
pub fn read_bill_on(
    ocr: &OcrOutput,
    masters: &Masters,
    own: &[Gstin],
    today: Option<Date>,
) -> Result<OcrReading, AssistError> {
    check_output(ocr)?;
    let lines: Vec<OcrLine> = ocr.lines.iter().map(as_printed).collect();
    let layout = Layout::new(&lines);
    let labels: Vec<_> = layout.segments.iter().map(|s| labels_in(&s.text)).collect();
    let tables = read_tables(&layout, &labels);
    let mut fields = Fields::new(&layout, &labels, &tables, own);
    let page = Page {
        doc_hash: &ocr.doc_hash,
    };

    let invoice_number = page.read(settled(fields.invoice_number()));
    let mut date = fields.date(today);
    let gstin = fields.supplier_gstin();
    let mut place = fields.place_of_supply();
    let mut taxable = fields.taxable();
    let (mut document_total, mut document_tax) = (fields.document_total(), fields.document_tax());
    let mut round_off = fields.round_off();
    fields.report_adjustments();
    let mut taxes = fields.heads(in_union_territory(gstin.as_ref()));
    // Last: the heading's name is what is left once the values are taken.
    let party_name = page.read(settled(fields.supplier_name()));

    let mut rejected = std::mem::take(&mut fields.rejected);
    rejected.extend(unsure(&layout));
    agree::check(
        &mut agree::Read {
            date: &mut date,
            gstin: &gstin,
            place: &mut place,
            taxable: &mut taxable,
            heads: &mut taxes,
            tax: &mut document_tax,
            round_off: &mut round_off,
            total: &mut document_total,
            largest_row: tables.largest_row(),
        },
        &mut rejected,
    );
    let (date, supplier_gstin) = (page.read(date), page.read(gstin));
    let (place_of_supply, round_off) = (page.read(place), page.read(round_off));
    let taxable = page.read(taxable);
    let (document_total, document_tax) = (page.read(document_total), page.read(document_tax));
    let mut create_ledgers = Vec::new();
    let party = resolve_party(
        masters,
        party_name.as_ref(),
        supplier_gstin.as_ref(),
        &mut rejected,
        &mut create_ledgers,
    );
    let mut lines: Vec<DraftLine> = taxable.map(taxable_line).into_iter().collect();
    lines.extend(page.tax_lines(masters, taxes, &mut create_ledgers));
    lines.extend(party_line(
        masters,
        party,
        party_name.as_ref(),
        supplier_gstin.as_ref(),
        document_total.as_ref(),
    ));
    let invoice_number_text = invoice_number.as_ref().map(|n| n.value.clone());
    let (items, item_rows) = page.items(masters, tables, &mut rejected);
    let draft = VoucherDraft {
        kind: BaseVoucherKind::Purchase,
        date,
        party_name,
        party,
        invoice_number,
        supplier_gstin,
        lines,
        items,
        document_total,
        document_tax,
        create_ledgers,
        narration: narration(invoice_number_text.as_deref()),
        place_of_supply,
        round_off,
        item_rows_seen: item_rows.map(|r| r.seen),
    };
    Ok(OcrReading {
        draft,
        rejected,
        item_rows,
    })
}

/// What is said of each page whose rows could not be told.
fn unsure(layout: &Layout) -> Vec<RejectedField> {
    layout
        .unsure_pages
        .iter()
        .map(|page| RejectedField {
            field: format!("page {page}"),
            text: String::new(),
            reason: "how far the page leans cannot be told, so the amounts that stand apart from \
                     their labels and the item rows were not read"
                .to_owned(),
        })
        .collect()
}

fn narration(number: Option<&str>) -> String {
    number.map_or_else(
        || "Purchase bill".to_owned(),
        |n| format!("Purchase bill {n}"),
    )
}

/// The credit line of the supplier for the bill's total. A supplier known by the GSTIN alone takes
/// the ledger's own name.
fn party_line(
    masters: &Masters,
    party: Option<LedgerId>,
    name: Option<&Transcribed<String>>,
    gstin: Option<&Transcribed<String>>,
    total: Option<&Transcribed<Paise>>,
) -> Option<DraftLine> {
    let ledger_name = match name {
        Some(name) => name.clone(),
        None => Transcribed {
            value: masters.ledgers.get(&party?)?.name.clone(),
            ..gstin?.clone()
        },
    };
    Some(DraftLine {
        ledger_name,
        ledger: party,
        side: DrCr::Cr,
        amount: total?.clone(),
    })
}

/// A line with the thousands commas an OCR engine takes for full stops put back
/// ([`commas_for_points`]), when the line waits for the person anyway.
fn as_printed(line: &OcrLine) -> OcrLine {
    let mut line = line.clone();
    if line.confidence_permille == crate::review::NEEDS_REVIEW_PERMILLE {
        line.text = commas_for_points(&line.text);
    }
    line
}

/// Whether the supplier's State levies Union territory tax in place of State tax, when its GSTIN
/// was read.
fn in_union_territory(gstin: Option<&Cell<String>>) -> Option<bool> {
    let state = Gstin::parse(&gstin?.value).ok()?.state()?;
    Some(state.is_utgst_territory())
}

/// A value nothing else on the bill can bear out: read by its place alone, it waits for the person.
fn settled<T>(mut cell: Option<Cell<T>>) -> Option<Cell<T>> {
    if let Some(cell) = &mut cell {
        cell.place.settle();
    }
    cell
}

/// The document the values are from.
struct Page<'a> {
    doc_hash: &'a str,
}

impl Page<'_> {
    fn read<T>(&self, cell: Option<Cell<T>>) -> Option<Transcribed<T>> {
        cell.map(|c| Transcribed {
            value: c.value,
            source: SourceRef::Document {
                doc_hash: self.doc_hash.to_owned(),
                page: c.place.page,
                bbox: c.place.bbox,
            },
            confidence_permille: c.place.confidence,
        })
    }

    /// The item rows as draft items, with a report of every row not read whole.
    fn items(
        &self,
        masters: &Masters,
        tables: Tables,
        rejected: &mut Vec<RejectedField>,
    ) -> (Vec<DraftItem>, Option<ItemRows>) {
        if !tables.found {
            return (Vec::new(), None);
        }
        let mut items = Vec::new();
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let seen = count(tables.items.len().saturating_add(tables.unread));
        let unread = count(tables.unread);
        let passed_over = tables.passed_over;
        let mut whole = 0;
        for (n, row) in tables.items.into_iter().enumerate() {
            if row.problems.is_empty() {
                whole += 1;
            } else {
                rejected.push(RejectedField {
                    field: format!("item row {}", n + 1),
                    text: row.text,
                    reason: row.problems.join("; "),
                });
            }
            let Some(name) = self.read(row.name) else {
                continue;
            };
            items.push(DraftItem {
                stock_item: resolve_item(masters, &name.value),
                name,
                qty: self.read(row.quantity).map(|t| t.map(Qty)),
                rate: self.read(row.rate).map(|t| t.map(Rate)),
                amount: self.read(row.amount),
                hsn: self.read(row.hsn),
                unit: self.read(row.unit),
                gst_rate: self.read(row.gst_rate).map(|t| t.map(Rate)),
                discount: self.read(row.discount),
            });
        }
        if passed_over || whole != seen - unread {
            rejected.push(RejectedField {
                field: "items".to_owned(),
                text: String::new(),
                reason: format!("{seen} item rows seen, {whole} read whole"),
            });
        }
        (items, Some(ItemRows { seen, read: whole }))
    }

    /// Debit lines for the tax heads read, each on the one tax ledger that fits. A head with no
    /// ledger at all is suggested for creation.
    fn tax_lines(
        &self,
        masters: &Masters,
        taxes: Vec<HeadRead>,
        create_ledgers: &mut Vec<String>,
    ) -> Vec<DraftLine> {
        let mut lines = Vec::new();
        for tax in taxes {
            let ledger = match resolve_tax(masters, tax.kind, tax.rate) {
                TaxMatch::One(id) => Some(id),
                TaxMatch::Ambiguous => None,
                TaxMatch::NoMatch => {
                    add_unique(create_ledgers, create_name(&tax));
                    None
                }
            };
            if let (Some(ledger_name), Some(amount)) =
                (self.read(Some(tax.name)), self.read(Some(tax.amount)))
            {
                lines.push(DraftLine {
                    ledger_name,
                    ledger,
                    side: DrCr::Dr,
                    amount,
                });
            }
        }
        lines
    }
}

/// The name suggested when no tax ledger exists: the head, with the rate when it was read.
fn create_name(tax: &HeadRead) -> String {
    let label = HEADS
        .iter()
        .find(|(kind, _, _)| *kind == tax.kind)
        .map_or("GST", |(_, _, label)| *label);
    match tax.rate {
        Some(rate) => format!("{label} @ {}%", rate.normalize()),
        None => label.to_owned(),
    }
}

/// The debit line for the taxable value. Its ledger is left for the person to choose: nothing on
/// the bill says which purchase ledger it belongs to.
fn taxable_line(amount: Transcribed<Paise>) -> DraftLine {
    DraftLine {
        ledger_name: Transcribed {
            value: "Taxable Value".to_owned(),
            source: amount.source.clone(),
            confidence_permille: amount.confidence_permille,
        },
        ledger: None,
        side: DrCr::Dr,
        amount,
    }
}

// ---------------------------------------------------------------------------------------------
// Checking the OCR output
// ---------------------------------------------------------------------------------------------

/// Document headings that mean the document is not a supplier's tax invoice.
const UNSUPPORTED_HEADINGS: [&str; 5] = [
    "credit note",
    "debit note",
    "proforma",
    "quotation",
    "estimate",
];

/// `lower` starts with `word` and the word ends there (not in the middle of a longer word).
fn starts_with_word(lower: &str, word: &str) -> bool {
    lower.starts_with(word)
        && lower
            .get(word.len()..)
            .and_then(|rest| rest.chars().next())
            .is_none_or(|c| !c.is_alphanumeric())
}

/// The most pieces of text read. A full page has about two hundred.
const MAX_LINES: usize = 5_000;

fn check_output(ocr: &OcrOutput) -> Result<(), AssistError> {
    if ocr.doc_hash.trim().is_empty() {
        return Err(output_error("the OCR output has no document hash"));
    }
    if ocr.lines.iter().all(|l| l.text.trim().is_empty()) {
        return Err(output_error("the OCR engine found no text on the document"));
    }
    if ocr.lines.len() > MAX_LINES {
        return Err(AssistError::Unsupported(Unsupported {
            what: "reading this bill".to_owned(),
            reason: format!(
                "it has more than {MAX_LINES} pieces of text; enter it in the voucher form"
            ),
        }));
    }
    if let Some(bad) = ocr.lines.iter().find(|l| l.confidence_permille > 1000) {
        return Err(output_error(format!(
            "an OCR line has confidence {} per-mille, above 1000",
            bad.confidence_permille
        )));
    }
    for line in &ocr.lines {
        let lower = line.text.trim().to_ascii_lowercase();
        if let Some(heading) = UNSUPPORTED_HEADINGS
            .iter()
            .find(|h| starts_with_word(&lower, h))
        {
            return Err(AssistError::Unsupported(Unsupported {
                what: format!("reading a document headed '{heading}'"),
                reason: "only a supplier's tax invoice is read into a purchase draft; enter this \
                         document in the voucher form"
                    .to_owned(),
            }));
        }
    }
    Ok(())
}

fn output_error(reason: impl Into<String>) -> AssistError {
    AssistError::Output {
        reason: reason.into(),
    }
}

/// The text after the label a line starts with, when it starts with one the reader knows (the
/// cloud bill read checks that every word after it was printed on the bill).
pub(crate) fn label_tail(text: &str) -> Option<&str> {
    let label = labels_in(text).into_iter().next()?;
    let at = text.find(label.printed)?;
    text.get(at..)?.strip_prefix(label.printed)
}
