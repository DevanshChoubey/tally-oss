//! The e-Invoice report screen (S23): the period's sales invoices, credit notes and debit notes in
//! e-invoicing scope, by section, with the company's e-invoicing settings beside them.
//!
//! # What it shows
//!
//! [`ledgerly_api::Api::einvoice_report`] for the GST return period: the sections of the
//! accounting product's e-Invoice report that the records decide (Missing/Invalid Information,
//! Pending for Exchange with e-Invoice System, Exported, Voucher Information Mismatch with QR Code, IRN Generated, IRN
//! Cancelled; <https://help.tallysolutions.com/how-to-view-e-invoice-report/>, read 2026-11-27),
//! each with its count and its vouchers, and how many sales were left out as not in scope. Beside
//! them, the e-invoicing applicable-from date and the UPI address, which the product keeps in the
//! company's GST details. With no applicable-from date the report is not shown and the screen
//! says how to set it. The mock states are `einvoice.default`, `einvoice.not-set`,
//! `einvoice.bulk-imported` and `einvoice.settings` (design/mock-v2/index.html,
//! `SCREENS.einvoice`).
//!
//! # What it does
//!
//! Enter opens the voucher on the cursor. Space marks a pending invoice and Ctrl+E exports the
//! marked ones (every pending one when none is marked; an exported one only when marked) for the IRP's bulk upload, one JSON file
//! each, to a folder ([`crate::screens::einvoice_export`], mock `einvoice.export` and
//! `einvoice.exported`). Ctrl+O reads the IRP's bulk-generation result file
//! (the bulk tool's CSV) and records each row's IRN ([`ledgerly_api::Api::import_irp_bulk`]); a
//! table says what became of each row. Ctrl+Enter opens the two settings for editing; Ctrl+A
//! saves both as audited setting changes and Esc closes the form. The report is read again after
//! a save or an import. Nothing is sent anywhere.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use std::collections::BTreeSet;
use std::path::PathBuf;

use egui::{Key, Modifiers, Rect, RichText, Ui, pos2, vec2};
use ledgerly_api::{
    Api, BulkOutcome, EInvoiceReport, EInvoiceRow, EInvoiceSection, IrnCancelReason,
};
use ledgerly_core::{Date, Outcome, Period, VoucherId};

use crate::i18n::{t, tf};
use crate::screen::{AppCtx, KeyHint, Screen, ScreenAction};
use crate::screens::einvoice_export::{self, ExportForm, ExportView, Exported};
use crate::screens::home::draw::{split_from, title};
use crate::screens::report_view::VoucherViewScreen;
use crate::screens::report_view::parse_period_date;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::shell::submit::save_opened;
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button, button_icon};
use crate::ui::card::{card, card_flush};
use crate::ui::icon::Icon;
use crate::ui::keycap::keycap;
use crate::ui::mock_table::{self, Width};
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::shown_path::shown_path;
use crate::ui::table::{CELL_PAD_X, T_ROW_HEIGHT, paint_cell_rule};
use crate::ui::{a11y, bold_font, tokens};
use crate::worker::ApiWorker;

/// The report's columns: Date, Number, Party, Type, IRN or reason.
const COLUMNS: [Width; 5] = [
    Width::Fixed(110.0),
    Width::Fixed(96.0),
    Width::Rest,
    Width::Fixed(64.0),
    Width::Rest,
];

/// Picks the bulk result file to read (a closure has no `Debug`).
pub type BulkPicker = Box<dyn FnMut() -> Option<PathBuf>>;

struct Picker(BulkPicker);

impl std::fmt::Debug for Picker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Picker")
    }
}

/// The system open dialog, offering CSV.
fn open_csv_dialog() -> Option<PathBuf> {
    crate::ui::dialogs::open_file(&t("einvoice.open_title"), &[("CSV", &["csv"])])
}

/// What one read of the report brought back.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Read {
    report: Outcome<EInvoiceReport>,
    applicable_from: Option<Date>,
    upi: Option<String>,
}

/// Where the report stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EInvoiceState {
    /// The report is being read.
    Loading,
    /// The report was read.
    Ready {
        /// The report, or why there is none (no applicable-from date, or the engine's reason).
        report: Outcome<EInvoiceReport>,
        /// The applicable-from date in force.
        applicable_from: Option<Date>,
        /// The UPI address in force.
        upi: Option<String>,
    },
    /// The report could not be read.
    Failed(String),
}

/// The settings form's typed text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettingsForm {
    /// e-Invoicing applicable from, as dd-mm-yyyy; empty clears it.
    pub applicable_from: String,
    /// The UPI address; empty clears it.
    pub upi: String,
}

/// What a save of the settings did: the date's answer, then the UPI address's.
type Saved = (Result<Outcome<()>, String>, Result<Outcome<()>, String>);

/// What a bulk import did.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Imported {
    /// The file could not be read.
    Unreadable(String),
    /// The API refused the file.
    Refused(String),
    /// Each row's outcome.
    Rows(Vec<BulkOutcome>),
}

