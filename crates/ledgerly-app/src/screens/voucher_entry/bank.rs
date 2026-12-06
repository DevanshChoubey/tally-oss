//! The bank details of a line on a bank account (round s32; mock states
//! `payment.bank-instrument`, `payment.bank-no-mode`, `contra.bank-details`).
//!
//! The product's Bank Allocations ask, for each line on a bank ledger, the transaction type with
//! the Inst No. and Inst date (<https://help.tallysolutions.com/record-payment-transactions/>,
//! read 2026-12-06). On a payment or receipt the account's are typed in the head, after the
//! Mode; on any other line they open in a popup after the line's amount. No fetched page names a
//! default transaction type, so a blank one on a bank account is refused with the reason, never
//! assumed; a blank Inst No. or Inst date stays blank.

use egui::{Area, Frame, Margin, Order, RichText, Stroke, Ui, pos2};
use ledgerly_model::Masters;

use super::draft::{DraftError, LedgerRef, inst_date, mode_label, parse_mode};
use super::draw::{Cx, FieldSpec, text_field};
use super::format_entry_date;
use super::state::{Field, VoucherEntryScreen};
use crate::screens::voucher_sheet::Look;
use crate::theme::{RADIUS_M, TEXT_BODY, TEXT_CAP, border_width, shadow_2};
use crate::ui::{bold_font, kind, para_text, tokens};

/// The width of the popup, as the mock's (`width:420px`).
const WIDTH: f32 = 420.0;

impl VoucherEntryScreen {
    /// The name of the bank account on line `i`, when its ledger is one.
    pub(super) fn bank_of_row(&self, masters: &Masters, i: usize) -> Option<String> {
        match self.draft.rows.get(i).and_then(|r| r.ledger.as_ref()) {
            Some(LedgerRef::Chosen(id)) => masters
                .ledgers
                .get(id)
                .filter(|l| l.bank.is_some())
                .map(|l| l.name.clone()),
            Some(LedgerRef::Pending(_)) | None => None,
        }
    }

    /// Whether line `i` asks its bank details in the popup: a line on a bank account other than
    /// a payment's or receipt's account, whose details are in the head.
    pub(super) fn line_takes_bank(&self, masters: &Masters, i: usize) -> bool {
        !(i == 0 && self.draft.is_single_entry()) && self.bank_of_row(masters, i).is_some()
    }

    /// Reads a typed transaction type into its label; refuses a blank one on bank account `bank`
    /// and one that names none of the seven. `Ok(())` leaves `text` as the label.
    fn accept_mode(text: &mut String, bank: Option<&str>) -> Result<(), String> {
        let typed = text.trim();
        if typed.is_empty() {
            return match bank {
                Some(name) => Err(DraftError::ModeMissing(name.to_owned()).to_string()),
                None => Ok(()),
            };
        }
        match parse_mode(typed) {
            Some(kind) => {
                mode_label(kind).clone_into(text);
                Ok(())
            }
            None => Err(format!(
                "The mode '{typed}' is none of Cheque, NEFT, RTGS, IMPS, UPI, Card or Other."
            )),
        }
    }

    /// Reads a typed Inst date into the long form the date field takes; refuses one that is not a
    /// date. A blank one stays blank.
    fn accept_inst_date(&self, text: &mut String) -> Result<(), String> {
        match inst_date(text, self.fy) {
            Ok(Some(date)) => {
                *text = format_entry_date(date);
                Ok(())
            }
            Ok(None) => {
                text.clear();
                Ok(())
            }
            Err(e) => Err(e.to_string()),
        }
    }

    /// Enter on the Mode of a single-entry account: the Inst No. follows on a bank account.
    pub(super) fn submit_mode(&mut self, masters: &Masters) {
        let bank = self.bank_of_row(masters, 0);
        match Self::accept_mode(&mut self.draft.mode_text, bank.as_deref()) {
            Ok(()) if bank.is_some() => self.go(Field::InstNo),
            Ok(()) => self.go(Field::Ledger(1)),
            Err(e) => self.fail(e),
        }
    }

    /// Enter on the Inst No.: the Inst date follows.
    pub(super) fn submit_inst_no(&mut self) {
        self.draft.inst_no_text = self.draft.inst_no_text.trim().to_owned();
        self.go(Field::InstDate);
    }

    /// Enter on the Inst date: the first particulars line follows.
    pub(super) fn submit_inst_date(&mut self) {
        let mut text = std::mem::take(&mut self.draft.inst_date_text);
        let read = self.accept_inst_date(&mut text);
        self.draft.inst_date_text = text;
        match read {
            Ok(()) => self.go(Field::Ledger(1)),
            Err(e) => self.fail(e),
        }
    }

