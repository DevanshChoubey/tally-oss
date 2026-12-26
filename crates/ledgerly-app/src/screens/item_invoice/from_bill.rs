//! A supplier's bill the assistant read, taken into the ordinary purchase form (round s112).
//!
//! Everything that was read is typed into the form for the person, who finishes the purchase there.
//! Nothing is hidden on the way: an item row that matched no item keeps its name as the text of the
//! item field, where Alt+C creates it, and what was not confirmed or does not fit the form is listed
//! above the sheet. The save records that the draft became the voucher
//! ([`ledgerly_api::Api::post_from_draft`]).

use ledgerly_api::{
    AI_CONFIDENCE_THRESHOLD_PERMILLE, DraftDiscount, DraftEdits, DraftItem, LineAmount,
    RejectedField, Transcribed, VoucherDraft, is_gst_tax_ledger, line_amount, needs_review,
    printed_head, state_of,
};
use ledgerly_core::{Date, Decimal, DrCr, EventSeq, FinancialYear, Outcome, StockItemId};
use ledgerly_model::{BaseVoucherKind, Books, Masters, StockItem};

use super::{
    BillRow, InvoiceDraft, InvoiceMode, InvoiceRow, ItemInvoiceScreen, ParticularRow, place_label,
};
use crate::i18n::Tr;
use crate::screens::voucher_entry::format_entry_date;
use crate::ui::format;

/// The bill a purchase form was filled from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FromBill {
    /// The assistant's draft.
    pub(super) draft: EventSeq,
    /// The file's name.
    file: String,
    /// What the person has to look at: unconfirmed values, and what does not fit the form.
    notes: Vec<String>,
    /// The figures the bill prints, to compare the form's with.
    printed: Vec<(String, String)>,
    /// Whether the person was told of a purchase with the same supplier and number, so that
    /// saving again says that this is another bill.
    pub(super) told_of_same: bool,
}

impl ItemInvoiceScreen {
    /// The purchase form filled from draft `id`, read from `file`, with the person's `edits`.
    ///
    /// # Errors
    /// Why the form cannot open, such as no active purchase voucher type.
    pub fn from_bill(
        books: &Books,
        today: Date,
        (id, file): (EventSeq, &str),
        draft: &VoucherDraft,
        edits: &DraftEdits,
    ) -> Result<Self, String> {
        let tr = crate::i18n::current();
        let type_id = books
            .masters
            .voucher_types
            .values()
            .find(|t| t.base == BaseVoucherKind::Purchase && t.active)
            .map(|t| t.id)
            .ok_or_else(|| tr.t("s112.form.no_type"))?;
        let fy = FinancialYear {
            start: books.company.fy_start,
        };
        let items = !edits.bill.by_ledger && !draft.items.is_empty();
        let mode = if items {
            InvoiceMode::Item
        } else {
            InvoiceMode::Accounting
        };
        let mut screen = match Self::open_in(books, type_id, fy, today, mode) {
            Ok(Outcome::Value(screen)) => screen,
            Ok(Outcome::Unsupported(u)) => return Err(u.reason),
            Err(e) => return Err(e.to_string()),
        };
        let mut notes = unconfirmed(draft, edits, &tr);
        head(&mut screen.draft, books, draft, edits, &mut notes, &tr);
        if items {
            screen.draft.rows = draft
                .items
                .iter()
                .enumerate()
                .map(|(n, row)| item_row(&books.masters, (n, row), edits, &mut notes, &tr))
                .collect();
        } else {
            screen.draft.particulars = particulars(&books.masters, draft, edits);
        }
        let read = u32::try_from(draft.items.len()).unwrap_or(u32::MAX);
        if let Some(seen) = draft
            .item_rows_seen
            .filter(|seen| *seen > read && !edits.bill.by_ledger)
        {
            notes.push(tr.tf(
                "s112.form.rows_left",
                &[("seen", &seen.to_string()), ("read", &read.to_string())],
            ));
        }
        screen.tax_picks = edits.bill.tax_ledgers.clone();
        // The party's own rules do not run again over what the bill and the person gave.
        screen.place_party = screen.draft.party;
        screen.from_bill = Some(FromBill {
            draft: id,
            file: file.to_owned(),
            notes,
            printed: printed(draft, &tr),
            told_of_same: false,
        });
        screen.focus = screen.first_field();
        Ok(screen)
    }

    /// Names what was found on the bill and has no place in the draft, such as freight: it is the
    /// person's to enter.
    pub fn note_not_used(&mut self, found: &[RejectedField]) {
        let tr = crate::i18n::current();
        if let Some(from) = &mut self.from_bill {
            from.notes.extend(found.iter().map(|f| {
                let words = [("text", f.text.as_str()), ("reason", f.reason.as_str())];
                tr.tf("s112.not_used", &words)
            }));
        }
    }

