//! A debit note raised on a customer's invoice in GSTR-1 (round s105).
//!
//! Sources, read 2026-12-20:
//!
//! * CGST Act s.34(3) and (4): where the tax invoice's value or tax is found to be less than what
//!   is payable, the supplier "shall issue to the recipient a debit note", and shall "declare the
//!   details of such debit note in the return for the month during which such debit note has been
//!   issued" (<https://cbic-gst.gov.in/hindi/CGST-bill-e.html>). So the note is placed by its own
//!   date, not by the date of its invoice.
//! * GSTN manual "Creation of Outward Supplies Return in GSTR-1", Table 9B
//!   (<https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm>):
//!   a CDNR note has a Note Type of Debit or Credit (6.7); a CDNUR note has a Type of B2CL,
//!   exports without payment or exports with payment (7.4) and a Note Type of Debit or Credit
//!   (7.8); a B2CL note's place of supply is inter-State (7.9). The page names no CDNUR type for
//!   a note on a B2CS invoice.
//! * GST Council flyer, chapter 33: Table 7 is "Taxable supplies (Net of debit notes and credit
//!   notes) to unregistered persons other than the supplies covered in Table 5"
//!   (<https://gstcouncil.gov.in/sites/default/files/e-version-gst-flyers/51_GST_Flyer_Chapter33.pdf>).
//!   So a debit note on a B2CS invoice adds to the Table 7 row of its place and rate.
//!
//! Round s111, both pages read again on 2026-12-25: Table 9B (Unregistered) is "for export
//! invoices" too, with the Type exports with or without payment (7.4) and the Note Type Debit or
//! Credit (7.8), and GSTR-3B's help (<https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm>)
//! fills table 3.1(a) from "9B Credit/Debit Notes pertaining to invoices declared in Tables-4, 5, 6C
//! and 15" and table 3.1(b) from those "pertaining to invoices declared in Table-6A,6B". So a debit
//! note on an export (6A), on a supply to an SEZ (6B) or on a deemed export (6C) is placed: a
//! CDNUR note of the export's type, or a CDNR note of its invoice's type. All its lines are of
//! that one kind of supply and its invoice was reported as the same kind.
//!
//! A debit note is placed like the credit note of the same invoice, with the Note Type Debit and
//! added where a credit note is taken off, in Table 12 too (round s110; the sources are at
//! `gstr1.hsn_credit_notes` in the rule pack). A price rise has no quantity, so it adds value and
//! tax alone. Held back, each with a reason that names the note:
//!
//! * a note with an e-commerce operator on it or on its invoice;
//! * a note with an exempt, nil-rated or non-GST line (the official texts disagree on its table, see
//!   the `nil_notes` module), or with lines of two kinds of supply;
//! * a note to a party outside India that is not on an export (one to a UIN holder is a CDNR note
//!   under the UIN, round s111; the source is in the `gstr1` module docs);
//! * a note whose invoice cannot be found through its reference, whose invoice is not placed in
//!   this return's tables, or whose place of supply, tax heads or rate differ from the invoice's
//!   (a rate changed in between: the tax on the increase would not be the rate that applied);
//! * a note whose supply date is not its date, because the month of the note decides.

use ledgerly_core::{Decimal, Paise, StateCode};
use ledgerly_gst_formats::gstr1::{
    B2bInvoiceType, CdnrNote, CdnurNote, CdnurType, ItemTax, LineItem, NoteKind, RecipientId,
};
use ledgerly_model::{Books, Voucher};

use super::{
    Ctx, Group, LineClass, Part, Placement, Recipient, Step, Stop, document_number, hsn_parts,
    is_inter, judge_numbered, judge_outward, needs, original_invoice, rate_groups, status_gate,
    stored_gst_mismatch,
};
use crate::GstError;
use crate::pack::RulePack;

/// The invoice that `note`, a debit note raised on a customer, raises, when GSTR-1 places the note;
/// else GSTR-1's reason for leaving it out, which names the note. It is the return's own
/// judgement of the note (every check of this module), so another document made from the note,
/// such as its e-invoice, is made only for a note the return holds.
///
/// `note` may be a draft: with no number the number is not checked, and with no GST block and no
/// ledger line there is no posted tax to compare. What the return checks across documents (a
/// number used twice) is not looked at.
///
/// # Errors
/// [`GstError`] as for [`super::build_gstr1`].
pub fn customer_debit_invoice<'a>(
    books: &'a Books,
    note: &Voucher,
    pack: &RulePack,
) -> Result<Result<&'a Voucher, String>, GstError> {
    if !note.rare.customer_debit_note {
        return Ok(Err(
            "the voucher is not a debit note raised on a customer's invoice".to_owned(),
        ));
    }
    let number = match status_gate(note).and_then(|()| match note.number {
        Some(_) => document_number(note),
        None => Ok(String::new()),
    }) {
        Ok(number) => number,
        Err(s) => return Ok(Err(s.reason)),
    };
    let unposted = note.gst.is_none() && note.ledger_lines.is_empty();
    if let Err(s) = judge_numbered(books, note, true, pack, number, unposted)? {
        return Ok(Err(s.reason));
    }
    Ok(original_invoice(books, note).map_err(|s| s.reason))
}

