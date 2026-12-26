//! GSTR-1 builder with exception buckets. **Card G8** implements this module.
//!
//! Frozen interface (plan card G8):
//!
//! ```text
//! pub enum Bucket { Ready, NotRelevant, Mismatch, NeedsCorrection }
//! pub struct BucketedVoucher { pub voucher: VoucherId, pub bucket: Bucket, pub reason: Option<String> }
//! pub fn build_gstr1(books: &Books, gstin: &Gstin, period: Period, pack: &RulePack) -> Result<Outcome<(Gstr1, Vec<BucketedVoucher>)>, GstError>;
//! ```
//!
//! # What is built
//!
//! Every voucher whose time of supply (its supply date, else its voucher date) falls inside
//! `period` gets exactly one [`BucketedVoucher`]; vouchers outside it are not part of this return
//! and get none. The same date selects the period in GSTR-3B (card G10) for sales. A voucher whose
//! time of supply cannot be decided is placed by its voucher date and listed as `NeedsCorrection`. The return holds Table 4 (B2B), 5
//! (B2CL), 6A (exports), 6B and 6C (SEZ supplies and deemed exports, as B2B rows of their
//! invoice type), 7 (B2CS, net of
//! credit notes), 8 (nil, exempt, non-GST), 9B (CDNR, and
//! CDNUR for notes on B2CL invoices and on exports), 12 (HSN) and 13 (documents issued).
//!
//! # E-commerce operators (round s99)
//!
//! A sale that names an e-commerce operator ([`ledgerly_model::EcommerceSupply`]) and the
//! operator's section: under section 52 it stays in its own table and Table 14(a) summarises it by
//! operator; under section 9(5) the operator pays the tax, so the sale is in Table 14(b) alone and
//! leaves Tables 4, 5, 7, 8 and 12 (not Table 13). See the `ecommerce` module for the sources
//! and for what is refused. A company with no sale through an operator gets the return it got
//! before.
//!
//! # Buckets
//!
//! * [`Bucket::Ready`]: the voucher's figures are in the return.
//! * [`Bucket::NeedsCorrection`] with `in_tables`: an item has no HSN/SAC or unit quantity code.
//!   The invoice stays in Tables 4, 5, 7, 8, 9B and 13 and is left out of Table 12 only.
//! * [`Bucket::NotRelevant`]: the voucher is not a GSTR-1 document: purchases and debit notes
//!   (inward), payments, journals, orders and stock vouchers, receipts with no advance, optional
//!   vouchers (memoranda) and cancelled vouchers (a cancelled sales voucher still counts as
//!   cancelled in Table 13). A debit note, journal, receipt, payment or contra that posts what
//!   looks like an outward supply is `NeedsCorrection` instead, never left out in silence (round
//!   s110, module `stray_outward`).
//! * [`Bucket::Mismatch`]: the books disagree with themselves. Either the tax stored on the
//!   voucher (`Voucher::gst`) differs from the tax recomputed by [`compute_voucher_tax`], or the
//!   rate-wise rows (each rate rounded to the paisa, [`rounded_shares`]) do not add up to the voucher's head totals.
//!   Books hold no portal data, so there is no comparison with the portal here.
//! * [`Bucket::NeedsCorrection`]: the voucher cannot be placed until the user fixes data (no
//!   number, a number over 16 characters, a registered party with no GSTIN, no HSN, no unit
//!   quantity code, a duplicate document number) **or** a rule is `Unsupported` (the reason then
//!   starts with `unsupported:` and names the rule). Nothing is guessed; the voucher is left out
//!   of the return and listed here, so the return is complete only when every in-period voucher
//!   is `Ready` or `NotRelevant`.
//!
//! # Rules
//!
//! * A sales voucher is a B2B invoice (registered recipient, GSTIN required), or for an
//!   unregistered or unknown recipient a B2CL invoice (inter-state and invoice value strictly
//!   above the pack's threshold) or a B2CS contribution. The invoice value is the taxable value
//!   plus the rounded tax heads plus the round-off line of the voucher's [`GstBreakup`].
//! * A sale whose party is Cash or a bank ledger is a cash sale to an unregistered recipient (round
//!   s110). Its place of supply must be on the voucher, as on every sale. One whose source names a
//!   registered buyer is `NeedsCorrection` ([`ledgerly_model::cash_buyer`]).
//! * Intra-state versus inter-state is the voucher's [`TaxHeads`], not a second opinion.
//! * Rate-wise rows are the taxable lines of the voucher grouped by rate; the **unrounded** line
//!   tax of a rate is summed and rounded half away from zero to the paisa once per rate and head.
//!   Union-territory tax goes in the state-tax column. B2CS rows add the per-voucher rate rows of
//!   all vouchers with the same place of supply, intra/inter flag and rate.
//! * Table 8 takes exempt, nil-rated and non-GST lines by inter/intra and registered/not.
//! * A credit note to a registered recipient is a CDNR note. A credit note to an unregistered
//!   recipient goes where its original invoice went. Table 7 is "Taxable supplies (Net of debit
//!   notes and credit notes) to unregistered persons other than the supplies covered in Table 5",
//!   and Table 9 holds the notes on Tables 4, 5 and 6 (GST Council flyer "Statement of Outward
//!   Supplies (GSTR-1) in GST", chapter 33,
//!   <https://gstcouncil.gov.in/sites/default/files/e-version-gst-flyers/51_GST_Flyer_Chapter33.pdf>,
//!   read 2026-11-28). The CDNUR type of a B2C large invoice is B2CL, whose place of supply "will
//!   be inter-state always" (GSTN manual "Creation of Outward Supplies Return in GSTR-1", Table 9B
//!   Unregistered, read 2026-11-28). So:
//!   * an intra-State note reduces the Table 7 row of its place and rate (B2CL is inter-State
//!     only, so its invoice was B2CS);
//!   * an inter-State note is placed by its original invoice: the sales voucher of the same
//!     party, not cancelled, numbered as the note's reference and, when the note has a reference
//!     date, dated on it. That invoice is placed by the rules of its own date (the B2CL threshold
//!     has changed over time). A B2CL invoice makes the note a CDNUR note of type B2CL with the
//!     invoice's place of supply; a B2CS invoice makes it a Table 7 reduction. No reference, no
//!     match, several matches, an invoice that is itself not placed, an invoice in another table,
//!     or a place of supply or tax heads that differ from the invoice's are `NeedsCorrection`.
//!   * A Table 7 row that credit notes take below zero is given as it is (round s111). FORM
//!     GSTR-1's instructions: "Negative value can be mentioned in this table, if required"
//!     (instruction 12(ii), CGST Rules Part B, <https://cbic-gst.gov.in/pdf/CGST-Rules-2017-Part-B-Forms.pdf>);
//!     since Notification 26/2022-Central Tax "Values shall be net of credit and debit notes"
//!     (<https://cbic-gst.gov.in/pdf/central-tax/ct26-2022.pdf>), and GSTR-3B is filled from the
//!     tables of GSTR-1 with "Net negative values" taken as zero there (GSTN advisory,
//!     <https://tutorial.gst.gov.in/downloads/news/auto_population_of_details_in_gstr3b_5122020.pdf>);
//!     all read 2026-12-25.
//!   * The exempt, nil-rated and non-GST lines of a credit note are put in no table, because the
//!     official texts disagree on Table 8 or Table 9B (round s111, the `nil_notes` module): the note
//!     is `NeedsCorrection` (`unsupported:`) and [`BucketedVoucher::untaxed_note`] has their value.
//!     Its taxable lines go where the rules above send them.
//! * A note to a UIN holder is a CDNR note under the UIN (round s111): the page "Credit / Debit
//!   Notes (Registered) - Add Note" has the field "Receiver GSTIN/UIN" and says what happens "On
//!   entering UIN number in Recipient GSTIN/UIN field" (the same manual, sections 6.3 and 6.8,
//!   read 2026-12-25), as Table 4A holds the sale.
//! * A credit note on a supply to an SEZ or on an export (round s82) is placed by the invoice it
//!   corrects, found as above through the note's reference. The GSTN manual's Table 9B (read
//!   2026-12-20, <https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm>)
//!   gives a CDNR note the checkboxes "Deemed Exports", "SEZ Supplies with payment" and "SEZ
//!   supplies without payment" (section 6.4), and a CDNUR note the Type B2CL, "exports without
//!   payment" or "exports with payment" (section 7.4), with no place of supply for an export
//!   type (section 7.9). So a note on an SEZ supply is a CDNR note whose invoice type is the
//!   invoice's, and a note on an export is a CDNUR note of export type with or without payment.
//!   The with-payment or LUT nature is the invoice's, not the party's: the note's own supply
//!   option must say the same, and the invoice must be in Table 6A or 6B, or the note is
//!   `NeedsCorrection` with a reason that says what to enter. Its taxable value and IGST are
//!   the note's own, and Table 12 nets them like those of any credit note. A debit note raised
//!   on a customer is the `debit` module's; any other debit note is an inward document here.
//! * HSN rows (Table 12) are summed per HSN, unit quantity code and rate, over **all** outward
//!   lines (taxable and not). Services (SAC) report `NA` and a zero quantity. The tax of a row is
//!   the sum of unrounded line tax rounded once. Credit notes reduce the rows, and debit notes on
//!   a customer add to them, as the rule pack says (`gstr1.hsn_credit_notes`, parameter
//!   `treatment` = `net` or `exclude`; its sources are in the pack); with no verified entry a
//!   note is `NeedsCorrection` (`unsupported:`). A row can so be below zero; it is given as it
//!   is, and the JSON is refused with it. [`Gstr1`] holds one
//!   combined Table 12; [`build_gstr1_hsn_split`] gives the B2B and B2C tabs the portal has
//!   from the May 2025 return period, which the GSTR-1 JSON writes as `hsn_b2b` and `hsn_b2c`.
//! * Table 13 lists each run of consecutive numbers (same prefix, numeric tail one apart) of
//!   invoices and of credit notes, with the cancelled ones counted. A gap starts a new run; the
//!   builder never invents a document. Receipt-voucher series are not summarised. The recipient's
//!   invoices (2) and payment vouchers (7) of reverse-charge purchases are passed in by the
//!   caller ([`build_gstr1_with_documents`]; the engine reads no settings): each is counted in
//!   the period of its date of issue, and a withdrawn one counts in the total and as cancelled.
//!   Delivery challans (9 to 12) are passed in the same way (round s94): the caller counts the
//!   delivery notes that record what the goods move for, each in its row. Debit notes (4),
//!   revised invoices (3), receipt vouchers (6) and refund vouchers (8) are not summarised: a
//!   debit note voucher is the purchase-side document here.
//!
//! # Pack entries read
//!
//! * `gstr1.b2cl_threshold`, parameter `invoice_value_rupees` (research 04-gst section 2.5: Rs 1
//!   lakh from 1 Aug 2024, N.12/2024-CT, tag `[V]`). Missing: inter-state sales to unregistered
//!   recipients are `NeedsCorrection`.
//! * `gstr1.hsn_credit_notes`, parameter `treatment`. Missing: notes are `NeedsCorrection`.
//!
//! # Not built (`unsupported:` per voucher)
//!
//! Outward supplies under reverse charge and services to a recipient outside India whose
//! voucher does not state the s.13 place of supply outside India (the tax computation refuses
//! them; an export of services that does is a 6A row with no shipping bill), advances
//! (Tables 11A and 11B are worked out by [`crate::advance_book`] and shown on the screen, but
//! have no file layout, so [`build_gstr1`] refuses a period that has them), the file layout of
//! Table 14 (no source read gives its keys, so [`build_gstr1`] refuses a period that has sales
//! through an e-commerce operator; [`ecommerce_tables`] works the table out for the screen),
//! Tables 15 and 15A (the operator's own side), amendments, and the time-of-supply rules of card G12 beyond the voucher's
//! own `supply_date` (the same date rule as [`compute_voucher_tax`] is used, because it demands
//! the rule set of exactly that date).

use std::collections::BTreeMap;