    /// Whether a form filled from a bill has something to look at before it is saved.
    pub(super) fn bill_has_notes(&self) -> bool {
        self.from_bill.as_ref().is_some_and(|b| !b.notes.is_empty())
    }

    /// The assistant's draft this form was filled from, until it is saved.
    #[must_use]
    pub fn bill_draft(&self) -> Option<EventSeq> {
        self.from_bill.as_ref().map(|b| b.draft)
    }

    /// The lines above the sheet of a form filled from a bill: where it came from, the figures the
    /// bill prints, and each thing to look at.
    #[must_use]
    pub fn bill_lines(&self) -> Vec<String> {
        let tr = crate::i18n::current();
        let Some(from) = &self.from_bill else {
            return Vec::new();
        };
        let mut out = vec![tr.tf("s112.form.from", &[("file", &from.file)])];
        if !from.printed.is_empty() {
            let figures: Vec<String> = from
                .printed
                .iter()
                .map(|(name, amount)| format!("{name} {amount}"))
                .collect();
            out.push(tr.tf("s112.form.printed", &[("figures", &figures.join(", "))]));
        }
        out.extend(from.notes.iter().cloned());
        out
    }
}

/// The values read that the person has not confirmed, in one line.
fn unconfirmed(draft: &VoucherDraft, edits: &DraftEdits, tr: &Tr) -> Vec<String> {
    let waiting: Vec<String> = needs_review(draft)
        .into_iter()
        .filter(|f| !edits.confirmed.contains(f))
        .map(|f| crate::screens::purchase_bill_ai::field_name(f, tr))
        .fold(Vec::new(), |mut out, name| {
            if !out.contains(&name) {
                out.push(name);
            }
            out
        });
    if waiting.is_empty() {
        return Vec::new();
    }
    vec![tr.tf("s112.form.unconfirmed", &[("fields", &waiting.join(", "))])]
}

fn head(
    form: &mut InvoiceDraft,
    books: &Books,
    draft: &VoucherDraft,
    edits: &DraftEdits,
    notes: &mut Vec<String>,
    tr: &Tr,
) {
    let masters = &books.masters;
    let name = |id: Option<ledgerly_core::LedgerId>| {
        id.and_then(|id| masters.ledgers.get(&id))
            .map(|l| l.name.clone())
    };
    let bill_date = draft.date.as_ref().map(|d| d.value).or(edits.date);
    if let Some(date) = bill_date {
        form.reference_date_text = format_entry_date(date);
        if date >= books.company.books_begin {
            form.date_text = format_entry_date(date);
        } else {
            notes.push(tr.tf(
                "s112.form.before_books",
                &[
                    ("date", &format::date(date)),
                    ("begin", &format::date(books.company.books_begin)),
                ],
            ));
        }
    }
    if let Some(date) = edits.date {
        form.date_text = format_entry_date(date);
    }
    form.party = edits.bill.party.or(draft.party);
    form.party_text = name(form.party)
        .or_else(|| draft.party_name.as_ref().map(|n| n.value.clone()))
        .unwrap_or_default();
    if let Some(number) = &draft.invoice_number {
        number.value.trim().clone_into(&mut form.reference_text);
    }
    let printed = draft
        .place_of_supply
        .as_ref()
        .and_then(|p| state_of(&p.value));
    if form.gst_enabled {
        form.place_text = edits
            .place_of_supply
            .or(printed)
            .map_or_else(String::new, place_label);
    }
    if let Some(gstin) = &edits.bill.registration {
        form.registration.choose(gstin);
    }
    draft.narration.clone_into(&mut form.narration);
    form.reverse_charge = edits.bill.reverse_charge;
    if let Some(date) = edits.bill.supply_date {
        form.supply_date_text = format_entry_date(date);
    }
    form.account = edits.bill.account;
    form.account_text = name(form.account).unwrap_or_default();
    if form.takes_bills(masters) {
        form.bills = vec![BillRow {
            kind_text: "New Ref".to_owned(),
            name: edits
                .bill
                .bill_name
                .clone()
                .unwrap_or_else(|| form.reference_text.clone()),
            amount_text: String::new(),
        }];
    }
}

