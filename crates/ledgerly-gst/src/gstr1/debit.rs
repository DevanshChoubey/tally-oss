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
//! A debit note is placed like the credit note of the same invoice, with the Note Type Debit and
//! added where a credit note is taken off, in Table 12 too (round s110; the sources are at
//! `gstr1.hsn_credit_notes` in the rule pack). A price rise has no quantity, so it adds value and
//! tax alone. Held back, each with a reason that names the note:
//!
//! * a note with an e-commerce operator on it or on its invoice;
//! * a note with an exempt, nil-rated or non-GST line (the official texts disagree on its table, see
//!   the `nil_notes` module), or one on a deemed export, a supply to an SEZ or an export (no source
//!   read places them);
//! * a note to a party outside India (one to a UIN holder is a CDNR note under the UIN, round s111;
//!   the source is in the `gstr1` module docs);
//! * a note whose invoice cannot be found through its reference, whose invoice is not placed in
//!   this return's tables, or whose place of supply, tax heads or rate differ from the invoice's
//!   (a rate changed in between: the tax on the increase would not be the rate that applied);
//! * a note whose supply date is not its date, because the month of the note decides.

use ledgerly_core::{Decimal, StateCode};
use ledgerly_gst_formats::gstr1::{
    B2bInvoiceType, CdnrNote, CdnurNote, CdnurType, ItemTax, LineItem, NoteKind, RecipientId,
};
use ledgerly_model::{Books, Voucher};

use super::{
    Ctx, Group, Inv, LineClass, Part, Placement, Recipient, Step, Stop, document_number, hsn_parts,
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
    /// Its place of supply.
    pos: StateCode,
    /// Whether it was inter-State.
    inter: bool,
    /// The rates of its rows.
    rates: Vec<Decimal>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Table {
    B2b,
    B2cl,
    B2cs,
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

/// The basis of an invoice's placement, or the name of the table when it is not a domestic
/// taxable invoice of the three the note can sit on.
fn basis_of(placement: &Placement) -> Result<Basis, &'static str> {
    match placement {
        // Table 4A holds a UIN holder's invoice under its UIN.
        Placement::B2b(RecipientId::Gstin(_) | RecipientId::Uin(_), inv)
            if inv.inv_type == B2bInvoiceType::Regular =>
        {
            inter_of(&inv.items)
                .map(|inter| Basis {
                    table: Table::B2b,
                    pos: inv.pos,
                    inter,
                    rates: rates_of(&inv.items),
                })
                .ok_or("an invoice with no rate row")
        }
        Placement::B2cl(pos, inv) => Ok(Basis {
            table: Table::B2cl,
            pos: *pos,
            inter: true,
            rates: rates_of(&inv.items),
        }),
        Placement::B2cs {
            pos, intra, groups, ..
        } => Ok(Basis {
            table: Table::B2cs,
            pos: *pos,
            inter: !*intra,
            rates: groups.iter().map(|g| g.rate).collect(),
        }),
        Placement::B2b(..) => Err("an invoice of another type than a regular B2B invoice"),
        Placement::NilOnly => Err("only in Table 8"),
        Placement::Cdnr(..) | Placement::Cdnur(..) => Err("a note"),
        Placement::Exp { .. } => Err("an export invoice"),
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
            "unsupported: {name}: its invoice `{number}` is {table}, not a B2B, B2CL or B2CS invoice; a debit note on it is not decided"
        ))
    }))
}

/// Holds back a note that no source places: see the module docs.
fn gate(c: &Ctx<'_>, classes: &[LineClass], recipient: &Recipient) -> Result<(), Stop> {
    let name = label(c.v);
    if c.v.rare.ecommerce.is_some() {
        return Err(needs(format!(
            "unsupported: {name}: a debit note on a sale through an e-commerce operator is not worked out; adjust it in the portal by hand"
        )));
    }
    if classes.iter().any(|k| matches!(k, LineClass::Nil(_))) {
        return Err(needs(format!(
            "unsupported: {name}: a debit note with an exempt, nil-rated or non-GST line: the official texts disagree on Table 8 or Table 9B of GSTR-1 for it (FORM GSTR-9 row 5I looks for it in Table 9B, while Table 9 is headed for the supplies of Tables 4, 5 and 6). Enter this note on the portal by hand: its taxable lines in Table 9B, or in Table 7 for a small sale to an unregistered person, and its other lines in Table 8 or in Table 9B"
        )));
    }
    if classes.iter().any(|k| !matches!(k, LineClass::Taxable)) {
        return Err(needs(format!(
            "unsupported: {name}: a debit note with a deemed-export, SEZ or export line: no source read places it; adjust the return for it in the portal by hand"
        )));
    }
    if c.v.rare.supply_date.is_some_and(|d| d != c.v.date) {
        return Err(needs(format!(
            "{name}: its supply date differs from its date; a debit note is declared in the return of the month it is issued, so clear the supply date"
        )));
    }
    match recipient {
        Recipient::Registered(_) | Recipient::UinHolder(_) | Recipient::Unregistered => Ok(()),
        Recipient::Overseas => Err(needs(format!(
            "unsupported: {name}: a debit note to a party outside India: no source read places it"
        ))),
    }
}

