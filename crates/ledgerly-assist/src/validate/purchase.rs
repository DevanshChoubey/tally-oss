//! A supplier's bill as the purchase form's own entry, and its printed figures against the
//! engine's (round s112).
//!
//! The purchase form sends the engine an *entry*: the header and the particulars or stock lines,
//! with no party line, no tax line and no total. The engine answers with the lines that post. A
//! bill the assistant read goes the same way, so a read bill and a typed one become the same
//! voucher:
//!
//! 1. [`purchase_entry`] makes the entry from the draft and the person's [`PurchaseChoices`];
//! 2. the caller asks the engine for its lines and figures, as the form does;
//! 3. [`compare_printed`] sets every figure printed on the bill beside the engine's, and
//!    [`first_difference`] says which one blocks the draft.
//!
//! Nothing printed is ever posted: a printed tax, total or round-off only has to agree.

use ledgerly_core::{
    Date, DrCr, Gstin, LedgerId, Paise, SignedAmount, StateCode, StockItemId, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, Books, InventoryLine, LedgerLine, Masters, RegistrationType, TaxLedgerKind,
    Voucher, VoucherMode, VoucherStatus,
};

use super::{DraftCheck, Halt, HeadSums, Step, check_gstin, check_supplier_state, pick_type, read};
use crate::proposal::{DraftLine, VoucherDraft};
use crate::seam::AssistError;

mod items;
pub use items::{LineAmount, item_notes, line_amount, rate_difference, same_unit};

/// What the person gave beside the bill. Nothing here is read from the document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PurchaseChoices {
    /// The day to enter the purchase on, when it is not the bill's own date.
    pub voucher_date: Option<Date>,
    /// The place of supply the person gave, or confirmed as printed.
    pub place_of_supply: Option<StateCode>,
    /// Which of the company's GSTINs the bill is made out to, in a company with several.
    pub registration: Option<Gstin>,
    /// Whether the purchase is under reverse charge; `None` follows the ledgers of the lines.
    pub reverse_charge: Option<bool>,
    /// The date of supply of a purchase under reverse charge.
    pub supply_date: Option<Date>,
    /// The purchase ledger the item rows post to.
    pub account: Option<LedgerId>,
    /// The stock item of a row, by the row's index: for a row the reader matched to none, or one
    /// the person matches to another item.
    pub items: Vec<(usize, StockItemId)>,
    /// The rows that print no unit and whose quantity the person says is in the item's.
    pub units_checked: Vec<usize>,
    /// The person enters the bill's value on ledgers and keeps its item rows out of stock.
    pub by_ledger: bool,
}

/// What the engine computed for an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineFigures {
    /// The value of the lines before tax.
    pub taxable: Paise,
    /// CGST.
    pub cgst: Paise,
    /// SGST.
    pub sgst: Paise,
    /// UTGST.
    pub utgst: Paise,
    /// IGST.
    pub igst: Paise,
    /// Cess.
    pub cess: Paise,
    /// The round-off line, signed.
    pub round_off: Paise,
    /// The value of the bill.
    pub total: Paise,
}

/// A figure the bill prints, beside the engine's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintedFigure {
    /// The draft field, such as `lines.cgst`, `document_tax` or `document_total`.
    pub field: String,
    /// The figure in words, such as `CGST`.
    pub label: String,
    /// As printed; `None` when the bill's was not read.
    pub printed: Option<Paise>,
    /// The engine's.
    pub engine: Paise,
}

impl PrintedFigure {
    /// Whether the figure stands in the way: printed and different, or not read while the engine
    /// has an amount there that nothing on the bill supports.
    #[must_use]
    pub fn differs(&self) -> bool {
        match self.printed {
            Some(printed) => printed != self.engine,
            None => !self.engine.is_zero(),
        }
    }
}

/// The entry the purchase form would send the engine for this bill: its header and particulars,
/// with no party line and no tax. [`DraftCheck::Blocked`] names the first thing the person still
/// has to give or correct.
///
/// # Errors
/// [`AssistError::Unsupported`] for a draft that is not a purchase, and for a supplier whose ledger
/// names two States.
pub fn purchase_entry(
    d: &VoucherDraft,
    books: &Books,
    threshold_permille: u16,
    choices: &PurchaseChoices,
) -> Result<DraftCheck, AssistError> {
    finish(entry(d, books, threshold_permille, choices))
}

