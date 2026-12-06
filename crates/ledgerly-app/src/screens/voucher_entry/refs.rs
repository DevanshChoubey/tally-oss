//! The other references of a line's bill-wise details: a reference typed by hand under the open
//! bills, with its type (New Ref, Agst Ref, Advance or On Account), its name and its part of the
//! line (the second table of the popup in `design/mock-v2/index.html`, `billPop`, state
//! `journal.bill-wise`). The four types are the accounting product's own, as its Bill-wise
//! Details screen lists them (<https://help.tallysolutions.com/article/Tally.ERP9/sales/sales-of-goods-services-tally.htm>, read 2026-11-29; Advance and Agst Ref also in
//! <https://help.tallysolutions.com/advances-received/>, read 2026-11-29), on every voucher kind
//! whose ledger tracks bills.
//!
//! A New Ref or an Advance also takes "Due Date or Credit Days" (round s32): the Bill-wise
//! Details screen of an invoice asks it
//! (<https://help.tallysolutions.com/docs/te9rel49/03_VOUCHER_ENTRY_IN_TALLY/01_Accounting_Vouchers/Print_Pymt_Rcpt_JV_Due_Date.htm>,
//! read 2026-12-06: "enter the Due Date or Credit Days", for New Ref, Agst Ref and Advance). A
//! reference typed by hand here is never an open bill's Agst Ref (those have their own rows), so
//! only New Ref and Advance ask it. A number is credit days ("30 days"); a date is the due date.
//!
//! Nothing here adds the parts up for display. The screen refuses to accept the details when the
//! parts do not add up to the line, and the engine checks again when it posts (`ledgerly-model`
//! `validate.rs`, `check_line_bills`; Against references with `ledgerly_engine::bills`).

use ledgerly_core::{Date, DrCr, FinancialYear, Paise, SignedAmount};
use ledgerly_model::{BillAllocation, BillRefKind};

use super::amount::eval_amount;
use super::date::{format_entry_date, parse_entry_date};
use super::display::format_amount;
use super::draft::{DraftError, DraftRow};
use super::draw::{Cx, FieldSpec, text_field};
use super::state::{Field, VoucherEntryScreen};
use crate::screens::item_invoice::BillRow;
use crate::screens::voucher_sheet::Look;
use crate::theme::{TEXT_BODY, TEXT_CAP};
use crate::ui::{bold_font, tokens};

/// The hint of an empty type, and the quiet line under the references.
pub(super) const REF_HINT: &str = "Type: New Ref, Agst Ref, Advance or On Account";

/// One reference typed by hand in the bill-wise details.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RefDraft {
    /// The type as typed: any start of New Ref, Agst Ref, Advance or On Account.
    pub kind_text: String,
    /// The bill's name (none for On Account).
    pub name: String,
    /// The part of the line, in rupees as typed.
    pub amount_text: String,
    /// The due date (dd-mm-yyyy) or credit days ("30 days"); blank for neither (round s32).
    pub due_text: String,
}

/// What a due date or credit days text reads as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Due {
    /// Nothing typed.
    None,
    /// A number of credit days.
    Days(u32),
    /// A due date.
    Date(Date),
}

/// Reads `text` as credit days ("30", "30 days", "1 day") or, given `fy`, as a date typed the way
/// the voucher's date is; `None` when it is neither. Without `fy` only a full dd-mm-yyyy date
/// reads (the form Enter writes).
fn read_due(text: &str, fy: Option<FinancialYear>) -> Option<Due> {
    let t = text.trim();
    if t.is_empty() {
        return Some(Due::None);
    }
    let number = t
        .strip_suffix("days")
        .or_else(|| t.strip_suffix("day"))
        .unwrap_or(t)
        .trim();
    if !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()) {
        return number.parse().ok().map(Due::Days);
    }
    if let Some(fy) = fy {
        parse_entry_date(t, fy).ok().map(Due::Date)
    } else {
        let format = time::macros::format_description!("[day]-[month]-[year]");
        Date::parse(t, format).ok().map(Due::Date)
    }
}

/// The text Enter writes for `due`.
fn due_label(due: Due) -> String {
    match due {
        Due::None => String::new(),
        Due::Days(1) => "1 day".to_owned(),
        Due::Days(n) => format!("{n} days"),
        Due::Date(d) => format_entry_date(d),
    }
}

