//! A voucher made from a statement line the books do not have (round s32, mock state
//! `bank.create-voucher`, `bankVoucherDialog()` in `design/mock-v2/index.html`).
//!
//! The product's reconciliation screen has "C: Create Voucher" for an amount not reflected in the
//! books, and after saving the line leaves that section
//! (<https://help.tallysolutions.com/article/te9rel61/Banking/new_voucher_bank_reconciliation.htm>,
//! read 2026-12-06). Here the key is Alt+C, the create key of the app's lists, because C changes
//! account on this screen. Alt+C on a waiting line with no suggestion opens the dialog: the line,
//! its amount, the voucher it makes (a payment for a withdrawal, a receipt for a deposit, dated the
//! line's date), the ledger to type and the narration, filled from the line. Ctrl+A saves through
//! [`ledgerly_api::Api::voucher_from_bank_line_of`], which posts the voucher and matches it to the
//! line in one commit; the line then shows as matched. Esc goes back with nothing saved.
//!
//! Round s48: on a line a saved bank rule fits, the dialog opens with the rule's ledger filled in
//! and the rule named under it (mock `bank.rule-voucher`); the toast says when the API recorded the
//! save as the rule's.
//!
//! Round s110: a line that is, or may be, in the books through another statement opens the dialog
//! with the voucher named and a box to tick; nothing is saved until the person has said that the
//! line is another transaction. The product asks in the same place: "If a transaction of the same
//! details exist in the books, a message appears", and Yes goes on to the voucher
//! (<https://help.tallysolutions.com/faq-banking-tally/>, read 2026-12-21).

use egui::{Area, Frame, Margin, Order, RichText, Sense, Stroke, Ui, pos2};
use ledgerly_api::tds::rules::TdsNature;
use ledgerly_api::{Api, BankLineVoucher};
use ledgerly_core::{BankStatementId, Date, Gstin, Outcome, Paise};

use super::{BankScreen, BankScreenError, Flow, LineStatus, format_line_date};
use crate::i18n::Tr;
use crate::screens::gstin_choice::GstinChoice;
use crate::screens::wire::{Done, unsupported_text};
use crate::theme::{self, RADIUS_L, SPACE_3, TEXT_BODY, TEXT_META, border_width};
use crate::ui::button::{ButtonKind, button, button_icon};
use crate::ui::icon::{self, Icon};
use crate::ui::{bold_font, kind, para, tokens};
use crate::worker::ApiWorker;

/// Width of the dialog (`style="width:560px"`).
const DIALOG_WIDTH: f32 = 560.0;
/// Distance from the window's top to the dialog (`.scrim{padding-top:72px}`).
const DIALOG_TOP: f32 = 72.0;
/// What the refusals made here say they were for.
const WHAT: &str = "a voucher from a bank line";

/// The dialog's fields while it is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct VoucherDialog {
    /// The statement line, by its row.
    pub(super) line_no: u32,
    /// The line's date, the voucher's date.
    date: Date,
    /// The bank's words for the line.
    description: String,
    /// The line's amount, as the statement gives it.
    amount: Paise,
    /// Money in (a receipt) or out (a payment).
    pub(super) flow: Flow,
    /// The ledger name, as typed.
    pub(super) ledger: String,
    /// The narration, filled with the line's words.
    pub(super) narration: String,
    /// The saved rule that filled the ledger, named under it (round s48).
    pub(super) rule: Option<super::RuleHint>,
    /// The voucher the books have, or may have, for this line (round s110).
    pub(super) in_books: Option<super::InBooks>,
    /// The person said the line is another transaction than that voucher.
    pub(super) another: bool,
    /// Which of the company's GSTINs the voucher belongs to, asked of a company with several
    /// (round s111).
    pub(super) gstin: GstinChoice,
    /// The TDS taken off a payment, when the person says it was (round s111).
    pub(super) tds: super::make_tds::TdsPart,
    /// Why the last save was refused, shown under the fields.
    pub(super) error: Option<String>,
    /// A save is running on the worker.
    pub(super) saving: bool,
    /// The ledger field has been given the keyboard once.
    focused: bool,
}

