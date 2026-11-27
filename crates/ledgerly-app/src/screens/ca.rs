//! The auditor's file work (S23, mock `SCREENS.ca`): export to XML (`ca.export`) and import from
//! a spreadsheet (`ca.sheet-import`).
//!
//! - [`ExportScreen`] writes `masters.xml` and `vouchers.xml` through
//!   `Api::export_tally_xml`, in the import form that the XML import reads back, and lists what
//!   was left out with why (never dropped silently).
//! - [`SheetImportScreen`] maps the columns of a CSV or XLSX file to the fields of a ledger or a
//!   voucher, previews what would go in (`Api::preview_sheet_import`), saves the mapping as a
//!   template (`Api::save_mapping_template`) and imports (`Api::import_sheet`). Rows that cannot
//!   go in are listed with the reason; nothing goes in until Import.
//!
//! Both compute nothing (rule C4): every count and reason comes from the API.

#![allow(clippy::float_arithmetic, reason = "layout in points")]


use egui::{Key, Modifiers, RichText};
use ledgerly_api::{
    MappingTemplate, MasterColumns, SheetColumn, SheetMapping, SheetPlan, VoucherColumns,
    XmlExportSummary,
};
use ledgerly_core::Outcome;

use crate::i18n::Tr;
use crate::shell::KeyHint;
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button_icon};
use crate::ui::card::{card, card_flush};
use crate::ui::icon::Icon;
use crate::ui::mock_table::{self, Width, panel_title};
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::{a11y, para, tokens};
use crate::worker::{Poll, Ticket};
use crate::{AppCtx, Screen, ScreenAction};

/// A labelled one-line field.
fn field(ui: &mut egui::Ui, label: &str, text: &mut String) {
    let t = tokens(ui);
    ui.label(RichText::new(label).size(TEXT_META).color(t.text_2));
    a11y::text_edit(
        ui,
        label,
        egui::TextEdit::singleline(text).desired_width(ui.available_width()),
    );
}

/// A cell of owned secondary text.
fn muted(text: String) -> mock_table::Cell<'static> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.add(egui::Label::new(crate::ui::para_text(&text, TEXT_BODY, t.text_2)).wrap());
    })
}

/// A cell of owned body text.
fn plain(text: String) -> mock_table::Cell<'static> {
    Box::new(move |ui| {
        let t = tokens(ui);
        ui.add(egui::Label::new(crate::ui::para_text(&text, TEXT_BODY, t.text)).wrap());
    })
}

/// What a ticket gave: the value, or the words for why not.
fn taken<R>(poll: Poll<Result<R, String>>) -> Option<Result<R, String>> {
    match poll {
        Poll::Pending => None,
        Poll::Ready(answer) => Some(answer),
        Poll::Taken | Poll::Lost => {
            Some(Err("The worker stopped; open the company again.".to_owned()))
        }
    }
}

/// The value of an outcome, or why the engine could not produce it.
fn value<R>(outcome: Outcome<R>) -> Result<R, String> {
    match outcome {
        Outcome::Value(v) => Ok(v),
        Outcome::Unsupported(u) => Err(crate::screens::wire::unsupported_message(
            &u.what, &u.reason,
        )),
    }
}

// ---- export ------------------------------------------------------------------------------------

/// Export to XML (mock `ca.export`).
#[derive(Debug)]
pub struct ExportScreen {
    folder: String,
    job: Option<Ticket<Result<XmlExportSummary, String>>>,
    done: Option<XmlExportSummary>,
    error: Option<String>,
}

impl ExportScreen {
    /// The screen with `folder` in the folder field.
    #[must_use]
    pub fn new(folder: String) -> Self {
        Self {
            folder,
            job: None,
            done: None,
            error: None,
        }
    }

    /// The screen for the open company: the folder field holds `Exports` beside the company
    /// file, when the file is known, written `~/...` under the home folder (a company in the
    /// default place gets `~/Documents/Ledgerly/Exports`).
    #[must_use]
    pub fn for_company(ctx: &AppCtx) -> Self {
        let folder = ctx
            .company_file
            .as_ref()
            .and_then(|p| p.parent())
            .map_or_default(|dir| crate::paths::display(&dir.join("Exports")));
        Self::new(folder)
    }