use ledgerly_core::{
    Date, Decimal, Gstin, Hsn, MoneyError, Outcome, Paise, Period, Qty, Rate, RoundingRule,
    StateCode, Uin, Unsupported, VoucherId, round_rupees_to_paise,
};
use ledgerly_gst_formats::gstr1::{
    B2bInvoice, B2bInvoiceType, B2bParty, B2clGroup, B2clInvoice, B2csKind, B2csRow, CdnrNote,
    CdnrParty, CdnurNote, CdnurType, DocIssue, DocRange, DocType, ExpGroup, ExpInvoice, ExpItem,
    Gstr1, HsnRow, ItemTax, LineItem, NilRow, NilSupplyKind, NoteKind, RecipientId,
};
use ledgerly_model::cash_buyer::registered_buyer_note;
use ledgerly_model::{
    BaseVoucherKind, BillRefKind, Books, EcommerceSection, RegistrationType, Voucher, VoucherStatus,
};

use crate::GstError;
use crate::advance_book::{AdvanceTables, advance_tables};
use crate::classify::{
    EXPORT_PORT_CODE_KEY, EXPORT_SHIPPING_BILL_DATE_KEY, EXPORT_SHIPPING_BILL_NO_KEY, SupplyKind,
    classify_line,
};
use crate::compute::{
    GstBreakup, LineSource, LineTax, TaxHeads, compute_voucher_tax, rounded_shares,
};
use crate::own_transfers::books_for_return;
use crate::pack::{RulePack, RuleSet};
use crate::stray_outward::{is_money_ledger, stray_outward};
use crate::voucher_label::registration_not_set;

/// Pack entry id of the B2CL invoice-value threshold (parameter `invoice_value_rupees`).
pub const B2CL_THRESHOLD_ID: &str = "gstr1.b2cl_threshold";

/// Pack entry id of the treatment of credit notes, and debit notes on a customer, in the HSN summary (parameter `treatment`,
/// `net` or `exclude`).
pub const HSN_CREDIT_NOTES_ID: &str = "gstr1.hsn_credit_notes";

/// Where a voucher stands for this return.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bucket {
    /// The voucher's figures are in the return.
    Ready,
    /// The voucher is not a GSTR-1 document.
    NotRelevant,
    /// The books disagree with themselves about this voucher.
    Mismatch,
    /// The voucher is left out until the user fixes data, or because a rule is unsupported.
    NeedsCorrection,
}

/// One voucher and the bucket it landed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BucketedVoucher {
    /// The voucher.
    pub voucher: VoucherId,
    /// Its bucket.
    pub bucket: Bucket,
    /// Why, for every bucket except `Ready`.
    pub reason: Option<String>,
    /// Whether the voucher's invoice is in Tables 4, 5, 7, 8, 9B and 13 although it is not
    /// `Ready`. It is when only [`BucketedVoucher::untaxed_note`] has no table, and when only
    /// Table 12 is incomplete (a missing HSN or unit quantity code),
    /// because GSTN's HSN field exists in Table 12 only (GSTR-1 user guide, read 2026-11-25,
    /// <https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm>).
    pub in_tables: bool,
    /// The exempt, nil-rated and non-GST lines of a credit note, which are in neither Table 8 nor
    /// Table 9B; its other lines are in their tables.
    pub untaxed_note: Option<UntaxedNote>,
}

impl BucketedVoucher {
    /// Whether the voucher is in its tables and Table 12 is short of it (a missing HSN or unit
    /// quantity code). `false` when all that is open is its [`BucketedVoucher::untaxed_note`].
    #[must_use]
    pub fn table_12_short(&self) -> bool {
        self.in_tables
            && self.bucket == Bucket::NeedsCorrection
            && self.reason.as_deref() != self.untaxed_note.as_ref().map(|n| n.reason.as_str())
    }
}

/// The part of a credit note no table of GSTR-1 is settled for (the `nil_notes` module).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UntaxedNote {
    /// The value of its exempt, nil-rated and non-GST lines.
    pub value: Paise,
    /// Why they have no table, and what to enter on the portal.
    pub reason: String,
}

/// Builds GSTR-1 for `gstin` and `period` from the books, with every in-period voucher bucketed.
///
/// `period` must be one calendar month or one calendar quarter (Jan-Mar, Apr-Jun, Jul-Sep,
/// Oct-Dec); anything else, a company without GST enabled and a composition registration are
/// `Unsupported`. A company with several GSTINs has a return for each, from the vouchers of that
/// registration ([`crate::registration`]), and `Unsupported` when they cannot be told apart.
/// Each voucher's rules are selected from `pack` by its time of supply.
///
/// # Errors
/// * [`GstError::Invalid`] when `gstin` is not a registration of the company, or a number is too
///   large to count.
/// * [`GstError::NotFound`] when a voucher refers to a voucher type, ledger, item or unit that is
///   not in the masters.
/// * [`GstError::Pack`] when a pack entry that is read is malformed.
/// * [`GstError::Money`] on arithmetic overflow.
pub fn build_gstr1(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    pack: &RulePack,
) -> Result<Outcome<(Gstr1, Vec<BucketedVoucher>)>, GstError> {
    let view = match books_for_return(books, gstin, period, "GSTR-1")? {
        Outcome::Value(view) => view,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let books = view.as_ref();
    match build_gstr1_with_documents(books, gstin, period, pack, &[])? {
        Outcome::Value(built) => {
            let tables = advance_tables(books, gstin, period, pack)?;
            if !tables.is_empty() {
                return Ok(Outcome::unsupported(
                    "GSTR-1 for a period with advances received",
                    "Tables 11A and 11B are shown by the GSTR-1 screen; this working does not carry them",
                ));
            }
            let eco = match ecommerce_tables(books, gstin, period, pack)? {
                Outcome::Value(t) => t,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            };
            if eco.is_empty() {
                Ok(Outcome::Value(built))
            } else {
                Ok(Outcome::unsupported(
                    "GSTR-1 for a period with sales through an e-commerce operator",
                    "Table 14 is shown by the GSTR-1 screen; this working does not carry it",
                ))
            }
        }
        other @ Outcome::Unsupported(_) => Ok(other),
    }
}

/// As [`build_gstr1`], with the documents the company file holds for `gstin` added to Table 13:
/// the recipient's invoices and payment vouchers of reverse-charge purchases. The engine does not
/// read settings, so the caller passes them in. A document dated outside `period` is not counted;
/// a withdrawn one counts in the total and as cancelled. With none passed this is `build_gstr1`.
///
/// # Errors
/// As [`build_gstr1`].
pub fn build_gstr1_with_documents(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    pack: &RulePack,
    issued: &[IssuedDocument],
) -> Result<Outcome<(Gstr1, Vec<BucketedVoucher>)>, GstError> {
    let evals = match evaluate_period(books, gstin, period, pack)? {
        Outcome::Value(e) => e,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let mut gstr1 = assemble(gstin, period, &evals)?;
    gstr1.doc_issue.extend(issued_series(issued, period)?);
    gstr1.doc_issue.sort_by_key(|d| type_rank(d.doc_type));
    let buckets = evals
        .iter()
        .map(|e| BucketedVoucher {
            voucher: e.id,
            bucket: e.bucket,
            reason: e.reason.clone(),
            in_tables: e.in_tables,
            untaxed_note: e
                .part
                .as_ref()
                .and_then(|p| p.unsettled.as_ref())
                .map(|u| u.note.clone()),
        })
        .collect();
    Ok(Outcome::Value((gstr1, buckets)))
}

/// The checks of the company and registration, then one [`Eval`] per voucher of the period.
fn evaluate_period(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    pack: &RulePack,
) -> Result<Outcome<Vec<Eval>>, GstError> {
    if let Outcome::Unsupported(u) = check_period(period) {
        return Ok(Outcome::Unsupported(u));
    }
    if !books.company.features.gst {
        return Ok(Outcome::unsupported(
            "GSTR-1 for a company without GST",
            "GST is not enabled for this company; enable it in the company features",
        ));
    }
    let registration = books
        .company
        .registrations
        .iter()
        .find(|r| &r.gstin == gstin)
        .ok_or_else(|| GstError::Invalid {
            field: "gstin".to_owned(),
            reason: format!("{gstin} is not a registration of this company"),
        })?;
    if let Outcome::Unsupported(u) = crate::registration_type::regular_over(
        registration,
        period,
        "GSTR-1",
        "a composition taxpayer does not file GSTR-1",
    ) {
        return Ok(Outcome::Unsupported(u));
    }
    // Only the vouchers of this registration (round s110).
    let view = match books_for_return(books, gstin, period, "GSTR-1")? {
        Outcome::Value(view) => view,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let books = view.as_ref();
    let advances = advance_tables(books, gstin, period, pack)?;
    let mut evals = Vec::new();
    for v in books
        .vouchers
        .values()
        .filter(|v| in_return_period(v, period))
    {
        evals.push(evaluate(books, v, pack, &advances)?);
    }
    flag_duplicates(&mut evals);
    Ok(Outcome::Value(evals))
}

/// Table 12 in its two tabs, "B2B Supplies" and "B2C Supplies".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HsnSplit {
    /// HSN rows of supplies to registered recipients.
    pub b2b: Vec<HsnRow>,
    /// HSN rows of supplies to unregistered recipients.
    pub b2c: Vec<HsnRow>,
    /// Vouchers to registered recipients that the B2B tab cannot take (an item with no HSN or
    /// unit quantity code), so the tab is short.
    pub b2b_gaps: Vec<HsnGap>,
    /// The same for the B2C tab.
    pub b2c_gaps: Vec<HsnGap>,
}

/// A voucher that a Table 12 tab cannot take, with the engine's reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HsnGap {
    /// The voucher.
    pub voucher: VoucherId,
    /// Why its HSN rows cannot be made.
    pub reason: String,
}

/// First day of the first return period with Table 12 in two tabs (GSTN advisory, see
/// [`build_gstr1_hsn_split`]).
pub const HSN_SPLIT_FROM: Date = time::macros::date!(2025 - 05 - 01);

/// Table 12 split into its "B2B Supplies" and "B2C Supplies" tabs, from the same vouchers and
/// rows as [`build_gstr1`]'s one table: a voucher to a registered recipient (Tables 4, 6B, 6C,
/// 8 registered, 9B registered) goes to B2B, any other (Tables 5, 6A, 7, 8 unregistered) to B2C.
/// GSTN advisory "Reporting of HSN codes in Table 12 of GSTR-1/1A"
/// (<https://tutorial.gst.gov.in/downloads/news/updated_advisory_hsn_table12_25042025.pdf>,
/// read 2026-11-28). `Unsupported` for a period that starts before May 2025, when the portal
/// had one table, and wherever [`build_gstr1`] is. The GSTR-1 JSON writes the two tabs as the
/// `hsn_b2b` and `hsn_b2c` lists (GSTN developer-portal release note of 23 January 2025).
///
/// # Errors
///
/// As [`build_gstr1`].
pub fn build_gstr1_hsn_split(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    pack: &RulePack,
) -> Result<Outcome<HsnSplit>, GstError> {
    if period.from() < HSN_SPLIT_FROM {
        return Ok(Outcome::unsupported(
            "Table 12 in B2B and B2C tabs",
            "the two tabs begin with the May 2025 return period; earlier periods have one Table 12",
        ));
    }
    let evals = match evaluate_period(books, gstin, period, pack)? {
        Outcome::Value(e) => e,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let mut b2b: BTreeMap<HsnKey, HsnAmounts> = BTreeMap::new();
    let mut b2c: BTreeMap<HsnKey, HsnAmounts> = BTreeMap::new();
    let (mut registered_gaps, mut other_gaps) = (Vec::new(), Vec::new());
    for e in &evals {
        let Some(part) = e.part.as_ref() else {
            continue;
        };
        if let Some(reason) = &part.hsn_gap {
            let gaps = if part.registered {
                &mut registered_gaps
            } else {
                &mut other_gaps
            };
            gaps.push(HsnGap {
                voucher: e.id,
                reason: reason.clone(),
            });
        }
        let tab = if part.registered { &mut b2b } else { &mut b2c };
        for (key, amounts) in &part.hsn {
            let slot = tab.entry(key.clone()).or_default();
            *slot = slot.plus(*amounts)?;
        }
    }
    let rows = |tab: BTreeMap<HsnKey, HsnAmounts>| -> Result<Vec<HsnRow>, GstError> {
        tab.into_iter().map(|(k, a)| hsn_row(k, a)).collect()
    };
    Ok(Outcome::Value(HsnSplit {
        b2b: rows(b2b)?,
        b2c: rows(b2c)?,
        b2b_gaps: registered_gaps,
        b2c_gaps: other_gaps,
    }))
}

// ---------------------------------------------------------------------------------------------
// Internal types

/// Why a voucher is not in the return, and which bucket that puts it in.
struct Stop {
    bucket: Bucket,
    reason: String,
}

/// An outer error, or a voucher that stops, or a value.
type Step<T> = Result<Result<T, Stop>, GstError>;

/// Unwraps a `Result<T, Stop>` or leaves a [`Step`] function with the stop.
macro_rules! go {
    ($e:expr) => {
        match $e {
            Ok(v) => v,
            Err(stop) => return Ok(Err(stop)),
        }
    };
}

/// Unwraps an `Outcome` or leaves a [`Step`] function with an `unsupported:` stop.
macro_rules! sup {
    ($e:expr) => {
        match $e {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Err(stop_unsupported(&u))),
        }
    };
}

mod debit;
mod ecommerce;
pub mod filed;
mod nil_notes;
pub use self::debit::customer_debit_invoice;
use self::ecommerce::EcoShare;
pub use self::ecommerce::{EcoIssue, EcoRow, EcoTables, ecommerce_tables};
pub(crate) use self::ecommerce::{operator_gstin, supply_of};

fn stop(bucket: Bucket, reason: impl Into<String>) -> Stop {
    Stop {
        bucket,
        reason: reason.into(),
    }
}

fn needs(reason: impl Into<String>) -> Stop {
    stop(Bucket::NeedsCorrection, reason)
}

fn stop_unsupported(u: &Unsupported) -> Stop {
    needs(format!("unsupported: {}: {}", u.what, u.reason))
}

/// The recipient of an outward supply.
enum Recipient {
    Registered(Gstin),
    /// A UN body, embassy or other notified person with a UIN: table 4 holds it under "GSTIN/UIN".
    UinHolder(Uin),
    Unregistered,
    /// A party outside India (Table 6A).
    Overseas,
}

impl Recipient {
    /// A registered recipient: Table 8's B2B rows and Table 12's B2B tab.
    fn registered(&self) -> bool {
        match self {
            Recipient::Registered(_) | Recipient::UinHolder(_) => true,
            Recipient::Unregistered | Recipient::Overseas => false,
        }
    }
}

/// What a line is reported as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum LineClass {
    Taxable,
    Deemed,
    Nil(NilClass),
    /// A supply to an SEZ unit or developer (Table 6B), `true` on payment of IGST.
    Sez(bool),
    /// An export of goods (Table 6A), `true` on payment of IGST.
    Export(bool),
}