/// The table under a bulk import's note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkView {
    /// The note's first line.
    pub head: String,
    /// Row, Document No. and Result of each row.
    pub rows: Vec<(String, String, String)>,
}

/// The e-Invoice report screen.
#[derive(Debug)]
pub struct EInvoiceScreen {
    period: Period,
    state: EInvoiceState,
    load: Latest<Result<Read, String>>,
    started: bool,
    selected: usize,
    form: Option<SettingsForm>,
    /// The date and the UPI address the form opened with.
    opened: (Option<Date>, Option<String>),
    focus_first: bool,
    form_error: Option<String>,
    save_job: Latest<Saved>,
    bulk_job: Latest<Imported>,
    bulk_path: String,
    bulk: Option<BulkView>,
    note: Option<(NoteKind, String)>,
    picker: Picker,
    marked: BTreeSet<VoucherId>,
    export: Option<ExportForm>,
    export_focus: bool,
    export_error: Option<String>,
    export_job: Latest<Exported>,
    export_shown: String,
    exported: Option<ExportView>,
}

impl EInvoiceScreen {
    /// The screen for the sales invoices, credit notes and debit notes dated within `period`.
    #[must_use]
    pub fn new(period: Period) -> Self {
        Self {
            period,
            state: EInvoiceState::Loading,
            load: Latest::default(),
            started: false,
            selected: 0,
            form: None,
            opened: (None, None),
            focus_first: false,
            form_error: None,
            save_job: Latest::default(),
            bulk_job: Latest::default(),
            bulk_path: String::new(),
            bulk: None,
            note: None,
            picker: Picker(Box::new(open_csv_dialog)),
            marked: BTreeSet::new(),
            export: None,
            export_focus: false,
            export_error: None,
            export_job: Latest::default(),
            export_shown: String::new(),
            exported: None,
        }
    }

    /// The invoices marked for export, in the report's order.
    #[must_use]
    pub fn marked(&self) -> Vec<VoucherId> {
        self.rows()
            .iter()
            .map(|r| r.voucher)
            .filter(|v| self.marked.contains(v))
            .collect()
    }

    /// The export card, while it is open.
    #[must_use]
    pub fn export_form(&self) -> Option<&ExportForm> {
        self.export.as_ref()
    }

    /// The export card, for typing into it.
    pub fn export_form_mut(&mut self) -> Option<&mut ExportForm> {
        self.export.as_mut()
    }

    /// Why the export card's export did not run, when it did not.
    #[must_use]
    pub fn export_error(&self) -> Option<&str> {
        self.export_error.as_deref()
    }

    /// The last export's table, when there was one.
    #[must_use]
    pub fn exported(&self) -> Option<&ExportView> {
        self.exported.as_ref()
    }

    /// Space: marks or unmarks the invoice on the cursor, when it is pending generation, exported
    /// (its file is then written again) or has an IRN to cancel (IRN Generated, or a mismatch with its QR code; round s50).
    fn toggle_mark(&mut self) {
        let Some(row) = self.rows().get(self.selected) else {
            return;
        };
        let markable = match row.section {
            EInvoiceSection::Pending
            | EInvoiceSection::Exported
            | EInvoiceSection::IrnGenerated
            | EInvoiceSection::Mismatch => true,
            EInvoiceSection::MissingInformation | EInvoiceSection::IrnCancelled => false,
        };
        if !markable {
            self.note = Some((NoteKind::Warn, t("einvoice.export.not_pending")));
            return;
        }
        let id = row.voucher;
        if !self.marked.remove(&id) {
            self.marked.insert(id);
        }
    }

    /// Ctrl+E: opens the export card for the marked invoices, or every pending one; marked
    /// invoices with an IRN are lined up for cancellation (never when none is marked).
    fn open_export(&mut self) {
        let marked = self.marked();
        let pending: Vec<(VoucherId, String)> = self
            .rows()
            .iter()
            .filter(|r| match r.section {
                EInvoiceSection::Pending => marked.is_empty() || marked.contains(&r.voucher),
                EInvoiceSection::Exported => marked.contains(&r.voucher),
                EInvoiceSection::MissingInformation
                | EInvoiceSection::Mismatch
                | EInvoiceSection::IrnGenerated
                | EInvoiceSection::IrnCancelled => false,
            })
            .map(|r| (r.voucher, r.number.clone()))
            .collect();
        let cancels: Vec<(VoucherId, String)> = self
            .rows()
            .iter()
            .filter(|r| {
                matches!(
                    r.section,
                    EInvoiceSection::IrnGenerated | EInvoiceSection::Mismatch
                )
            })
            .filter(|r| marked.contains(&r.voucher))
            .map(|r| (r.voucher, r.number.clone()))
            .collect();
        if pending.is_empty() && cancels.is_empty() {
            self.note = Some((NoteKind::Warn, t("einvoice.export.none")));
            return;
        }
        let folder = self
            .export
            .as_ref()
            .map_or_else(default_folder, |f| f.folder.clone());
        let (ids, numbers) = pending.into_iter().unzip();
        let (cancels, cancel_numbers) = cancels.into_iter().unzip();
        let (reason, remark) = self.export.as_ref().map_or_else(
            || (IrnCancelReason::Duplicate, String::new()),
            |f| (f.reason, f.remark.clone()),
        );
        self.export = Some(ExportForm {
            ids,
            numbers,
            folder,
            marked: !marked.is_empty(),
            cancels,
            cancel_numbers,
            reason,
            remark,
        });
        self.form = None;
        self.export_error = None;
        self.export_focus = true;
    }

