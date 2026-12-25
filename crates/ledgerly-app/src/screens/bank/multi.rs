//! Several vouchers from marked statement lines (round s104, mock states `bank.marked-lines`,
//! `bank.multi-voucher` and `bank.multi-refused`, `bankMultiDialog()` in
//! `design/mock-v2/index.html`).
//!
//! The product's help makes vouchers from statement lines one at a time, or several at once: the
//! transactions are selected, each is given a ledger in the Ledger Name column or all share one
//! Common Ledger, and one save makes the vouchers
//! (<https://help.tallysolutions.com/auto-create-vouchers/>, read 2026-12-20). Here Space marks a
//! waiting line with no suggestion, and Alt+C with lines marked opens one dialog for them all: a
//! common ledger for the lines that have none of their own, and a ledger field per line. Ctrl+A
//! saves through [`ledgerly_api::Api::vouchers_from_bank_lines_of`], which posts every voucher and
//! matches each to its line in one commit, or writes nothing and names the line it refused. Esc
//! goes back with nothing saved.
//!
//! The page saves the vouchers as optional and reconciles them when they are made regular. Here
//! each voucher is regular and matched in the same save, as for one line (`make`). A consolidated
//! voucher for several lines (Alt+F7 on the page) is not built: the page does not say the voucher's
//! date or the bank date when the lines are on different days.

use egui::{RichText, Ui};
use ledgerly_api::{Api, BankLineVoucher};
use ledgerly_core::{BankStatementId, Date, Gstin, Outcome, Paise};

use super::make::{DialogChoice, buttons, gstin_field, show_dialog};
use super::{BankScreen, BankScreenError, Flow, LineStatus, format_line_date};
use crate::i18n::Tr;
use crate::screens::gstin_choice::GstinChoice;
use crate::screens::wire::{Done, unsupported_text};
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::icon::{self, Icon};
use crate::ui::{bold_font, para, tokens};
use crate::worker::ApiWorker;

/// Width of the dialog.
const DIALOG_WIDTH: f32 = 760.0;
/// The most the list of lines takes before it scrolls.
const ROWS_HEIGHT: f32 = 320.0;
/// What the refusals made here say they were for.
const WHAT: &str = "vouchers from bank lines";

/// One marked line in the dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct MultiRow {
    /// The statement line, by its row.
    pub(super) line_no: u32,
    /// The line's date, the voucher's date.
    date: Date,
    /// The bank's words for the line.
    description: String,
    /// The line's amount, as the statement gives it.
    amount: Paise,
    /// Money in (a receipt) or out (a payment).
    flow: Flow,
    /// The ledger typed for this line; empty takes the common ledger.
    pub(super) ledger: String,
}

/// The dialog's fields while it is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct MultiDialog {
    /// The marked lines, in the order of the statement.
    pub(super) rows: Vec<MultiRow>,
    /// The ledger for each line that has none of its own.
    pub(super) common: String,
    /// Which of the company's GSTINs the vouchers on a GST ledger belong to (round s111).
    pub(super) gstin: GstinChoice,
    /// Why the last save was refused, shown under the fields.
    pub(super) error: Option<String>,
    /// A save is running on the worker.
    pub(super) saving: bool,
    /// The common ledger field has been given the keyboard once.
    focused: bool,
}

/// A save waiting for the worker: each line with the ledger name and narration typed for it.
#[derive(Debug, Clone)]
pub(super) struct MultiRequest {
    statement: BankStatementId,
    entries: Vec<(u32, String, String)>,
    /// The GSTIN chosen, if any.
    gstin: Option<Gstin>,
}

/// The lines saved, and the saved vouchers' types and numbers in words in the same order, or why
/// nothing was saved.
pub(super) type MultiAnswer = (Vec<u32>, Result<Outcome<Vec<String>>, String>);