impl RefDraft {
    /// Whether nothing was typed in the reference.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.kind_text.trim().is_empty()
            && self.name.trim().is_empty()
            && self.amount_text.trim().is_empty()
            && self.due_text.trim().is_empty()
    }
}

/// The bill allocation of one typed reference of line `line` (1-based), on the line's side.
///
/// # Errors
/// [`DraftError::RefKind`] for a type that names none of the four, [`DraftError::RefName`] for a
/// New Ref, Agst Ref or Advance without a name, [`DraftError::Amount`] for a part that does not
/// read and [`DraftError::ZeroAmount`] for a part of zero.
pub(super) fn ref_allocation(
    r: &RefDraft,
    side: ledgerly_core::DrCr,
    line: usize,
) -> Result<BillAllocation, DraftError> {
    let kind = BillRow::parse_kind(&r.kind_text).ok_or_else(|| DraftError::RefKind {
        line,
        typed: r.kind_text.trim().to_owned(),
    })?;
    let name = match kind {
        BillRefKind::OnAccount => String::new(),
        BillRefKind::New | BillRefKind::Against | BillRefKind::Advance => {
            let name = r.name.trim();
            if name.is_empty() {
                return Err(DraftError::RefName {
                    line,
                    kind: BillRow::kind_label(kind),
                });
            }
            name.to_owned()
        }
    };
    let amount =
        eval_amount(&r.amount_text).map_err(|source| DraftError::Amount { line, source })?;
    if amount.is_zero() {
        return Err(DraftError::ZeroAmount { line });
    }
    let due = match kind {
        BillRefKind::New | BillRefKind::Advance => {
            read_due(&r.due_text, None).ok_or_else(|| DraftError::RefDue {
                line,
                typed: r.due_text.trim().to_owned(),
            })?
        }
        BillRefKind::Against | BillRefKind::OnAccount => Due::None,
    };
    let (due_date, credit_days) = match due {
        Due::None => (None, None),
        Due::Days(n) => (None, Some(n)),
        Due::Date(d) => (Some(d), None),
    };
    Ok(BillAllocation {
        kind,
        name,
        due_date,
        credit_days,
        amount: SignedAmount { amount, side },
    })
}

/// The references of `row` that hold anything.
pub(super) fn typed_refs(row: &DraftRow) -> impl Iterator<Item = &RefDraft> {
    row.refs.iter().filter(|r| !r.is_blank())
}

impl VoucherEntryScreen {
    fn ref_mut(&mut self, k: usize) -> Option<&mut RefDraft> {
        let row = self.panel?.row;
        let r = self.draft.rows.get_mut(row)?;
        while r.refs.len() <= k {
            r.refs.push(RefDraft::default());
        }
        r.refs.get_mut(k)
    }

    fn ref_kind(&self, k: usize) -> Option<BillRefKind> {
        let row = self.panel?.row;
        let r = self.draft.rows.get(row)?.refs.get(k)?;
        BillRow::parse_kind(&r.kind_text)
    }

    /// Types `text` into the type of reference `k` of the open bill-wise details.
    pub fn set_ref_kind_text(&mut self, k: usize, text: &str) {
        if let Some(r) = self.ref_mut(k) {
            text.clone_into(&mut r.kind_text);
        }
    }

    /// Types `text` into the name of reference `k` of the open bill-wise details.
    pub fn set_ref_name_text(&mut self, k: usize, text: &str) {
        if let Some(r) = self.ref_mut(k) {
            text.clone_into(&mut r.name);
        }
    }

    /// Types `text` into the due date or credit days of reference `k` of the open bill-wise
    /// details.
    pub fn set_ref_due_text(&mut self, k: usize, text: &str) {
        if let Some(r) = self.ref_mut(k) {
            text.clone_into(&mut r.due_text);
        }
    }

    /// Types `text` into the amount of reference `k` of the open bill-wise details.
    pub fn set_ref_amount_text(&mut self, k: usize, text: &str) {
        if let Some(r) = self.ref_mut(k) {
            text.clone_into(&mut r.amount_text);
        }
    }

    /// Goes to the type of reference `k`, making room for it.
    pub(super) fn go_ref(&mut self, k: usize) {
        let _ = self.ref_mut(k);
        self.go(Field::RefKind(k));
    }

