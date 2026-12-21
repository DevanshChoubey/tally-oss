//! The payment answers form of the GSTR-3B tab (round s70, mock `gst.gstr3b-payment-answers`):
//! the electronic credit ledger's opening balance of the month and the exceptions of Rule 86B,
//! which the engine needs before it can work out the payment of tax of a month whose taxable
//! sales are over fifty lakh rupees.
//!
//! The screen computes nothing here. Typed amounts are read with the master form's rupee parser
//! ([`crate::screens::masters::parse_rupees`]); the engine checks them and decides which answers
//! are kept for the month and which for the financial year (`ledgerly-api`, `gstr3b_answers`).
//! Alt+Y opens the form, Ctrl+A saves it and the working is built again, Esc closes it.

use egui::{Align2, Sense, Stroke, Ui, pos2, vec2};
use ledgerly_api::{Gstr3bPaymentAnswers, Gstr3bTaxAmounts, Rule86bAnswers, Rule86bEarlierMonths};
use ledgerly_core::format::format_inr;
use ledgerly_core::{FinancialYear, Paise, Period};

use super::{GstScreen, UiEvent};
use crate::i18n::Tr;
use crate::screens::home::draw::{split, title};
use crate::screens::voucher_sheet::{InputSpec, Look, input};
use crate::theme::{RADIUS_S, RADIUS_XS, TEXT_BODY, TEXT_META, border_width};
use crate::ui::button::{ButtonKind, button};
use crate::ui::note::{NoteKind, note};
use crate::ui::{bold_font, kind, para, para_text, tokens};

/// Width of an amount field.
const AMOUNT_W: f32 = 170.0;

/// The payment answers form, as typed and picked. An answer is `None` while not answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentAnswersForm {
    /// The month the form is for, as the page names it, such as `November 2026`.
    pub month: String,
    /// The financial year clauses (a), (b) and (c) are kept for, such as `2026-27`.
    pub year: String,
    /// Whether clause (f) is asked: the month is from 1 February 2026, when the clause began.
    pub clause_f: bool,
    /// The opening balance as typed: integrated, central and State/UT tax, then cess. All four
    /// empty is no balance given.
    pub opening: [String; 4],
    /// Clause (a): income tax of more than one lakh rupees in each of the last two years.
    pub income_tax: Option<bool>,
    /// Clause (b): a refund of more than one lakh rupees under clause (i) of s.54(3)'s proviso.
    pub refund_clause_i: Option<bool>,
    /// Clause (c): the same under clause (ii).
    pub refund_clause_ii: Option<bool>,
    /// Clause (d): output tax paid through the electronic cash ledger in the earlier months, as
    /// typed.
    pub earlier_cash: String,
    /// Clause (d): the earlier months' total output tax, as typed.
    pub earlier_tax: String,
    /// Clause (e): a Government Department, public sector undertaking, local authority or
    /// statutory body.
    pub public_body: Option<bool>,
    /// The Commissioner's order removing the restriction.
    pub removed_by_commissioner: Option<bool>,
    /// Clause (f): not a manufacturer, supplying rule 31D goods. Asked only when `clause_f`.
    pub non_manufacturer: Option<bool>,
    /// What is wrong with what was typed, until it is saved again.
    pub error: Option<String>,
}

/// The financial year holding `period`'s first day, such as `2026-27`.
fn year_name(period: Period) -> String {
    FinancialYear::containing(period.from()).map_or_else(|_| String::new(), FinancialYear::label)
}

/// Whether `period` is inside one calendar month (the engine keeps answers for exact months and
/// refuses anything else).
pub(super) fn is_one_month(period: Period) -> bool {
    period.from().year() == period.to().year() && period.from().month() == period.to().month()
}

/// An amount as the form shows a saved figure.
fn typed(amount: Paise) -> String {
    format_inr(amount)
}