/// Where the taxable lines of a voucher are reported, as its line kinds decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// A B2B (or B2C, or note) row of this invoice type.
    Domestic(B2bInvoiceType),
    /// A Table 6A export, `true` on payment of IGST.
    Export(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum NilClass {
    NilRated,
    Exempt,
    NonGst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum NilKey {
    InterB2b,
    InterB2c,
    IntraB2b,
    IntraB2c,
}

impl NilKey {
    fn of(inter: bool, registered: bool) -> NilKey {
        match (inter, registered) {
            (true, true) => NilKey::InterB2b,
            (true, false) => NilKey::InterB2c,
            (false, true) => NilKey::IntraB2b,
            (false, false) => NilKey::IntraB2c,
        }
    }

    fn kind(self) -> NilSupplyKind {
        match self {
            NilKey::InterB2b => NilSupplyKind::InterB2b,
            NilKey::InterB2c => NilSupplyKind::InterB2c,
            NilKey::IntraB2b => NilSupplyKind::IntraB2b,
            NilKey::IntraB2c => NilSupplyKind::IntraB2c,
        }
    }
}

/// A document the company file holds that Table 13 lists and no voucher stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum IssuedKind {
    /// The recipient's invoice of a reverse-charge purchase (Table 13 row 2).
    InwardFromUnregistered,
    /// The payment voucher of a reverse-charge purchase (Table 13 row 7).
    PaymentVoucher,
    /// A delivery challan for job work (Table 13 row 9), from a delivery note (round s94).
    ChallanJobWork,
    /// A delivery challan for supply on approval (row 10).
    ChallanOnApproval,
    /// A delivery challan in case of liquid gas (row 11).
    ChallanLiquidGas,
    /// A delivery challan in cases other than by way of supply, excluding rows 9 to 11 (row 12).
    ChallanOther,
}

/// One document issued by the company, passed to [`build_gstr1_with_documents`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuedDocument {
    /// Which row of Table 13 it belongs to.
    pub kind: IssuedKind,
    /// The serial number it was given.
    pub number: String,
    /// The date it was issued; the return period of this date counts it.
    pub issued_on: Date,
    /// Whether it was withdrawn. A withdrawn document keeps its number and counts as cancelled.
    pub withdrawn: bool,
}

/// The kinds of document in Table 13 that this module summarises.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum DocKind {
    Invoice,
    CreditNote,
    /// A debit note raised on a customer's invoice (round s105).
    DebitNote,
}

struct Doc {
    kind: DocKind,
    number: String,
    cancelled: bool,
}

/// Amounts of one rate, in paise.
#[derive(Debug, Clone, Copy, Default)]
struct Sums {
    taxable: Paise,
    cgst: Paise,
    sgst: Paise,
    igst: Paise,
    cess: Paise,
}

impl Sums {
    fn plus(self, o: Sums) -> Result<Sums, GstError> {
        Ok(Sums {
            taxable: self.taxable.checked_add(o.taxable)?,
            cgst: self.cgst.checked_add(o.cgst)?,
            sgst: self.sgst.checked_add(o.sgst)?,
            igst: self.igst.checked_add(o.igst)?,
            cess: self.cess.checked_add(o.cess)?,
        })
    }

    fn minus(self, o: Sums) -> Result<Sums, GstError> {
        Ok(Sums {
            taxable: self.taxable.checked_sub(o.taxable)?,
            cgst: self.cgst.checked_sub(o.cgst)?,
            sgst: self.sgst.checked_sub(o.sgst)?,
            igst: self.igst.checked_sub(o.igst)?,
            cess: self.cess.checked_sub(o.cess)?,
        })
    }

    /// `self` plus `o`, or minus it for a credit note.
    fn signed(self, o: Sums, credit: bool) -> Result<Sums, GstError> {
        if credit { self.minus(o) } else { self.plus(o) }
    }

    fn below_zero(&self) -> bool {
        [self.taxable, self.cgst, self.sgst, self.igst, self.cess]
            .iter()
            .any(|p| p.is_negative())
    }
}

/// One rate of one voucher, rounded.
#[derive(Debug, Clone, Copy)]
struct Group {
    rate: Decimal,
    amt: Sums,
}