    fn start_export(&mut self, worker: &ApiWorker) {
        let Some(form) = &self.export else {
            return;
        };
        let typed = form.folder.trim();
        if typed.is_empty() {
            self.export_error = Some(t("einvoice.export.err.folder"));
            return;
        }
        let folder = crate::ui::shown_path::typed_path(typed);
        self.export_shown = shown_path(&folder);
        let ids = form.ids.clone();
        let cancels = form.cancels.clone();
        let (reason, remark) = (form.reason, form.remark.trim().to_owned());
        let (from, to) = (self.period.from(), self.period.to());
        self.export_error = None;
        self.export_job.start(worker, move |api: &mut Api| {
            let generated = if ids.is_empty() {
                Vec::new()
            } else {
                match api.export_einvoices(from, to, &ids, &folder) {
                    Err(e) => return Err(e.to_string()),
                    Ok(Outcome::Unsupported(u)) => return Ok(Outcome::Unsupported(u)),
                    Ok(Outcome::Value(rows)) => rows,
                }
            };
            let cancelled = if cancels.is_empty() {
                Vec::new()
            } else {
                match api.export_irn_cancellations(from, to, &cancels, reason, &remark, &folder) {
                    Err(e) => return Err(e.to_string()),
                    Ok(Outcome::Unsupported(u)) => return Ok(Outcome::Unsupported(u)),
                    Ok(Outcome::Value(rows)) => rows,
                }
            };
            Ok(Outcome::Value((generated, cancelled)))
        });
    }

    fn finish_export(&mut self, done: Done<Exported>) {
        match done {
            Done::Lost => self.export_error = Some(t("einvoice.worker_stopped")),
            Done::Ready(Err(why)) => {
                self.export_error = Some(tf("einvoice.export.failed", &[("why", &why)]));
            }
            Done::Ready(Ok(Outcome::Unsupported(u))) => {
                self.export_error = Some(tf("einvoice.export.failed", &[("why", &u.reason)]));
            }
            Done::Ready(Ok(Outcome::Value((generated, cancelled)))) => {
                self.export = None;
                self.marked.clear();
                self.note = None;
                self.bulk = None;
                self.exported = Some(einvoice_export::export_view(
                    &self.export_shown,
                    &generated,
                    &cancelled,
                ));
            }
        }
    }

    /// Replaces the open dialog Ctrl+O uses (the tests and the capture tool pick a file).
    pub fn set_picker(&mut self, picker: BulkPicker) {
        self.picker = Picker(picker);
    }

    /// Where the report stands.
    #[must_use]
    pub fn state(&self) -> &EInvoiceState {
        &self.state
    }

    /// The report's rows, in order, when it was read.
    #[must_use]
    pub fn rows(&self) -> &[EInvoiceRow] {
        match &self.state {
            EInvoiceState::Ready {
                report: Outcome::Value(r),
                ..
            } => &r.rows,
            EInvoiceState::Ready { .. } | EInvoiceState::Loading | EInvoiceState::Failed(_) => &[],
        }
    }

    /// The settings form, while it is open.
    #[must_use]
    pub fn form(&self) -> Option<&SettingsForm> {
        self.form.as_ref()
    }

    /// The settings form, for typing into it.
    pub fn form_mut(&mut self) -> Option<&mut SettingsForm> {
        self.form.as_mut()
    }

    /// Why the settings form was not saved, when it was not.
    #[must_use]
    pub fn form_error(&self) -> Option<&str> {
        self.form_error.as_deref()
    }

    /// The note the screen shows, when there is one.
    #[must_use]
    pub fn note(&self) -> Option<&str> {
        self.note.as_ref().map(|(_, text)| text.as_str())
    }

    /// The last bulk import's table, when there was one.
    #[must_use]
    pub fn bulk(&self) -> Option<&BulkView> {
        self.bulk.as_ref()
    }