/// The rupees of `text`, or why they are not an amount. An empty field is a mistake here: callers
/// test for empty first.
fn rupees(key: &str, text: &str, tr: &Tr) -> Result<Paise, String> {
    crate::screens::masters::parse_rupees(&tr.t(key), text).map_err(|e| e.to_string())
}

impl PaymentAnswersForm {
    /// The form for `period`, showing the answers already `stored`.
    #[must_use]
    pub fn new(stored: &Gstr3bPaymentAnswers, period: Period, month: &str) -> Self {
        let a = &stored.rule_86b;
        let opening = stored.opening_credit.map_or_else(Default::default, |o| {
            [
                typed(o.integrated),
                typed(o.central),
                typed(o.state_ut),
                typed(o.cess),
            ]
        });
        let (earlier_cash, earlier_tax) = a.earlier_months.map_or_else(Default::default, |e| {
            (typed(e.cash_paid), typed(e.output_tax))
        });
        Self {
            month: month.to_owned(),
            year: year_name(period),
            clause_f: ledgerly_api::rule_86b_clause_f_in_force(period.from()),
            opening,
            income_tax: a.income_tax_over_one_lakh_two_years,
            refund_clause_i: a.refund_over_one_lakh_clause_i,
            refund_clause_ii: a.refund_over_one_lakh_clause_ii,
            earlier_cash,
            earlier_tax,
            public_body: a.public_body,
            removed_by_commissioner: a.removed_by_commissioner,
            non_manufacturer: a.non_manufacturer_of_rule_31d_goods,
            error: None,
        }
    }

    /// The answers as typed, or what to fix. Nothing is checked beyond reading the amounts: the
    /// engine refuses a negative amount and decides what each answer holds for.
    ///
    /// # Errors
    /// The words saying which field is not an amount, or that a balance or clause (d) is half
    /// typed.
    pub fn to_answers(&self, tr: &Tr) -> Result<Gstr3bPaymentAnswers, String> {
        Ok(Gstr3bPaymentAnswers {
            opening_credit: self.opening_credit(tr)?,
            rule_86b: Rule86bAnswers {
                income_tax_over_one_lakh_two_years: self.income_tax,
                refund_over_one_lakh_clause_i: self.refund_clause_i,
                refund_over_one_lakh_clause_ii: self.refund_clause_ii,
                earlier_months: self.earlier_months(tr)?,
                public_body: self.public_body,
                removed_by_commissioner: self.removed_by_commissioner,
                non_manufacturer_of_rule_31d_goods: if self.clause_f {
                    self.non_manufacturer
                } else {
                    None
                },
            },
        })
    }

    fn opening_credit(&self, tr: &Tr) -> Result<Option<Gstr3bTaxAmounts>, String> {
        let [igst, cgst, sgst, cess] = &self.opening;
        let fields = [igst, cgst, sgst, cess];
        if fields.iter().all(|t| t.trim().is_empty()) {
            return Ok(None);
        }
        if fields.iter().any(|t| t.trim().is_empty()) {
            return Err(tr.t("gst.answers.err_heads"));
        }
        Ok(Some(Gstr3bTaxAmounts {
            integrated: rupees("gst.answers.igst", igst, tr)?,
            central: rupees("gst.answers.cgst", cgst, tr)?,
            state_ut: rupees("gst.answers.sgst", sgst, tr)?,
            cess: rupees("gst.answers.cess", cess, tr)?,
        }))
    }

    fn earlier_months(&self, tr: &Tr) -> Result<Option<Rule86bEarlierMonths>, String> {
        let (cash, tax) = (self.earlier_cash.trim(), self.earlier_tax.trim());
        match (cash.is_empty(), tax.is_empty()) {
            (true, true) => Ok(None),
            (false, false) => Ok(Some(Rule86bEarlierMonths {
                cash_paid: rupees("gst.answers.cash_paid", cash, tr)?,
                output_tax: rupees("gst.answers.output_tax", tax, tr)?,
            })),
            (true, false) | (false, true) => Err(tr.t("gst.answers.err_both")),
        }
    }
}