impl BankScreen {
    /// Marks the focused line for a voucher (Space), or takes its mark off.
    ///
    /// # Errors
    /// [`BankScreenError::LineNotPending`] when the line is matched or set aside;
    /// [`BankScreenError::HasSuggestion`] when a suggestion waits on it (accept or skip it
    /// first); [`BankScreenError::MaybeInBooks`] when the line is or may be in the books already;
    /// [`BankScreenError::NotWorker`] when the screen does not run on the API worker.
    pub fn toggle_mark(&mut self) -> Result<(), BankScreenError> {
        let result = self.try_toggle_mark();
        self.note(result)
    }

    fn try_toggle_mark(&mut self) -> Result<(), BankScreenError> {
        if !self.is_worker() {
            return Err(BankScreenError::NotWorker);
        }
        // A line the books have through another statement is named with its voucher, below.
        let line_no = match self.lines.get(self.focus) {
            Some(line) if line.status == LineStatus::InBooks => line.view.line_no,
            Some(_) | None => self.require_pending()?,
        };
        if self.suggestion_for(line_no).is_some() {
            return Err(BankScreenError::HasSuggestion { line_no });
        }
        if let Some(found) = self.in_books(line_no) {
            return Err(BankScreenError::MaybeInBooks {
                line_no,
                voucher: found.voucher.clone(),
            });
        }
        if !self.marked.remove(&line_no) {
            self.marked.insert(line_no);
        }
        Ok(())
    }

    /// The statement lines marked for a voucher, lowest first.
    #[must_use]
    pub fn marked_lines(&self) -> Vec<u32> {
        self.marked.iter().copied().collect()
    }

    /// Opens the dialog for the marked lines (Alt+C with lines marked). A line that has been
    /// matched or set aside since it was marked is dropped from the marks.
    ///
    /// # Errors
    /// [`BankScreenError::NoLines`] when no marked line still waits;
    /// [`BankScreenError::NotWorker`] when the screen does not run on the API worker.
    pub fn open_multi_dialog(&mut self) -> Result<(), BankScreenError> {
        let result = self.try_open_multi_dialog();
        self.note(result)
    }

    fn try_open_multi_dialog(&mut self) -> Result<(), BankScreenError> {
        if !self.is_worker() {
            return Err(BankScreenError::NotWorker);
        }
        let mut rows = Vec::new();
        for line in &self.lines {
            if self.marked.contains(&line.view.line_no) && line.status == LineStatus::Pending {
                let hint = self.rule_hint(line.view.line_no);
                rows.push(MultiRow {
                    line_no: line.view.line_no,
                    date: line.view.date,
                    description: line.view.description.clone(),
                    amount: line.view.amount,
                    flow: line.view.flow,
                    ledger: hint.and_then(|h| h.ledger_name.clone()).unwrap_or_default(),
                });
            }
        }
        let waiting: std::collections::BTreeSet<u32> = rows.iter().map(|r| r.line_no).collect();
        self.marked.retain(|n| waiting.contains(n));
        if rows.is_empty() {
            return Err(BankScreenError::NoLines);
        }
        self.multi = Some(MultiDialog {
            rows,
            common: String::new(),
            gstin: GstinChoice::default(),
            error: None,
            saving: false,
            focused: false,
        });
        Ok(())
    }

    /// Whether the dialog for vouchers from several lines is open.
    #[must_use]
    pub fn multi_dialog_open(&self) -> bool {
        self.multi.is_some()
    }

    /// Why the dialog's last save was refused.
    #[must_use]
    pub fn multi_error(&self) -> Option<&str> {
        self.multi.as_ref().and_then(|d| d.error.as_deref())
    }

    /// Types `name` into the dialog's common ledger field.
    pub fn set_multi_common(&mut self, name: &str) {
        if let Some(d) = self.multi.as_mut() {
            name.clone_into(&mut d.common);
        }
    }

    /// Types `name` into the ledger field of statement line `line_no` in the dialog.
    pub fn set_multi_ledger(&mut self, line_no: u32, name: &str) {
        if let Some(row) = self
            .multi
            .as_mut()
            .and_then(|d| d.rows.iter_mut().find(|r| r.line_no == line_no))
        {
            name.clone_into(&mut row.ledger);
        }
    }

    /// Closes the dialog with nothing saved. A save already sent still lands.
    pub fn close_multi_dialog(&mut self) {
        if self.multi.as_ref().is_some_and(|d| !d.saving) {
            self.multi = None;
        }
    }