    /// Enter on a type: an empty one accepts the details; a known one is written out in full and
    /// goes to the name (to the amount for On Account, which has no name).
    pub(super) fn submit_ref_kind(&mut self, k: usize) {
        let typed = self
            .ref_mut(k)
            .map_or_else(String::new, |r| r.kind_text.trim().to_owned());
        if typed.is_empty() {
            return self.accept_bills();
        }
        let Some(kind) = BillRow::parse_kind(&typed) else {
            return self.fail("The type is New Ref, Agst Ref, Advance or On Account.");
        };
        if let Some(r) = self.ref_mut(k) {
            BillRow::kind_label(kind).clone_into(&mut r.kind_text);
            if kind == BillRefKind::OnAccount {
                r.name.clear();
            }
        }
        if kind == BillRefKind::OnAccount {
            return self.open_ref_amount(k);
        }
        self.go(Field::RefName(k));
    }

    /// Enter on a name: it must be given; an Agst Ref must name a bill the engine says is open.
    pub(super) fn submit_ref_name(&mut self, k: usize) {
        let name = self
            .ref_mut(k)
            .map_or_else(String::new, |r| r.name.trim().to_owned());
        let kind = self.ref_kind(k);
        if name.is_empty() {
            let label = kind.map_or("reference", BillRow::kind_label);
            return self.fail(format!("Give the {label} a name."));
        }
        if kind == Some(BillRefKind::Against)
            && let Some(open) = self.open_bills()
        {
            let side = self
                .panel
                .and_then(|p| self.draft.rows.get(p.row))
                .map(|r| r.side);
            match (open.iter().find(|b| b.name == name), side) {
                (None, _) => {
                    return self.fail(format!("No bill named '{name}' is open for this party."));
                }
                // The engine settles a bill only from the side opposite it
                // (`ledgerly_engine::bills::validate_bill_refs`).
                (Some(bill), Some(side)) if bill.open.side == side => {
                    let word = match side {
                        DrCr::Dr => "debit",
                        DrCr::Cr => "credit",
                    };
                    return self.fail(format!(
                        "{name} is open on the {word} side, like this line; an Agst Ref settles a bill from the other side. Type a New Ref instead."
                    ));
                }
                // Every open bill the line can settle has its own row above; typing it here too
                // would settle the one bill twice.
                (Some(_), Some(_) | None) => {
                    return self.fail(format!(
                        "{name} is listed above; type its amount on its own row."
                    ));
                }
            }
        }
        if let Some(r) = self.ref_mut(k) {
            r.name = name;
        }
        match kind {
            Some(BillRefKind::New | BillRefKind::Advance) => self.go(Field::RefDue(k)),
            Some(BillRefKind::Against | BillRefKind::OnAccount) | None => self.open_ref_amount(k),
        }
    }

    /// Enter on a due date or credit days: written out ("30 days", dd-mm-yyyy), then the amount.
    pub(super) fn submit_ref_due(&mut self, k: usize) {
        let typed = self
            .ref_mut(k)
            .map_or_else(String::new, |r| r.due_text.clone());
        let Some(due) = read_due(&typed, Some(self.fy)) else {
            return self.fail("Type the credit days (30) or the due date (dd-mm-yyyy).");
        };
        if let Some(r) = self.ref_mut(k) {
            r.due_text = due_label(due);
        }
        self.open_ref_amount(k);
    }

    /// Goes to the amount of reference `k`; an empty amount is offered what the line has left
    /// after the bills and the other references (the line's own figure less what was typed).
    fn open_ref_amount(&mut self, k: usize) {
        let empty = self
            .ref_mut(k)
            .is_some_and(|r| r.amount_text.trim().is_empty());
        if empty
            && let Some(left) = self.refs_left(k)
            && let Some(r) = self.ref_mut(k)
        {
            r.amount_text = left.to_rupees().to_string();
        }
        self.go(Field::RefAmount(k));
    }

    /// What the open line has left after its typed bills and its references other than `k`, when
    /// that is more than zero and everything typed reads.
    fn refs_left(&self, k: usize) -> Option<Paise> {
        let row = self.panel?.row;
        let line = self.draft.line_amount(row).ok().flatten()?;
        let r = self.draft.rows.get(row)?;
        let mut used = Paise::ZERO;
        for b in r.bills.iter().filter(|b| !b.amount_text.trim().is_empty()) {
            used = used.checked_add(eval_amount(&b.amount_text).ok()?).ok()?;
        }
        for (j, x) in r.refs.iter().enumerate() {
            if j == k || x.amount_text.trim().is_empty() {
                continue;
            }
            used = used.checked_add(eval_amount(&x.amount_text).ok()?).ok()?;
        }
        line.checked_sub(used).ok().filter(|left| !left.is_zero())
    }