impl GstScreen {
    /// The payment answers stored for the month on show, as the last load read them; `None`
    /// until they are read, or when they could not be.
    #[must_use]
    pub fn payment_answers(&self) -> Option<&Gstr3bPaymentAnswers> {
        self.answers.as_ref()
    }

    /// Whether an opening balance of the credit ledger is stored for the month on show.
    pub(super) fn opening_given(&self) -> bool {
        self.answers
            .as_ref()
            .is_some_and(|a| a.opening_credit.is_some())
    }

    /// The stored answers once they are known to be current: read, with no load and no change on
    /// its way. Saving replaces every answer, so the form starts from nothing less.
    fn current_answers(&self) -> Option<&Gstr3bPaymentAnswers> {
        if self.is_loading() || self.has_pending_changes() {
            return None;
        }
        self.answers.as_ref()
    }

    /// The payment answers form, while it is open.
    #[must_use]
    pub fn payment_answers_form(&self) -> Option<&PaymentAnswersForm> {
        self.answers_form.as_ref()
    }

    /// The open payment answers form, to type into.
    pub fn payment_answers_form_mut(&mut self) -> Option<&mut PaymentAnswersForm> {
        self.answers_form.as_mut()
    }

    /// Whether the payment answers can be given for what is on show: a registration, stored
    /// answers that have been read and a period that is one month.
    #[must_use]
    pub fn can_answer_payment(&self) -> bool {
        self.own_gstin.is_some()
            && self.run_scope().is_some_and(|(_, p)| is_one_month(p))
            && self.current_answers().is_some()
    }

    /// Alt+Y: opens the payment answers form for the month on show, with the answers stored.
    pub fn open_payment_answers(&mut self) {
        let Some((_, period)) = self.run_scope() else {
            self.notice = Some(self.tr.t("gst.answers.no_return"));
            return;
        };
        if !is_one_month(period) {
            self.notice = Some(self.tr.t("gst.answers.not_month"));
            return;
        }
        let Some(stored) = self.current_answers().copied() else {
            self.notice = Some(self.tr.t("gst.answers.not_read"));
            return;
        };
        self.answers_opened = stored;
        self.answers_form = Some(PaymentAnswersForm::new(&stored, period, &self.period_label));
    }

    /// Esc: closes the form without saving.
    pub fn close_payment_answers(&mut self) {
        self.answers_form = None;
    }

    /// Ctrl+A: saves the form. A typed value that is not an amount stays on the form with the
    /// reason; otherwise the engine is asked, and the form closes and the working is built again
    /// when it has saved them.
    pub fn save_payment_answers(&mut self) {
        let Some(form) = self.answers_form.as_mut() else {
            return;
        };
        match form.to_answers(&self.tr) {
            Ok(answers) => {
                form.error = None;
                self.queue_answers(answers);
            }
            Err(message) => form.error = Some(message),
        }
    }

    /// Reads the keys of the open form: Ctrl+A saves it and Esc closes it, even while a field has
    /// the keyboard.
    pub(super) fn read_answer_keys(&mut self, ui: &Ui) {
        use egui::{Key, Modifiers};
        let (save, close) = ui.ctx().input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::A),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if save {
            self.save_payment_answers();
        }
        if close {
            self.close_payment_answers();
        }
    }

    /// The open form and what it explains, in place of the GSTR-3B table.
    pub(super) fn draw_answers(&mut self, ui: &mut Ui, events: &mut Vec<UiEvent>) {
        let tr = self.tr.clone();
        let Some(form) = self.answers_form.as_mut() else {
            return;
        };
        split(
            ui,
            |ui| draw_form(ui, &tr, form, events),
            |ui| draw_side(ui, &tr),
        );
    }
}