/// The word a message uses for the note: a debit note raised on a customer, or a credit note.
pub(super) fn note_word(v: &Voucher) -> &'static str {
    if v.rare.customer_debit_note {
        "debit note"
    } else {
        "credit note"
    }
}

/// The note's name for a message.
fn label(v: &Voucher) -> String {
    v.number
        .as_deref()
        .map_or_else(|| "a debit note".to_owned(), |n| format!("debit note {n}"))
}

/// What the note's invoice was reported as.
struct Basis {
    /// Where the invoice went.
    table: Table,
    /// Its place of supply; an export invoice has none.
    pos: Option<StateCode>,
    /// Whether it was inter-State.
    inter: bool,
    /// The rates of its rows.
    rates: Vec<Decimal>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Table {
    /// Table 4, 6B or 6C, by the type of the invoice.
    B2b(B2bInvoiceType),
    B2cl,
    B2cs,
    /// Table 6A, with or without payment of tax.
    Export(bool),
}

/// The one kind of supply the lines of a note are of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Nature {
    /// An ordinary taxable, SEZ or deemed export supply, by the type its invoice has.
    Domestic(B2bInvoiceType),
    /// An export, with or without payment of tax.
    Export(bool),
}

impl Nature {
    fn words(self) -> &'static str {
        match self {
            Self::Domestic(B2bInvoiceType::Regular) => "an ordinary taxable supply",
            Self::Domestic(B2bInvoiceType::DeemedExport) => "a deemed export",
            Self::Domestic(B2bInvoiceType::SezWithPayment) => {
                "a supply to an SEZ with payment of IGST"
            }
            Self::Domestic(B2bInvoiceType::SezWithoutPayment) => {
                "a supply to an SEZ without payment of IGST"
            }
            Self::Export(true) => "an export with payment of IGST",
            Self::Export(false) => "an export without payment of IGST",
        }
    }
}

impl Table {
    /// The kind of supply an invoice of this table is.
    fn nature(self) -> Nature {
        match self {
            Self::B2b(inv_type) => Nature::Domestic(inv_type),
            Self::B2cl | Self::B2cs => Nature::Domestic(B2bInvoiceType::Regular),
            Self::Export(with_payment) => Nature::Export(with_payment),
        }
    }
}

fn inter_of(items: &[LineItem]) -> Option<bool> {
    items.first().map(|i| match i.tax {
        ItemTax::Igst(_) => true,
        ItemTax::CgstSgst { .. } => false,
    })
}

fn rates_of(items: &[LineItem]) -> Vec<Decimal> {
    items.iter().map(|i| i.rate.0).collect()
}

/// The basis of an invoice's placement, or the name of the table when it is not one a note can
/// sit on.
fn basis_of(placement: &Placement) -> Result<Basis, &'static str> {
    match placement {
        // Table 4A holds a UIN holder's invoice under its UIN.
        Placement::B2b(RecipientId::Gstin(_) | RecipientId::Uin(_), inv) => inter_of(&inv.items)
            .map(|inter| Basis {
                table: Table::B2b(inv.inv_type),
                pos: Some(inv.pos),
                inter,
                rates: rates_of(&inv.items),
            })
            .ok_or("an invoice with no rate row"),
        Placement::Exp { with_payment, inv } => Ok(Basis {
            table: Table::Export(*with_payment),
            pos: None,
            inter: true,
            rates: inv.items.iter().map(|i| i.rate.0).collect(),
        }),
        Placement::B2cl(pos, inv) => Ok(Basis {
            table: Table::B2cl,
            pos: Some(*pos),
            inter: true,
            rates: rates_of(&inv.items),
        }),
        Placement::B2cs {
            pos, intra, groups, ..
        } => Ok(Basis {
            table: Table::B2cs,
            pos: Some(*pos),
            inter: !*intra,
            rates: groups.iter().map(|g| g.rate).collect(),
        }),
        Placement::NilOnly => Err("only in Table 8"),
        Placement::Cdnr(..) | Placement::Cdnur(..) => Err("a note"),
        Placement::OperatorPays => Err("a sale on which the e-commerce operator pays the tax"),
    }
}