impl Group {
    fn item(&self, inter: bool) -> LineItem {
        let tax = if inter {
            ItemTax::Igst(self.amt.igst)
        } else {
            ItemTax::CgstSgst {
                cgst: self.amt.cgst,
                sgst: self.amt.sgst,
            }
        };
        LineItem {
            rate: Rate(self.rate),
            taxable: self.amt.taxable,
            tax,
            cess: self.amt.cess,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct HsnKey {
    hsn: Hsn,
    uqc: String,
    rate: Decimal,
}

/// Unrounded rupee amounts of an HSN row.
#[derive(Debug, Clone, Copy, Default)]
struct HsnAmounts {
    qty: Decimal,
    taxable: Decimal,
    cgst: Decimal,
    sgst: Decimal,
    igst: Decimal,
    cess: Decimal,
}

impl HsnAmounts {
    fn plus(self, o: HsnAmounts) -> Result<HsnAmounts, GstError> {
        Ok(HsnAmounts {
            qty: dec_add(self.qty, o.qty)?,
            taxable: dec_add(self.taxable, o.taxable)?,
            cgst: dec_add(self.cgst, o.cgst)?,
            sgst: dec_add(self.sgst, o.sgst)?,
            igst: dec_add(self.igst, o.igst)?,
            cess: dec_add(self.cess, o.cess)?,
        })
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct NilAmounts {
    nil_rated: Paise,
    exempt: Paise,
    non_gst: Paise,
}

/// Where a voucher's taxable lines go.
enum Placement {
    /// No taxable line: the voucher is only in Tables 8, 12 and 13.
    NilOnly,
    B2b(RecipientId, B2bInvoice),
    B2cl(StateCode, B2clInvoice),
    Cdnr(RecipientId, CdnrNote),
    /// Table 9B for an unregistered recipient: a note on a B2CL invoice.
    Cdnur(CdnurNote),
    /// Table 7: a B2CS invoice, or a credit note that reduces Table 7 (`credit`).
    B2cs {
        pos: StateCode,
        intra: bool,
        groups: Vec<Group>,
        credit: bool,
    },
    /// Table 6A, `with_payment` on payment of IGST.
    Exp {
        with_payment: bool,
        inv: ExpInvoice,
    },
    /// A sale on which the e-commerce operator pays the tax under section 9(5), or a credit note
    /// on one: in none of these tables, only in Table 14(b) and the document counts of Table 13.
    OperatorPays,
}

/// Everything one voucher adds to the return.
struct Part {
    placement: Placement,
    nil: Vec<(NilKey, NilClass, Paise)>,
    /// The lines of a credit note that have no settled table.
    unsettled: Option<nil_notes::Unsettled>,
    hsn: Vec<(HsnKey, HsnAmounts)>,
    /// Why Table 12 cannot take this voucher (a missing HSN or unit quantity code). The invoice
    /// still belongs in its other tables: GSTN's HSN field exists in Table 12 only.
    hsn_gap: Option<String>,
    /// The recipient is registered (the B2B tab of Table 12).
    registered: bool,
    /// What the voucher adds to Table 14, when it went through an e-commerce operator.
    eco: Option<EcoShare>,
}

struct Eval {
    id: VoucherId,
    bucket: Bucket,
    reason: Option<String>,
    in_tables: bool,
    doc: Option<Doc>,
    part: Option<Part>,
}

/// What `build_part` works on.
struct Ctx<'a> {
    books: &'a Books,
    v: &'a Voucher,
    /// The whole pack, for a note's original invoice of another date.
    pack: &'a RulePack,
    rules: &'a RuleSet,
    breakup: &'a GstBreakup,
    /// Nothing is posted yet, so there is no posted or stored tax to compare: a draft asked about
    /// through [`customer_debit_invoice`]. Never set for the return itself.
    unposted: bool,
}

/// The facts of one invoice or note, before its table is chosen.
#[expect(
    clippy::struct_field_names,
    reason = "inv_type mirrors the GSTR-1 field it fills"
)]
struct Inv {
    number: String,
    value: Paise,
    pos: StateCode,
    inter: bool,
    inv_type: B2bInvoiceType,
    items: Vec<LineItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HsnNotes {
    Net,
    Exclude,
}

fn dec_add(a: Decimal, b: Decimal) -> Result<Decimal, GstError> {
    a.checked_add(b)
        .ok_or_else(|| GstError::from(MoneyError::Overflow))
}

fn round_paise(rupees: Decimal) -> Result<Paise, GstError> {
    round_rupees_to_paise(rupees, RoundingRule::HalfUpToPaise).map_err(GstError::from)
}

fn not_found(what: String) -> GstError {
    GstError::NotFound { what }
}

fn invalid(field: &str, reason: String) -> GstError {
    GstError::Invalid {
        field: field.to_owned(),
        reason,
    }
}

// ---------------------------------------------------------------------------------------------
// Period and time of supply

/// `Unsupported` unless the period is one calendar month or one calendar quarter.
fn check_period(period: Period) -> Outcome<()> {
    let (from, to) = (period.from(), period.to());
    let months = (to.year() - from.year()) * 12 + i32::from(u8::from(to.month()))
        - i32::from(u8::from(from.month()))
        + 1;
    let starts_on_first = from.day() == 1;
    let ends_on_last = to.next_day().is_none_or(|n| n.month() != to.month());
    let quarter_start = u8::from(from.month()) % 3 == 1;
    if starts_on_first && ends_on_last && (months == 1 || (months == 3 && quarter_start)) {
        Outcome::Value(())
    } else {
        Outcome::unsupported(
            format!("GSTR-1 for the period {from} to {to}"),
            "a return covers one calendar month, or one calendar quarter under QRMP",
        )
    }
}

/// The time of supply taken from the voucher: its `supply_date`, else its date. This is the same
/// rule as `compute_voucher_tax` and `classify_line` apply, which demand a rule set of exactly
/// that date.
fn time_of_supply(v: &Voucher) -> Outcome<Date> {
    match (v.rare.supply_date, v.rare.payment_date) {
        (Some(d), Some(_) | None) => Outcome::Value(d),
        (None, Some(p)) if p < v.date => Outcome::unsupported(
            "time of supply with a payment dated before the invoice",
            "set the supply date explicitly; the time-of-supply rules are not applied here",
        ),
        (None, Some(_) | None) => Outcome::Value(v.date),
    }
}

/// The day whose return reports `v`: a customer debit note's own date (CGST Act s.34(4): a debit
/// note is declared in the return for the month it is issued), else its time of supply.
#[must_use]
pub fn reported_on(v: &Voucher) -> Date {
    if v.rare.customer_debit_note {
        return v.date;
    }
    match time_of_supply(v) {
        Outcome::Value(d) => d,
        Outcome::Unsupported(_) => v.date,
    }
}

/// Whether `v` is reported in `period`: by its time of supply, the same date G10 uses for sales,
/// so an invoice dated 31 Jan and supplied on 1 Feb is in February's return and not January's. A
/// voucher whose time of supply is `Unsupported` is placed by its voucher date instead, so it is
/// listed (as `NeedsCorrection`) in exactly one period rather than in none.
fn in_return_period(v: &Voucher, period: Period) -> bool {
    period.contains(reported_on(v))
}

// ---------------------------------------------------------------------------------------------
// One voucher

fn evaluate(
    books: &Books,
    v: &Voucher,
    pack: &RulePack,
    advances: &AdvanceTables,
) -> Result<Eval, GstError> {
    let base = books
        .masters
        .voucher_types
        .get(&v.type_id)
        .ok_or_else(|| not_found(format!("voucher type {}", v.type_id.0)))?
        .base;
    let doc = doc_entry(v, doc_kind(base, v));
    let judged = match base {
        BaseVoucherKind::Sales => judge_outward(books, v, false, pack)?,
        BaseVoucherKind::CreditNote => judge_outward(books, v, true, pack)?,
        BaseVoucherKind::DebitNote if v.rare.customer_debit_note => {
            judge_outward(books, v, true, pack)?
        }
        BaseVoucherKind::Receipt => judge_receipt(books, v, advances)?,
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => judge_other(books, v, base)?,
    };
    Ok(match judged {
        Ok(part) => {
            let open = part.unsettled.as_ref().map(|u| u.note.reason.clone());
            let reason = match (part.hsn_gap.clone(), open) {
                (Some(gap), Some(open)) => Some(format!("{gap}; {open}")),
                (gap, open) => gap.or(open),
            };
            Eval {
                id: v.id,
                bucket: if reason.is_some() {
                    Bucket::NeedsCorrection
                } else {
                    Bucket::Ready
                },
                reason,
                in_tables: true,
                doc,
                part: Some(part),
            }
        }
        Err(s) => Eval {
            id: v.id,
            bucket: s.bucket,
            reason: Some(s.reason),
            in_tables: false,
            doc,
            part: None,
        },
    })
}

fn doc_kind(base: BaseVoucherKind, v: &Voucher) -> Option<DocKind> {
    match base {
        BaseVoucherKind::Sales => Some(DocKind::Invoice),
        BaseVoucherKind::CreditNote => Some(DocKind::CreditNote),
        BaseVoucherKind::DebitNote if v.rare.customer_debit_note => Some(DocKind::DebitNote),
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => None,
    }
}

/// The Table 13 entry of a voucher: invoices and credit notes that were issued (cancelled ones
/// count as cancelled; optional vouchers were never issued).
fn doc_entry(v: &Voucher, kind: Option<DocKind>) -> Option<Doc> {
    let kind = kind?;
    let cancelled = match v.status {
        VoucherStatus::Regular | VoucherStatus::PostDated => false,
        VoucherStatus::Cancelled => true,
        VoucherStatus::Optional => return None,
    };
    let number = v
        .number
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())?;
    Some(Doc {
        kind,
        number: number.to_owned(),
        cancelled,
    })
}

fn status_gate(v: &Voucher) -> Result<(), Stop> {
    match v.status {
        VoucherStatus::Regular => Ok(()),
        VoucherStatus::Optional => Err(stop(
            Bucket::NotRelevant,
            "an optional voucher is a memorandum, not a supply",
        )),
        VoucherStatus::Cancelled => Err(stop(
            Bucket::NotRelevant,
            "a cancelled voucher is not a supply; it counts as cancelled in Table 13",
        )),
        VoucherStatus::PostDated => Err(needs(
            "unsupported: a post-dated voucher: whether it is reported before its date is not decided",
        )),
    }
}

/// A voucher of a kind GSTR-1 does not report. One that posts what looks like an outward supply
/// (a debit note on a customer without the mark, a journal with sales and tax) needs correction:
/// it is in no table, and the return must say so ([`crate::stray_outward`]).
fn judge_other(books: &Books, v: &Voucher, base: BaseVoucherKind) -> Step<Part> {
    if let (VoucherStatus::Regular | VoucherStatus::PostDated, Some(reason)) =
        (v.status, stray_outward(v, base, &books.masters)?)
    {
        return Ok(Err(needs(reason)));
    }
    Ok(Err(stop(
        Bucket::NotRelevant,
        format!("a {base:?} voucher is not reported in GSTR-1"),
    )))
}

/// A receipt is relevant only when it carries an advance. Its tax is in Tables 11A and 11B
/// ([`crate::advance_book`]); a receipt the tables could not take needs correction, and so does one
/// that posts a sale ([`crate::stray_outward`]).
fn judge_receipt(books: &Books, v: &Voucher, advances: &AdvanceTables) -> Step<Part> {
    go!(status_gate(v));
    if let Some(reason) = stray_outward(v, BaseVoucherKind::Receipt, &books.masters)? {
        return Ok(Err(needs(reason)));
    }
    let has_advance = v
        .ledger_lines
        .iter()
        .any(|l| l.bills.iter().any(|b| b.kind == BillRefKind::Advance));
    if !has_advance {
        return Ok(Err(stop(
            Bucket::NotRelevant,
            "a receipt with no advance is not reported in GSTR-1",
        )));
    }
    Ok(match advances.issues.iter().find(|i| i.voucher == v.id) {
        Some(issue) => Err(needs(format!(
            "unsupported: an advance received: {}",
            issue.reason
        ))),
        None => Err(stop(
            Bucket::NotRelevant,
            "an advance received: its tax, if any is due, is in Tables 11A and 11B",
        )),
    })
}

fn document_number(v: &Voucher) -> Result<String, Stop> {
    let Some(n) = v.number.as_deref().map(str::trim).filter(|n| !n.is_empty()) else {
        return Err(needs(
            "the voucher has no number; every invoice and note needs one",
        ));
    };
    let len = n.chars().count();
    if len > 16 {
        return Err(needs(format!(
            "number `{n}` has {len} characters; the limit is 16 (CGST Rules 2017 rule 46(b))"
        )));
    }
    Ok(n.to_owned())
}

fn judge_outward(books: &Books, v: &Voucher, is_note: bool, pack: &RulePack) -> Step<Part> {
    if let Err(s) = status_gate(v) {
        return Ok(Err(s));
    }
    if is_note && let Some(reason) = crate::registration_type::note_across_change(books, v) {
        return Ok(Err(needs(reason)));
    }
    let number = go!(document_number(v));
    judge_numbered(books, v, is_note, pack, number, false)
}

/// [`judge_outward`] past the status and number checks; `unposted` as [`Ctx::unposted`].
fn judge_numbered(
    books: &Books,
    v: &Voucher,
    is_note: bool,
    pack: &RulePack,
    number: String,
    unposted: bool,
) -> Step<Part> {
    let _ = sup!(time_of_supply(v));
    let rules = sup!(pack.for_time_of_supply(books.masters.rate_day(v)));
    let breakup = sup!(compute_voucher_tax(
        v,
        &books.masters,
        &rules,
        &books.company
    )?);
    let recipient = go!(recipient_of(books, v)?);
    let c = Ctx {
        books,
        v,
        pack,
        rules: &rules,
        breakup: &breakup,
        unposted,
    };
    build_part(&c, number, is_note, &recipient)
}

/// Builds the whole contribution of a voucher whose tax was computed; nothing is kept unless
/// every line succeeds.
fn build_part(c: &Ctx<'_>, number: String, is_note: bool, recipient: &Recipient) -> Step<Part> {
    let classes = go!(classify_lines(c)?);
    if c.v.rare.customer_debit_note {
        return debit::build(c, number, recipient, &classes);
    }
    let shape = go!(shape(&classes));
    let groups = go!(rate_groups(c, &classes)?);
    if let Some(reason) = stored_gst_mismatch(c)? {
        return Ok(Err(stop(Bucket::Mismatch, reason)));
    }
    let eco = go!(ecommerce::judge(
        c, is_note, &classes, shape, recipient, &groups
    )?);
    if eco
        .as_ref()
        .is_some_and(|s| s.section == EcommerceSection::Pays95)
    {
        // The operator pays the tax: the sale is in Table 14(b) alone (module `ecommerce`).
        return Ok(Ok(Part {
            placement: Placement::OperatorPays,
            nil: Vec::new(),
            unsettled: None,
            hsn: Vec::new(),
            hsn_gap: None,
            registered: recipient.registered(),
            eco,
        }));
    }
    let (hsn, hsn_gap) = hsn_parts(c, is_note)?;
    let (nil, unsettled) = if is_note {
        let key = NilKey::of(is_inter(c.breakup.heads), recipient.registered());
        (Vec::new(), nil_notes::unsettled(c, &classes, key)?)
    } else {
        (nil_parts(c, &classes, recipient), None)
    };
    let value = c
        .breakup
        .total_before_round_off
        .checked_add(c.breakup.round_off)?;
    let placement = match shape {
        Shape::Export(with_payment) if is_note => {
            go!(export_note(c, number, value, with_payment, &groups)?)
        }
        Shape::Export(with_payment) => {
            go!(export_placement(c, number, value, with_payment, &groups))
        }
        Shape::Domestic(inv_type) => {
            let Some(pos) = c.v.place_of_supply else {
                return Ok(Err(needs("the voucher has no place of supply")));
            };
            let inter = is_inter(c.breakup.heads);
            let inv = Inv {
                number,
                value,
                pos,
                inter,
                inv_type,
                items: groups.iter().map(|g| g.item(inter)).collect(),
            };
            go!(placement(c, is_note, recipient, inv, &groups)?)
        }
    };
    Ok(Ok(Part {
        placement,
        nil,
        unsettled,
        hsn,
        hsn_gap,
        registered: recipient.registered(),
        eco,
    }))
}

/// Table 6A: an export invoice, with the port code and the shipping bill the sale records
/// ([`EXPORT_PORT_CODE_KEY`], [`EXPORT_SHIPPING_BILL_NO_KEY`] and
/// [`EXPORT_SHIPPING_BILL_DATE_KEY`]; the GSTN manual's 6A Exports tile takes both, read
/// 2026-11-28). A shipping bill number without its date, or the reverse, needs correction. A
/// credit note on an export is [`export_note`]'s.
fn export_placement(
    c: &Ctx<'_>,
    number: String,
    value: Paise,
    with_payment: bool,
    groups: &[Group],
) -> Result<Placement, Stop> {
    let text = |key: &str| {
        c.v.rare
            .extra
            .get(key)
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
    };
    let port_code = text(EXPORT_PORT_CODE_KEY).map(str::to_owned);
    let shipping_bill = match (
        text(EXPORT_SHIPPING_BILL_NO_KEY),
        text(EXPORT_SHIPPING_BILL_DATE_KEY),
    ) {
        (None, None) => None,
        (Some(no), Some(date)) => {
            let format = time::macros::format_description!("[year]-[month]-[day]");
            let date = Date::parse(date, &format).map_err(|_| {
                needs(format!(
                    "the shipping bill date \"{date}\" is not a date as yyyy-mm-dd"
                ))
            })?;
            Some((no.to_owned(), date))
        }
        (Some(_), None) => {
            return Err(needs(
                "the shipping bill number has no shipping bill date; 6A takes both",
            ));
        }
        (None, Some(_)) => {
            return Err(needs(
                "the shipping bill date has no shipping bill number; 6A takes both",
            ));
        }
    };
    Ok(Placement::Exp {
        with_payment,
        inv: ExpInvoice {
            num: number,
            date: c.v.date,
            value,
            port_code,
            shipping_bill,
            items: groups
                .iter()
                .map(|g| ExpItem {
                    rate: Rate(g.rate),
                    taxable: g.amt.taxable,
                    igst: g.amt.igst,
                    cess: g.amt.cess,
                })
                .collect(),
        },
    })
}

/// A credit note on an export: a CDNUR note of type "exports with payment" or "exports without
/// payment" (GSTN manual "Creation of Outward Supplies Return in GSTR-1", Table 9B Unregistered,
/// section 7.4: the Type is B2CL, exports without payment or exports with payment; for an export
/// type "POS filed will not be shown", section 7.9; read 2026-12-20). The type is that of the
/// invoice the note corrects, found through the note's reference ([`tie_note`]).
fn export_note(
    c: &Ctx<'_>,
    number: String,
    value: Paise,
    with_payment: bool,
    groups: &[Group],
) -> Step<Placement> {
    let nature = ZeroRatedNote {
        sez: false,
        with_payment,
    };
    go!(tie_note(c.books, c.v, c.pack, nature, None)?);
    let ur_type = if with_payment {
        CdnurType::ExportWithPayment
    } else {
        CdnurType::ExportWithoutPayment
    };
    Ok(Ok(Placement::Cdnur(CdnurNote {
        ur_type,
        kind: NoteKind::Credit,
        num: number,
        date: c.v.date,
        value,
        items: groups.iter().map(|g| g.item(true)).collect(),
    })))
}

fn is_inter(heads: TaxHeads) -> bool {
    match heads {
        TaxHeads::Igst => true,
        TaxHeads::CgstSgst | TaxHeads::CgstUtgst => false,
    }
}

fn recipient_of(books: &Books, v: &Voucher) -> Step<Recipient> {
    let Some(party_id) = v.party else {
        return Ok(Ok(Recipient::Unregistered));
    };
    let ledger = books
        .masters
        .ledgers
        .get(&party_id)
        .ok_or_else(|| not_found(format!("party ledger {}", party_id.0)))?;
    // Cash or a bank as the party, and the source names a registered buyer (round s110).
    let base = books.masters.voucher_types.get(&v.type_id).map(|t| t.base);
    if let Some(note) = base.and_then(|b| registered_buyer_note(&books.masters, b, v)) {
        return Ok(Err(needs(note)));
    }
    // The note's or the invoice's own date (CGST Rules 46(d) and 53(1)(f)).
    let Some(details) = ledger.party_on(v.date) else {
        // Cash or a bank as the party: a cash sale, to a buyer the books do not name.
        if is_money_ledger(&books.masters, ledger) {
            return Ok(Ok(Recipient::Unregistered));
        }
        return Ok(Err(needs(registration_not_set(&ledger.name))));
    };
    let name = &ledger.name;
    if let (RegistrationType::Uin, None, Some(uin)) =
        (details.registration, &details.gstin, &details.uin)
    {
        return Ok(Ok(Recipient::UinHolder(uin.clone())));
    }
    if details.uin.is_some() && details.registration != RegistrationType::Uin {
        return Ok(Err(needs(format!(
            "party `{name}` carries a UIN but is not marked as a UIN holder; fix one of them"
        ))));
    }
    Ok(match (details.registration, &details.gstin) {
        (RegistrationType::Regular | RegistrationType::Composition, Some(g)) => {
            Ok(Recipient::Registered(g.clone()))
        }
        (RegistrationType::Regular | RegistrationType::Composition, None) => Err(needs(format!(
            "party `{name}` is a registered taxpayer but has no GSTIN; add it to the party ledger"
        ))),
        (RegistrationType::Unregistered | RegistrationType::Consumer, None) => {
            Ok(Recipient::Unregistered)
        }
        (RegistrationType::Unregistered | RegistrationType::Consumer, Some(_)) => Err(needs(
            format!("party `{name}` is marked unregistered but carries a GSTIN; fix one of them"),
        )),
        (RegistrationType::Sez, Some(g)) => Ok(Recipient::Registered(g.clone())),
        (RegistrationType::Sez, None) => Err(needs(format!(
            "party `{name}` is an SEZ unit or developer but has no GSTIN; add it to the party ledger"
        ))),
        (RegistrationType::Overseas, Some(_) | None) => Ok(Recipient::Overseas),
        (RegistrationType::Uin, None) => Err(needs(format!(
            "unsupported: a supply to party `{name}`, a UIN holder: the B2B row needs the UIN; add it to the party ledger"
        ))),
        (RegistrationType::Uin, Some(_)) => Err(needs(format!(
            "party `{name}` is a UIN holder but carries a GSTIN; a UIN holder has a UIN, not a GSTIN, so fix the party"
        ))),
    })
}

fn line_class(kind: SupplyKind) -> Result<LineClass, Stop> {
    match kind {
        SupplyKind::Taxable => Ok(LineClass::Taxable),
        SupplyKind::DeemedExport => Ok(LineClass::Deemed),
        SupplyKind::Exempt => Ok(LineClass::Nil(NilClass::Exempt)),
        SupplyKind::NilRated => Ok(LineClass::Nil(NilClass::NilRated)),
        SupplyKind::NonGst => Ok(LineClass::Nil(NilClass::NonGst)),
        SupplyKind::SezWithPayment => Ok(LineClass::Sez(true)),
        SupplyKind::SezUnderLut => Ok(LineClass::Sez(false)),
        SupplyKind::ExportWithPayment => Ok(LineClass::Export(true)),
        SupplyKind::ExportUnderLut => Ok(LineClass::Export(false)),
        SupplyKind::Advance => Err(needs(format!(
            "unsupported: a {kind:?} line: this kind of supply is not built into GSTR-1"
        ))),
    }
}

/// Classifies every taxed line of the breakup, in the breakup's order.
fn classify_lines(c: &Ctx<'_>) -> Step<Vec<LineClass>> {
    // Ledger lines of an accounting invoice that carry a GST classification, in voucher order;
    // the breakup lists its ledger lines in the same order.
    let positions: Vec<usize> =
        c.v.ledger_lines
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                c.books
                    .masters
                    .ledgers
                    .get(&l.ledger)
                    .is_some_and(|m| m.gst.is_some())
            })
            .map(|(i, _)| i)
            .collect();
    let mut out = Vec::with_capacity(c.breakup.lines.len());
    for (ordinal, line) in c.breakup.lines.iter().enumerate() {
        let index = match line.source {
            LineSource::Inventory { index } => index,
            LineSource::Ledger { .. } => *positions.get(ordinal).ok_or_else(|| {
                invalid(
                    "line",
                    format!("taxed line {ordinal} has no matching ledger line"),
                )
            })?,
        };
        let kind = sup!(classify_line(c.v, index, &c.books.masters, c.rules)?);
        out.push(go!(line_class(kind)));
    }
    Ok(Ok(out))
}