/// Checks that the note has its invoice's place of supply, tax heads and rates.
fn tie(c: &Ctx<'_>, groups: &[Group], basis: &Basis, pos: StateCode, inter: bool) -> Option<Stop> {
    let name = label(c.v);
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
    if let Err(s) = gate(c, classes, recipient) {
        return Ok(Err(s));
    }
    let groups = match rate_groups(c, classes)? {
        Ok(g) => g,
        Err(s) => return Ok(Err(s)),
    };
    if !c.unposted
        && let Some(reason) = stored_gst_mismatch(c)?
    {
        return Ok(Err(super::stop(super::Bucket::Mismatch, reason)));
    }
    let Some(pos) = c.v.place_of_supply else {
        return Ok(Err(needs(format!(
            "{}: it has no place of supply",
            label(c.v)
        ))));
    };
    let inter = is_inter(c.breakup.heads);
    let basis = match invoice_basis(c)? {
        Ok(b) => b,
        Err(s) => return Ok(Err(s)),
    };
    if let Some(s) = tie(c, &groups, &basis, pos, inter) {
        return Ok(Err(s));
    }
    let value = c
        .breakup
        .total_before_round_off
        .checked_add(c.breakup.round_off)?;
    let items: Vec<LineItem> = groups.iter().map(|g| g.item(inter)).collect();
    let inv = Inv {
        number,
        value,
        pos,
        inter,
        inv_type: B2bInvoiceType::Regular,
        items,
    };
    let (hsn, hsn_gap) = hsn_parts(c, true)?;
    let placement = place(c, recipient, &basis, inv, &groups);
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

/// The table the note goes in, from the recipient and from where its invoice went.
fn place(
    c: &Ctx<'_>,
    recipient: &Recipient,
    basis: &Basis,
    inv: Inv,
    groups: &[Group],
) -> Result<Placement, Stop> {
    let name = label(c.v);
    let registered = |ctin: RecipientId, inv: Inv| {
        Placement::Cdnr(
            ctin,
            CdnrNote {
                kind: NoteKind::Debit,
                num: inv.number,
                date: c.v.date,
                value: inv.value,
                pos: inv.pos,
                reverse_charge: false,
                inv_type: B2bInvoiceType::Regular,
                items: inv.items,
            },
        )
    };
    match (recipient, basis.table) {
        (Recipient::Registered(ctin), Table::B2b) => Ok(registered(ctin.clone().into(), inv)),
        (Recipient::UinHolder(uin), Table::B2b) => Ok(registered(uin.clone().into(), inv)),
        (Recipient::Unregistered, Table::B2cl) => Ok(Placement::Cdnur(CdnurNote {
            ur_type: CdnurType::B2cl { pos: inv.pos },
            kind: NoteKind::Debit,
            num: inv.number,
            date: c.v.date,
            value: inv.value,
            items: inv.items,
        })),
        (Recipient::Unregistered, Table::B2cs) => Ok(Placement::B2cs {
            pos: inv.pos,
            intra: !basis.inter,
            groups: groups.to_vec(),
            credit: false,
        }),
        (Recipient::Registered(_) | Recipient::UinHolder(_), Table::B2cl | Table::B2cs)
        | (Recipient::Unregistered, Table::B2b) => Err(needs(format!(
            "{name}: its recipient is not registered as its invoice's recipient was; correct the party or the reference"
        ))),
        (Recipient::Overseas, Table::B2b | Table::B2cl | Table::B2cs) => Err(needs(format!(
            "unsupported: {name}: a debit note to a party outside India"
        ))),
    }
}