    /// Whether a call is running.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.load.is_pending()
            || self.save_job.is_pending()
            || self.bulk_job.is_pending()
            || self.export_job.is_pending()
    }

    fn start_load(&mut self, worker: &ApiWorker) {
        let (from, to) = (self.period.from(), self.period.to());
        self.load.start(worker, move |api: &mut Api| {
            let report = api.einvoice_report(from, to).map_err(|e| e.to_string())?;
            let applicable_from = api.einvoice_applicable_from().map_err(|e| e.to_string())?;
            let upi = api.upi_address().map_err(|e| e.to_string())?;
            Ok(Read {
                report,
                applicable_from,
                upi,
            })
        });
    }

    fn tick(&mut self, worker: &ApiWorker) {
        if !self.started {
            self.started = true;
            self.start_load(worker);
        }
        if let Some(done) = self.load.poll() {
            self.state = match done {
                Done::Ready(Ok(read)) => EInvoiceState::Ready {
                    report: read.report,
                    applicable_from: read.applicable_from,
                    upi: read.upi,
                },
                Done::Ready(Err(why)) => EInvoiceState::Failed(why),
                Done::Lost => EInvoiceState::Failed(t("einvoice.worker_stopped")),
            };
            let count = self.rows().len();
            self.selected = self.selected.min(count.saturating_sub(1));
        }
        if let Some(done) = self.save_job.poll() {
            self.finish_save(done);
            self.start_load(worker);
        }
        if let Some(done) = self.bulk_job.poll() {
            self.finish_bulk(done);
            self.start_load(worker);
        }
        if let Some(done) = self.export_job.poll() {
            self.finish_export(done);
            // What was written is under Exported now (round s111).
            self.start_load(worker);
        }
    }

    fn open_form(&mut self) {
        let (from, upi) = match &self.state {
            EInvoiceState::Ready {
                applicable_from,
                upi,
                ..
            } => (*applicable_from, upi.clone()),
            EInvoiceState::Loading | EInvoiceState::Failed(_) => (None, None),
        };
        self.opened = (from, upi.clone());
        self.form = Some(SettingsForm {
            applicable_from: from.map_or_else(String::new, dmy),
            upi: upi.unwrap_or_default(),
        });
        self.form_error = None;
        self.focus_first = true;
    }

    fn save(&mut self, worker: &ApiWorker) {
        let Some(form) = &self.form else {
            return;
        };
        let typed = form.applicable_from.trim();
        let date = if typed.is_empty() {
            None
        } else if let Ok(d) = parse_period_date(typed) {
            Some(d)
        } else {
            self.form_error = Some(t("einvoice.err.date"));
            return;
        };
        let upi = form.upi.trim().to_owned();
        self.form_error = None;
        let opened = self.opened.clone();
        self.save_job.start(worker, move |api: &mut Api| {
            let new = (date, (!upi.is_empty()).then(|| upi.clone()));
            // One of the two may be stored already: a save whose UPI address was refused keeps the
            // form open, to be saved again.
            let now = |api: &Api| {
                let now = (api.einvoice_applicable_from()?, api.upi_address()?);
                Ok((
                    if now.0 == new.0 { opened.0 } else { now.0 },
                    if now.1 == new.1 {
                        opened.1.clone()
                    } else {
                        now.1
                    },
                ))
            };
            if let Err(why) = save_opened(api, "einvoice.settings.title", &opened, now, |_| Ok(()))
            {
                return (Err(why), Ok(Outcome::Value(())));
            }
            let from = api
                .set_einvoice_applicable_from(date)
                .map_err(|e| e.to_string());
            if !matches!(from, Ok(Outcome::Value(()))) {
                // The date was refused: the UPI address is left as it was.
                return (from, Ok(Outcome::Value(())));
            }
            let upi = if upi.is_empty() {
                api.set_upi_address(None)
            } else {
                api.set_upi_address(Some(&upi))
            }
            .map_err(|e| e.to_string());
            (from, upi)
        });
    }

    fn finish_save(&mut self, done: Done<Saved>) {
        let (from, upi) = match done {
            Done::Ready(saved) => saved,
            Done::Lost => {
                self.form_error = Some(t("einvoice.worker_stopped"));
                return;
            }
        };
        let refusal = |r: Result<Outcome<()>, String>| match r {
            Ok(Outcome::Value(())) => None,
            Ok(Outcome::Unsupported(u)) => Some(u.reason),
            Err(e) => Some(e),
        };
        match (refusal(from), refusal(upi)) {
            (None, None) => {
                self.form = None;
                self.note = Some((NoteKind::Ok, t("einvoice.saved")));
            }
            (None, Some(why)) => {
                self.form_error = Some(tf("einvoice.saved_date_only", &[("why", &why)]));
            }
            (Some(why), _) => {
                self.form_error = Some(tf("einvoice.not_saved", &[("why", &why)]));
            }
        }
    }

    fn start_bulk(&mut self, worker: &ApiWorker) {
        let Some(path) = (self.picker.0)() else {
            return;
        };
        self.bulk_path = shown_path(&path);
        self.bulk_job.start(worker, move |api: &mut Api| {
            let text = match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(e) => return Imported::Unreadable(e.to_string()),
            };
            match api.import_irp_bulk(&text) {
                Ok(Outcome::Value(rows)) => Imported::Rows(rows),
                Ok(Outcome::Unsupported(u)) => Imported::Refused(u.reason),
                Err(e) => Imported::Refused(e.to_string()),
            }
        });
    }

    fn finish_bulk(&mut self, done: Done<Imported>) {
        let path = self.bulk_path.clone();
        match done {
            Done::Lost => {
                self.bulk = None;
                self.note = Some((NoteKind::Bad, t("einvoice.worker_stopped")));
            }
            Done::Ready(Imported::Unreadable(error)) => {
                self.bulk = None;
                self.note = Some((
                    NoteKind::Bad,
                    tf(
                        "einvoice.bulk.unreadable",
                        &[("path", &path), ("error", &error)],
                    ),
                ));
            }
            Done::Ready(Imported::Refused(reason)) => {
                self.bulk = None;
                self.note = Some((
                    NoteKind::Bad,
                    tf(
                        "einvoice.bulk.refused",
                        &[("path", &path), ("reason", &reason)],
                    ),
                ));
            }
            Done::Ready(Imported::Rows(rows)) => {
                self.note = None;
                self.bulk = Some(bulk_view(&path, &rows));
            }
        }
    }

    /// Reads this frame's keys; returns the action they ask for.
    fn handle_keys(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) -> ScreenAction {
        if self.export.is_some() {
            let (export, close) = ui.input_mut(|i| {
                (
                    i.consume_key(Modifiers::COMMAND, Key::A),
                    i.consume_key(Modifiers::NONE, Key::Escape),
                )
            });
            if close {
                self.export = None;
                self.export_error = None;
            } else if export
                && !self.export_job.is_pending()
                && let Some(w) = worker
            {
                self.start_export(w);
            }
            return ScreenAction::Stay;
        }
        if self.form.is_some() {
            let (save, close) = ui.input_mut(|i| {
                (
                    i.consume_key(Modifiers::COMMAND, Key::A),
                    i.consume_key(Modifiers::NONE, Key::Escape),
                )
            });
            if close {
                self.form = None;
                self.form_error = None;
            } else if save && let Some(w) = worker {
                self.save(w);
            }
            return ScreenAction::Stay;
        }
        if ui.ctx().text_edit_focused() {
            return ScreenAction::Stay;
        }
        let (export, mark) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::E),
                i.consume_key(Modifiers::NONE, Key::Space),
            )
        });
        if mark {
            self.toggle_mark();
        }
        if export {
            self.open_export();
        }
        let (alter, bulk, open, down, up) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::Enter),
                i.consume_key(Modifiers::COMMAND, Key::O),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::J)
                    || i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::K)
                    || i.consume_key(Modifiers::NONE, Key::ArrowUp),
            )
        });
        if alter {
            self.open_form();
        }
        if bulk && let Some(w) = worker {
            self.start_bulk(w);
        }
        let count = self.rows().len();
        if down && count > 0 {
            self.selected = (self.selected + 1).min(count - 1);
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        }
        if open && let Some(row) = self.rows().get(self.selected) {
            return ScreenAction::Push(Box::new(VoucherViewScreen::new(row.voucher)));
        }
        ScreenAction::Stay
    }

    fn subtitle_text(&self) -> String {
        let from = crate::ui::format::date(self.period.from());
        let to = crate::ui::format::date(self.period.to());
        match &self.state {
            EInvoiceState::Ready {
                applicable_from: Some(since),
                ..
            } => tf(
                // From 1 January 2027 reverse-charge purchases are listed too (round s110).
                if ledgerly_api::self_invoice_needs_irn(self.period.to()) {
                    "einvoice.sub_rcm"
                } else {
                    "einvoice.sub"
                },
                &[
                    ("from", &from),
                    ("to", &to),
                    ("since", &crate::ui::format::date(*since)),
                ],
            ),
            EInvoiceState::Ready { .. } | EInvoiceState::Loading | EInvoiceState::Failed(_) => {
                tf("einvoice.sub_not_set", &[("from", &from), ("to", &to)])
            }
        }
    }

    /// The page head with its two buttons, and what a click on one starts.
    fn draw_head(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) {
        let sub = self.subtitle_text();
        let (mut alter, mut bulk, mut export) = (false, false, false);
        page_head(ui, &t("einvoice.title"), Some(&sub), |ui| {
            alter = button(
                ui,
                &t("einvoice.btn.alter"),
                Some("Ctrl+Enter"),
                ButtonKind::Secondary,
            )
            .clicked();
            bulk = button_icon(
                ui,
                Some(Icon::Upload),
                &t("einvoice.btn.bulk"),
                Some("Ctrl+O"),
                ButtonKind::Secondary,
            )
            .clicked();
            // The head lays its buttons out from the right: the last one is drawn first, as the
            // mock's "Export for upload".
            export = button_icon(
                ui,
                Some(Icon::File),
                &t("einvoice.btn.export"),
                Some("Ctrl+E"),
                ButtonKind::Secondary,
            )
            .clicked();
        });
        if alter {
            self.open_form();
        }
        if bulk && let Some(w) = worker {
            self.start_bulk(w);
        }
        if export {
            self.open_export();
        }
    }

    /// The export card and the last export's table, above the report.
    fn draw_export(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) {
        if let Some(form) = self.export.as_mut() {
            let focus = std::mem::take(&mut self.export_focus);
            let error = self.export_error.clone();
            let mut clicked = (false, false);
            card(ui, |ui| {
                ui.set_min_width(ui.available_width());
                clicked = einvoice_export::draw_form(ui, form, error.as_deref(), focus);
            });
            ui.add_space(12.0);
            match clicked {
                (_, true) => {
                    self.export = None;
                    self.export_error = None;
                }
                (true, false) if !self.export_job.is_pending() => {
                    if let Some(w) = worker {
                        self.start_export(w);
                    }
                }
                _ => {}
            }
        }
        if let Some(view) = &self.exported {
            einvoice_export::draw_view(ui, view);
            ui.add_space(12.0);
        }
    }

    fn draw(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) -> ScreenAction {
        let mut action = ScreenAction::Stay;
        self.draw_head(ui, worker);
        if let Some((kind, text)) = &self.note {
            note(ui, *kind, text);
            ui.add_space(12.0);
        }
        if let Some(view) = &self.bulk {
            draw_bulk(ui, view);
            ui.add_space(12.0);
        }
        self.draw_export(ui, worker);
        let state = self.state.clone();
        let marked = self.marked.clone();
        let mut opened = None;
        let mut save_clicked = false;
        let mut close_clicked = false;
        let selected = self.selected;
        split_from(
            ui,
            mock_table::least_width(&COLUMNS),
            |ui| opened = draw_left(ui, &state, selected, &marked),
            |ui| {
                card(ui, |ui| {
                    title(ui, &t("einvoice.settings.title"));
                    if let Some(form) = self.form.as_mut() {
                        let focus = std::mem::take(&mut self.focus_first);
                        let (s, c) = draw_form(ui, form, self.form_error.as_deref(), focus);
                        save_clicked = s;
                        close_clicked = c;
                    } else {
                        draw_settings(ui, &state);
                    }
                });
            },
        );
        if let Some(index) = opened
            && let Some(voucher) = self.rows().get(index).map(|r| r.voucher)
        {
            self.selected = index;
            action = ScreenAction::Push(Box::new(VoucherViewScreen::new(voucher)));
        }
        if close_clicked {
            self.form = None;
            self.form_error = None;
        } else if save_clicked && let Some(w) = worker {
            self.save(w);
        }
        action
    }
}