/// What the person did in the dialog this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DialogChoice {
    /// Nothing yet.
    None,
    /// Save (Ctrl+A).
    Save,
    /// Back (Esc), or a click on the scrim.
    Back,
}

/// A save waiting for the worker.
#[derive(Debug, Clone)]
pub(super) struct MakeRequest {
    statement: BankStatementId,
    line_no: u32,
    ledger: String,
    narration: String,
    /// The number of the rule that filled the ledger, if one did.
    rule: Option<usize>,
    /// The person said the line is another transaction than the one the books have.
    another: bool,
    /// The GSTIN chosen, if any.
    gstin: Option<Gstin>,
    /// The TDS taken off the payment.
    tds: Option<ledgerly_api::BankLineTds>,
}

/// The line, the rule that filled the ledger, and the saved voucher's type and number in words
/// with whether its match is a rule match, or why it was not saved.
pub(super) type MakeAnswer = (u32, Option<usize>, Result<Outcome<(String, bool)>, String>);

impl BankScreen {
    /// Opens the dialog for a voucher from the focused line (Alt+C).
    ///
    /// # Errors
    /// [`BankScreenError::LineNotPending`] when the line is matched or set aside;
    /// [`BankScreenError::HasSuggestion`] when a suggestion waits on it (accept or skip it
    /// first); [`BankScreenError::NotWorker`] when the screen does not run on the API worker.
    pub fn open_voucher_dialog(&mut self) -> Result<(), BankScreenError> {
        let result = self.try_open_voucher_dialog();
        self.note(result)
    }

    fn try_open_voucher_dialog(&mut self) -> Result<(), BankScreenError> {
        if !self.is_worker() {
            return Err(BankScreenError::NotWorker);
        }
        // A line the books have through another statement opens too: the dialog asks.
        let line_no = match self.lines.get(self.focus) {
            Some(line) if line.status == LineStatus::InBooks => line.view.line_no,
            Some(_) | None => self.require_pending()?,
        };
        if self.suggestion_for(line_no).is_some() {
            return Err(BankScreenError::HasSuggestion { line_no });
        }
        let rule = self.rule_hint(line_no).cloned();
        let in_books = self.in_books(line_no).cloned();
        let Some(line) = self.lines.iter().find(|l| l.view.line_no == line_no) else {
            return Err(BankScreenError::UnknownLine { line_no });
        };
        let view = &line.view;
        self.voucher = Some(VoucherDialog {
            line_no,
            date: view.date,
            description: view.description.clone(),
            amount: view.amount,
            flow: view.flow,
            ledger: rule
                .as_ref()
                .and_then(|r| r.ledger_name.clone())
                .unwrap_or_default(),
            narration: view.description.trim().to_owned(),
            rule,
            in_books,
            another: false,
            gstin: GstinChoice::default(),
            tds: super::make_tds::TdsPart::default(),
            error: None,
            saving: false,
            focused: false,
        });
        Ok(())
    }

    /// Whether the dialog for a voucher from a line is open.
    #[must_use]
    pub fn voucher_dialog_open(&self) -> bool {
        self.voucher.is_some()
    }

    /// The narration in the open dialog.
    #[must_use]
    pub fn voucher_narration(&self) -> Option<&str> {
        self.voucher.as_ref().map(|d| d.narration.as_str())
    }

    /// Why the dialog's last save was refused.
    #[must_use]
    pub fn voucher_error(&self) -> Option<&str> {
        self.voucher.as_ref().and_then(|d| d.error.as_deref())
    }

    /// Types `name` into the dialog's ledger field.
    pub fn set_voucher_ledger(&mut self, name: &str) {
        if let Some(d) = self.voucher.as_mut() {
            name.clone_into(&mut d.ledger);
        }
    }

    /// Types `text` into the dialog's narration field.
    pub fn set_voucher_narration(&mut self, text: &str) {
        if let Some(d) = self.voucher.as_mut() {
            text.clone_into(&mut d.narration);
        }
    }