    /// Enter on a reference's amount: the next reference.
    pub(super) fn submit_ref_amount(&mut self, k: usize) {
        let text = self
            .ref_mut(k)
            .map_or_else(String::new, |r| r.amount_text.clone());
        let amount = match eval_amount(&text) {
            Ok(amount) => amount,
            Err(e) => return self.fail(e.to_string()),
        };
        if amount.is_zero() {
            return self.fail("An amount of zero settles nothing.");
        }
        if let Some(r) = self.ref_mut(k) {
            r.amount_text = amount.to_rupees().to_string();
        }
        self.go_ref(k.saturating_add(1));
    }

    /// Shift+Enter in the references.
    pub(super) fn ref_step_back(&self, field: Field) -> Field {
        let row = self.panel.map_or(0, |p| p.row);
        match field {
            Field::RefKind(0) => {
                let count = self.open_bills().map_or(0, <[_]>::len);
                if count == 0 {
                    Field::Amount(row)
                } else {
                    Field::Bill(count.saturating_sub(1))
                }
            }
            Field::RefKind(k) => Field::RefAmount(k.saturating_sub(1)),
            Field::RefName(k) => Field::RefKind(k),
            Field::RefDue(k) => Field::RefName(k),
            Field::RefAmount(k) => match self.ref_kind(k) {
                Some(BillRefKind::OnAccount) => Field::RefKind(k),
                Some(BillRefKind::New | BillRefKind::Advance) => Field::RefDue(k),
                Some(BillRefKind::Against) | None => Field::RefName(k),
            },
            Field::Date
            | Field::Number
            | Field::Ledger(_)
            | Field::Amount(_)
            | Field::Mode
            | Field::InstNo
            | Field::InstDate
            | Field::BankMode(_)
            | Field::BankInstNo(_)
            | Field::BankInstDate(_)
            | Field::Bill(_)
            | Field::CostCategory
            | Field::CostCentre(_)
            | Field::CostAmount(_)
            | Field::Narration => field,
        }
    }

