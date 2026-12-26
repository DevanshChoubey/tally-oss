//! Printing a saved voucher or a report (card P1).
//!
//! The PDF bytes come from `ledgerly-print` only; no figure is drawn or computed here. A voucher
//! the print crate cannot print is `Outcome::Unsupported` with its reason, never a blank page.
//! A report without a print layout is refused by [`Api::print_report`] too.

use ledgerly_core::format::format_inr;
use ledgerly_core::{Decimal, Rate, RoundingRule, round_rupees_to_paise};
use ledgerly_core::{DrCr, Outcome, Paise, VoucherId};
use ledgerly_gst::classify::EXPORT_COUNTRY_CODE_KEY;
use ledgerly_gst::compute::{LineSource, LineTax};
use ledgerly_gst::pack::load_pack;
use ledgerly_model::{
    BaseVoucherKind, Books, RegistrationType, StoredGst, TaxLedgerKind, Taxability, Voucher,
    VoucherStatus,
};
use ledgerly_print::TAX_INVOICE_A4;
use ledgerly_print::pdf::{
    ColumnAlign, EDocPrint, GroupTax, InvoiceExtras, PrintedDocument, ReportPage, RowStyle,
    TaxGroup, UpiPayee, ZeroRated, render_invoice_pages_extras, render_report_pages_with,
    render_wide_report_pages_with,
};
use ledgerly_print::setup::PrintSetup;
use ledgerly_print::template::{PrintError, load_template};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::print_text::{PrintAlign, PrintRowStyle, print_text};
use ledgerly_reports::{Report, ReportKind, ReportParams};

use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::BUNDLED_RATE_PACK;
use crate::voucher_gst::compute_for;

impl Api {
    /// Renders saved voucher `id` as a PDF on the built-in A4 tax invoice template.
    ///
    /// Only sales invoices, credit notes and debit notes print. Any other voucher, and any voucher
    /// without a GST block, is `Unsupported` with the reason. Nothing is written to disk here.
    ///
    /// # Errors
    /// [`ApiError::UnknownVoucher`] when the voucher is not in the books, [`ApiError::Print`]
    /// when the built-in template fails to load or the renderer fails on a voucher it should
    /// print, and [`ApiError::Stale`] after a saved change whose reload failed.
    pub fn print_voucher(&self, id: VoucherId) -> Result<Outcome<Vec<u8>>, ApiError> {
        Ok(self.print_voucher_document(id)?.map(|doc| doc.pdf))
    }

    /// As [`Api::print_voucher`], with the pages the PDF was written from, so a preview shows
    /// the engine's own layout.
    ///
    /// # Errors
    /// As [`Api::print_voucher`].
    pub fn print_voucher_document(
        &self,
        id: VoucherId,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
        self.print_voucher_document_with(id, &PrintSetup::default())
    }

    /// As [`Api::print_voucher_document`], on the paper, copies, pages and first page number
    /// `setup` names.
    ///
    /// # Errors
    /// As [`Api::print_voucher`]; [`ApiError::Print`] with a setup error when the settings
    /// cannot be used for this document (for example a page range past its last page).
    pub fn print_voucher_document_with(
        &self,
        id: VoucherId,
        setup: &PrintSetup,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
        self.guard_voucher_print(id)?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let voucher = books
            .vouchers
            .get(&id)
            .ok_or(ApiError::UnknownVoucher { id: id.0 })?;
        // What is printed, by the voucher's number (never its internal id).
        let what = voucher
            .number
            .as_deref()
            .map_or_else(|| "print voucher".to_owned(), |n| format!("print {n}"));
        let voucher_type = books.masters.voucher_types.get(&voucher.type_id);
        let kind = match voucher_type {
            Some(t) => t.base,
            None => {
                return Ok(Outcome::unsupported(
                    what.clone(),
                    "the voucher's type is not in the books",
                ));
            }
        };
        if setup.advance_voucher {
            return printed(what, self.render_advance_voucher(books, voucher, setup)?);
        }
        let rendered = match voucher_layout(kind) {
            Layout::TaxDocument => {
                if let Some(reason) =
                    ledgerly_gst::registration_type::invoice_across_change(books, voucher)
                {
                    return Ok(Outcome::unsupported(what, reason));
                }
                let Some(gst) = voucher.gst.as_ref() else {
                    return Ok(Outcome::unsupported(
                        what.clone(),
                        "only sales invoices, credit notes and debit notes print, and this voucher has no GST block",
                    ));
                };
                let template = load_template(TAX_INVOICE_A4)?;
                let facts = match tax_facts(books, voucher, kind, gst)? {
                    Ok(facts) => facts,
                    Err(reason) => return Ok(Outcome::unsupported(what, reason)),
                };
                self.render_tax_document(id, kind, &template, gst, setup, &facts)?
            }
            Layout::Accounts(title) => match voucher_page(books, voucher, title) {
                Ok(page) => render_report_pages_with(&page, setup),
                Err(e) => Err(e),
            },
            Layout::StockDocument => self.render_stock_document(books, voucher, kind, setup)?,
            Layout::None => {
                let name = voucher_type.map_or("", |t| t.name.as_str());
                return Ok(Outcome::unsupported(
                    what.clone(),
                    format!("a {name} voucher has no print layout"),
                ));
            }
        };
        printed(what, rendered)
    }