    /// Ticks the dialog's TDS box and fills its fields as typed (round s111).
    pub fn set_voucher_tds(&mut self, nature: TdsNature, gross: &str, reference: &str) {
        if let Some(d) = self.voucher.as_mut() {
            d.tds.on = true;
            d.tds.nature = Some(nature);
            gross.clone_into(&mut d.tds.gross);
            reference.clone_into(&mut d.tds.reference);
        }
    }

    /// Ticks "With GST in it" and types the GST (round s111).
    pub fn set_voucher_tds_gst(&mut self, gst: &str) {
        if let Some(d) = self.voucher.as_mut() {
            d.tds.includes_gst = true;
            gst.clone_into(&mut d.tds.gst);
        }
    }

    /// Closes the dialog with nothing saved. A save already sent still lands.
    pub fn close_voucher_dialog(&mut self) {
        if self.voucher.as_ref().is_some_and(|d| !d.saving) {
            self.voucher = None;
        }
    }

    /// Saves the dialog (Ctrl+A): the next tick sends it to the worker. An empty ledger is
    /// refused here; every other check is the engine's.
    pub fn save_voucher(&mut self) {
        let statement = self.statement;
        let empty = self.tr.t("bank.voucher.no_ledger");
        let unanswered = self.tr.t("bank.in_books.unanswered");
        let Some(d) = self.voucher.as_mut() else {
            return;
        };
        if d.saving {
            return;
        }
        if d.ledger.trim().is_empty() {
            d.error = Some(empty);
            return;
        }
        if d.in_books.is_some() && !d.another {
            d.error = Some(unanswered);
            return;
        }
        let tds = match d.tds.read() {
            Ok(tds) => tds,
            Err(key) => {
                d.error = Some(self.tr.t(key));
                return;
            }
        };
        d.error = None;
        d.saving = true;
        let request = MakeRequest {
            statement,
            line_no: d.line_no,
            ledger: d.ledger.trim().to_owned(),
            narration: d.narration.clone(),
            rule: d.rule.as_ref().map(|r| r.rule),
            another: d.in_books.is_some() && d.another,
            gstin: d.gstin.chosen().cloned(),
            tds,
        };
        if let Some(run) = self.run.as_mut() {
            run.make_pending = Some(request);
        }
    }

    /// Sends a waiting save to the worker.
    pub(super) fn send_make(&mut self, handle: &ApiWorker) {
        let Some(run) = self.run.as_mut() else {
            return;
        };
        if run.make.is_pending() {
            return;
        }
        let Some(request) = run.make_pending.take() else {
            return;
        };
        run.make.start_asking(handle, move |api| {
            (request.line_no, request.rule, make_voucher(api, &request))
        });
    }

    /// Applies a finished save.
    pub(super) fn apply_make(&mut self, done: Done<MakeAnswer>) {
        let failed = |screen: &mut Self, text: String| {
            if let Some(d) = screen.voucher.as_mut() {
                d.saving = false;
                d.error = Some(text);
            }
        };
        match done {
            Done::Lost => failed(self, super::worker::LOST.to_owned()),
            Done::Ready((_, _, Err(text))) => failed(self, text),
            Done::Ready((_, _, Ok(Outcome::Unsupported(u)))) => failed(self, unsupported_text(&u)),
            Done::Ready((line_no, rule, Ok(Outcome::Value((voucher, by_rule))))) => {
                self.voucher = None;
                crate::shell::submit::note_changed();
                for line in &mut self.lines {
                    if line.view.line_no == line_no {
                        line.status = LineStatus::Matched;
                    }
                }
                if let Some(run) = self.run.as_mut() {
                    run.matched.insert(line_no);
                    run.want_load = true;
                }
                let line = line_no.to_string();
                let text = match rule.filter(|_| by_rule) {
                    Some(rule) => self.tr.tf(
                        "bank.rules.saved",
                        &[
                            ("voucher", voucher.as_str()),
                            ("rule", &rule.to_string()),
                            ("line", &line),
                        ],
                    ),
                    None => self.tr.tf(
                        "bank.voucher.saved",
                        &[("voucher", voucher.as_str()), ("line", &line)],
                    ),
                };
                self.said = Some((text, None));
            }
        }
    }