    /// The table of other references drawn as the mock's second `table.t`: Other references
    /// (the type), Name, Due or days (round s32) and Amount, one selected line per reference that holds anything or has
    /// the keyboard, then the quiet line.
    #[expect(
        clippy::too_many_lines,
        reason = "one table drawn row by row; splitting would only pass the same borrows around"
    )]
    pub(super) fn draw_ref_rows(
        &mut self,
        ui: &mut egui::Ui,
        base: egui::Id,
        cx: &mut Cx<'_>,
        row: usize,
    ) {
        use crate::ui::table::{
            CELL_PAD_X, RowState, T_HEAD_HEIGHT, T_ROW_HEIGHT, paint_head_rule, paint_row,
        };
        use egui::{Align, Align2, FontId, Layout, Rect, UiBuilder, vec2};
        let t = tokens(ui);
        let total = ui.available_width();
        let kind_w = 110.0_f32;
        let amount_w = 120.0_f32;
        let due_w = 96.0_f32;
        let name_w = total - kind_w - due_w - amount_w;
        ui.add_space(8.0);
        let (head, _) = ui.allocate_exact_size(vec2(total, T_HEAD_HEIGHT), egui::Sense::hover());
        for (x, align, label) in [
            (
                head.left() + CELL_PAD_X,
                Align2::LEFT_CENTER,
                "Other references",
            ),
            (
                head.left() + kind_w + CELL_PAD_X,
                Align2::LEFT_CENTER,
                "Name",
            ),
            (
                head.left() + kind_w + name_w + CELL_PAD_X,
                Align2::LEFT_CENTER,
                "Due or days",
            ),
            (head.right() - CELL_PAD_X, Align2::RIGHT_CENTER, "Amount"),
        ] {
            ui.painter().text(
                egui::pos2(x, head.center().y),
                align,
                label,
                bold_font(ui, TEXT_CAP),
                t.text_3,
            );
        }
        paint_head_rule(ui, head);
        let count = self.draft.rows.get(row).map_or(0, |r| r.refs.len());
        for k in 0..count {
            let filled = self
                .draft
                .rows
                .get(row)
                .and_then(|r| r.refs.get(k))
                .is_some_and(|r| !r.is_blank());
            let on_it = matches!(
                cx.focus,
                Field::RefKind(j) | Field::RefName(j) | Field::RefDue(j) | Field::RefAmount(j) if j == k
            );
            if !filled && !on_it {
                continue;
            }
            let (line, _) = ui.allocate_exact_size(vec2(total, T_ROW_HEIGHT), egui::Sense::hover());
            paint_row(
                ui,
                line,
                RowState {
                    selected: filled,
                    hovered: false,
                    sub: false,
                },
            );
            let Some(r) = self.draft.rows.get_mut(row).and_then(|r| r.refs.get_mut(k)) else {
                return;
            };
            let cells = [
                Rect::from_min_size(
                    egui::pos2(line.left() + 2.0, line.top() + 2.0),
                    vec2(kind_w - 6.0, T_ROW_HEIGHT - 5.0),
                ),
                Rect::from_min_size(
                    egui::pos2(line.left() + kind_w, line.top() + 2.0),
                    vec2(name_w - 6.0, T_ROW_HEIGHT - 5.0),
                ),
                Rect::from_min_size(
                    egui::pos2(line.left() + kind_w + name_w, line.top() + 2.0),
                    vec2(due_w - 6.0, T_ROW_HEIGHT - 5.0),
                ),
                Rect::from_min_size(
                    egui::pos2(line.left() + kind_w + name_w + due_w, line.top() + 2.0),
                    vec2(amount_w - 4.0, T_ROW_HEIGHT - 5.0),
                ),
            ];
            let specs = [
                FieldSpec {
                    id: base.with(("ref-kind", k)),
                    field: Field::RefKind(k),
                    name: "Reference type",
                    hint: "Type",
                },
                FieldSpec {
                    id: base.with(("ref-name", k)),
                    field: Field::RefName(k),
                    name: "Reference name",
                    hint: "",
                },
                FieldSpec {
                    id: base.with(("ref-due", k)),
                    field: Field::RefDue(k),
                    name: "Due date or credit days",
                    hint: "",
                },
                FieldSpec {
                    id: base.with(("ref-amount", k)),
                    field: Field::RefAmount(k),
                    name: "Reference amount",
                    hint: "",
                },
            ];
            let plain = !r.amount_text.trim().is_empty()
                && r.amount_text
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == '.');
            // The offered amount and an accepted one read with Indian grouping, as the open
            // bills' amounts do; what the user is typing stays as typed.
            let canonical = |p: Paise| p.to_rupees().to_string() == r.amount_text.trim();
            let shown = eval_amount(&r.amount_text)
                .ok()
                .filter(|p| plain && (cx.focus != Field::RefAmount(k) || canonical(*p)));
            let texts: [&mut String; 4] = [
                &mut r.kind_text,
                &mut r.name,
                &mut r.due_text,
                &mut r.amount_text,
            ];
            for (c, ((cell, spec), text)) in cells.iter().zip(specs.iter()).zip(texts).enumerate() {
                let numeric = c == 3;
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(*cell)
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        // An accepted amount reads with Indian grouping; what is typed stays.
                        if numeric && let Some(paise) = shown {
                            let mut grouped = format_amount(paise);
                            let response = text_field(
                                ui,
                                cx,
                                spec,
                                &mut grouped,
                                Look::Cell,
                                true,
                                Some(cell.width()),
                            );
                            if response.changed() {
                                *text = grouped.chars().filter(|c| *c != ',').collect();
                            }
                        } else {
                            text_field(ui, cx, spec, text, Look::Cell, numeric, Some(cell.width()));
                        }
                    },
                );
            }
        }
        let (quiet, _) = ui.allocate_exact_size(vec2(total, T_ROW_HEIGHT), egui::Sense::hover());
        paint_row(
            ui,
            quiet,
            RowState {
                selected: false,
                hovered: false,
                sub: false,
            },
        );
        ui.painter().text(
            egui::pos2(quiet.left() + CELL_PAD_X, quiet.center().y),
            Align2::LEFT_CENTER,
            REF_HINT,
            FontId::proportional(TEXT_BODY),
            t.text_2,
        );
    }
}