/// The form's card: the opening balance, the Rule 86B questions and the buttons.
fn draw_form(ui: &mut Ui, tr: &Tr, form: &mut PaymentAnswersForm, events: &mut Vec<UiEvent>) {
    crate::ui::card::card(ui, |ui| {
        title(
            ui,
            &tr.tf("gst.answers.title", &[("period", form.month.as_str())]),
        );
        if let Some(message) = &form.error {
            note(ui, NoteKind::Bad, message);
        }
        draw_opening(ui, tr, form);
        draw_rule_86b(ui, tr, form);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let save = tr.t("gst.answers.save");
            if button(ui, &save, Some("Ctrl+A"), ButtonKind::Primary).clicked() {
                events.push(UiEvent::SaveAnswers);
            }
            let cancel = tr.t("gst.answers.cancel");
            if button(ui, &cancel, Some("Esc"), ButtonKind::Secondary).clicked() {
                events.push(UiEvent::CloseAnswers);
            }
        });
    });
}

/// The credit ledger's balance at the start of the month: four amounts.
fn draw_opening(ui: &mut Ui, tr: &Tr, form: &mut PaymentAnswersForm) {
    ui.add_space(8.0);
    heading(
        ui,
        &tr.tf(
            "gst.answers.opening_title",
            &[("period", form.month.as_str())],
        ),
    );
    para(
        ui,
        &tr.t("gst.answers.opening_hint"),
        TEXT_META,
        tokens(ui).text_3,
    );
    ui.add_space(4.0);
    let [igst, cgst, sgst, cess] = &mut form.opening;
    // The four boxes share the card's width, so none runs under the card beside it (round s110).
    let gaps = 3.0 * ui.spacing().item_spacing.x;
    let width = ((ui.available_width() - gaps) / 4.0)
        .floor()
        .clamp(80.0, AMOUNT_W);
    ui.horizontal_wrapped(|ui| {
        field(ui, &tr.t("gst.answers.igst"), "igst", igst, width);
        field(ui, &tr.t("gst.answers.cgst"), "cgst", cgst, width);
        field(ui, &tr.t("gst.answers.sgst"), "sgst", sgst, width);
        field(ui, &tr.t("gst.answers.cess"), "cess", cess, width);
    });
}

/// The questions of Rule 86B, each with its clause named, and the note on what each holds for.
fn draw_rule_86b(ui: &mut Ui, tr: &Tr, form: &mut PaymentAnswersForm) {
    ui.add_space(12.0);
    heading(ui, &tr.t("gst.answers.r86b_title"));
    para(
        ui,
        &tr.t("gst.answers.r86b_hint"),
        TEXT_META,
        tokens(ui).text_3,
    );
    let year = [("year", form.year.as_str())];
    let month = [("month", form.month.as_str())];
    ui.add_space(6.0);
    choice(
        ui,
        tr,
        &tr.tf("gst.answers.clause_a", &year),
        &mut form.income_tax,
    );
    choice(
        ui,
        tr,
        &tr.tf("gst.answers.clause_b", &year),
        &mut form.refund_clause_i,
    );
    choice(
        ui,
        tr,
        &tr.tf("gst.answers.clause_c", &year),
        &mut form.refund_clause_ii,
    );
    ui.add_space(10.0);
    caption(ui, &tr.tf("gst.answers.clause_d", &month));
    ui.horizontal_wrapped(|ui| {
        field(
            ui,
            &tr.t("gst.answers.cash_paid"),
            "cash",
            &mut form.earlier_cash,
            AMOUNT_W,
        );
        field(
            ui,
            &tr.t("gst.answers.output_tax"),
            "tax",
            &mut form.earlier_tax,
            AMOUNT_W,
        );
    });
    choice(
        ui,
        tr,
        &tr.tf("gst.answers.clause_e", &month),
        &mut form.public_body,
    );
    choice(
        ui,
        tr,
        &tr.tf("gst.answers.order", &month),
        &mut form.removed_by_commissioner,
    );
    if form.clause_f {
        choice(
            ui,
            tr,
            &tr.tf("gst.answers.clause_f", &month),
            &mut form.non_manufacturer,
        );
    }
    ui.add_space(6.0);
    para(
        ui,
        &tr.t("gst.answers.footer"),
        TEXT_META,
        tokens(ui).text_3,
    );
}