/// One item row as the form takes it. The amount is typed only where the form needs it: a value
/// with a fraction of a paisa, or a discount in rupees, which the form has no column for.
fn item_row(
    masters: &Masters,
    (index, row): (usize, &DraftItem),
    edits: &DraftEdits,
    notes: &mut Vec<String>,
    tr: &Tr,
) -> InvoiceRow {
    let chosen = edits.bill.items.iter().rev().find(|(n, _)| *n == index);
    let item: Option<(StockItemId, &StockItem)> = chosen
        .map(|(_, id)| *id)
        .or(row.stock_item)
        .and_then(|id| masters.stock_items.get(&id).map(|i| (id, i)));
    let number = (index.saturating_add(1)).to_string();
    let text = |d: Decimal| d.normalize().to_string();
    let mut out = InvoiceRow {
        item: item.map(|(id, _)| id),
        item_text: item.map_or_else(|| row.name.value.clone(), |(_, i)| i.name.clone()),
        qty_text: row.qty.as_ref().map_or_default(|q| text(q.value.0)),
        rate_text: row.rate.as_ref().map_or_default(|r| text(r.value.0)),
        ..InvoiceRow::default()
    };
    if item.is_none() {
        notes.push(tr.tf(
            "s112.form.no_item",
            &[("row", &number), ("name", &row.name.value)],
        ));
    }
    if let (Some((_, item)), Some(unit)) = (item, &row.unit)
        && let Some(held) = masters.units.get(&item.unit)
        && !ledgerly_api::same_unit(&unit.value, held)
    {
        // The quantity is in another unit: it is the person's to work out.
        out.qty_text = String::new();
        let qty = row.qty.as_ref().map_or_default(|q| text(q.value.0));
        notes.push(tr.tf(
            "s112.form.unit",
            &[
                ("row", &number),
                ("qty", &qty),
                ("unit", &unit.value),
                ("held", &held.symbol),
            ],
        ));
    }
    let percent = match row.discount.as_ref().map(|d| d.value) {
        Some(DraftDiscount::Percent(p)) => {
            out.discount_text = text(p.0);
            Some(p.0)
        }
        Some(DraftDiscount::Amount(_)) => None,
        None => Some(Decimal::ZERO),
    };
    let printed = row.amount.as_ref().map(|a| a.value);
    let worked = match (&row.qty, &row.rate, percent) {
        (Some(q), Some(r), Some(p)) => line_amount(q.value.0, r.value.0, p).ok(),
        _ => None,
    };
    match (worked, printed) {
        (Some(LineAmount::Exact(a)), Some(b)) if a == b => {}
        (Some(LineAmount::Exact(a)), Some(b)) => notes.push(tr.tf(
            "s112.form.amount",
            &[
                ("row", &number),
                ("printed", &format::amount(b)),
                ("worked", &format::amount(a)),
            ],
        )),
        (Some(LineAmount::Fraction(_)) | None, Some(b)) => {
            out.amount_text = text(b.to_rupees());
        }
        (_, None) => {}
    }
    out
}

/// The value lines of the bill, each on the ledger chosen for it. The tax and the supplier's lines
/// are the engine's to make.
fn particulars(masters: &Masters, draft: &VoucherDraft, edits: &DraftEdits) -> Vec<ParticularRow> {
    let mut out: Vec<ParticularRow> = draft
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.side == DrCr::Dr && printed_head(l, masters).is_none())
        .map(|(index, line)| {
            let ledger = edits
                .line_ledgers
                .iter()
                .rev()
                .find(|(n, _)| *n == index)
                .map(|(_, id)| *id)
                .or(line.ledger)
                .filter(|id| !is_gst_tax_ledger(masters, *id));
            ParticularRow {
                ledger,
                ledger_text: ledger
                    .and_then(|id| masters.ledgers.get(&id))
                    .map_or_default(|l| l.name.clone()),
                amount_text: line.amount.value.to_rupees().normalize().to_string(),
                ..ParticularRow::default()
            }
        })
        .collect();
    if out.is_empty() {
        out.push(ParticularRow::default());
    }
    out
}

/// The bill's own total, tax and round-off.
fn printed(draft: &VoucherDraft, tr: &Tr) -> Vec<(String, String)> {
    let confident = |t: &&Transcribed<ledgerly_core::Paise>| {
        // A value read badly is no figure to compare with; one waiting for review is, and is
        // listed as unconfirmed.
        t.is_confident(AI_CONFIDENCE_THRESHOLD_PERMILLE)
            || t.confidence_permille == ledgerly_api::NEEDS_REVIEW_PERMILLE
    };
    [
        ("s112.form.tax", draft.document_tax.as_ref()),
        ("s112.form.round_off", draft.round_off.as_ref()),
        ("s112.form.total", draft.document_total.as_ref()),
    ]
    .into_iter()
    .filter_map(|(key, value)| {
        let value = value.filter(confident)?;
        Some((tr.t(key), format::amount(value.value)))
    })
    .collect()
}