/// The folder the export card starts with: the Documents folder under the home folder, shown as
/// `~/Documents` (the home folder itself when there is none).
fn default_folder() -> String {
    let home = crate::ui::shown_path::typed_path("~");
    let documents = home.join("Documents");
    shown_path(if documents.is_dir() {
        &documents
    } else {
        &home
    })
}

/// `d` as dd-mm-yyyy, the way the form takes it.
fn dmy(d: Date) -> String {
    format!("{:02}-{:02}-{}", d.day(), u8::from(d.month()), d.year())
}

/// The section's title in the UI's language.
fn section_label(section: EInvoiceSection) -> String {
    t(match section {
        EInvoiceSection::MissingInformation => "einvoice.section.missing",
        EInvoiceSection::Pending => "einvoice.section.pending",
        EInvoiceSection::Exported => "einvoice.section.exported",
        EInvoiceSection::Mismatch => "einvoice.section.mismatch",
        EInvoiceSection::IrnGenerated => "einvoice.section.generated",
        EInvoiceSection::IrnCancelled => "einvoice.section.cancelled",
    })
}

/// The table under a bulk import's note: one line per row of the file.
#[must_use]
pub fn bulk_view(path: &str, rows: &[BulkOutcome]) -> BulkView {
    let ok = rows.iter().filter(|r| r.result.is_ok()).count();
    let bad = rows.len().saturating_sub(ok);
    BulkView {
        head: tf(
            "einvoice.bulk.head",
            &[
                ("path", path),
                ("ok", &ok.to_string()),
                ("bad", &bad.to_string()),
            ],
        ),
        rows: rows
            .iter()
            .map(|r| {
                let result = match &r.result {
                    Ok(_) => t("einvoice.bulk.recorded"),
                    Err(why) => tf("einvoice.bulk.not_recorded", &[("why", why)]),
                };
                (r.row.to_string(), r.doc_no.clone(), result)
            })
            .collect(),
    }
}