    /// Starts the export into the folder field's folder (Enter).
    pub fn export(&mut self, ctx: &AppCtx) {
        if self.job.is_some() {
            return;
        }
        let folder = crate::paths::expand(&self.folder);
        if folder.as_os_str().is_empty() {
            self.error = Some("Type the folder to write the files to.".to_owned());
            return;
        }
        let Some(worker) = ctx.api.as_ref() else {
            self.error = Some("No company is open.".to_owned());
            return;
        };
        self.error = None;
        self.done = None;
        self.job = Some(worker.run(move |api| {
            std::fs::create_dir_all(&folder)
                .map_err(|e| {
                    format!(
                        "The folder {} could not be made: {e}.",
                        crate::paths::display(&folder)
                    )
                })?;
            api.export_tally_xml(&folder)
                .map_err(|e| format!("The files were not written: {e}."))
                .and_then(value)
        }));
    }

    /// What the last export wrote, if it finished.
    #[must_use]
    pub fn summary(&self) -> Option<&XmlExportSummary> {
        self.done.as_ref()
    }

    /// The refusal shown, if any.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Whether the export is running.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.job.is_some()
    }

    fn poll(&mut self) {
        if let Some(answer) = self.job.as_mut().and_then(|t| taken(t.poll())) {
            self.job = None;
            match answer {
                Ok(summary) => self.done = Some(summary),
                Err(reason) => self.error = Some(reason),
            }
        }
    }

    fn choose_folder(&mut self) {
        if let Some(dir) = crate::ui::dialogs::pick_folder("Folder for the XML files") {
            self.folder = crate::paths::display(&dir);
        }
    }
}

impl Screen for ExportScreen {
    fn title(&self, _tr: &Tr) -> String {
        "Export to XML".to_owned()
    }

    fn keys(&self, _tr: &Tr) -> Vec<KeyHint> {
        vec![
            KeyHint::new("", "Export to XML"),
            KeyHint::new("Enter", "Export"),
            KeyHint::new("Ctrl+O", "Choose folder"),
            KeyHint::new("Esc", "Back"),
        ]
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.poll();
        if self.job.is_some() {
            ui.ctx().request_repaint();
        }
        let (enter, open) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::COMMAND, Key::O),
            )
        });
        let (mut go, mut pick) = (enter, open);
        page_head(
            ui,
            "Export to XML",
            Some(
                "Masters and vouchers as XML that the import of another accounting program reads. Everything left out is listed.",
            ),
            |_| {},
        );
        ui.set_max_width(820.0);
        card(ui, |ui| {
            let t = tokens(ui);
            field(ui, "Folder", &mut self.folder);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                go |= button_icon(
                    ui,
                    Some(Icon::Upload),
                    "Export",
                    Some("Enter"),
                    ButtonKind::Primary,
                )
                .clicked();
                pick |= button_icon(
                    ui,
                    None,
                    "Choose folder",
                    Some("Ctrl+O"),
                    ButtonKind::Secondary,
                )
                .clicked();
            });
            if self.job.is_some() {
                ui.add_space(8.0);
                para(ui, "Writing the files...", TEXT_META, t.text_3);
            }
            if let Some(error) = &self.error {
                ui.add_space(10.0);
                note(ui, NoteKind::Bad, error);
            }
            if let Some(done) = &self.done {
                draw_done(ui, done);
            }
        });
        if pick {
            self.choose_folder();
        }
        if go {
            self.export(ctx);
        }
        ScreenAction::Stay
    }
}

/// What an export wrote, and what it left out with why.
fn draw_done(ui: &mut egui::Ui, done: &XmlExportSummary) {
    let t = tokens(ui);
    ui.add_space(10.0);
    note(
        ui,
        NoteKind::Ok,
        &format!(
            "Wrote masters.xml ({} masters) and vouchers.xml ({} vouchers).",
            done.masters, done.vouchers
        ),
    );
    ui.add_space(14.0);
    panel_title(ui, None, "Left out");
    if done.left_out.is_empty() {
        para(ui, "Nothing was left out.", TEXT_META, t.text_2);
    } else {
        let rows = done
            .left_out
            .iter()
            .map(|l| vec![plain(l.object.clone()), muted(l.reason.clone())])
            .collect();
        mock_table::table(
            ui,
            &[Width::Rest, Width::Rest],
            Some(&["What", "Why"]),
            rows,
        );
    }
}