    /// Opens the bank details of line `i`.
    pub(super) fn open_bank(&mut self, i: usize) {
        self.bank_panel = Some(i);
        self.go(Field::BankMode(i));
    }

    /// Esc in the bank details: back to the line's amount. A bank line left with no transaction
    /// type is refused on save.
    pub fn close_bank(&mut self) {
        if let Some(row) = self.bank_panel.take() {
            self.go(Field::Amount(row));
        }
    }

    /// Enter on the transaction type of line `i`.
    pub(super) fn submit_bank_mode(&mut self, masters: &Masters, i: usize) {
        let bank = self.bank_of_row(masters, i);
        let Some(row) = self.draft.rows.get_mut(i) else {
            return;
        };
        match Self::accept_mode(&mut row.bank.mode, bank.as_deref()) {
            Ok(()) => self.go(Field::BankInstNo(i)),
            Err(e) => self.fail(e),
        }
    }

    /// Enter on the Inst No. of line `i`.
    pub(super) fn submit_bank_inst_no(&mut self, i: usize) {
        if let Some(row) = self.draft.rows.get_mut(i) {
            row.bank.inst_no = row.bank.inst_no.trim().to_owned();
        }
        self.go(Field::BankInstDate(i));
    }

    /// Enter on the Inst date of line `i`: the details close and the voucher goes on.
    pub(super) fn submit_bank_inst_date(&mut self, masters: &Masters, i: usize) {
        let mut text = self
            .draft
            .rows
            .get_mut(i)
            .map_or_else(String::new, |r| std::mem::take(&mut r.bank.inst_date));
        let read = self.accept_inst_date(&mut text);
        if let Some(row) = self.draft.rows.get_mut(i) {
            row.bank.inst_date = text;
        }
        match read {
            Ok(()) => {
                self.bank_panel = None;
                self.after_bank(masters, i);
            }
            Err(e) => self.fail(e),
        }
    }

    /// Draws the bank details when they are open. Does nothing otherwise.
    #[expect(
        clippy::too_many_lines,
        reason = "one popup drawn top to bottom; splitting would only pass the same borrows around"
    )]
    pub(super) fn draw_bank_panel(
        &mut self,
        ui: &mut Ui,
        base: egui::Id,
        masters: &Masters,
        cx: &mut Cx<'_>,
    ) {
        let Some(row) = self.bank_panel else {
            return;
        };
        let name = self.bank_of_row(masters, row).unwrap_or_default();
        let t = tokens(ui);
        let k = kind(ui);
        let at = pos2(
            ui.max_rect().right().min(ui.ctx().content_rect().right()) - 40.0 - WIDTH,
            ui.max_rect().top() + 230.0,
        );
        Area::new(base.with("bank-panel"))
            .order(Order::Foreground)
            .fade_in(false)
            .fixed_pos(at)
            .constrain(true)
            .show(ui.ctx(), |ui| {
                Frame::new()
                    .fill(t.surface_3)
                    .stroke(Stroke::new(border_width(k), t.border_strong))
                    .corner_radius(RADIUS_M)
                    .shadow(shadow_2(k))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(WIDTH - 28.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("Bank details for {name}"))
                                    .font(bold_font(ui, TEXT_BODY + 1.0))
                                    .color(t.text),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new("Esc")
                                            .font(bold_font(ui, TEXT_CAP))
                                            .color(t.text_3),
                                    );
                                },
                            );
                        });
                        ui.label(para_text(
                            "Opened because the line is on a bank account. Enter on Inst date closes it.",
                            TEXT_CAP,
                            t.text_3,
                        ));
                        ui.add_space(6.0);
                        let Some(bank) = self.draft.rows.get_mut(row).map(|r| &mut r.bank) else {
                            return;
                        };
                        let specs = [
                            (
                                FieldSpec {
                                    id: base.with(("bank-mode", row)),
                                    field: Field::BankMode(row),
                                    name: "Transaction type",
                                    hint: "Cheque, NEFT, RTGS, IMPS, UPI, Card or Other",
                                },
                                &mut bank.mode,
                            ),
                            (
                                FieldSpec {
                                    id: base.with(("bank-inst-no", row)),
                                    field: Field::BankInstNo(row),
                                    name: "Inst No.",
                                    hint: "",
                                },
                                &mut bank.inst_no,
                            ),
                            (
                                FieldSpec {
                                    id: base.with(("bank-inst-date", row)),
                                    field: Field::BankInstDate(row),
                                    name: "Inst date",
                                    hint: "dd-mm-yyyy",
                                },
                                &mut bank.inst_date,
                            ),
                        ];
                        for (spec, text) in specs {
                            ui.label(para_text(spec.name, TEXT_CAP, t.text_2));
                            text_field(ui, cx, &spec, text, Look::Boxed, false, None);
                            ui.add_space(4.0);
                        }
                    });
            });
    }
}