fn finish(step: Step<Voucher>) -> Result<DraftCheck, AssistError> {
    match step {
        Ok(voucher) => Ok(DraftCheck::Ok(voucher)),
        Err(Halt::Blocked { field, reason }) => Ok(DraftCheck::Blocked { field, reason }),
        Err(Halt::Unsupported(u)) => Err(AssistError::Unsupported(u)),
    }
}

fn entry(
    d: &VoucherDraft,
    books: &Books,
    threshold: u16,
    choices: &PurchaseChoices,
) -> Step<Voucher> {
    if d.kind != BaseVoucherKind::Purchase {
        return Err(Halt::unsupported(
            format!("a purchase entry from a {:?} draft", d.kind),
            "only a supplier's bill becomes a purchase",
        ));
    }
    let type_id = pick_type(books, d.kind)?;
    let (date, reference_date) = dates(d, books, threshold, choices)?;
    let party = supplier(d, books, threshold)?;
    let gst = books.company.features.gst;
    if gst && choices.place_of_supply.is_none() {
        return Err(Halt::blocked(
            "place_of_supply",
            "give the place of supply: it decides between CGST with SGST and IGST, and is never guessed",
        ));
    }
    if gst && books.company.registrations.len() > 1 && choices.registration.is_none() {
        return Err(Halt::blocked(
            "registration",
            "the company has several GSTINs; choose the one this bill is made out to",
        ));
    }
    let (mode, ledger_lines, inventory_lines) = if by_items(d, choices) {
        check_credit_lines(d, books, party)?;
        let lines = items::stock_lines(d, books, threshold, choices)?;
        (VoucherMode::ItemInvoice, Vec::new(), lines)
    } else {
        let lines = particulars(d, books, threshold, party)?;
        (VoucherMode::AccountingInvoice, lines, Vec::new())
    };
    let marked = marked_reverse_charge(books, &ledger_lines, &inventory_lines);
    let reverse_charge = gst && choices.reverse_charge.unwrap_or(marked);
    if reverse_charge && choices.supply_date.is_none() {
        return Err(Halt::blocked(
            "supply_date",
            "this purchase is under reverse charge, so the company owes the tax; give the date of supply (CGST Act s.12(3) and s.13(3)), which the bill's date does not decide",
        ));
    }
    let reference = read(d.invoice_number.as_ref(), "invoice_number", threshold)?
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let voucher = Voucher {
        id: VoucherId(0),
        type_id,
        number: None,
        rare: ledgerly_model::RareFields {
            supply_date: choices.supply_date.filter(|_| reverse_charge),
            gst_registration: choices.registration.clone().filter(|_| gst),
            ..ledgerly_model::RareFields::EMPTY
        }
        .into(),
        date,
        status: VoucherStatus::Regular,
        mode,
        party: Some(party),
        place_of_supply: choices.place_of_supply.filter(|_| gst),
        reverse_charge,
        reference: reference.map(Into::into),
        reference_date,
        narration: d.narration.trim().to_owned().into(),
        ledger_lines: ledger_lines.into(),
        inventory_lines: inventory_lines.into(),
        gst: None,
        tally: None,
    };
    if gst {
        check_supplier_state(&voucher, d.kind, books)?;
        check_registered(d, &voucher, books, threshold)?;
    }
    Ok(voucher)
}

/// Whether the bill is entered by its item rows: it has some, and the person did not choose to
/// enter its value on ledgers.
#[must_use]
pub fn by_items(d: &VoucherDraft, choices: &PurchaseChoices) -> bool {
    !choices.by_ledger && (!d.items.is_empty() || d.item_rows_seen.is_some_and(|n| n > 0))
}

/// "Applicable for Reverse Charge" on a ledger or a stock item of the lines, as the purchase form
/// reads it.
fn marked_reverse_charge(books: &Books, ledgers: &[LedgerLine], items: &[InventoryLine]) -> bool {
    let masters = &books.masters;
    ledgers.iter().any(|l| {
        masters
            .ledgers
            .get(&l.ledger)
            .and_then(|m| m.gst.as_ref())
            .is_some_and(|g| g.reverse_charge)
    }) || items.iter().any(|l| {
        masters
            .stock_items
            .get(&l.item)
            .is_some_and(|i| i.reverse_charge)
    })
}