fn draw_bulk(ui: &mut Ui, view: &BulkView) {
    let tk = tokens(ui);
    let (fill, edge, _) = crate::ui::note::colors(NoteKind::Info, &tk);
    egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, edge))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(&view.head)
                    .font(bold_font(ui, TEXT_BODY))
                    .color(tk.text),
            );
            ui.add_space(8.0);
            let head = [
                t("einvoice.bulk.col.row"),
                t("einvoice.bulk.col.doc"),
                t("einvoice.bulk.col.result"),
            ];
            let head: Vec<&str> = head.iter().map(String::as_str).collect();
            let rows = view
                .rows
                .iter()
                .map(|(row, doc, result)| {
                    vec![
                        mock_table::text_owned(row.clone()),
                        mock_table::text_owned(doc.clone()),
                        mock_table::text_owned(result.clone()),
                    ]
                })
                .collect();
            mock_table::table(
                ui,
                &[Width::Fixed(64.0), Width::Fixed(140.0), Width::Rest],
                Some(&head),
                rows,
            );
        });
}

/// Draws the report's sections and rows; returns the row clicked, when one was.
fn draw_report(
    ui: &mut Ui,
    report: &EInvoiceReport,
    selected: usize,
    marked: &BTreeSet<VoucherId>,
) -> Option<usize> {
    let head = [
        t("einvoice.col.date"),
        t("einvoice.col.number"),
        t("einvoice.col.party"),
        t("einvoice.col.type"),
        t("einvoice.col.detail"),
    ];
    let head: Vec<&str> = head.iter().map(String::as_str).collect();
    mock_table::table(ui, &COLUMNS, Some(&head), Vec::new());
    let mut clicked = None;
    let mut index = 0usize;
    for section in EInvoiceSection::ALL {
        sub_line(ui, &section_label(section), report.count(section));
        let rows: Vec<(usize, &EInvoiceRow)> = report
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.section == section)
            .collect();
        if rows.is_empty() {
            continue;
        }
        let first = index;
        let cells = rows
            .iter()
            .map(|(_, r)| {
                vec![
                    mock_table::text_owned(crate::ui::format::date(r.date)),
                    mock_table::text_owned(if marked.contains(&r.voucher) {
                        format!("\u{2713} {}", r.number)
                    } else {
                        r.number.clone()
                    }),
                    mock_table::text_owned(r.party.clone()),
                    mock_table::muted(r.doc_type),
                    mock_table::muted_owned(r.detail.clone()),
                ]
            })
            .collect();
        let local = selected.checked_sub(first).filter(|l| *l < rows.len());
        let (_, lines) = mock_table::table_rows(ui, &COLUMNS, None, cells, local);
        for (line, (at, r)) in lines.iter().zip(&rows) {
            let response = ui.interact(
                *line,
                ui.make_persistent_id(("einv-row", *at)),
                egui::Sense::click(),
            );
            a11y::name(ui, &response, egui::Role::Row, &r.number);
            if response.clicked() {
                clicked = Some(*at);
            }
        }
        index += rows.len();
    }
    if report.not_applicable > 0 {
        let tk = tokens(ui);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            let key = if report.not_applicable == 1 {
                "einvoice.not_listed_one"
            } else {
                "einvoice.not_listed"
            };
            ui.label(
                RichText::new(tf(key, &[("count", &report.not_applicable.to_string())]))
                    .size(TEXT_META)
                    .color(tk.text_2),
            );
        });
        ui.add_space(10.0);
    }
    clicked
}