    /// Draws what the last save said as a toast for a few seconds, then drops it.
    #[allow(clippy::float_arithmetic, reason = "the toast's age in seconds")]
    pub(super) fn draw_said(&mut self, ctx: &egui::Context) {
        let Some((text, born)) = &mut self.said else {
            return;
        };
        let now = ctx.input(|i| i.time);
        let born = *born.get_or_insert(now);
        if now - born > SAID_SECONDS {
            self.said = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let _outcome = crate::ui::toast::toast(ctx, text, None);
    }

    /// What the last save said (the mock's toast), while it shows.
    #[must_use]
    pub fn said(&self) -> Option<&str> {
        self.said.as_ref().map(|(text, _)| text.as_str())
    }
}

/// How long the toast after a save shows.
const SAID_SECONDS: f64 = 6.0;

/// Finds the typed ledger by name or alias (any case) and saves the voucher. Returns the voucher's
/// type and number in words, and whether the API recorded its match as a rule match.
fn make_voucher(api: &mut Api, request: &MakeRequest) -> Result<Outcome<(String, bool)>, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(books) => books,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let typed = request.ledger.as_str();
    let found = books.masters.ledgers.values().find(|l| {
        l.name.eq_ignore_ascii_case(typed)
            || l.aliases.iter().any(|a| a.eq_ignore_ascii_case(typed))
    });
    let Some(ledger) = found.map(|l| l.id) else {
        return Ok(Outcome::unsupported(
            WHAT,
            format!("no ledger is named '{typed}'"),
        ));
    };
    let entry = BankLineVoucher {
        row: request.line_no,
        ledger,
        narration: request.narration.clone(),
    };
    let gstin = request.gstin.as_ref();
    let saved = if let Some(tds) = &request.tds {
        api.voucher_from_bank_line_with_tds_of(
            request.statement,
            &entry,
            tds,
            gstin,
            request.another,
        )
    } else {
        api.voucher_from_bank_line_of(request.statement, &entry, gstin, request.another)
    };
    let result = match saved.map_err(|e| e.to_string())? {
        Outcome::Value(result) => result,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let Some(posted) = result.posted else {
        return Err("the voucher was not saved".to_owned());
    };
    let name = super::names::saved_name(api, posted.id)?;
    let by_rule = api
        .bank_matches(request.statement)
        .map_err(|e| e.to_string())?
        .iter()
        .any(|m| m.vouchers == [posted.id] && m.kind == ledgerly_model::MatchKind::Rule);
    Ok(Outcome::Value((name, by_rule)))
}

/// Draws the dialog over a scrim.
pub(super) fn draw(ui: &Ui, dialog: &mut VoucherDialog, bank: &str, tr: &Tr) -> DialogChoice {
    let saving = dialog.saving;
    show_dialog(ui, saving, DIALOG_WIDTH, |ui| fields(ui, dialog, bank, tr))
}

/// Draws `body` in a dialog `wide` points across, over a scrim; a click on the scrim goes back
/// unless a save is running. Returns what the person chose in `body`.
#[allow(clippy::float_arithmetic, reason = "placing the dialog")]
pub(super) fn show_dialog(
    ui: &Ui,
    saving: bool,
    wide: f32,
    body: impl FnOnce(&mut Ui) -> DialogChoice,
) -> DialogChoice {
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    let k = kind(ui);
    let t = tokens(ui);
    let scrim_clicked = Area::new(ui.scope_id().with("bank-voucher-scrim"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .show(&ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(rect, 0.0, theme::scrim(k));
            response.clicked()
        })
        .inner;
    let width = wide.min(screen.width() - 2.0 * SPACE_3);
    let left = screen.center().x - width / 2.0;
    let mut choice = DialogChoice::None;
    Area::new(ui.scope_id().with("bank-voucher-dialog"))
        .order(Order::Foreground)
        .fixed_pos(pos2(left, screen.top() + DIALOG_TOP))
        .show(&ctx, |ui| {
            Frame::new()
                .fill(t.surface)
                .stroke(Stroke::new(border_width(k), t.border_strong))
                .corner_radius(RADIUS_L)
                .shadow(theme::shadow_2(k))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(width - 32.0);
                    choice = body(ui);
                });
        });
    if choice == DialogChoice::None && scrim_clicked && !saving {
        choice = DialogChoice::Back;
    }
    choice
}