fn is_nil(class: LineClass) -> bool {
    match class {
        LineClass::Nil(_) => true,
        LineClass::Taxable | LineClass::Deemed | LineClass::Sez(_) | LineClass::Export(_) => false,
    }
}

/// Checks that the lines can be reported together and returns where they go.
fn shape(classes: &[LineClass]) -> Result<Shape, Stop> {
    let mut kinds: Vec<LineClass> = classes.iter().copied().filter(|c| !is_nil(*c)).collect();
    kinds.sort();
    kinds.dedup();
    let zero_rated = kinds
        .iter()
        .any(|c| matches!(c, LineClass::Sez(_) | LineClass::Export(_)));
    if zero_rated && classes.iter().any(|c| is_nil(*c)) {
        return Err(needs(
            "unsupported: a zero-rated invoice with exempt, nil-rated or non-GST lines: how it splits between Tables 6 and 8 is not decided",
        ));
    }
    match kinds.as_slice() {
        // `kinds` holds no nil line; an exempt, nil-rated or non-GST voucher is placed by the
        // `[]` alternative, and the `Nil` alternative is there to name every class
        [] | [LineClass::Taxable | LineClass::Nil(_)] => {
            Ok(Shape::Domestic(B2bInvoiceType::Regular))
        }
        [LineClass::Deemed] => Ok(Shape::Domestic(B2bInvoiceType::DeemedExport)),
        [LineClass::Sez(true)] => Ok(Shape::Domestic(B2bInvoiceType::SezWithPayment)),
        [LineClass::Sez(false)] => Ok(Shape::Domestic(B2bInvoiceType::SezWithoutPayment)),
        [LineClass::Export(with_payment)] => Ok(Shape::Export(*with_payment)),
        [_, _, ..] => Err(needs(
            "unsupported: a voucher whose lines belong in different GSTR-1 tables (ordinary, deemed-export, SEZ or export lines together)",
        )),
    }
}

// ---------------------------------------------------------------------------------------------
// Rate rows, stored-tax check

#[derive(Default)]
struct Raw {
    taxable: Paise,
    cgst: Decimal,
    sgst: Decimal,
    igst: Decimal,
    cess: Decimal,
}

/// The taxable lines grouped by rate, each head rounded once per rate. `Mismatch` when the rounded
/// rows do not add up to the voucher's head totals.
fn rate_groups(c: &Ctx<'_>, classes: &[LineClass]) -> Step<Vec<Group>> {
    let mut raw: BTreeMap<Decimal, Raw> = BTreeMap::new();
    for (line, class) in c.breakup.lines.iter().zip(classes) {
        if is_nil(*class) {
            continue;
        }
        let r = raw.entry(line.rate_percent).or_default();
        r.taxable = r.taxable.checked_add(line.taxable)?;
        r.cgst = dec_add(r.cgst, line.cgst)?;
        r.sgst = dec_add(r.sgst, dec_add(line.sgst, line.utgst)?)?;
        r.igst = dec_add(r.igst, line.igst)?;
        r.cess = dec_add(r.cess, line.cess)?;
    }
    let t = c.breakup.totals;
    // The rows of a head add up to its tax on the voucher.
    let shares = |total: Paise, of: fn(&Raw) -> Decimal| {
        rounded_shares(&raw.values().map(of).collect::<Vec<_>>(), total)
    };
    let cgst = shares(t.cgst, |r| r.cgst)?;
    let sgst = shares(t.sgst.checked_add(t.utgst)?, |r| r.sgst)?;
    let igst = shares(t.igst, |r| r.igst)?;
    let cess = shares(t.cess, |r| r.cess)?;
    let taxes = cgst.into_iter().zip(sgst).zip(igst.into_iter().zip(cess));
    let groups: Vec<Group> = raw
        .iter()
        .zip(taxes)
        .map(|((rate, r), ((cgst, sgst), (igst, cess)))| Group {
            rate: *rate,
            amt: Sums {
                taxable: r.taxable,
                cgst,
                sgst,
                igst,
                cess,
            },
        })
        .collect();
    let checks = [
        ("CGST", sum_by(&groups, |g| g.amt.cgst)?, t.cgst),
        (
            "state tax",
            sum_by(&groups, |g| g.amt.sgst)?,
            t.sgst.checked_add(t.utgst)?,
        ),
        ("IGST", sum_by(&groups, |g| g.amt.igst)?, t.igst),
        ("cess", sum_by(&groups, |g| g.amt.cess)?, t.cess),
    ];
    for (name, rows, voucher) in checks {
        if rows != voucher {
            return Ok(Err(stop(
                Bucket::Mismatch,
                format!(
                    "the rate-wise {name} adds up to Rs {} but the voucher's {name} is Rs {}",
                    rows.to_rupees(),
                    voucher.to_rupees()
                ),
            )));
        }
    }
    Ok(Ok(groups))
}