    /// Saves the dialog (Ctrl+A): the next tick sends it to the worker. A line with no ledger
    /// of its own and no common ledger is refused here, naming the line; every other check is
    /// the engine's.
    pub fn save_multi(&mut self) {
        let statement = self.statement;
        let missing = self.tr.t("bank.multi.no_ledger");
        let Some(d) = self.multi.as_mut() else {
            return;
        };
        if d.saving {
            return;
        }
        let common = d.common.trim().to_owned();
        let mut entries = Vec::new();
        for row in &d.rows {
            let own = row.ledger.trim();
            let ledger = if own.is_empty() { common.as_str() } else { own };
            if ledger.is_empty() {
                d.error = Some(missing.replace("{line}", &row.line_no.to_string()));
                return;
            }
            entries.push((
                row.line_no,
                ledger.to_owned(),
                row.description.trim().to_owned(),
            ));
        }
        d.error = None;
        d.saving = true;
        let gstin = d.gstin.chosen().cloned();
        if let Some(run) = self.run.as_mut() {
            run.multi_pending = Some(MultiRequest {
                statement,
                entries,
                gstin,
            });
        }
    }

    /// Sends a waiting save to the worker.
    pub(super) fn send_multi(&mut self, handle: &ApiWorker) {
        let Some(run) = self.run.as_mut() else {
            return;
        };
        if run.multi.is_pending() {
            return;
        }
        let Some(request) = run.multi_pending.take() else {
            return;
        };
        run.multi.start_asking(handle, move |api| {
            let rows = request.entries.iter().map(|(row, _, _)| *row).collect();
            (rows, make_vouchers(api, &request))
        });
    }

    /// Applies a finished save.
    pub(super) fn apply_multi(&mut self, done: Done<MultiAnswer>) {
        let failed = |screen: &mut Self, text: String| {
            if let Some(d) = screen.multi.as_mut() {
                d.saving = false;
                d.error = Some(text);
            }
        };
        match done {
            Done::Lost => failed(self, super::worker::LOST.to_owned()),
            Done::Ready((_, Err(text))) => failed(self, text),
            Done::Ready((_, Ok(Outcome::Unsupported(u)))) => failed(self, unsupported_text(&u)),
            Done::Ready((rows, Ok(Outcome::Value(words)))) => {
                self.multi = None;
                crate::shell::submit::note_changed();
                self.marked.clear();
                for line in &mut self.lines {
                    if rows.contains(&line.view.line_no) {
                        line.status = LineStatus::Matched;
                    }
                }
                if let Some(run) = self.run.as_mut() {
                    run.matched.extend(rows.iter().copied());
                    run.want_load = true;
                }
                self.said = Some((self.saved_words(&words), None));
            }
        }
    }

    /// What a finished save says: how many vouchers, and the first and last.
    fn saved_words(&self, words: &[String]) -> String {
        let count = words.len().to_string();
        match (words.first(), words.last()) {
            (Some(first), Some(last)) if words.len() > 1 => self.tr.tf(
                "bank.multi.saved",
                &[("count", &count), ("first", first), ("last", last)],
            ),
            (Some(only), Some(_)) => self.tr.tf("bank.multi.saved_one", &[("voucher", only)]),
            (None, _) | (Some(_), None) => self.tr.t("bank.multi.saved_none"),
        }
    }
}

/// Finds each typed ledger by name or alias (any case) and saves the vouchers. Returns each saved
/// voucher's type and number in words, in the order of the lines.
fn make_vouchers(api: &mut Api, request: &MultiRequest) -> Result<Outcome<Vec<String>>, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(books) => books,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let mut entries = Vec::new();
    for (row, typed, narration) in &request.entries {
        let found = books.masters.ledgers.values().find(|l| {
            l.name.eq_ignore_ascii_case(typed)
                || l.aliases.iter().any(|a| a.eq_ignore_ascii_case(typed))
        });
        let Some(ledger) = found.map(|l| l.id) else {
            return Ok(Outcome::unsupported(
                WHAT,
                format!("statement line {row}: no ledger is named '{typed}'"),
            ));
        };
        entries.push(BankLineVoucher {
            row: *row,
            ledger,
            narration: narration.clone(),
        });
    }
    let made = match api
        .vouchers_from_bank_lines_of(request.statement, &entries, request.gstin.as_ref())
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(made) => made,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let words: Result<Vec<String>, String> = made
        .vouchers
        .iter()
        .map(|v| super::names::saved_name(api, v.id))
        .collect();
    words.map(Outcome::Value)
}