/// The day the purchase is entered on and the bill's own date. A person who types a date for a
/// bill whose date was not read types the bill's date.
fn dates(
    d: &VoucherDraft,
    books: &Books,
    threshold: u16,
    choices: &PurchaseChoices,
) -> Step<(Date, Option<Date>)> {
    let bill = read(d.date.as_ref(), "date", threshold)?
        .copied()
        .or(choices.voucher_date);
    let Some(date) = choices.voucher_date.or(bill) else {
        return Err(Halt::blocked(
            "date",
            "the date is missing or was read with too little confidence; type it in",
        ));
    };
    let begin = books.company.books_begin;
    if date < begin {
        return Err(Halt::blocked(
            "date",
            format!(
                "{date} is before the books begin on {begin}; give a later day to enter the purchase on (the bill keeps its own date), or enter what is still owed as an opening bill of the supplier"
            ),
        ));
    }
    Ok((date, bill))
}

/// The supplier's ledger, which the reader matched or the person chose. The bill's GSTIN must be
/// one of that ledger's.
fn supplier(d: &VoucherDraft, books: &Books, threshold: u16) -> Step<LedgerId> {
    let Some(party) = super::resolve_party(d, books, threshold)? else {
        return Err(Halt::blocked(
            "party",
            "no ledger is chosen for the supplier; choose one, or create it with the name and GSTIN on the bill",
        ));
    };
    check_gstin(d, books, Some(party), threshold)?;
    Ok(party)
}

/// A bill that prints a GSTIN is from a registered supplier. A ledger that says Unregistered would
/// post it without credit and leave it out of the GSTR-2B match, so the ledger is corrected first.
fn check_registered(d: &VoucherDraft, v: &Voucher, books: &Books, threshold: u16) -> Step<()> {
    let Some(gstin) = read(d.supplier_gstin.as_ref(), "supplier_gstin", threshold)? else {
        return Ok(());
    };
    let registration = books.masters.party_of_supply(v).map(|p| p.registration);
    match registration {
        Some(RegistrationType::Unregistered | RegistrationType::Consumer) => Err(Halt::blocked(
            "supplier_gstin",
            format!(
                "the bill prints the GSTIN {gstin}, but the supplier's ledger says it is not registered; correct the ledger's registration and GSTIN"
            ),
        )),
        Some(
            RegistrationType::Regular
            | RegistrationType::Composition
            | RegistrationType::Sez
            | RegistrationType::Overseas
            | RegistrationType::Uin,
        )
        | None => Ok(()),
    }
}

/// What a draft line is on a purchase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineIs {
    /// A tax head as printed: checked, never posted.
    Tax(TaxLedgerKind),
    /// The supplier's line: checked, never posted.
    Party,
    /// A value the person's purchase or expense ledger takes.
    Particular,
}

fn line_is(line: &DraftLine, masters: &Masters) -> LineIs {
    if let Some(kind) = printed_head(line, masters) {
        return LineIs::Tax(kind);
    }
    match line.side {
        DrCr::Cr => LineIs::Party,
        DrCr::Dr => LineIs::Particular,
    }
}

/// The tax head of a draft line: its ledger's, or, while no ledger is matched, the head the bill
/// prints as the line's first word.
#[must_use]
pub fn printed_head(line: &DraftLine, masters: &Masters) -> Option<TaxLedgerKind> {
    if let Some(ledger) = line.ledger.and_then(|id| masters.ledgers.get(&id)) {
        return ledger.tax.map(|t| t.kind).filter(|k| gst_head(*k));
    }
    let word = line
        .ledger_name
        .value
        .split(|c: char| !c.is_ascii_alphabetic())
        .find(|w| !w.is_empty())?
        .to_ascii_lowercase();
    match word.as_str() {
        "cgst" => Some(TaxLedgerKind::Cgst),
        "sgst" => Some(TaxLedgerKind::Sgst),
        "utgst" => Some(TaxLedgerKind::Utgst),
        "igst" => Some(TaxLedgerKind::Igst),
        "cess" => Some(TaxLedgerKind::Cess),
        _ => None,
    }
}

fn gst_head(kind: TaxLedgerKind) -> bool {
    match kind {
        TaxLedgerKind::Cgst
        | TaxLedgerKind::Sgst
        | TaxLedgerKind::Utgst
        | TaxLedgerKind::Igst
        | TaxLedgerKind::Cess => true,
        TaxLedgerKind::Tds | TaxLedgerKind::Tcs | TaxLedgerKind::Other => false,
    }
}

/// Every credit line of the draft must be the supplier's: another is never dropped.
fn check_credit_lines(d: &VoucherDraft, books: &Books, party: LedgerId) -> Step<()> {
    for (index, line) in d.lines.iter().enumerate() {
        let credit = line_is(line, &books.masters) == LineIs::Party;
        if credit && line.ledger.is_some_and(|id| id != party) {
            return Err(Halt::blocked(
                format!("lines[{index}].ledger"),
                "a credit line that is not the supplier's is not read into a purchase; open the draft in the purchase form",
            ));
        }
    }
    Ok(())
}