/// The invoice the note names, found through its reference, with the way it was reported.
fn invoice_basis(c: &Ctx<'_>) -> Step<Basis> {
    let name = label(c.v);
    let original = match original_invoice(c.books, c.v) {
        Ok(o) => o,
        Err(s) => return Ok(Err(needs(format!("{name}: {}", s.reason)))),
    };
    if original.rare.ecommerce.is_some() {
        return Ok(Err(needs(format!(
            "unsupported: {name}: a debit note on a sale through an e-commerce operator is not worked out; adjust it in the portal by hand"
        ))));
    }
    let number = original.number.as_deref().unwrap_or_default().trim();
    let part = match judge_outward(c.books, original, false, c.pack)? {
        Ok(part) => part,
        Err(s) => {
            return Ok(Err(needs(format!(
                "{name}: its invoice `{number}` is not in this return's tables ({}), so the note cannot be placed either",
                s.reason
            ))));
        }
    };
    Ok(basis_of(&part.placement).map_err(|table| {
        needs(format!(
            "unsupported: {name}: its invoice `{number}` is {table}, not a B2B, B2CL, B2CS or export invoice; a debit note on it is not decided"
        ))
    }))
}

/// The kind of supply of a line; `None` for an exempt, nil-rated or non-GST one.
fn nature_of(class: LineClass) -> Option<Nature> {
    match class {
        LineClass::Taxable => Some(Nature::Domestic(B2bInvoiceType::Regular)),
        LineClass::Deemed => Some(Nature::Domestic(B2bInvoiceType::DeemedExport)),
        LineClass::Sez(true) => Some(Nature::Domestic(B2bInvoiceType::SezWithPayment)),
        LineClass::Sez(false) => Some(Nature::Domestic(B2bInvoiceType::SezWithoutPayment)),
        LineClass::Export(with_payment) => Some(Nature::Export(with_payment)),
        LineClass::Nil(_) => None,
    }
}

/// The one kind of supply of the note's lines, or why the note is held back: no source places it
/// (see the module docs).
fn gate(c: &Ctx<'_>, classes: &[LineClass], recipient: &Recipient) -> Result<Nature, Stop> {
    let name = label(c.v);
    if c.v.rare.ecommerce.is_some() {
        return Err(needs(format!(
            "unsupported: {name}: a debit note on a sale through an e-commerce operator is not worked out; adjust it in the portal by hand"
        )));
    }
    let mut nature: Option<Nature> = None;
    for class in classes {
        let Some(this) = nature_of(*class) else {
            return Err(needs(format!(
                "unsupported: {name}: a debit note with an exempt, nil-rated or non-GST line: the official texts disagree on Table 8 or Table 9B of GSTR-1 for it (FORM GSTR-9 row 5I looks for it in Table 9B, while Table 9 is headed for the supplies of Tables 4, 5 and 6). Enter this note on the portal by hand: its taxable lines in Table 9B, or in Table 7 for a small sale to an unregistered person, and its other lines in Table 8 or in Table 9B"
            )));
        };
        if nature.is_some_and(|n| n != this) {
            return Err(needs(format!(
                "unsupported: {name}: a debit note with lines of two kinds of supply (ordinary, deemed-export, SEZ or export lines together); enter one debit note for each"
            )));
        }
        nature = Some(this);
    }
    let Some(nature) = nature else {
        return Err(needs(format!("{name}: it has no taxed line")));
    };
    if c.v.rare.supply_date.is_some_and(|d| d != c.v.date) {
        return Err(needs(format!(
            "{name}: its supply date differs from its date; a debit note is declared in the return of the month it is issued, so clear the supply date"
        )));
    }
    match recipient {
        Recipient::Registered(_) | Recipient::UinHolder(_) | Recipient::Unregistered => Ok(nature),
        Recipient::Overseas => match nature {
            Nature::Export(_) => Ok(nature),
            Nature::Domestic(_) => Err(needs(format!(
                "unsupported: {name}: a debit note to a party outside India on a supply that is not an export: no source read places it"
            ))),
        },
    }
}

/// Checks that the note has its invoice's kind of supply, place of supply, tax heads and rates.
fn tie(
    c: &Ctx<'_>,
    groups: &[Group],
    basis: &Basis,
    nature: Nature,
    (pos, inter): (Option<StateCode>, bool),
) -> Option<Stop> {
    let name = label(c.v);
    if nature != basis.table.nature() {
        return Some(needs(format!(
            "{name}: it is on {} but its invoice is {}; a note has the nature of its invoice, so correct the note's sales ledger or its reference",
            nature.words(),
            basis.table.nature().words()
        )));
    }
    if pos != basis.pos || inter != basis.inter {
        return Some(needs(format!(
            "{name}: its place of supply or tax heads differ from those of its invoice; a note has its invoice's place of supply"
        )));
    }
    for g in groups {
        if !basis.rates.contains(&g.rate) {
            return Some(needs(format!(
                "unsupported: {name}: it is taxed at {}% but its invoice was not; a rate changed in between is not decided, so enter the note at the invoice's rate",
                g.rate
            )));
        }
    }
    None
}