/// One row of the facts table: a muted label and its value, both from the left as the mock's
/// table cells are.
fn fact(ui: &mut Ui, label: &str, value: &str) {
    let t = tokens(ui);
    ui.label(RichText::new(label).size(TEXT_BODY).color(t.text_2));
    ui.label(RichText::new(value).size(TEXT_BODY).color(t.text));
    ui.end_row();
}

/// The dialog's heading, facts, fields and buttons.
fn fields(ui: &mut Ui, d: &mut VoucherDialog, bank: &str, tr: &Tr) -> DialogChoice {
    let t = tokens(ui);
    let mut choice = DialogChoice::None;
    ui.horizontal(|ui| {
        icon::icon(ui, Icon::Plus, t.text);
        ui.label(
            RichText::new(tr.t("bank.voucher.title"))
                .font(bold_font(ui, 16.0))
                .color(t.text),
        );
    });
    ui.add_space(4.0);
    let intro = match &d.in_books {
        None => tr.t("bank.voucher.intro"),
        Some(_) => tr.t("bank.in_books.intro"),
    };
    para(ui, &intro, TEXT_BODY, t.text_2);
    ui.add_space(10.0);
    // The questions scroll in a small window, so that what was refused and the buttons under them
    // stay on screen.
    let room = questions_height(ui, d.error.as_deref());
    egui::ScrollArea::vertical()
        .max_height(room)
        .show(ui, |ui| questions(ui, d, bank, tr));
    if let Some(error) = &d.error {
        ui.add_space(ERROR_GAP);
        para(ui, error, TEXT_META, t.bad);
    }
    ui.add_space(BUTTONS_GAP);
    if let Some(pressed) = buttons(ui, d.saving, tr) {
        choice = pressed;
    }
    choice
}

/// Points above the refusal's line.
const ERROR_GAP: f32 = 6.0;

/// Points above the dialog's buttons.
const BUTTONS_GAP: f32 = 10.0;

/// Points the buttons take with the frame's margin and shadow under them.
const BUTTONS_ROOM: f32 = 64.0;

/// The height left for the questions in this window, over the refusal and the buttons.
#[allow(clippy::float_arithmetic, reason = "layout in points")]
fn questions_height(ui: &Ui, error: Option<&str>) -> f32 {
    let refusal = error.map_or(0.0, |text| {
        let font = egui::FontId::proportional(TEXT_META);
        let galley = ui.painter().layout(
            text.to_owned(),
            font,
            egui::Color32::PLACEHOLDER,
            ui.available_width(),
        );
        // `para` sets its lines further apart than the font does.
        let lines = u16::try_from(galley.rows.len()).unwrap_or(u16::MAX);
        ERROR_GAP + f32::from(lines) * crate::ui::line_height(TEXT_META)
    });
    let below = refusal + BUTTONS_GAP + BUTTONS_ROOM;
    (ui.ctx().content_rect().bottom() - ui.cursor().top() - below).max(FIELD_SHOWN)
}

/// The least height the questions are given: a field with its label.
const FIELD_SHOWN: f32 = 60.0;