fn sum_by(groups: &[Group], f: impl Fn(&Group) -> Paise) -> Result<Paise, GstError> {
    let mut sum = Paise::ZERO;
    for g in groups {
        sum = sum.checked_add(f(g))?;
    }
    Ok(sum)
}

/// A description of the first difference between the tax stored on the voucher and the tax
/// recomputed from the masters; `None` when they agree. A voucher with no stored block is
/// compared by the tax it posts (see [`crate::posted_tax`]).
fn stored_gst_mismatch(c: &Ctx<'_>) -> Result<Option<String>, GstError> {
    // A sale on which the operator pays the tax stores no tax: it is checked against the breakup
    // as charged (round s99), while the returns keep the tax worked out.
    let charged = crate::posted_tax::charged_breakup(c.books, c.v, c.breakup)?;
    let Some(stored) = &c.v.gst else {
        // No stored block (an imported or pulled voucher): the tax posted to its GST ledgers is
        // compared with the computed one, so the return never shows a figure the books lack
        // (round s78).
        let masters = &c.books.masters;
        return Ok(
            match crate::posted_tax::posted_tax_difference(c.v, masters, &charged)? {
                Some(d) => Some(d.describe()),
                None => crate::untaxed_supply::untaxed_supply(c.v, masters, &charged)?,
            },
        );
    };
    if let Some(d) = crate::posted_tax::stored_tax_difference(c.v, &charged)? {
        return Ok(Some(d.describe_stored()));
    }
    if stored.round_off != charged.round_off {
        return Ok(Some(format!(
            "the voucher was saved with a round-off of Rs {} but the masters now give Rs {}; open and save the voucher again, or put the masters back",
            stored.round_off.to_rupees(),
            charged.round_off.to_rupees()
        )));
    }
    Ok(None)
}

// ---------------------------------------------------------------------------------------------
// Tables 4, 5, 7, 9B placement

fn placement(
    c: &Ctx<'_>,
    is_note: bool,
    recipient: &Recipient,
    inv: Inv,
    groups: &[Group],
) -> Step<Placement> {
    if inv.items.is_empty() {
        return Ok(Ok(Placement::NilOnly));
    }
    let date = c.v.date;
    let sez_with_payment = match inv.inv_type {
        B2bInvoiceType::SezWithPayment => Some(true),
        B2bInvoiceType::SezWithoutPayment => Some(false),
        B2bInvoiceType::Regular | B2bInvoiceType::DeemedExport => None,
    };
    if let (true, Some(with_payment)) = (is_note, sez_with_payment) {
        // A note on an SEZ supply is a CDNR note of the invoice type of the invoice it corrects.
        let nature = ZeroRatedNote {
            sez: true,
            with_payment,
        };
        go!(tie_note(c.books, c.v, c.pack, nature, Some(inv.pos))?);
    }
    match (recipient, is_note) {
        (Recipient::Registered(ctin), false) => Ok(Ok(Placement::B2b(
            RecipientId::Gstin(ctin.clone()),
            B2bInvoice {
                num: inv.number,
                date,
                value: inv.value,
                pos: inv.pos,
                reverse_charge: false,
                inv_type: inv.inv_type,
                items: inv.items,
            },
        ))),
        (Recipient::Registered(ctin), true) => {
            Ok(Ok(registered_note(ctin.clone().into(), inv, date)))
        }
        (Recipient::UinHolder(uin), true) => Ok(Ok(registered_note(uin.clone().into(), inv, date))),
        (Recipient::UinHolder(uin), false) => Ok(Ok(Placement::B2b(
            RecipientId::Uin(uin.clone()),
            B2bInvoice {
                num: inv.number,
                date,
                value: inv.value,
                pos: inv.pos,
                reverse_charge: false,
                inv_type: inv.inv_type,
                items: inv.items,
            },
        ))),
        (Recipient::Unregistered, true) => unregistered_note(c, inv, groups),
        (Recipient::Unregistered, false) => unregistered_invoice(c, inv, groups),
        (Recipient::Overseas, true | false) => Ok(Err(needs(
            "unsupported: a supply to a party outside India that is not an export of goods",
        ))),
    }
}

/// A credit note of Table 9B, "Credit/Debit Notes (Registered)", to `ctin`.
fn registered_note(ctin: RecipientId, inv: Inv, date: Date) -> Placement {
    Placement::Cdnr(
        ctin,
        CdnrNote {
            kind: NoteKind::Credit,
            num: inv.number,
            date,
            value: inv.value,
            pos: inv.pos,
            reverse_charge: false,
            inv_type: inv.inv_type,
            items: inv.items,
        },
    )
}

/// B2CL when inter-state and strictly above the pack's threshold, otherwise B2CS.
fn unregistered_invoice(c: &Ctx<'_>, inv: Inv, groups: &[Group]) -> Step<Placement> {
    if inv.inter {
        let limit = go!(rupee_param(
            c.rules,
            B2CL_THRESHOLD_ID,
            "invoice_value_rupees"
        )?);
        if inv.value > limit {
            return Ok(Ok(Placement::B2cl(
                inv.pos,
                B2clInvoice {
                    num: inv.number,
                    date: c.v.date,
                    value: inv.value,
                    items: inv.items,
                },
            )));
        }
    }
    Ok(Ok(Placement::B2cs {
        pos: inv.pos,
        intra: !inv.inter,
        groups: groups.to_vec(),
        credit: false,
    }))
}

/// A credit note to an unregistered recipient: a CDNUR note of type B2CL when its invoice is in
/// Table 5, a reduction of Table 7 when its invoice is in Table 7 (module docs). An intra-State
/// note reduces Table 7 at once, as B2CL is inter-State only.
fn unregistered_note(c: &Ctx<'_>, inv: Inv, groups: &[Group]) -> Step<Placement> {
    let table_7 = Placement::B2cs {
        pos: inv.pos,
        intra: !inv.inter,
        groups: groups.to_vec(),
        credit: true,
    };
    if !inv.inter {
        return Ok(Ok(table_7));
    }
    let original = go!(original_invoice(c.books, c.v));
    let number = original
        .number
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_owned();
    let part = match judge_outward(c.books, original, false, c.pack)? {
        Ok(part) => part,
        Err(s) => {
            return Ok(Err(needs(format!(
                "the credit note's original invoice `{number}` is not in this return's tables ({}), so the note cannot be placed either",
                s.reason
            ))));
        }
    };
    let differs = || {
        needs(format!(
            "the credit note's place of supply or tax heads differ from those of its original invoice `{number}`; a note has its invoice's place of supply"
        ))
    };
    let elsewhere = |table: &str| {
        needs(format!(
            "unsupported: the credit note's original invoice `{number}` is {table}, not a B2CL or B2CS invoice; a note to an unregistered recipient on it is not decided"
        ))
    };
    Ok(match part.placement {
        Placement::B2cl(pos, _) if pos == inv.pos => Ok(Placement::Cdnur(CdnurNote {
            ur_type: CdnurType::B2cl { pos },
            kind: NoteKind::Credit,
            num: inv.number,
            date: c.v.date,
            value: inv.value,
            items: inv.items,
        })),
        Placement::B2cs { pos, intra, .. } if pos == inv.pos && !intra => Ok(table_7),
        Placement::B2cl(..) | Placement::B2cs { .. } => Err(differs()),
        Placement::NilOnly => Err(elsewhere("only in Table 8 (no taxable line)")),
        Placement::B2b(..) => Err(elsewhere("a B2B invoice")),
        Placement::Exp { .. } => Err(elsewhere("an export invoice")),
        Placement::Cdnr(..) | Placement::Cdnur(..) => Err(elsewhere("a note")),
        Placement::OperatorPays => Err(elsewhere(
            "a sale on which the e-commerce operator pays the tax",
        )),
    })
}

/// The sales invoice a credit note names: a sales voucher of the note's party, not cancelled,
/// whose number is the note's reference (case and surrounding spaces ignored), dated on the
/// note's reference date when the note has one.
fn original_invoice<'a>(books: &'a Books, note: &Voucher) -> Result<&'a Voucher, Stop> {
    let word = debit::note_word(note);
    let Some(wanted) = note
        .reference
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
    else {
        return Err(needs(format!(
            "the {word} names no original invoice (its reference is empty): enter the number of the invoice it corrects as the note's reference, because the GSTR-1 table of the note depends on that invoice"
        )));
    };
    let found = sales_invoices_named(books, note, wanted, note.reference_date);
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(needs(match note.reference_date {
            Some(d) => format!(
                "the {word}'s reference `{wanted}` dated {d} names no sales invoice of this party"
            ),
            None => {
                format!("the {word}'s reference `{wanted}` names no sales invoice of this party")
            }
        })),
        [_, _, ..] => Err(needs(format!(
            "the {word}'s reference `{wanted}` names {} sales invoices of this party; give the invoice's date as the reference date",
            found.len()
        ))),
    }
}

/// The sales vouchers of the party of `note`, not cancelled, numbered `number` (case and surrounding spaces
/// ignored) and, when `dated` is given, of that date. Voucher numbers restart each financial year
/// by default, so there can be more than one: a caller that needs one invoice must not take the
/// first. Two GSTINs of the company may each have the number (round s110): an invoice that
/// records another GSTIN than the note is not among them.
#[must_use]
pub fn sales_invoices_named<'a>(
    books: &'a Books,
    note: &Voucher,
    number: &str,
    dated: Option<Date>,
) -> Vec<&'a Voucher> {
    let number = number.trim();
    let other_gstin = |o: &Voucher| match (&note.rare.gst_registration, &o.rare.gst_registration) {
        (Some(own), Some(held)) => own != held,
        (None, _) | (_, None) => false,
    };
    books
        .vouchers
        .values()
        .filter(|o| {
            books
                .masters
                .voucher_types
                .get(&o.type_id)
                .is_some_and(|t| t.base == BaseVoucherKind::Sales)
                && o.party == note.party
                && !other_gstin(o)
                && o.status != VoucherStatus::Cancelled
                && o.number
                    .as_deref()
                    .is_some_and(|n| n.trim().eq_ignore_ascii_case(number))
                && dated.is_none_or(|d| o.date == d)
        })
        .collect()
}

/// The nature of a supply to an SEZ or an export, which a credit note on it must share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ZeroRatedNote {
    /// A supply to an SEZ unit or developer (Table 6B); otherwise an export (Table 6A).
    pub(crate) sez: bool,
    /// With payment of IGST; otherwise under bond or LUT.
    pub(crate) with_payment: bool,
}

impl ZeroRatedNote {
    fn describe(self) -> &'static str {
        match (self.sez, self.with_payment) {
            (true, true) => "an SEZ supply with payment of IGST",
            (true, false) => "an SEZ supply without payment of IGST",
            (false, true) => "an export with payment of IGST",
            (false, false) => "an export without payment of IGST",
        }
    }
}

/// The nature and place of supply of an invoice placed in Table 6A or 6B; `None` for any other.
fn zero_rated_nature(placement: &Placement) -> Option<(ZeroRatedNote, Option<StateCode>)> {
    match placement {
        Placement::B2b(_, inv) => match inv.inv_type {
            B2bInvoiceType::SezWithPayment => Some((
                ZeroRatedNote {
                    sez: true,
                    with_payment: true,
                },
                Some(inv.pos),
            )),
            B2bInvoiceType::SezWithoutPayment => Some((
                ZeroRatedNote {
                    sez: true,
                    with_payment: false,
                },
                Some(inv.pos),
            )),
            B2bInvoiceType::Regular | B2bInvoiceType::DeemedExport => None,
        },
        Placement::Exp { with_payment, .. } => Some((
            ZeroRatedNote {
                sez: false,
                with_payment: *with_payment,
            },
            None,
        )),
        Placement::NilOnly
        | Placement::OperatorPays
        | Placement::B2cl(..)
        | Placement::Cdnr(..)
        | Placement::Cdnur(..)
        | Placement::B2cs { .. } => None,
    }
}