/// The whole contribution of a debit note raised on a customer's invoice.
pub(super) fn build(
    c: &Ctx<'_>,
    number: String,
    recipient: &Recipient,
    classes: &[LineClass],
) -> Step<Part> {
    let nature = match gate(c, classes, recipient) {
        Ok(n) => n,
        Err(s) => return Ok(Err(s)),
    };
    let groups = match rate_groups(c, classes)? {
        Ok(g) => g,
        Err(s) => return Ok(Err(s)),
    };
    if !c.unposted
        && let Some(reason) = stored_gst_mismatch(c)?
    {
        return Ok(Err(super::stop(super::Bucket::Mismatch, reason)));
    }
    // An export note has no place of supply (GSTN manual, 7.9).
    let pos = match nature {
        Nature::Export(_) => None,
        Nature::Domestic(_) => {
            if c.v.place_of_supply.is_none() {
                return Ok(Err(needs(format!(
                    "{}: it has no place of supply",
                    label(c.v)
                ))));
            }
            c.v.place_of_supply
        }
    };
    let inter = is_inter(c.breakup.heads);
    let basis = match invoice_basis(c)? {
        Ok(b) => b,
        Err(s) => return Ok(Err(s)),
    };
    if let Some(s) = tie(c, &groups, &basis, nature, (pos, inter)) {
        return Ok(Err(s));
    }
    let value = c
        .breakup
        .total_before_round_off
        .checked_add(c.breakup.round_off)?;
    let note = NoteRow {
        number,
        value,
        items: groups.iter().map(|g| g.item(inter)).collect(),
    };
    let (hsn, hsn_gap) = hsn_parts(c, true)?;
    let placement = place(c, recipient, &basis, note, &groups);
    Ok(placement.map(|placement| Part {
        placement,
        nil: Vec::new(),
        unsettled: None,
        hsn,
        hsn_gap,
        registered: recipient.registered(),
        eco: None,
    }))
}

/// The note's number, value and rate rows.
struct NoteRow {
    number: String,
    value: Paise,
    items: Vec<LineItem>,
}

/// The table the note goes in, from the recipient and from where its invoice went.
fn place(
    c: &Ctx<'_>,
    recipient: &Recipient,
    basis: &Basis,
    note: NoteRow,
    groups: &[Group],
) -> Result<Placement, Stop> {
    let name = label(c.v);
    let unregistered = |ur_type: CdnurType, note: NoteRow| {
        Placement::Cdnur(CdnurNote {
            ur_type,
            kind: NoteKind::Debit,
            num: note.number,
            date: c.v.date,
            value: note.value,
            items: note.items,
        })
    };
    let registered = |ctin: RecipientId, pos, inv_type, note: NoteRow| {
        Placement::Cdnr(
            ctin,
            CdnrNote {
                kind: NoteKind::Debit,
                num: note.number,
                date: c.v.date,
                value: note.value,
                pos,
                reverse_charge: false,
                inv_type,
                items: note.items,
            },
        )
    };
    match (recipient, basis.table, basis.pos) {
        (Recipient::Registered(ctin), Table::B2b(inv_type), Some(pos)) => {
            Ok(registered(ctin.clone().into(), pos, inv_type, note))
        }
        (Recipient::UinHolder(uin), Table::B2b(B2bInvoiceType::Regular), Some(pos)) => Ok(
            registered(uin.clone().into(), pos, B2bInvoiceType::Regular, note),
        ),
        (Recipient::Unregistered, Table::B2cl, Some(pos)) => {
            Ok(unregistered(CdnurType::B2cl { pos }, note))
        }
        (Recipient::Overseas, Table::Export(true), _) => {
            Ok(unregistered(CdnurType::ExportWithPayment, note))
        }
        (Recipient::Overseas, Table::Export(false), _) => {
            Ok(unregistered(CdnurType::ExportWithoutPayment, note))
        }
        (Recipient::Unregistered, Table::B2cs, Some(pos)) => Ok(Placement::B2cs {
            pos,
            intra: !basis.inter,
            groups: groups.to_vec(),
            credit: false,
        }),
        (
            Recipient::Registered(_)
            | Recipient::Unregistered
            | Recipient::Overseas
            | Recipient::UinHolder(_),
            Table::B2b(_) | Table::B2cl | Table::B2cs | Table::Export(_),
            _,
        ) => Err(needs(format!(
            "{name}: its recipient is not registered as its invoice's recipient was; correct the party or the reference"
        ))),
    }
}