/// The purchase's particulars: every value line, each on the ledger the person chose for it.
fn particulars(
    d: &VoucherDraft,
    books: &Books,
    threshold: u16,
    party: LedgerId,
) -> Step<Vec<LedgerLine>> {
    check_credit_lines(d, books, party)?;
    let mut lines = Vec::new();
    for (index, line) in d.lines.iter().enumerate() {
        match line_is(line, &books.masters) {
            LineIs::Tax(_) | LineIs::Party => {}
            LineIs::Particular => lines.push(particular(index, line, books, threshold)?),
        }
    }
    if lines.is_empty() {
        return Err(Halt::blocked(
            "lines",
            "no taxable value was read from the bill; open the draft in the purchase form and type it",
        ));
    }
    Ok(lines)
}

fn particular(index: usize, line: &DraftLine, books: &Books, threshold: u16) -> Step<LedgerLine> {
    let ledger_field = format!("lines[{index}].ledger");
    let amount_field = format!("lines[{index}].amount");
    let Some(ledger) = line
        .ledger
        .filter(|id| books.masters.ledgers.contains_key(id))
    else {
        return Err(Halt::blocked(
            ledger_field,
            format!(
                "choose the purchase or expense ledger for '{}'",
                line.ledger_name.value
            ),
        ));
    };
    let Some(amount) = read(Some(&line.amount), &amount_field, threshold)? else {
        return Err(Halt::blocked(
            amount_field,
            "the amount was read with too little confidence; type it in",
        ));
    };
    if amount.is_zero() || amount.is_negative() {
        return Err(Halt::blocked(
            amount_field,
            "the amount must be more than zero",
        ));
    }
    Ok(LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount: SignedAmount {
            amount: *amount,
            side: line.side,
        },
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    })
}

/// Every figure the bill prints beside the engine's, in the order the bill has them. A head neither
/// prints nor computes is left out.
///
/// # Errors
/// [`AssistError::Output`] when a confidence is malformed or an amount overflows.
pub fn compare_printed(
    d: &VoucherDraft,
    books: &Books,
    threshold_permille: u16,
    figures: &EngineFigures,
) -> Result<Vec<PrintedFigure>, AssistError> {
    compared(d, books, threshold_permille, figures).map_err(|halt| match halt {
        Halt::Blocked { field, reason } => AssistError::Output {
            reason: format!("{field}: {reason}"),
        },
        Halt::Unsupported(u) => AssistError::Unsupported(u),
    })
}

/// The printed amounts of the lines that are neither the supplier's nor a tax head's, together.
fn taxable_read(d: &VoucherDraft, books: &Books, threshold: u16) -> Step<Option<Paise>> {
    let mut taxable: Option<Paise> = None;
    for (index, line) in d.lines.iter().enumerate() {
        if line_is(line, &books.masters) != LineIs::Particular {
            continue;
        }
        let field = format!("lines[{index}].amount");
        if let Some(amount) = read(Some(&line.amount), &field, threshold)? {
            taxable = Some(taxable.unwrap_or(Paise::ZERO).checked_add(*amount)?);
        }
    }
    Ok(taxable)
}