/// The facts of the line, the ledger, the narration and the TDS questions.
fn questions(ui: &mut Ui, d: &mut VoucherDialog, bank: &str, tr: &Tr) {
    let t = tokens(ui);
    facts(ui, d, bank, tr);
    if let Some(found) = &d.in_books {
        ui.add_space(10.0);
        let key = if found.certain {
            "bank.in_books.certain"
        } else {
            "bank.in_books.unclear"
        };
        let text = tr.tf(key, &[("voucher", found.voucher.as_str())]);
        crate::ui::note::note(ui, crate::ui::note::NoteKind::Warn, &text);
        ui.add_space(4.0);
        let another = ui.checkbox(&mut d.another, tr.t("bank.in_books.another"));
        crate::ui::a11y::show_focused(&another);
    }
    let out = d.flow == Flow::Out;
    ui.add_space(10.0);
    let ledger_label = tr.t(if out {
        "bank.voucher.paid_to"
    } else {
        "bank.voucher.received_from"
    });
    para(ui, &ledger_label, TEXT_META, t.text_2);
    let ledger = crate::ui::a11y::text_edit(
        ui,
        &ledger_label,
        crate::ui::form::line(&mut d.ledger).desired_width(f32::INFINITY),
    );
    if !d.focused {
        ledger.request_focus();
        d.focused = true;
    }
    let meta = d.rule.as_ref().map_or_else(
        || tr.t("bank.voucher.ledger_meta"),
        |hint| super::rules::filled_note(hint, d.flow, tr),
    );
    para(ui, &meta, TEXT_META, t.text_3);
    ui.add_space(8.0);
    let narration_label = tr.t("bank.voucher.narration");
    para(ui, &narration_label, TEXT_META, t.text_2);
    let _narration = crate::ui::a11y::text_edit(
        ui,
        &narration_label,
        crate::ui::form::line(&mut d.narration).desired_width(f32::INFINITY),
    );
    gstin_field(ui, &mut d.gstin, tr);
    ui.add_space(8.0);
    if out {
        d.tds.draw(ui, tr);
        ui.add_space(8.0);
    }
    if !d.tds.on {
        para(ui, &tr.t("bank.voucher.bills"), TEXT_META, t.text_3);
    }
}

/// The choice of the company's GSTIN, for a company with several; nothing for any other.
pub(super) fn gstin_field(ui: &mut Ui, choice: &mut GstinChoice, tr: &Tr) {
    if !choice.is_offered() {
        return;
    }
    ui.add_space(8.0);
    crate::screens::gstin_choice::caption(ui);
    choice.combo(ui, "bank-voucher-gstin");
    para(
        ui,
        &tr.t("bank.voucher.gstin_meta"),
        TEXT_META,
        tokens(ui).text_3,
    );
}

/// The facts of the line and the voucher it makes, in a two-column table.
fn facts(ui: &mut Ui, d: &VoucherDialog, bank: &str, tr: &Tr) {
    let date = format_line_date(d.date);
    let out = d.flow == Flow::Out;
    egui::Grid::new("bank-voucher-facts")
        .num_columns(2)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            fact(
                ui,
                &tr.t("bank.voucher.line"),
                &format!("{date} \u{b7} {}", d.description),
            );
            // The column says which way the money went, so the amount carries no sign (the
            // mock's `inr(amt)`).
            fact(
                ui,
                &tr.t(if out {
                    "bank.voucher.withdrawal"
                } else {
                    "bank.voucher.deposit"
                }),
                &crate::ui::format::amount(d.amount),
            );
            fact(
                ui,
                &tr.t("bank.voucher.voucher"),
                &tr.tf(
                    if out {
                        "bank.voucher.payment_from"
                    } else {
                        "bank.voucher.receipt_into"
                    },
                    &[("date", &date), ("bank", bank)],
                ),
            );
        });
}

/// Save and Back, at the right: Save (or "Saving..." while the worker runs it), then Back.
pub(super) fn buttons(ui: &mut Ui, saving: bool, tr: &Tr) -> Option<DialogChoice> {
    let mut choice = None;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if button(
                ui,
                &tr.t("bank.voucher.back"),
                Some("Esc"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                choice = Some(DialogChoice::Back);
            }
            let save = if saving {
                tr.t("bank.voucher.saving")
            } else {
                tr.t("bank.voucher.save")
            };
            if button_icon(ui, None, &save, Some("Ctrl+A"), ButtonKind::Primary).clicked() {
                choice = Some(DialogChoice::Save);
            }
        });
    });
    choice
}