// ---- spreadsheet import ------------------------------------------------------------------------

/// The fields of a transactions mapping, in the mock's order, with whether each is mandatory.
const VOUCHER_FIELDS: [(&str, bool); 10] = [
    ("Date", true),
    ("Voucher type", true),
    ("Voucher number", false),
    ("Party", false),
    ("Ledger", true),
    ("Amount", true),
    ("Dr or Cr", true),
    ("Narration", false),
    ("Bill type", false),
    ("Bill name", false),
];

/// The fields of a masters (ledger) mapping.
const MASTER_FIELDS: [(&str, bool); 5] = [
    ("Name", true),
    ("Group", true),
    ("Opening balance", false),
    ("Dr or Cr", false),
    ("Bill by bill", false),
];

/// What the sheet holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetKind {
    /// Vouchers.
    Transactions,
    /// Ledgers.
    Masters,
}

/// What a background job gave back.
#[derive(Debug)]
enum SheetAnswer {
    Templates(Vec<MappingTemplate>),
    Preview(SheetPlan),
    Imported(ledgerly_api::SheetImportSummary),
    Saved(String),
}

/// Import from a spreadsheet (mock `ca.sheet-import`).
#[derive(Debug)]
pub struct SheetImportScreen {
    kind: SheetKind,
    template: String,
    file: String,
    header_row: String,
    columns: Vec<String>,
    templates: Option<Vec<MappingTemplate>>,
    job: Option<Ticket<Result<SheetAnswer, String>>>,
    preview: Option<SheetPlan>,
    imported: Option<ledgerly_api::SheetImportSummary>,
    notice: Option<String>,
    error: Option<String>,
}

impl Default for SheetImportScreen {
    fn default() -> Self {
        Self {
            kind: SheetKind::Transactions,
            template: String::new(),
            file: String::new(),
            header_row: "1".to_owned(),
            columns: vec![String::new(); VOUCHER_FIELDS.len()],
            templates: None,
            job: None,
            preview: None,
            imported: None,
            notice: None,
            error: None,
        }
    }
}

/// A column field's text as a column: one to three capital letters are a column letter,
/// anything else is the header text.
fn column(text: &str) -> Option<SheetColumn> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let letters = (1..=3).contains(&text.len()) && text.chars().all(|c| c.is_ascii_uppercase());
    Some(if letters {
        SheetColumn::Letter(text.to_owned())
    } else {
        SheetColumn::Header(text.to_owned())
    })
}

/// A column as the field shows it.
fn column_text(column: Option<&SheetColumn>) -> String {
    match column {
        None => String::new(),
        Some(SheetColumn::Letter(t) | SheetColumn::Header(t)) => t.clone(),
    }
}

impl SheetImportScreen {
    /// Fills the form as typing does (tests and the capture tool): the template name, the file,
    /// and the column of each field in the order the screen lists them.
    pub fn fill(&mut self, kind: SheetKind, template: &str, file: &str, columns: &[&str]) {
        self.set_kind(kind);
        template.clone_into(&mut self.template);
        file.clone_into(&mut self.file);
        for (slot, text) in self.columns.iter_mut().zip(columns) {
            (*text).clone_into(slot);
        }
    }

    /// The preview, once read.
    #[must_use]
    pub fn preview(&self) -> Option<&SheetPlan> {
        self.preview.as_ref()
    }

    /// What the import did, once it finished.
    #[must_use]
    pub fn imported(&self) -> Option<&ledgerly_api::SheetImportSummary> {
        self.imported.as_ref()
    }

    /// The refusal shown, if any.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The saved templates' names, once read.
    #[must_use]
    pub fn template_names(&self) -> Vec<String> {
        self.templates
            .as_ref()
            .map_or_else(Vec::new, |ts| ts.iter().map(|t| t.name.clone()).collect())
    }