fn compared(
    d: &VoucherDraft,
    books: &Books,
    threshold: u16,
    figures: &EngineFigures,
) -> Step<Vec<PrintedFigure>> {
    let mut out = Vec::new();
    let taxable = taxable_read(d, books, threshold)?;
    if let Some(printed) = taxable {
        out.push(PrintedFigure {
            field: "taxable_value".to_owned(),
            label: "Taxable value".to_owned(),
            printed: Some(printed),
            engine: figures.taxable,
        });
    }
    let heads = [
        (TaxLedgerKind::Cgst, "cgst", "CGST", figures.cgst),
        (TaxLedgerKind::Sgst, "sgst", "SGST", figures.sgst),
        (TaxLedgerKind::Utgst, "utgst", "UTGST", figures.utgst),
        (TaxLedgerKind::Igst, "igst", "IGST", figures.igst),
        (TaxLedgerKind::Cess, "cess", "Cess", figures.cess),
    ];
    for (kind, name, label, engine) in heads {
        let mut printed = None;
        for (index, line) in d.lines.iter().enumerate() {
            if printed_head(line, &books.masters) != Some(kind) {
                continue;
            }
            let field = format!("lines[{index}].amount");
            if let Some(amount) = read(Some(&line.amount), &field, threshold)? {
                printed = Some(printed.unwrap_or(Paise::ZERO).checked_add(*amount)?);
            }
        }
        if printed.is_some() || !engine.is_zero() {
            out.push(PrintedFigure {
                field: format!("lines.{name}"),
                label: label.to_owned(),
                printed,
                engine,
            });
        }
    }
    if let Some(tax) = read(d.document_tax.as_ref(), "document_tax", threshold)? {
        out.push(PrintedFigure {
            field: "document_tax".to_owned(),
            label: "Total tax".to_owned(),
            printed: Some(*tax),
            engine: HeadSums {
                cgst: figures.cgst,
                sgst: figures.sgst,
                utgst: figures.utgst,
                igst: figures.igst,
                cess: figures.cess,
            }
            .total()?,
        });
    }
    if let Some(round_off) = read(d.round_off.as_ref(), "round_off", threshold)? {
        out.push(PrintedFigure {
            field: "round_off".to_owned(),
            label: "Round-off".to_owned(),
            printed: Some(*round_off),
            engine: figures.round_off,
        });
    }
    let supplier = d
        .lines
        .iter()
        .find(|l| line_is(l, &books.masters) == LineIs::Party);
    let total = match read(d.document_total.as_ref(), "document_total", threshold)? {
        Some(total) => Some(total),
        None => read(supplier.map(|l| &l.amount), "document_total", threshold)?,
    };
    out.push(PrintedFigure {
        field: "document_total".to_owned(),
        label: "Total".to_owned(),
        printed: total.copied(),
        engine: figures.total,
    });
    Ok(out)
}

/// The first printed figure that stands in the way, as a blocked draft with both figures.
#[must_use]
pub fn first_difference(figures: &[PrintedFigure]) -> Option<(String, String)> {
    let figure = figures.iter().find(|f| f.differs())?;
    let engine = figure.engine.to_rupees();
    let reason = match figure.printed {
        Some(printed) => format!(
            "{} on the bill is {} but the engine computes {engine}",
            figure.label,
            printed.to_rupees()
        ),
        None => format!(
            "{} was not read from the bill, and the engine computes {engine}; check it against the bill in the purchase form",
            figure.label
        ),
    };
    Some((figure.field.clone(), reason))
}

/// Whether the bill charges no tax: no tax printed, or every printed tax nil.
///
/// # Errors
/// As [`compare_printed`].
pub fn charges_no_tax(
    d: &VoucherDraft,
    books: &Books,
    threshold_permille: u16,
) -> Result<bool, AssistError> {
    let nil = EngineFigures {
        taxable: Paise::ZERO,
        cgst: Paise::ZERO,
        sgst: Paise::ZERO,
        utgst: Paise::ZERO,
        igst: Paise::ZERO,
        cess: Paise::ZERO,
        round_off: Paise::ZERO,
        total: Paise::ZERO,
    };
    Ok(compare_printed(d, books, threshold_permille, &nil)?
        .iter()
        .filter(|f| f.field.starts_with("lines.") || f.field == "document_tax")
        .all(|f| f.printed.is_none_or(Paise::is_zero)))
}

/// The State a bill prints as its place of supply (`Karnataka (29)`, `29-Karnataka`, `Karnataka`),
/// or `None` when it names none, or a code and a name that are two States. It is only an offer: the
/// place counts once the person confirms it.
#[must_use]
pub fn printed_place(text: &str) -> Option<StateCode> {
    let codes: Vec<&str> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|t| !t.is_empty())
        .collect();
    let words = |s: &str| {
        s.split(|c: char| !c.is_alphabetic())
            .map(str::to_lowercase)
            // "Karnataka, State Code: 29"
            .filter(|t| !t.is_empty() && t != "code" && t != "state")
            .collect::<Vec<_>>()
    };
    let named = words(text);
    let by_name = StateCode::all()
        // Codes 25 and 28 are kept for old invoices; a name never means them.
        .filter(|s| !s.name().contains("(before"))
        .find(|s| words(s.name()) == named);
    match (codes.as_slice(), named.is_empty()) {
        ([], false) => by_name,
        // 99 is the Centre's jurisdiction, no place of supply.
        ([code], true) => StateCode::new(code.parse().ok()?)
            .ok()
            .filter(|s| s.get() != 99),
        ([code], false) => {
            let printed = StateCode::new(code.parse().ok()?).ok()?;
            (by_name == Some(printed)).then_some(printed)
        }
        ([], true) | ([_, _, ..], _) => None,
    }
}