/// Ties a credit note on an SEZ or export supply to the invoice it corrects (found through the
/// note's reference). The note takes its with-payment or LUT nature from that invoice: the party
/// alone does not say it. The invoice must be placed in Table 6A or 6B with the nature the note's
/// own lines carry, and, for an SEZ note, the same place of supply.
fn tie_note(
    books: &Books,
    note: &Voucher,
    pack: &RulePack,
    nature: ZeroRatedNote,
    pos: Option<StateCode>,
) -> Step<()> {
    let original = go!(original_invoice(books, note));
    let number = original
        .number
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_owned();
    let part = match judge_outward(books, original, false, pack)? {
        Ok(part) => part,
        Err(s) => {
            return Ok(Err(needs(format!(
                "the credit note's original invoice `{number}` is not in this return's tables ({}), so the note cannot be placed either",
                s.reason
            ))));
        }
    };
    let Some((found, found_pos)) = zero_rated_nature(&part.placement) else {
        return Ok(Err(needs(format!(
            "the credit note is on {} but its original invoice `{number}` is not reported in Table 6A or 6B; correct the note's reference or the invoice",
            nature.describe()
        ))));
    };
    if found != nature {
        return Ok(Err(needs(format!(
            "the credit note is on {} but its original invoice `{number}` is {}; a note has the nature of the invoice it corrects, so correct the note's supply option or its reference",
            nature.describe(),
            found.describe()
        ))));
    }
    if matches!((pos, found_pos), (Some(a), Some(b)) if a != b) {
        return Ok(Err(needs(format!(
            "the credit note's place of supply differs from that of its original invoice `{number}`; a note has its invoice's place of supply"
        ))));
    }
    Ok(Ok(()))
}

/// Why a credit note on an SEZ or export supply cannot be tied to its invoice; `None` when it
/// can. GSTR-3B reduces its Table 3.1(b) only by notes that GSTR-1 places.
pub(crate) fn zero_rated_note_gap(
    books: &Books,
    note: &Voucher,
    pack: &RulePack,
    nature: ZeroRatedNote,
) -> Result<Option<String>, GstError> {
    let pos = if nature.sez {
        note.place_of_supply
    } else {
        None
    };
    Ok(tie_note(books, note, pack, nature, pos)?
        .err()
        .map(|s| s.reason))
}

/// The date of the invoice a credit note corrects: the date of the sales voucher its reference
/// names, else the note's own reference date; `None` when the note says neither.
#[must_use]
pub fn note_original_date(books: &Books, note: &Voucher) -> Option<Date> {
    match original_invoice(books, note) {
        Ok(original) => Some(original.date),
        Err(_) => note.reference_date,
    }
}

/// The first of the credit notes `ids` that GSTR-1 of `period` leaves out (with its reason), or
/// `None` when it places them all. GSTR-3B counts a credit note only where GSTR-1 places it, so
/// that the two returns agree (round s83). `Unsupported` where GSTR-1 itself is.
///
/// # Errors
/// As [`build_gstr1`].
pub(crate) fn first_unplaced_note(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    pack: &RulePack,
    ids: &[VoucherId],
) -> Result<Outcome<Option<(VoucherId, String)>>, GstError> {
    let evals = match evaluate_period(books, gstin, period, pack)? {
        Outcome::Value(e) => e,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    for e in &evals {
        if ids.contains(&e.id) && e.part.is_none() {
            let reason = e.reason.clone().unwrap_or_default();
            return Ok(Outcome::Value(Some((e.id, reason))));
        }
    }
    Ok(Outcome::Value(None))
}

/// A rupee amount from a verified pack entry.
fn rupee_param(rules: &RuleSet, id: &str, key: &str) -> Step<Paise> {
    let entry = sup!(rules.get(id));
    let text = entry.params().get(key).ok_or_else(|| GstError::Pack {
        reason: format!("entry `{id}` has no `{key}` parameter"),
    })?;
    let rupees = text.trim().parse::<Decimal>().map_err(|e| GstError::Pack {
        reason: format!("entry `{id}`: {key} `{text}` is not a decimal number ({e})"),
    })?;
    Ok(Ok(round_paise(rupees)?))
}

// ---------------------------------------------------------------------------------------------
// Tables 8 and 12

fn nil_parts(
    c: &Ctx<'_>,
    classes: &[LineClass],
    recipient: &Recipient,
) -> Vec<(NilKey, NilClass, Paise)> {
    let registered = recipient.registered();
    let key = NilKey::of(is_inter(c.breakup.heads), registered);
    let mut out = Vec::new();
    for (line, class) in c.breakup.lines.iter().zip(classes) {
        if let LineClass::Nil(n) = class {
            out.push((key, *n, line.taxable));
        }
    }
    out
}

fn credit_note_hsn(rules: &RuleSet) -> Step<HsnNotes> {
    let entry = sup!(rules.get(HSN_CREDIT_NOTES_ID));
    match entry.params().get("treatment").map(String::as_str) {
        Some("net") => Ok(Ok(HsnNotes::Net)),
        Some("exclude") => Ok(Ok(HsnNotes::Exclude)),
        Some(other) => Err(GstError::Pack {
            reason: format!(
                "entry `{HSN_CREDIT_NOTES_ID}`: treatment `{other}` is not net or exclude"
            ),
        }),
        None => Err(GstError::Pack {
            reason: format!("entry `{HSN_CREDIT_NOTES_ID}` has no `treatment` parameter"),
        }),
    }
}

/// The Table 12 rows of the voucher's lines, and why some line has none. A line with no HSN or
/// unit quantity code is left out of Table 12 only; the rest of its voucher is still reported. A
/// credit note is taken off the rows and a debit note on a customer is added to them.
fn hsn_parts(c: &Ctx<'_>, is_note: bool) -> Result<HsnParts, GstError> {
    let negate = if is_note {
        match credit_note_hsn(c.rules)? {
            Ok(HsnNotes::Net) => !c.v.rare.customer_debit_note,
            Ok(HsnNotes::Exclude) => return Ok((Vec::new(), None)),
            Err(gap) => return Ok((Vec::new(), Some(gap.reason))),
        }
    } else {
        false
    };
    let signed = |d: Decimal| if negate { -d } else { d };
    let mut out = Vec::with_capacity(c.breakup.lines.len());
    let mut gap = None;
    for line in &c.breakup.lines {
        let (hsn, uqc, qty) = match hsn_facts(c, line)? {
            Ok(facts) => facts,
            Err(missing) => {
                gap.get_or_insert(missing.reason);
                continue;
            }
        };
        out.push((
            HsnKey {
                hsn,
                uqc,
                rate: line.rate_percent,
            },
            HsnAmounts {
                qty: signed(qty),
                taxable: signed(line.taxable.to_rupees()),
                cgst: signed(line.cgst),
                sgst: signed(dec_add(line.sgst, line.utgst)?),
                igst: signed(line.igst),
                cess: signed(line.cess),
            },
        ));
    }
    Ok((out, gap))
}

/// Table 12 rows of a voucher, and the reason a line has none.
type HsnParts = (Vec<(HsnKey, HsnAmounts)>, Option<String>);

/// The HSN or SAC, unit quantity code and quantity of a line.
fn hsn_facts(c: &Ctx<'_>, line: &LineTax) -> Step<(Hsn, String, Decimal)> {
    match line.source {
        LineSource::Inventory { index } => {
            let inv =
                c.v.inventory_lines.get(index).ok_or_else(|| {
                    invalid("line", format!("inventory line {index} does not exist"))
                })?;
            let item = c
                .books
                .masters
                .stock_items
                .get(&inv.item)
                .ok_or_else(|| not_found(format!("stock item {}", inv.item.0)))?;
            let Some(hsn) = item.hsn.clone() else {
                return Ok(Err(needs(format!(
                    "item `{}` has no HSN or SAC code; Table 12 needs one",
                    item.name
                ))));
            };
            if hsn.is_sac() {
                return Ok(Ok((hsn, "NA".to_owned(), Decimal::ZERO)));
            }
            let unit = c
                .books
                .masters
                .units
                .get(&inv.unit)
                .ok_or_else(|| not_found(format!("unit {}", inv.unit.0)))?;
            let Some(uqc) = unit.uqc.clone().filter(|u| !u.trim().is_empty()) else {
                return Ok(Err(needs(format!(
                    "unit `{}` has no unit quantity code; Table 12 needs one",
                    unit.symbol
                ))));
            };
            // The form asks for a "Total quantity" (FORM GSTR-1 Table 12) and no source read says
            // which it is for goods billed for less, or more, than moved (round s111; the CGST
            // Rules' forms at <https://cbic-gst.gov.in/pdf/18052021-CGST-Rules-2017-Part-B-Forms.pdf>
            // and <https://help.tallysolutions.com/gstr-1-report/>, read 2026-12-25).
            if inv.refs.billed.is_some() {
                return Ok(Err(needs(format!(
                    "unsupported: item `{}` is billed for {} and {} moved; no source read says \
                     which quantity Table 12 reports",
                    item.name,
                    inv.billed_qty().0.normalize(),
                    inv.qty.0.normalize()
                ))));
            }
            Ok(Ok((hsn, uqc, inv.qty.0)))
        }
        LineSource::Ledger { ledger } => {
            let master = c.books.masters.ledgers.get(&ledger);
            let hsn = master
                .and_then(|l| l.gst.as_ref())
                .and_then(|g| g.hsn.clone());
            match hsn {
                Some(h) if h.is_sac() => Ok(Ok((h, "NA".to_owned(), Decimal::ZERO))),
                Some(h) => Ok(Err(needs(format!(
                    "unsupported: goods HSN {} on a ledger line: an accounting invoice has no quantity or unit",
                    h.as_str()
                )))),
                None => Ok(Err(needs(format!(
                    "ledger `{}` has no HSN or SAC code; Table 12 needs one",
                    master.map_or("", |l| l.name.as_str())
                )))),
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The whole return

/// A voucher number used by two or more vouchers cannot be placed: the table rows and Table 13
/// would count one document twice.
fn flag_duplicates(evals: &mut [Eval]) {
    let mut uses: BTreeMap<(DocKind, String), usize> = BTreeMap::new();
    for d in evals.iter().filter_map(|e| e.doc.as_ref()) {
        *uses.entry((d.kind, d.number.clone())).or_insert(0) += 1;
    }
    for e in &mut *evals {
        let Some(d) = &e.doc else { continue };
        let count = uses.get(&(d.kind, d.number.clone())).copied().unwrap_or(0);
        // A document already marked (its Table 12 gap, an untaxed note) is still in the tables (`part`), so it is
        // held back here too and keeps both reasons.
        if count > 1 && e.part.is_some() {
            let repeated = format!(
                "document number `{}` is used by {count} vouchers; every document needs its own",
                d.number
            );
            e.reason = Some(match e.reason.take() {
                Some(gap) => format!("{repeated}; {gap}"),
                None => repeated,
            });
            e.bucket = Bucket::NeedsCorrection;
            e.in_tables = false;
            e.part = None;
        }
    }
}

#[derive(Default)]
struct Agg {
    b2b: BTreeMap<RecipientId, Vec<B2bInvoice>>,
    b2cl: BTreeMap<StateCode, Vec<B2clInvoice>>,
    cdnr: BTreeMap<RecipientId, Vec<CdnrNote>>,
    cdnur: Vec<CdnurNote>,
    b2cs: BTreeMap<(StateCode, bool, Decimal), Sums>,
    nil: BTreeMap<NilKey, NilAmounts>,
    hsn: BTreeMap<HsnKey, HsnAmounts>,
    /// Export invoices, keyed by "with payment".
    exp: BTreeMap<bool, Vec<ExpInvoice>>,
}

impl Agg {
    fn add(&mut self, part: &Part) -> Result<(), GstError> {
        match &part.placement {
            Placement::NilOnly | Placement::OperatorPays => {}
            Placement::B2b(ctin, inv) => {
                self.b2b.entry(ctin.clone()).or_default().push(inv.clone());
            }
            Placement::B2cl(pos, inv) => self.b2cl.entry(*pos).or_default().push(inv.clone()),
            Placement::Cdnr(ctin, note) => {
                self.cdnr
                    .entry(ctin.clone())
                    .or_default()
                    .push(note.clone());
            }
            Placement::Cdnur(note) => self.cdnur.push(note.clone()),
            Placement::Exp { with_payment, inv } => {
                self.exp.entry(*with_payment).or_default().push(inv.clone());
            }
            Placement::B2cs {
                pos,
                intra,
                groups,
                credit,
            } => {
                for g in groups {
                    let slot = self.b2cs.entry((*pos, *intra, g.rate)).or_default();
                    *slot = slot.signed(g.amt, *credit)?;
                }
            }
        }
        for (key, class, taxable) in &part.nil {
            let slot = self.nil.entry(*key).or_default();
            let field = match class {
                NilClass::NilRated => &mut slot.nil_rated,
                NilClass::Exempt => &mut slot.exempt,
                NilClass::NonGst => &mut slot.non_gst,
            };
            *field = field.checked_add(*taxable)?;
        }
        for (key, amounts) in &part.hsn {
            let slot = self.hsn.entry(key.clone()).or_default();
            *slot = slot.plus(*amounts)?;
        }
        Ok(())
    }
}

#[expect(
    clippy::similar_names,
    reason = "intra and inter name the two GSTR-1 supply kinds; the similarity is the meaning"
)]
fn assemble(gstin: &Gstin, period: Period, evals: &[Eval]) -> Result<Gstr1, GstError> {
    let mut agg = Agg::default();
    for part in evals.iter().filter_map(|e| e.part.as_ref()) {
        agg.add(part)?;
    }
    let b2b = agg
        .b2b
        .into_iter()
        .map(|(ctin, mut invoices)| {
            invoices.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.num.cmp(&b.num)));
            B2bParty { ctin, invoices }
        })
        .collect();
    let b2cl = agg
        .b2cl
        .into_iter()
        .map(|(pos, mut invoices)| {
            invoices.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.num.cmp(&b.num)));
            B2clGroup { pos, invoices }
        })
        .collect();
    let cdnr = agg
        .cdnr
        .into_iter()
        .map(|(ctin, mut notes)| {
            notes.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.num.cmp(&b.num)));
            CdnrParty { ctin, notes }
        })
        .collect();
    let mut cdnur = agg.cdnur;
    cdnur.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.num.cmp(&b.num)));
    let b2cs = agg
        .b2cs
        .into_iter()
        .map(|((pos, intra, rate), amt)| B2csRow {
            intra_state: intra,
            kind: B2csKind::Other,
            pos,
            line: Group { rate, amt }.item(!intra),
        })
        .collect();
    let nil = agg
        .nil
        .into_iter()
        .map(|(key, a)| NilRow {
            kind: key.kind(),
            nil_rated: a.nil_rated,
            exempt: a.exempt,
            non_gst: a.non_gst,
        })
        .collect();
    // with payment (WPAY) first, then without (WOPAY)
    let mut exp = Vec::with_capacity(agg.exp.len());
    for (with_payment, mut invoices) in agg.exp.into_iter().rev() {
        invoices.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.num.cmp(&b.num)));
        exp.push(ExpGroup {
            with_payment,
            invoices,
        });
    }
    let mut hsn = Vec::with_capacity(agg.hsn.len());
    for (key, a) in agg.hsn {
        hsn.push(hsn_row(key, a)?);
    }
    Ok(Gstr1 {
        gstin: gstin.clone(),
        period,
        aggregate_turnover: None,
        current_turnover: None,
        b2b,
        b2cl,
        b2cs,
        cdnr,
        cdnur,
        exp,
        nil,
        hsn,
        doc_issue: doc_issue(evals)?,
    })
}