/// A section's line (`tr.sub`): its title in semibold on `surface-2`, its count at the right.
fn sub_line(ui: &mut Ui, label: &str, count: usize) {
    let tk = tokens(ui);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, T_ROW_HEIGHT), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, tk.surface_2);
    let font = bold_font(ui, TEXT_BODY);
    ui.painter().text(
        pos2(rect.min.x + CELL_PAD_X, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font.clone(),
        tk.text,
    );
    ui.painter().text(
        pos2(rect.max.x - CELL_PAD_X, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        count.to_string(),
        font,
        tk.text,
    );
    paint_cell_rule(ui, Rect::from_min_size(rect.min, rect.size()));
}

/// The two settings as a ruled table, then the screen's keys as keycaps.
fn draw_settings(ui: &mut Ui, state: &EInvoiceState) {
    let (from, upi) = match state {
        EInvoiceState::Ready {
            applicable_from,
            upi,
            ..
        } => (
            applicable_from.map_or_else(|| t("einvoice.settings.not_set"), crate::ui::format::date),
            upi.clone()
                .unwrap_or_else(|| t("einvoice.settings.not_set")),
        ),
        EInvoiceState::Loading | EInvoiceState::Failed(_) => (String::new(), String::new()),
    };
    mock_table::table(
        ui,
        &[Width::Rest, Width::Rest],
        None,
        vec![
            vec![
                mock_table::muted_owned(t("einvoice.settings.from")),
                mock_table::text_owned(from),
            ],
            vec![
                mock_table::muted_owned(t("einvoice.settings.upi")),
                mock_table::text_owned(upi),
            ],
        ],
    );
    ui.add_space(8.0);
    let keys = [
        ("Space", "einvoice.key.mark"),
        ("Ctrl+E", "einvoice.key.export"),
        ("Ctrl+Enter", "einvoice.key.alter"),
        ("Ctrl+O", "einvoice.key.bulk"),
        ("Enter", "einvoice.key.open"),
    ];
    let rows = keys
        .iter()
        .map(|(key, what)| {
            let key = *key;
            let cap: mock_table::Cell<'_> = Box::new(move |ui: &mut Ui| {
                keycap(ui, key);
            });
            vec![cap, mock_table::muted_owned(t(what))]
        })
        .collect();
    mock_table::table(ui, &[Width::Fixed(104.0), Width::Rest], None, rows);
}