    /// Whether a job is running on the worker.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.job.is_some()
    }

    fn set_kind(&mut self, kind: SheetKind) {
        if self.kind != kind {
            self.kind = kind;
            let n = match kind {
                SheetKind::Transactions => VOUCHER_FIELDS.len(),
                SheetKind::Masters => MASTER_FIELDS.len(),
            };
            self.columns = vec![String::new(); n];
            self.preview = None;
        }
    }

    fn fields(&self) -> &'static [(&'static str, bool)] {
        match self.kind {
            SheetKind::Transactions => &VOUCHER_FIELDS,
            SheetKind::Masters => &MASTER_FIELDS,
        }
    }

    /// The mapping the form describes, or which mandatory field has no column.
    fn template_of_form(&self) -> Result<MappingTemplate, String> {
        let name = self.template.trim();
        if name.is_empty() {
            return Err("Give the template a name.".to_owned());
        }
        let header_row: u32 = self
            .header_row
            .trim()
            .parse()
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(|| "The header row must be a row number, 1 or more.".to_owned())?;
        let at = |i: usize| self.columns.get(i).and_then(|t| column(t));
        let need = |i: usize| {
            at(i).ok_or_else(|| {
                let label = self.fields().get(i).map_or("A field", |f| f.0);
                format!("{label} needs a column.")
            })
        };
        let mapping = match self.kind {
            SheetKind::Transactions => SheetMapping::Transactions(VoucherColumns {
                date: need(0)?,
                voucher_type: need(1)?,
                number: at(2),
                party: at(3),
                ledger: need(4)?,
                amount: need(5)?,
                side: need(6)?,
                narration: at(7),
                bill_type: at(8),
                bill_name: at(9),
            }),
            SheetKind::Masters => SheetMapping::Masters(MasterColumns {
                name: need(0)?,
                group: need(1)?,
                opening: at(2),
                opening_side: at(3),
                bill_wise: at(4),
            }),
        };
        Ok(MappingTemplate {
            name: name.to_owned(),
            sheet: None,
            header_row,
            mapping,
        })
    }

    /// Puts a saved template into the form.
    fn load_template(&mut self, template: &MappingTemplate) {
        self.template.clone_from(&template.name);
        self.header_row = template.header_row.to_string();
        match &template.mapping {
            SheetMapping::Transactions(c) => {
                self.set_kind(SheetKind::Transactions);
                self.columns = [
                    Some(&c.date),
                    Some(&c.voucher_type),
                    c.number.as_ref(),
                    c.party.as_ref(),
                    Some(&c.ledger),
                    Some(&c.amount),
                    Some(&c.side),
                    c.narration.as_ref(),
                    c.bill_type.as_ref(),
                    c.bill_name.as_ref(),
                ]
                .into_iter()
                .map(column_text)
                .collect();
            }
            SheetMapping::Masters(c) => {
                self.set_kind(SheetKind::Masters);
                self.columns = [
                    Some(&c.name),
                    Some(&c.group),
                    c.opening.as_ref(),
                    c.opening_side.as_ref(),
                    c.bill_wise.as_ref(),
                ]
                .into_iter()
                .map(column_text)
                .collect();
            }
        }
    }

    /// Starts reading the saved templates.
    fn read_templates(&mut self, ctx: &AppCtx) {
        let Some(worker) = ctx.api.as_ref() else {
            self.error = Some("No company is open.".to_owned());
            return;
        };
        self.job = Some(worker.run(|api| {
            api.mapping_templates()
                .map_err(|e| format!("The saved templates could not be read: {e}."))
                .and_then(value)
                .map(SheetAnswer::Templates)
        }));
    }

    /// Starts the preview (Alt+P), the save (Ctrl+S) or the import (Enter).
    pub fn start(&mut self, what: SheetJob, ctx: &AppCtx) {
        if self.job.is_some() {
            return;
        }
        let template = match self.template_of_form() {
            Ok(t) => t,
            Err(reason) => {
                self.error = Some(reason);
                return;
            }
        };
        let file = crate::paths::expand(&self.file);
        if what != SheetJob::Save && file.as_os_str().is_empty() {
            self.error = Some("Type the file to import.".to_owned());
            return;
        }
        let Some(worker) = ctx.api.as_ref() else {
            self.error = Some("No company is open.".to_owned());
            return;
        };
        self.error = None;
        self.notice = None;
        self.job = Some(worker.run(move |api| {
            match what {
                SheetJob::Preview => api
                    .preview_sheet_import(&template, &file)
                    .map_err(|e| format!("{e}."))
                    .and_then(value)
                    .map(SheetAnswer::Preview),
                SheetJob::Import => api
                    .import_sheet(&template, &file)
                    .map_err(|e| format!("{e}."))
                    .and_then(value)
                    .map(SheetAnswer::Imported),
                SheetJob::Save => {
                    let name = template.name.clone();
                    api.save_mapping_template(&template)
                        .map_err(|e| format!("The template was not saved: {e}."))
                        .and_then(value)
                        .map(|()| SheetAnswer::Saved(name))
                }
            }
        }));
    }

    fn poll(&mut self) {
        let Some(answer) = self.job.as_mut().and_then(|t| taken(t.poll())) else {
            return;
        };
        self.job = None;
        match answer {
            Ok(SheetAnswer::Templates(list)) => {
                if self.template.is_empty()
                    && let Some(first) = list.first()
                {
                    self.load_template(first);
                }
                self.templates = Some(list);
            }
            Ok(SheetAnswer::Preview(plan)) => {
                self.imported = None;
                self.preview = Some(plan);
            }
            Ok(SheetAnswer::Imported(summary)) => {
                crate::shell::submit::note_changed();
                self.preview = None;
                self.imported = Some(summary);
            }
            Ok(SheetAnswer::Saved(name)) => {
                self.notice = Some(format!("Saved the template \"{name}\"."));
                self.templates = None;
            }
            Err(reason) => self.error = Some(reason),
        }
    }

    fn draw_mapping(&mut self, ui: &mut egui::Ui) -> Option<SheetJob> {
        let mut want = None;
        panel_title(ui, None, "Mapping");
        ui.horizontal(|ui| {
            for (kind, label) in [
                (SheetKind::Transactions, "Vouchers"),
                (SheetKind::Masters, "Ledgers"),
            ] {
                let style = if self.kind == kind {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                };
                if button_icon(ui, None, label, None, style).clicked() {
                    self.set_kind(kind);
                }
            }
        });
        ui.add_space(8.0);
        ui.columns(2, |cols| {
            if let [left, right] = cols {
                field(left, "Template", &mut self.template);
                field(right, "File", &mut self.file);
            }
        });
        ui.add_space(6.0);
        field(ui, "Header row", &mut self.header_row);
        ui.add_space(10.0);
        let t = tokens(ui);
        let fields = self.fields();
        egui::Grid::new("sheet-mapping")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label(RichText::new("Field").size(TEXT_META).color(t.text_3));
                ui.label(
                    RichText::new("Column (letter or header)")
                        .size(TEXT_META)
                        .color(t.text_3),
                );
                ui.end_row();
                for ((label, mandatory), text) in fields.iter().zip(self.columns.iter_mut()) {
                    let shown = if *mandatory {
                        (*label).to_owned()
                    } else {
                        format!("{label} (optional)")
                    };
                    ui.label(RichText::new(&shown).size(TEXT_BODY).color(t.text));
                    a11y::text_edit(
                        ui,
                        label,
                        egui::TextEdit::singleline(text).desired_width(160.0),
                    );
                    ui.end_row();
                }
            });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if button_icon(ui, None, "Import", Some("Enter"), ButtonKind::Primary).clicked() {
                want = Some(SheetJob::Import);
            }
            if button_icon(ui, None, "Preview", Some("Alt+P"), ButtonKind::Secondary).clicked() {
                want = Some(SheetJob::Preview);
            }
            if button_icon(
                ui,
                None,
                "Save template",
                Some("Ctrl+S"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                want = Some(SheetJob::Save);
            }
        });
        want
    }

    fn draw_result(&self, ui: &mut egui::Ui) {
        let t = tokens(ui);
        if let Some(plan) = &self.preview {
            let ready = plan.vouchers.len() + plan.ledgers.len();
            let what = match self.kind {
                SheetKind::Transactions => "voucher",
                SheetKind::Masters => "ledger",
            };
            let mut rows: Vec<Vec<mock_table::Cell<'static>>> = plan
                .exceptions
                .iter()
                .map(|e| vec![plain(e.row.to_string()), muted(e.reason.clone())])
                .collect();
            rows.extend(plan.notes.iter().map(|n| {
                vec![
                    plain(n.row.to_string()),
                    muted(format!("Note: {}", n.reason)),
                ]
            }));
            if !rows.is_empty() {
                mock_table::table(
                    ui,
                    &[Width::Fixed(60.0), Width::Rest],
                    Some(&["Row", "Exception"]),
                    rows,
                );
                ui.add_space(8.0);
            }
            let s = |n: usize| if n == 1 { "" } else { "s" };
            let n = plan.exceptions.len();
            para(
                ui,
                &format!(
                    "{ready} {what}{} ready, {n} exception{}. Nothing is imported until you press Import.",
                    s(ready),
                    s(n)
                ),
                TEXT_BODY,
                t.text,
            );
        } else if let Some(done) = &self.imported {
            note(
                ui,
                NoteKind::Ok,
                &format!(
                    "Imported {}; {} row(s) not imported.",
                    done.created,
                    done.exceptions.len()
                ),
            );
            if !done.exceptions.is_empty() {
                ui.add_space(8.0);
                let rows = done
                    .exceptions
                    .iter()
                    .map(|e| vec![plain(e.row.to_string()), muted(e.reason.clone())])
                    .collect();
                mock_table::table(
                    ui,
                    &[Width::Fixed(60.0), Width::Rest],
                    Some(&["Row", "Exception"]),
                    rows,
                );
            }
        } else {
            para(
                ui,
                "Preview (Alt+P) lists what would go in and every row that would not, with why.",
                TEXT_META,
                t.text_3,
            );
        }
    }
}