/// One Table 12 row: every amount rounded once, half away from zero, to the paisa.
fn hsn_row(key: HsnKey, a: HsnAmounts) -> Result<HsnRow, GstError> {
    let taxable = round_paise(a.taxable)?;
    let mut row = HsnRow {
        hsn: key.hsn,
        description: String::new(),
        uqc: key.uqc,
        qty: Qty(a.qty),
        value: taxable,
        taxable,
        rate: Rate(key.rate),
        igst: round_paise(a.igst)?,
        cgst: round_paise(a.cgst)?,
        sgst: round_paise(a.sgst)?,
        cess: round_paise(a.cess)?,
    };
    for tax in [row.igst, row.cgst, row.sgst, row.cess] {
        row.value = row.value.checked_add(tax)?;
    }
    Ok(row)
}

// ---------------------------------------------------------------------------------------------
// Table 13

/// The place of a document type in the form's list (1 to 12).
const fn type_rank(t: DocType) -> u8 {
    match t {
        DocType::OutwardInvoice => 1,
        DocType::InwardFromUnregistered => 2,
        DocType::RevisedInvoice => 3,
        DocType::DebitNote => 4,
        DocType::CreditNote => 5,
        DocType::ReceiptVoucher => 6,
        DocType::PaymentVoucher => 7,
        DocType::RefundVoucher => 8,
        DocType::ChallanJobWork => 9,
        DocType::ChallanOnApproval => 10,
        DocType::ChallanLiquidGas => 11,
        DocType::ChallanOther => 12,
    }
}

/// The series of the passed documents dated in `period`, one per kind, in runs of consecutive
/// numbers.
fn issued_series(issued: &[IssuedDocument], period: Period) -> Result<Vec<DocIssue>, GstError> {
    let mut by_kind: BTreeMap<IssuedKind, BTreeMap<String, bool>> = BTreeMap::new();
    for d in issued.iter().filter(|d| period.contains(d.issued_on)) {
        let number = d.number.trim();
        if number.is_empty() {
            continue;
        }
        by_kind
            .entry(d.kind)
            .or_default()
            .insert(number.to_owned(), d.withdrawn);
    }
    let mut out = Vec::new();
    for (kind, numbers) in by_kind {
        let ranges = ranges_of(&numbers)?;
        if !ranges.is_empty() {
            out.push(DocIssue {
                doc_type: match kind {
                    IssuedKind::InwardFromUnregistered => DocType::InwardFromUnregistered,
                    IssuedKind::PaymentVoucher => DocType::PaymentVoucher,
                    IssuedKind::ChallanJobWork => DocType::ChallanJobWork,
                    IssuedKind::ChallanOnApproval => DocType::ChallanOnApproval,
                    IssuedKind::ChallanLiquidGas => DocType::ChallanLiquidGas,
                    IssuedKind::ChallanOther => DocType::ChallanOther,
                },
                ranges,
            });
        }
    }
    Ok(out)
}

fn doc_issue(evals: &[Eval]) -> Result<Vec<DocIssue>, GstError> {
    // number -> cancelled, per kind; a repeated number counts once (it is flagged elsewhere)
    let mut by_kind: BTreeMap<DocKind, BTreeMap<String, bool>> = BTreeMap::new();
    for d in evals.iter().filter_map(|e| e.doc.as_ref()) {
        by_kind
            .entry(d.kind)
            .or_default()
            .insert(d.number.clone(), d.cancelled);
    }
    let mut out = Vec::new();
    for (kind, numbers) in by_kind {
        let ranges = ranges_of(&numbers)?;
        if !ranges.is_empty() {
            out.push(DocIssue {
                doc_type: match kind {
                    DocKind::Invoice => DocType::OutwardInvoice,
                    DocKind::CreditNote => DocType::CreditNote,
                    DocKind::DebitNote => DocType::DebitNote,
                },
                ranges,
            });
        }
    }
    Ok(out)
}

/// The text before and after the digits that count a series.
type SeriesKey<'a> = (&'a str, &'a str);

/// A run of digits of a document number that could be its counter.
#[derive(Clone, Copy)]
struct Counter<'a> {
    series: SeriesKey<'a>,
    number: u64,
}

/// The runs of digits in `text`, the last one first; one too long to count is left out.
fn counters(text: &str) -> Vec<Counter<'_>> {
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.trim_end_matches(|c: char| !c.is_ascii_digit()).len();
        let head = rest.get(..end).unwrap_or_default();
        let start = head.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let digits = head.get(start..).unwrap_or_default();
        if digits.len() <= 18
            && let Ok(number) = digits.parse::<u64>()
        {
            out.push(Counter {
                series: (
                    text.get(..start).unwrap_or_default(),
                    text.get(end..).unwrap_or_default(),
                ),
                number,
            });
        }
        rest = text.get(..start).unwrap_or_default();
    }
    out
}

/// The counter of each number. Digits at the end count (`INV/26-27/7`) when another number shares
/// the text before them. A number left over is counted by the last digits that are all it differs
/// in from another one left over, as a voucher type with a suffix gives (`7/26-27`, `8/26-27`);
/// failing that by the digits at its end. `None` when there are none.
fn counters_of<'a>(numbers: &[&'a str]) -> Vec<Option<Counter<'a>>> {
    let all: Vec<Vec<Counter<'a>>> = numbers.iter().map(|text| counters(text)).collect();
    let at_end = |list: &[Counter<'a>]| list.iter().find(|c| c.series.1.is_empty()).copied();
    let mut ends: BTreeMap<SeriesKey<'a>, usize> = BTreeMap::new();
    for c in all.iter().filter_map(|list| at_end(list)) {
        let n = ends.entry(c.series).or_insert(0);
        *n = n.saturating_add(1);
    }
    let shared = |map: &BTreeMap<SeriesKey<'a>, usize>, c: &Counter<'a>| {
        map.get(&c.series).is_some_and(|n| *n > 1)
    };
    let settled: Vec<Option<Counter<'a>>> = all
        .iter()
        .map(|list| at_end(list).filter(|c| shared(&ends, c)))
        .collect();
    let mut left: BTreeMap<SeriesKey<'a>, usize> = BTreeMap::new();
    for (list, _) in all.iter().zip(&settled).filter(|(_, s)| s.is_none()) {
        for c in list {
            let n = left.entry(c.series).or_insert(0);
            *n = n.saturating_add(1);
        }
    }
    all.iter()
        .zip(settled)
        .map(|(list, found)| {
            found
                .or_else(|| list.iter().find(|c| shared(&left, c)).copied())
                .or_else(|| at_end(list))
        })
        .collect()
}

fn bump(n: u32) -> Result<u32, GstError> {
    n.checked_add(1)
        .ok_or_else(|| invalid("doc_issue", "too many documents to count".to_owned()))
}

fn new_run(text: &str, cancelled: bool) -> DocRange {
    DocRange {
        from: text.to_owned(),
        to: text.to_owned(),
        total: 1,
        cancelled: u32::from(cancelled),
    }
}

/// Appends the runs of consecutive numbers among `docs` (counter, original text, cancelled).
fn extend_runs(mut docs: Vec<(u64, &str, bool)>, out: &mut Vec<DocRange>) -> Result<(), GstError> {
    docs.sort_unstable();
    let mut last: Option<u64> = None;
    let mut run: Option<DocRange> = None;
    for (n, text, cancelled) in docs {
        let continues = last.and_then(|l| l.checked_add(1)) == Some(n);
        match run.take() {
            Some(mut r) if continues => {
                text.clone_into(&mut r.to);
                r.total = bump(r.total)?;
                if cancelled {
                    r.cancelled = bump(r.cancelled)?;
                }
                run = Some(r);
            }
            Some(done) => {
                out.push(done);
                run = Some(new_run(text, cancelled));
            }
            None => run = Some(new_run(text, cancelled)),
        }
        last = Some(n);
    }
    out.extend(run);
    Ok(())
}

/// Runs of consecutive numbers of one series (see [`counters_of`]); a number with no counter is a
/// run of one.
fn ranges_of(numbers: &BTreeMap<String, bool>) -> Result<Vec<DocRange>, GstError> {
    let mut by_series: BTreeMap<SeriesKey<'_>, Vec<(u64, &str, bool)>> = BTreeMap::new();
    let mut out = Vec::new();
    let texts: Vec<&str> = numbers.keys().map(String::as_str).collect();
    for ((text, cancelled), counter) in numbers.iter().zip(counters_of(&texts)) {
        match counter {
            Some(c) => {
                by_series
                    .entry(c.series)
                    .or_default()
                    .push((c.number, text.as_str(), *cancelled));
            }
            None => out.push(new_run(text, *cancelled)),
        }
    }
    for docs in by_series.into_values() {
        extend_runs(docs, &mut out)?;
    }
    out.sort_by(|a, b| a.from.cmp(&b.from));
    Ok(out)
}