/// The card beside the form: what saving the answers changes.
fn draw_side(ui: &mut Ui, tr: &Tr) {
    crate::ui::card::card(ui, |ui| {
        title(ui, &tr.t("gst.answers.side_title"));
        let t = tokens(ui);
        for key in [
            "gst.answers.side_balance",
            "gst.answers.side_rule",
            "gst.answers.side_not_filed",
        ] {
            para(ui, &tr.t(key), TEXT_BODY, t.text_2);
            ui.add_space(6.0);
        }
    });
}

/// A heading of a part of the form.
fn heading(ui: &mut Ui, text: &str) {
    let t = tokens(ui);
    ui.label(
        egui::RichText::new(text)
            .font(bold_font(ui, TEXT_BODY))
            .color(t.text),
    );
}

/// A caption over a field (`.fld label`).
fn caption(ui: &mut Ui, text: &str) {
    let t = tokens(ui);
    ui.label(para_text(text, TEXT_META, t.text_2));
}

/// A labelled one-line amount field.
fn field(ui: &mut Ui, label: &str, id: &str, value: &mut String, width: f32) {
    ui.vertical(|ui| {
        ui.set_max_width(width);
        ui.spacing_mut().item_spacing.y = 4.0;
        caption(ui, label);
        let response = input(
            ui,
            value,
            &InputSpec {
                id: egui::Id::unique(("gst-answer", id)),
                hint: "",
                look: Look::Boxed,
                numeric: true,
                invalid: false,
                bad_ink: false,
                width: Some(width),
            },
        );
        // A screen reader (and a scripted click) finds the field by its label.
        crate::ui::a11y::name(ui, &response, egui::Role::TextInput, label);
    });
}

/// A question with its three answers: not answered, no, yes. A click sets `value`.
fn choice(ui: &mut Ui, tr: &Tr, label: &str, value: &mut Option<bool>) {
    let names = [
        tr.t("gst.answers.unanswered"),
        tr.t("gst.answers.no"),
        tr.t("gst.answers.yes"),
    ];
    let answers = [None, Some(false), Some(true)];
    let at = answers.iter().position(|a| *a == *value).unwrap_or(0);
    if let Some(i) = plist(ui, label, &names, at)
        && let Some(answer) = answers.get(i)
    {
        *value = *answer;
    }
}

/// A caption over a bordered list of choices with the chosen one marked (the mock's `.plist`).
/// Returns the place of a clicked choice.
fn plist(ui: &mut Ui, label: &str, options: &[String], chosen: usize) -> Option<usize> {
    let mut clicked = None;
    ui.add_space(8.0);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        caption(ui, label);
        let t = tokens(ui);
        egui::Frame::new()
            .fill(t.surface)
            .stroke(Stroke::new(border_width(kind(ui)), t.border_strong))
            .corner_radius(RADIUS_S)
            .inner_margin(egui::Margin::same(4))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                // A screen reader hears the options as one radio group named by the caption.
                let group = egui::UiBuilder::new()
                    .accessibility_role(egui::accesskit::Role::RadioGroup)
                    .accessibility_label(label);
                ui.scope_builder(group, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (i, option) in options.iter().enumerate() {
                        let (rect, response) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                        let on = i == chosen;
                        if on {
                            ui.painter().rect_filled(rect, RADIUS_XS, t.accent_soft);
                        }
                        let (font, ink) = if on {
                            (bold_font(ui, TEXT_BODY), t.accent_ink)
                        } else {
                            (egui::FontId::proportional(TEXT_BODY), t.text)
                        };
                        ui.painter().text(
                            pos2(rect.left() + 8.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            option,
                            font,
                            ink,
                        );
                        crate::ui::a11y::name_selected(
                            ui,
                            &response,
                            egui::Role::RadioButton,
                            on,
                            option,
                        );
                        if response.clicked() {
                            clicked = Some(i);
                        }
                    }
                });
            });
    });
    clicked
}