    /// Renders report `p` as a PDF: the company, the title and period, and the engine's table,
    /// with the heading repeated on each page and page numbers at the foot.
    ///
    /// The reports with a print layout are the trial balance, balance sheet, profit and loss,
    /// day book, ledger vouchers, registers and cash and bank book. Any other report is `Unsupported` with the reason and the
    /// export the user can use instead.
    ///
    /// # Errors
    /// The errors of [`Api::report`], [`ApiError::Report`] when the report cannot be turned into
    /// print text, [`ApiError::Print`] for a renderer failure, and [`ApiError::Stale`].
    pub fn print_report(&self, p: &ReportParams) -> Result<Outcome<Vec<u8>>, ApiError> {
        Ok(self.print_report_document(p)?.map(|doc| doc.pdf))
    }

    /// As [`Api::print_report`], with the pages the PDF was written from, so a preview shows
    /// the engine's own layout.
    ///
    /// # Errors
    /// As [`Api::print_report`].
    pub fn print_report_document(
        &self,
        p: &ReportParams,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
        self.print_report_document_with(p, &PrintSetup::default())
    }

    /// As [`Api::print_report_document`], on the paper, copies, pages and first page number
    /// `setup` names.
    ///
    /// # Errors
    /// As [`Api::print_report`]; [`ApiError::Print`] with a setup error when the settings
    /// cannot be used for this document.
    pub fn print_report_document_with(
        &self,
        p: &ReportParams,
        setup: &PrintSetup,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
        self.guard_report(
            crate::users::report_facility(&p.kind),
            crate::security::Action::Print,
        )?;
        if let Some(refused) = without_print_layout(&p.kind) {
            return Ok(Outcome::Unsupported(refused));
        }
        let report = match self.report(p)? {
            Outcome::Value(report) => report,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        self.printed_report(&report, p, setup)
    }

    /// `report`, the answer to `p`, laid out as a printed document on `setup` (round s32: shared by
    /// printing and Export as PDF, so both write the same bytes). The caller checks that the
    /// report's kind has a print layout.
    ///
    /// # Errors
    /// As [`Api::print_report_document_with`].
    pub(crate) fn printed_report(
        &self,
        report: &Report,
        p: &ReportParams,
        setup: &PrintSetup,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
        let company = match self.cached_books()? {
            Outcome::Value(books) => books.company.name.clone(),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let text = print_text(report)?;
        let page = ReportPage {
            company,
            title: report.title.clone(),
            period: format!("{} to {}", dmy(p.period.from()), dmy(p.period.to())),
            headings: text.headings,
            rows: text.rows.iter().map(|r| r.cells.clone()).collect(),
            notes: text.notes,
            aligns: text
                .aligns
                .iter()
                .map(|a| match a {
                    PrintAlign::Left => ColumnAlign::Left,
                    PrintAlign::Right => ColumnAlign::Right,
                })
                .collect(),
            styles: text
                .rows
                .iter()
                .map(|r| match r.style {
                    PrintRowStyle::Plain => RowStyle::Plain,
                    PrintRowStyle::Band => RowStyle::Band,
                    PrintRowStyle::Total => RowStyle::Total,
                })
                .collect(),
        };
        let rendered = if any_number_of_columns(&p.kind) {
            render_wide_report_pages_with(&page, setup)
        } else {
            render_report_pages_with(&page, setup)
        };
        match rendered {
            Ok(doc) => Ok(Outcome::Value(doc)),
            Err(PrintError::Unsupported { reason }) => Ok(Outcome::unsupported(
                format!("print {}", report.title),
                reason,
            )),
            Err(other) => Err(ApiError::Print(other)),
        }
    }
}

/// What the renderer made of `what`, a refusal of its own as `Unsupported`.
fn printed(
    what: String,
    rendered: Result<PrintedDocument, PrintError>,
) -> Result<Outcome<PrintedDocument>, ApiError> {
    match rendered {
        Ok(doc) => Ok(Outcome::Value(doc)),
        Err(PrintError::Unsupported { reason }) => Ok(Outcome::unsupported(what, reason)),
        Err(other) => Err(ApiError::Print(other)),
    }
}

/// A date as day-month-year, the form the screens print.
fn dmy(d: ledgerly_core::Date) -> String {
    format!("{:02}-{:02}-{}", d.day(), u8::from(d.month()), d.year())
}

/// How a voucher of a kind prints.
enum Layout {
    /// A tax invoice, credit note or debit note, on the tax invoice template.
    TaxDocument,
    /// Particulars with debit and credit, under this title.
    Accounts(&'static str),
    /// A delivery challan, or a sales or purchase order (round s110); a receipt note, a rejection,
    /// a stock journal or a physical stock voucher (round s111).
    StockDocument,
    /// No print layout.
    None,
}

/// The layout of each voucher kind. Every kind is named: a new kind must be decided here.
fn voucher_layout(kind: BaseVoucherKind) -> Layout {
    match kind {
        BaseVoucherKind::Sales | BaseVoucherKind::CreditNote | BaseVoucherKind::DebitNote => {
            Layout::TaxDocument
        }
        BaseVoucherKind::Payment => Layout::Accounts("Payment Voucher"),
        BaseVoucherKind::Receipt => Layout::Accounts("Receipt Voucher"),
        BaseVoucherKind::Journal => Layout::Accounts("Journal Voucher"),
        BaseVoucherKind::Contra => Layout::Accounts("Contra Voucher"),
        BaseVoucherKind::Purchase => Layout::Accounts("Purchase Voucher"),
        BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock => Layout::StockDocument,
        BaseVoucherKind::Memorandum | BaseVoucherKind::ReversingJournal => Layout::None,
    }
}

fn render_error(reason: impl Into<String>) -> PrintError {
    PrintError::Render {
        reason: reason.into(),
    }
}

/// The rows of a voucher page, with how each is drawn.
#[derive(Default)]
struct VoucherRows {
    rows: Vec<Vec<String>>,
    styles: Vec<RowStyle>,
}

impl VoucherRows {
    fn push(&mut self, label: String, debit: String, credit: String, style: RowStyle) {
        self.rows.push(vec![label, debit, credit]);
        self.styles.push(style);
    }

    fn note(&mut self, label: String) {
        self.push(label, String::new(), String::new(), RowStyle::Plain);
    }
}

/// The page of a payment, receipt, journal, contra or purchase voucher: the company, the voucher
/// title, its number and date, then each ledger line under Debit or Credit as stored, the items
/// of a purchase, the totals, and the reference and narration. Nothing is computed beyond the sum
/// of the stored lines, which must agree (a posted voucher has equal debits and credits).
fn voucher_page(books: &Books, voucher: &Voucher, title: &str) -> Result<ReportPage, PrintError> {
    match voucher.status {
        VoucherStatus::Regular | VoucherStatus::PostDated => {}
        VoucherStatus::Optional => {
            return Err(PrintError::Unsupported {
                reason: "an optional voucher is not in the books and does not print".to_owned(),
            });
        }
        VoucherStatus::Cancelled => {
            return Err(PrintError::Unsupported {
                reason: "a cancelled voucher has no amounts to print".to_owned(),
            });
        }
    }
    let mut out = VoucherRows::default();
    let (debit, credit) = ledger_rows(books, voucher, &mut out)?;
    item_rows(books, voucher, &mut out)?;
    out.push(
        "Total".to_owned(),
        format_inr(debit),
        format_inr(credit),
        RowStyle::Total,
    );
    if let Some(reference) = &voucher.reference {
        let on = voucher
            .reference_date
            .map_or_else(String::new, |d| format!(" dated {}", dmy(d)));
        out.note(format!("Reference: {reference}{on}"));
    }
    if !voucher.narration.is_empty() {
        out.note(format!("Narration: {}", voucher.narration));
    }
    let number = voucher
        .number
        .as_deref()
        .map_or("not allocated".to_owned(), str::to_owned);
    Ok(ReportPage {
        company: books.company.name.clone(),
        title: title.to_owned(),
        period: format!("No. {number}, dated {}", dmy(voucher.date)),
        headings: vec![
            "Particulars".to_owned(),
            "Debit".to_owned(),
            "Credit".to_owned(),
        ],
        rows: out.rows,
        notes: Vec::new(),
        aligns: vec![ColumnAlign::Left, ColumnAlign::Right, ColumnAlign::Right],
        styles: out.styles,
    })
}

/// The ledger lines as rows, and the debit and credit sums (which must agree).
fn ledger_rows(
    books: &Books,
    voucher: &Voucher,
    out: &mut VoucherRows,
) -> Result<(Paise, Paise), PrintError> {
    let (mut debit, mut credit) = (Paise::ZERO, Paise::ZERO);
    for line in &voucher.ledger_lines {
        let ledger =
            books.masters.ledgers.get(&line.ledger).ok_or_else(|| {
                render_error(format!("ledger {} is not in the books", line.ledger.0))
            })?;
        let amount = format_inr(line.amount.amount);
        match line.amount.side {
            DrCr::Dr => {
                debit = debit.checked_add(line.amount.amount).map_err(overflow)?;
                out.push(ledger.name.clone(), amount, String::new(), RowStyle::Plain);
            }
            DrCr::Cr => {
                credit = credit.checked_add(line.amount.amount).map_err(overflow)?;
                out.push(ledger.name.clone(), String::new(), amount, RowStyle::Plain);
            }
        }
    }
    if debit != credit {
        return Err(render_error(
            "the voucher's debits and credits differ, so it is not printed",
        ));
    }
    Ok((debit, credit))
}

/// The stock lines of the voucher, under an "Items" heading, as stored.
fn item_rows(books: &Books, voucher: &Voucher, out: &mut VoucherRows) -> Result<(), PrintError> {
    if voucher.inventory_lines.is_empty() {
        return Ok(());
    }
    out.push(
        "Items".to_owned(),
        String::new(),
        String::new(),
        RowStyle::Band,
    );
    for line in &voucher.inventory_lines {
        let item = books.masters.stock_items.get(&line.item).ok_or_else(|| {
            render_error(format!("stock item {} is not in the books", line.item.0))
        })?;
        let unit = books
            .masters
            .units
            .get(&line.unit)
            .ok_or_else(|| render_error(format!("unit {} is not in the books", line.unit.0)))?;
        let billed = line.refs.billed.map_or_else(String::new, |b| {
            format!(", {} {} billed", b.0.normalize(), unit.symbol)
        });
        out.note(format!(
            "{}: {} {}{billed} at {} = {}",
            item.name,
            line.qty.0.normalize(),
            unit.symbol,
            line.rate.0.normalize(),
            format_inr(line.amount)
        ));
    }
    Ok(())
}

fn overflow(_: ledgerly_core::MoneyError) -> PrintError {
    render_error("an amount on the voucher is too large to add")
}

/// What the engine says of an item invoice besides its stored tax lines, which carry no HSN code,
/// no exempt value and no word on an export.
#[derive(Default)]
struct TaxFacts {
    /// The lines by HSN or SAC code and rate; empty when the stored lines alone are used.
    groups: Vec<TaxGroup>,
    /// On an export or a supply to an SEZ, whether integrated tax is paid on it.
    zero_rated: Option<bool>,
}

/// The tax of an item invoice grouped by HSN or SAC code and rate, from the engine's own
/// per-line figures (the stored GST lines carry neither). Each head is summed unrounded over the
/// group's lines and rounded once to the paisa, as the engine rounds a voucher's heads; the
/// printer checks the groups add up to the stored lines. No groups (the stored lines alone are
/// used) when the voucher has no item lines, an item has no HSN, the engine does not answer, or a
/// head rate is not found on the stored lines.
///
/// The inner `Err` is the reason a sale without a tax line cannot be printed: it is an exempt
/// supply (a bill of supply), an export under bond, or one whose tax was never worked out, and
/// only the engine can say which.
fn tax_facts(
    books: &Books,
    v: &Voucher,
    kind: BaseVoucherKind,
    gst: &StoredGst,
) -> Result<Result<TaxFacts, String>, ApiError> {
    if v.inventory_lines.is_empty() {
        return Ok(Ok(TaxFacts::default()));
    }
    let pack = load_pack(BUNDLED_RATE_PACK)?;
    let breakup = match compute_for(books, v, &pack)? {
        Outcome::Value(breakup) => breakup,
        Outcome::Unsupported(u)
            if kind == BaseVoucherKind::Sales && gst.lines.is_empty() && !v.reverse_charge =>
        {
            return Ok(Err(format!(
                "the sale charges no tax, and whether it is a tax invoice or a bill of supply is \
                 not known: {}: {}",
                u.what, u.reason
            )));
        }
        Outcome::Unsupported(_) => return Ok(Ok(TaxFacts::default())),
    };
    let party = books.masters.party_of_document(v).map(|p| p.registration);
    let abroad = matches!(
        party,
        Some(RegistrationType::Overseas | RegistrationType::Sez)
    );
    let taxable = breakup.lines.iter().any(|l| !l.rate_percent.is_zero());
    Ok(Ok(TaxFacts {
        groups: group_lines(books, v, kind, gst, &breakup).unwrap_or_default(),
        zero_rated: (kind == BaseVoucherKind::Sales && abroad && taxable)
            .then(|| breakup.lines.iter().any(|l| !l.igst.is_zero())),
    }))
}

/// Whether a line is an exempt supply (CGST Act s.2(47)): exempt, nil-rated or non-taxable, or a
/// taxable item the company supplies at 0%, which is nil-rated. On a purchase-side note a 0% line
/// is one whose supplier charges no tax, which says nothing of the goods.
fn is_exempt(kind: BaseVoucherKind, line: &LineTax) -> bool {
    match line.taxability {
        Taxability::Exempt | Taxability::NilRated | Taxability::NonGst => true,
        Taxability::Taxable => {
            matches!(kind, BaseVoucherKind::Sales | BaseVoucherKind::CreditNote)
                && line.rate_percent.is_zero()
        }
    }
}

/// One group being added up.
struct Acc {
    hsn: String,
    total_rate: Decimal,
    exempt: bool,
    lines: Vec<usize>,
    taxable: Paise,
    cgst: Decimal,
    sgst: Decimal,
    igst: Decimal,
}

/// The engine's lines gathered by item HSN code and total rate, heads summed unrounded.
fn accumulate(
    books: &Books,
    v: &Voucher,
    kind: BaseVoucherKind,
    breakup: &ledgerly_gst::compute::GstBreakup,
) -> Option<Vec<Acc>> {
    let mut accs: Vec<Acc> = Vec::new();
    for line in &breakup.lines {
        let LineSource::Inventory { index } = line.source else {
            return None;
        };
        let inv = v.inventory_lines.get(index)?;
        let hsn = books
            .masters
            .stock_items
            .get(&inv.item)?
            .hsn
            .as_ref()?
            .as_str();
        let exempt = is_exempt(kind, line);
        let at = accs
            .iter()
            .position(|a| a.hsn == hsn && a.total_rate == line.rate_percent && a.exempt == exempt);
        let at = if let Some(at) = at {
            at
        } else {
            accs.push(Acc {
                hsn: hsn.to_owned(),
                total_rate: line.rate_percent,
                exempt,
                lines: Vec::new(),
                taxable: Paise::ZERO,
                cgst: Decimal::ZERO,
                sgst: Decimal::ZERO,
                igst: Decimal::ZERO,
            });
            accs.len().checked_sub(1)?
        };
        let acc = accs.get_mut(at)?;
        acc.lines.push(index);
        acc.taxable = acc.taxable.checked_add(line.taxable).ok()?;
        acc.cgst = acc.cgst.checked_add(line.cgst)?;
        acc.sgst = acc.sgst.checked_add(line.sgst.checked_add(line.utgst)?)?;
        acc.igst = acc.igst.checked_add(line.igst)?;
    }
    Some(accs)
}

fn group_lines(
    books: &Books,
    v: &Voucher,
    kind: BaseVoucherKind,
    gst: &StoredGst,
    breakup: &ledgerly_gst::compute::GstBreakup,
) -> Option<Vec<TaxGroup>> {
    let accs = accumulate(books, v, kind, breakup)?;
    let head_rate = |kinds: &[TaxLedgerKind], total: Decimal, half: bool| -> Option<Rate> {
        gst.lines
            .iter()
            .filter(|l| kinds.contains(&l.kind))
            .map(|l| l.rate_percent)
            .find(|r| {
                if half {
                    r.0.checked_add(r.0) == Some(total)
                } else {
                    r.0 == total
                }
            })
    };
    let round = |d: Decimal| round_rupees_to_paise(d, RoundingRule::HalfUpToPaise).ok();
    accs.into_iter()
        .map(|a| {
            // A head without tax has no rate to find: an exempt line, or one supplied under bond.
            let tax = |kinds: &[TaxLedgerKind], amount: Decimal, half: bool| {
                if amount.is_zero() {
                    return Some(None);
                }
                Some(Some(GroupTax {
                    rate: head_rate(kinds, a.total_rate, half)?,
                    tax: round(amount)?,
                }))
            };
            Some(TaxGroup {
                hsn: a.hsn.clone(),
                lines: a.lines.clone(),
                taxable: a.taxable,
                exempt: a.exempt,
                central: tax(&[TaxLedgerKind::Cgst], a.cgst, true)?,
                state: tax(&[TaxLedgerKind::Sgst, TaxLedgerKind::Utgst], a.sgst, true)?,
                integrated: tax(&[TaxLedgerKind::Igst], a.igst, false)?,
            })
        })
        .collect()
}

impl Api {
    /// Renders tax document `id` with what the IRP and the e-way bill portal gave and, on a
    /// sales invoice, the company's UPI payment code (round s23).
    fn render_tax_document(
        &self,
        id: VoucherId,
        kind: BaseVoucherKind,
        template: &ledgerly_print::template::Template,
        gst: &StoredGst,
        setup: &PrintSetup,
        facts: &TaxFacts,
    ) -> Result<Result<PrintedDocument, PrintError>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => {
                return Ok(Err(PrintError::Unsupported { reason: u.reason }));
            }
        };
        let voucher = books
            .vouchers
            .get(&id)
            .ok_or(ApiError::UnknownVoucher { id: id.0 })?;
        let status = self.edoc_events_of(id)?;
        let ack_date = status
            .irn
            .as_ref()
            .map_or_else(String::new, |r| print_time(r.ack_at));
        let active = status
            .irn
            .as_ref()
            .filter(|_| status.irn_cancelled_at.is_none());
        let edoc = EDocPrint {
            irn: active.map(|r| (r.irn.as_str(), r.ack_no, ack_date.as_str())),
            signed_qr: active.and_then(|r| r.signed_qr.as_deref()),
            ewb_no: status.active_ewb().map(|e| e.ewb_no),
        };
        let vpa = self.upi_address()?;
        let payee_name = books
            .company
            .mailing_name
            .clone()
            .unwrap_or_else(|| books.company.name.clone());
        let upi = vpa
            .as_deref()
            .filter(|_| kind == BaseVoucherKind::Sales)
            .map(|vpa| UpiPayee {
                vpa,
                name: payee_name.as_str(),
            });
        let letterhead = match self.letterhead(books, kind == BaseVoucherKind::Sales)? {
            Ok(own) => own,
            Err(reason) => return Ok(Err(PrintError::Unsupported { reason })),
        };
        let delivery = match crate::delivery_address::recorded(books, voucher) {
            Ok(delivery) => delivery,
            Err(reason) => return Ok(Err(PrintError::Unsupported { reason })),
        };
        let extras = InvoiceExtras {
            delivery: delivery
                .as_ref()
                .map(crate::delivery_address::Recorded::printed),
            declaration: kind == BaseVoucherKind::Sales
                && edoc.irn.is_none()
                && self.carries_declaration(books, voucher)?,
            letterhead: Some(&letterhead),
            upi,
            edoc: (edoc.irn.is_some() || edoc.ewb_no.is_some()).then_some(edoc),
            zero_rated: facts.zero_rated.map(|on_payment| ZeroRated {
                on_payment,
                country: destination(books, voucher),
            }),
            mark_copies: edoc.irn.is_none(),
        };
        Ok(render_invoice_pages_extras(
            template,
            voucher,
            books,
            gst,
            &extras,
            setup,
            &facts.groups,
        ))
    }
}

/// The country an export goes to: the party's, or the code typed on the voucher. A party's form
/// starts at India, which is no destination of an export; `None` when neither names another. No
/// dated change takes a party abroad or to another country, so the ledger's first details do.
fn destination<'a>(books: &'a Books, v: &'a Voucher) -> Option<&'a str> {
    let party = v
        .party
        .and_then(|id| books.masters.ledgers.get(&id))
        .and_then(|l| l.party.as_ref())
        .filter(|p| p.registration == RegistrationType::Overseas)?;
    [
        Some(party.address.country.as_str()),
        v.rare.extra.get(EXPORT_COUNTRY_CODE_KEY).map(|c| &**c),
    ]
    .into_iter()
    .flatten()
    .map(str::trim)
    .find(|c| !c.is_empty() && !c.eq_ignore_ascii_case("india"))
}

/// A portal time as the invoice prints it, "05-Oct-2026 15:18" (IST).
fn print_time(at: time::OffsetDateTime) -> String {
    let at = at.to_offset(crate::einvoice_irn::IST);
    let month = match at.month() {
        time::Month::January => "Jan",
        time::Month::February => "Feb",
        time::Month::March => "Mar",
        time::Month::April => "Apr",
        time::Month::May => "May",
        time::Month::June => "Jun",
        time::Month::July => "Jul",
        time::Month::August => "Aug",
        time::Month::September => "Sep",
        time::Month::October => "Oct",
        time::Month::November => "Nov",
        time::Month::December => "Dec",
    };
    format!(
        "{:02}-{month}-{} {:02}:{:02}",
        at.day(),
        at.year(),
        at.hour(),
        at.minute()
    )
}

/// Whether a report of `kind` can have more columns than a page is wide, so that its widths are
/// checked before it prints (the registers and the cash and bank book, round s111).
fn any_number_of_columns(kind: &ReportKind) -> bool {
    matches!(
        kind,
        ReportKind::Register(_) | ReportKind::Analysis(AnalysisKind::CashBankBook)
    )
}

/// Why a report of `kind` cannot be printed, or exported as PDF, when it has no print layout;
/// `None` for the kinds that have one.
pub(crate) fn without_print_layout(kind: &ReportKind) -> Option<ledgerly_core::Unsupported> {
    let printable = match kind {
        ReportKind::TrialBalance
        | ReportKind::BalanceSheet
        | ReportKind::ProfitAndLoss
        | ReportKind::DayBook
        | ReportKind::LedgerVouchers(_)
        | ReportKind::Register(_)
        | ReportKind::Analysis(AnalysisKind::CashBankBook) => true,
        ReportKind::GroupSummary(_)
        | ReportKind::GroupLedgers(_)
        | ReportKind::Outstanding { .. }
        | ReportKind::StockSummary
        | ReportKind::GodownSummary
        | ReportKind::BatchSummary
        | ReportKind::CostCategorySummary
        | ReportKind::CostCentreBreakup(_)
        | ReportKind::CostLedgerBreakup(_)
        | ReportKind::ChequeRegister
        | ReportKind::Analysis(
            AnalysisKind::RatioAnalysis
            | AnalysisKind::CashFlow
            | AnalysisKind::CashFlowSummary
            | AnalysisKind::FundsFlow
            | AnalysisKind::FundsFlowSummary
            | AnalysisKind::BudgetVariance(_)
            | AnalysisKind::TrialBalanceBudget(_)
            | AnalysisKind::GroupSummaryBudget(..)
            | AnalysisKind::MsmeDues
            | AnalysisKind::MsmeYearEnd
            | AnalysisKind::MsmeInterest
            | AnalysisKind::MsmePaidLater
            | AnalysisKind::CashFlowProjection { .. }
            | AnalysisKind::Schedule3BalanceSheet
            | AnalysisKind::Schedule3ProfitAndLoss
            | AnalysisKind::Interest
            | AnalysisKind::LedgerInterest(_)
            | AnalysisKind::InCurrency(..)
            | AnalysisKind::CreditLimits,
        )
        | ReportKind::Forex(_)
        | ReportKind::Audit(_) => false,
    };
    (!printable).then(|| ledgerly_core::Unsupported {
        what: "print report".to_owned(),
        reason: "reports have no print layout yet; export the report to CSV or XLSX (Ctrl+E) \
                 instead"
            .to_owned(),
    })
}