/// Draws the dialog over a scrim.
pub(super) fn draw(ui: &Ui, dialog: &mut MultiDialog, tr: &Tr) -> DialogChoice {
    let saving = dialog.saving;
    show_dialog(ui, saving, DIALOG_WIDTH, |ui| fields(ui, dialog, tr))
}

/// The dialog's heading, the common ledger, the lines with their ledgers, and the buttons.
fn fields(ui: &mut Ui, d: &mut MultiDialog, tr: &Tr) -> DialogChoice {
    let t = tokens(ui);
    ui.horizontal(|ui| {
        icon::icon(ui, Icon::Plus, t.text);
        ui.label(
            RichText::new(tr.t("bank.multi.title"))
                .font(bold_font(ui, 16.0))
                .color(t.text),
        );
    });
    ui.add_space(4.0);
    para(ui, &tr.t("bank.multi.intro"), TEXT_BODY, t.text_2);
    ui.add_space(10.0);
    let common_label = tr.t("bank.multi.common");
    para(ui, &common_label, TEXT_META, t.text_2);
    let common = crate::ui::a11y::text_edit(
        ui,
        &common_label,
        crate::ui::form::line(&mut d.common).desired_width(f32::INFINITY),
    );
    if !d.focused {
        common.request_focus();
        d.focused = true;
    }
    para(ui, &tr.t("bank.multi.common_meta"), TEXT_META, t.text_3);
    ui.add_space(8.0);
    // Many lines scroll, so that the buttons under them stay on screen.
    egui::ScrollArea::vertical()
        .max_height(ROWS_HEIGHT)
        .show(ui, |ui| rows(ui, d, tr));
    gstin_field(ui, &mut d.gstin, tr);
    ui.add_space(8.0);
    para(ui, &tr.t("bank.voucher.bills"), TEXT_META, t.text_3);
    if let Some(error) = &d.error {
        ui.add_space(6.0);
        para(ui, error, TEXT_META, t.bad);
    }
    ui.add_space(10.0);
    buttons(ui, d.saving, tr).unwrap_or(DialogChoice::None)
}

/// The marked lines as a table, a ledger field at the end of each.
fn rows(ui: &mut Ui, d: &mut MultiDialog, tr: &Tr) {
    let t = tokens(ui);
    let ledger_label = tr.t("bank.multi.ledger");
    egui::Grid::new("bank-multi-rows")
        .num_columns(5)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            for head in [
                tr.t("bank.col.date"),
                tr.t("bank.col.narration"),
                tr.t("bank.col.withdrawal"),
                tr.t("bank.col.deposit"),
                ledger_label.clone(),
            ] {
                ui.label(RichText::new(head).size(TEXT_META).color(t.text_2));
            }
            ui.end_row();
            for row in &mut d.rows {
                let amount = crate::ui::format::amount(row.amount);
                let (out, income) = match row.flow {
                    Flow::Out => (amount.as_str(), ""),
                    Flow::In => ("", amount.as_str()),
                };
                for text in [format_line_date(row.date), row.description.clone()] {
                    ui.label(RichText::new(text).size(TEXT_BODY).color(t.text));
                }
                for text in [out, income] {
                    ui.label(RichText::new(text).size(TEXT_BODY).color(t.text));
                }
                let name = format!("{ledger_label} {}", row.line_no);
                let _ledger = crate::ui::a11y::text_edit(
                    ui,
                    &name,
                    crate::ui::form::line(&mut row.ledger).desired_width(180.0),
                );
                ui.end_row();
            }
        });
}