/// The settings form; returns whether Save and Close were clicked.
fn draw_form(
    ui: &mut Ui,
    form: &mut SettingsForm,
    error: Option<&str>,
    focus: bool,
) -> (bool, bool) {
    let tk = tokens(ui);
    let field = |ui: &mut Ui, label: &str, text: &mut String, hint: &str, focus: bool| {
        let label = t(label);
        ui.label(RichText::new(&label).size(TEXT_META).color(tk.text_2));
        let response = a11y::text_edit(
            ui,
            &label,
            crate::ui::form::line(text).desired_width(ui.available_width()),
        );
        if focus {
            response.request_focus();
        }
        ui.label(RichText::new(t(hint)).size(TEXT_META).color(tk.text_3));
        ui.add_space(10.0);
    };
    field(
        ui,
        "einvoice.settings.from",
        &mut form.applicable_from,
        "einvoice.hint.from",
        focus,
    );
    field(
        ui,
        "einvoice.settings.upi",
        &mut form.upi,
        "einvoice.hint.upi",
        false,
    );
    if let Some(error) = error {
        note(ui, NoteKind::Bad, error);
        ui.add_space(8.0);
    }
    let mut save = false;
    let mut close = false;
    ui.horizontal(|ui| {
        save = button(
            ui,
            &t("einvoice.btn.save"),
            Some("Ctrl+A"),
            ButtonKind::Primary,
        )
        .clicked();
        close = button(
            ui,
            &t("einvoice.btn.close"),
            Some("Esc"),
            ButtonKind::Secondary,
        )
        .clicked();
    });
    (save, close)
}

impl Screen for EInvoiceScreen {
    fn title(&self, _tr: &crate::i18n::Tr) -> String {
        t("einvoice.title")
    }

    fn subtitle(&self, _tr: &crate::i18n::Tr) -> Option<String> {
        Some(self.subtitle_text())
    }

    fn key_bar_name(&self, _tr: &crate::i18n::Tr) -> String {
        if self.export.is_some() {
            t("einvoice.export.title")
        } else if self.form.is_some() {
            t("einvoice.settings.title")
        } else {
            t("einvoice.title")
        }
    }

    fn keys(&self, _tr: &crate::i18n::Tr) -> Vec<KeyHint> {
        if self.export.is_some() {
            return vec![
                KeyHint::new("Ctrl+A", t("einvoice.kb.export")),
                KeyHint::new("Esc", t("einvoice.kb.close")),
            ];
        }
        if self.form.is_some() {
            return vec![
                KeyHint::new("Ctrl+A", t("einvoice.kb.save")),
                KeyHint::new("Tab", t("einvoice.kb.next")),
                KeyHint::new("Esc", t("einvoice.kb.close")),
            ];
        }
        vec![
            KeyHint::new("J / K", t("einvoice.kb.move")),
            KeyHint::new("Enter", t("einvoice.kb.open")),
            KeyHint::new("Space", t("einvoice.kb.mark")),
            KeyHint::new("Ctrl+E", t("einvoice.kb.export_for_upload")),
            KeyHint::new("Ctrl+O", t("einvoice.kb.bulk")),
            KeyHint::new("Ctrl+Enter", t("einvoice.kb.alter")),
        ]
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        self.rows().get(self.selected).map(|r| r.number.clone())
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        let worker = ctx.api.as_ref();
        if let Some(w) = worker {
            self.tick(w);
        }
        if self.is_busy() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        let keyed = self.handle_keys(ui, worker);
        if !matches!(keyed, ScreenAction::Stay) {
            return keyed;
        }
        let mut action = ScreenAction::Stay;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                action = self.draw(ui, worker);
            });
        action
    }
}

/// The left of the page: the report's sections, or the note saying why there are none. Returns
/// the row Enter or a click opened.
fn draw_left(
    ui: &mut Ui,
    state: &EInvoiceState,
    selected: usize,
    marked: &BTreeSet<VoucherId>,
) -> Option<usize> {
    let mut opened = None;
    match state {
        EInvoiceState::Loading => {
            // The list is on its way: lines to come, never a count (s28).
            crate::ui::skeleton::lines(
                ui,
                &crate::ui::skeleton::loading(&t("einvoice.title")),
                &[0.8, 0.62, 0.72, 0.5],
            );
        }
        EInvoiceState::Failed(why) => {
            note(ui, NoteKind::Bad, &tf("einvoice.failed", &[("why", why)]));
        }
        EInvoiceState::Ready {
            applicable_from: None,
            ..
        } => {
            note(ui, NoteKind::Warn, &t("einvoice.not_set_note"));
        }
        EInvoiceState::Ready {
            report: Outcome::Unsupported(u),
            ..
        } => {
            note(ui, NoteKind::Warn, &unsupported_text(u));
        }
        EInvoiceState::Ready {
            report: Outcome::Value(report),
            ..
        } => {
            card_flush(ui, |ui| {
                ui.set_min_width(ui.available_width());
                opened = draw_report(ui, report, selected, marked);
            });
        }
    }
    opened
}