/// What a sheet import button or key starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetJob {
    /// Read the file and list what would go in (Alt+P).
    Preview,
    /// Import (Enter).
    Import,
    /// Save the mapping as a template (Ctrl+S).
    Save,
}

impl Screen for SheetImportScreen {
    fn title(&self, _tr: &Tr) -> String {
        "Import from a spreadsheet".to_owned()
    }

    fn keys(&self, _tr: &Tr) -> Vec<KeyHint> {
        vec![
            KeyHint::new("", "Import from a spreadsheet"),
            KeyHint::new("Enter", "Import"),
            KeyHint::new("Alt+P", "Preview"),
            KeyHint::new("Ctrl+S", "Save template"),
            KeyHint::new("Esc", "Back"),
        ]
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        if self.templates.is_none() && self.job.is_none() && self.error.is_none() {
            self.read_templates(ctx);
        }
        self.poll();
        if self.job.is_some() {
            ui.ctx().request_repaint();
        }
        let keyed = ui.input_mut(|i| {
            if i.consume_key(Modifiers::ALT, Key::P) {
                Some(SheetJob::Preview)
            } else if i.consume_key(Modifiers::COMMAND, Key::S) {
                Some(SheetJob::Save)
            } else if i.consume_key(Modifiers::NONE, Key::Enter) {
                Some(SheetJob::Import)
            } else {
                None
            }
        });
        page_head(
            ui,
            "Import from a spreadsheet",
            Some("Masters or vouchers from a spreadsheet, with the columns mapped once and saved."),
            |_| {},
        );
        let mut clicked = None;
        ui.columns(2, |cols| {
            if let [left, right] = cols {
                card(left, |ui| {
                    clicked = self.draw_mapping(ui);
                    let names = self.template_names();
                    if !names.is_empty() {
                        ui.add_space(8.0);
                        let t = tokens(ui);
                        para(
                            ui,
                            &format!("Saved templates: {}", names.join(", ")),
                            TEXT_META,
                            t.text_3,
                        );
                    }
                });
                card_flush(right, |ui| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin::same(12))
                        .show(ui, |ui| {
                            if let Some(error) = &self.error {
                                note(ui, NoteKind::Bad, error);
                                ui.add_space(8.0);
                            }
                            if let Some(text) = &self.notice {
                                note(ui, NoteKind::Ok, text);
                                ui.add_space(8.0);
                            }
                            if self.job.is_some() {
                                para(ui, "Reading the file...", TEXT_META, tokens(ui).text_3);
                            }
                            self.draw_result(ui);
                        });
                });
            }
        });
        if let Some(what) = keyed.or(clicked) {
            self.start(what, ctx);
        }
        ScreenAction::Stay
    }
}
