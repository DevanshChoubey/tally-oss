//! The auditor's file work (S23, mock `SCREENS.ca`): export to XML (`ca.export`) and import from
//! a spreadsheet (`ca.sheet-import`).
//!
//! - [`ExportScreen`] writes `masters.xml` and `vouchers.xml` through
//!   `Api::export_tally_xml`, in the import form that the XML import reads back, and lists what
//!   was left out with why (never dropped silently).
//! - [`SheetImportScreen`] maps the columns of a CSV file or of one worksheet of an XLSX workbook
//!   to the fields of a ledger, a group, a stock item, an accounting voucher or an inventory
//!   voucher, previews what would go in (`Api::preview_sheet_import`), saves the mapping as a
//!   template (`Api::save_mapping_template`) and imports (`Api::import_sheet`). Rows that cannot
//!   go in are listed with the reason; nothing goes in until Import.
//!
//!   A saved template is deleted with Alt+D after a Yes (the product's mapping templates page,
//!   <https://help.tallysolutions.com/how-to-manage-mapping-templates-for-importing-data/>, read
//!   2026-11-28).
//!
//!   Save for (Alt+S, round s32, mock `ca.sheet-all-companies`): a template is saved for this
//!   company, in the company file, or for all companies, in the app's settings folder, where every
//!   company lists it ("All Companies: Saves the template in the TallyPrime application folder",
//!   <https://help.tallysolutions.com/getting-started-with-importing-data-into-tallyprime/>, read
//!   2026-12-06). Loading a template sets Save for to its own scope, so Ctrl+S and Alt+D act
//!   where it was saved.
//!
//! Both compute nothing (rule C4): every count and reason comes from the API. Every word goes
//! through the translations (`i18n::lit` and `i18n::tf`).

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use egui::{Key, Modifiers, RichText};
use ledgerly_api::{
    GroupColumns, InventoryColumns, LedgerGstColumns, MappingTemplate, MasterColumns, SheetColumn,
    SheetMapping, SheetPlan, StockItemColumns, VoucherColumns, XmlExportSummary,
};
use ledgerly_core::Outcome;

use crate::i18n::{self, Tr};
use crate::screens::kept_import::{Kept, progress_line};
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
        crate::ui::form::line(text).desired_width(ui.available_width()),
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
        Poll::Taken | Poll::Lost => Some(Err(i18n::lit(
            "The worker stopped; open the company again.",
        ))),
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
            self.error = Some(i18n::lit("Type the folder to write the files to."));
            return;
        }
        let Some(worker) = ctx.api.as_ref() else {
            self.error = Some(i18n::lit("No company is open."));
            return;
        };
        self.error = None;
        self.done = None;
        self.job = Some(worker.run(move |api| {
            std::fs::create_dir_all(&folder).map_err(|e| {
                i18n::tf(
                    "s23.ca.folder_not_made",
                    &[
                        ("folder", &crate::paths::display(&folder)),
                        ("error", &e.to_string()),
                    ],
                )
            })?;
            api.export_tally_xml(&folder)
                .map_err(|e| i18n::tf("s23.ca.not_written", &[("error", &e.to_string())]))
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
        if let Some(dir) = crate::ui::dialogs::pick_folder(&i18n::lit("Folder for the XML files")) {
            self.folder = crate::paths::display(&dir);
        }
    }
}

impl Screen for ExportScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.lit("Export to XML")
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        vec![
            KeyHint::new("", tr.lit("Export to XML")),
            KeyHint::new("Enter", tr.lit("Export")),
            KeyHint::new("Ctrl+O", tr.lit("Choose folder")),
            KeyHint::new("Esc", tr.lit("Back")),
        ]
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.poll();
        if self.job.is_some() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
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
            &i18n::lit("Export to XML"),
            Some(&i18n::lit(
                "Masters and vouchers as XML that the import of another accounting program reads. Everything left out is listed.",
            )),
            |_| {},
        );
        ui.set_max_width(820.0);
        card(ui, |ui| {
            let t = tokens(ui);
            field(ui, &i18n::lit("Folder"), &mut self.folder);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                go |= button_icon(
                    ui,
                    Some(Icon::Upload),
                    &i18n::lit("Export"),
                    Some("Enter"),
                    ButtonKind::Primary,
                )
                .clicked();
                pick |= button_icon(
                    ui,
                    None,
                    &i18n::lit("Choose folder"),
                    Some("Ctrl+O"),
                    ButtonKind::Secondary,
                )
                .clicked();
            });
            if self.job.is_some() {
                ui.add_space(8.0);
                para(ui, &i18n::lit("Writing the files..."), TEXT_META, t.text_3);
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
        &i18n::tf(
            "s23.ca.wrote",
            &[
                ("masters", &done.masters.to_string()),
                ("vouchers", &done.vouchers.to_string()),
            ],
        ),
    );
    ui.add_space(14.0);
    panel_title(ui, None, &i18n::lit("Left out"));
    if done.left_out.is_empty() {
        para(ui, &i18n::lit("Nothing was left out."), TEXT_META, t.text_2);
    } else {
        let rows = done
            .left_out
            .iter()
            .map(|l| vec![plain(l.object.clone()), muted(l.reason.clone())])
            .collect();
        let (what, why) = (i18n::lit("What"), i18n::lit("Why"));
        mock_table::table(
            ui,
            &[Width::Rest, Width::Rest],
            Some(&[what.as_str(), why.as_str()]),
            rows,
        );
    }
}

// ---- spreadsheet import ------------------------------------------------------------------------

/// The fields of a transactions mapping, in the mock's order, with whether each is mandatory.
const VOUCHER_FIELDS: [(&str, bool); 13] = [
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
    ("Transaction type", false),
    ("Inst No.", false),
    ("Inst date", false),
];

/// The fields of a masters (ledger) mapping.
const MASTER_FIELDS: [(&str, bool); 10] = [
    ("Name", true),
    ("Group", true),
    ("Opening balance", false),
    ("Dr or Cr", false),
    ("Bill by bill", false),
    ("Taxability", false),
    ("Rate", false),
    ("HSN/SAC", false),
    ("Nature of transaction", false),
    ("Reverse charge", false),
];

/// Where the GST fields start in [`MASTER_FIELDS`]; Taxability is the first.
const MASTER_GST_AT: usize = 5;

/// The fields of a groups mapping.
const GROUP_FIELDS: [(&str, bool); 2] = [("Name", true), ("Under", true)];

/// Where the GST fields start in [`STOCK_ITEM_FIELDS`]; HSN/SAC is the first, then Taxability.
const STOCK_GST_AT: usize = 6;

/// A refusal naming Taxability when a stock items mapping has a Rate, Applicable from or Reverse
/// charge column and no Taxability column (an HSN/SAC alone is allowed).
fn stock_gst_needs_taxability(c: &StockItemColumns) -> Result<(), String> {
    let others = c.gst_rate.is_some() || c.applicable_from.is_some() || c.reverse_charge.is_some();
    if c.taxability.is_none() && others {
        return Err(i18n::tf(
            "s23.ca.needs_column",
            &[("field", &i18n::lit("Taxability"))],
        ));
    }
    Ok(())
}

/// The fields of a stock items mapping.
const STOCK_ITEM_FIELDS: [(&str, bool); 11] = [
    ("Name", true),
    ("Under (stock group)", false),
    ("Unit", true),
    ("Opening quantity", false),
    ("Opening rate", false),
    ("Godown", false),
    ("HSN/SAC", false),
    ("Taxability", false),
    ("Rate", false),
    ("Applicable from", false),
    ("Reverse charge", false),
];

/// The fields of an inventory vouchers mapping.
const INVENTORY_FIELDS: [(&str, bool); 11] = [
    ("Date", true),
    ("Voucher type", true),
    ("Voucher number", false),
    ("Party", false),
    ("Stock item", true),
    ("Quantity", true),
    ("Rate", true),
    ("Amount", false),
    ("Godown", false),
    ("Narration", false),
    ("Side (stock journal)", false),
];

/// What the sheet holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetKind {
    /// Accounting vouchers.
    Transactions,
    /// Ledgers.
    Masters,
    /// Account groups.
    Groups,
    /// Stock items with their opening stock.
    StockItems,
    /// Receipt notes, delivery notes, rejections and stock journals, line by line.
    Inventory,
}

impl SheetKind {
    /// Every kind, in the order of the screen's buttons.
    const ALL: [Self; 5] = [
        Self::Transactions,
        Self::Masters,
        Self::Groups,
        Self::StockItems,
        Self::Inventory,
    ];

    /// The button's words.
    fn label(self) -> String {
        match self {
            Self::Transactions => i18n::lit("Vouchers"),
            Self::Masters => i18n::lit("Ledgers"),
            Self::Groups => i18n::lit("Groups"),
            Self::StockItems => i18n::lit("Stock items"),
            Self::Inventory => i18n::lit("Inventory vouchers"),
        }
    }

    /// The fields of a mapping of this kind, with whether each is mandatory.
    fn fields(self) -> &'static [(&'static str, bool)] {
        match self {
            Self::Transactions => &VOUCHER_FIELDS,
            Self::Masters => &MASTER_FIELDS,
            Self::Groups => &GROUP_FIELDS,
            Self::StockItems => &STOCK_ITEM_FIELDS,
            Self::Inventory => &INVENTORY_FIELDS,
        }
    }

    /// What one or several ready rows are: "1 voucher", "2 stock items".
    fn ready(self, n: usize) -> String {
        let one = n == 1;
        let what = match (self, one) {
            (Self::Transactions | Self::Inventory, true) => i18n::lit("voucher"),
            (Self::Transactions | Self::Inventory, false) => i18n::lit("vouchers"),
            (Self::Masters, true) => i18n::lit("ledger"),
            (Self::Masters, false) => i18n::lit("ledgers"),
            (Self::Groups, true) => i18n::lit("group"),
            (Self::Groups, false) => i18n::lit("groups"),
            (Self::StockItems, true) => i18n::lit("stock item"),
            (Self::StockItems, false) => i18n::lit("stock items"),
        };
        format!("{n} {what}")
    }
}

/// Where a mapping template is saved (Save for, Alt+S).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TemplateScope {
    /// In the company file, as an audited setting.
    #[default]
    ThisCompany,
    /// In the app's settings folder on this computer, listed by every company.
    AllCompanies,
}

impl TemplateScope {
    /// The other scope (Alt+S).
    #[must_use]
    pub const fn toggled(self) -> Self {
        match self {
            Self::ThisCompany => Self::AllCompanies,
            Self::AllCompanies => Self::ThisCompany,
        }
    }
}

/// What an import from a sheet answers.
type SheetResult = Result<Outcome<ledgerly_api::SheetImportSummary>, ledgerly_api::ApiError>;

/// What a background job gave back.
#[derive(Debug)]
enum SheetAnswer {
    /// This company's templates, then those saved for all companies.
    Templates(Vec<MappingTemplate>, Vec<MappingTemplate>),
    Preview(SheetPlan, Vec<String>, &'static [&'static str]),
    Imported(ledgerly_api::SheetImportSummary),
    Saved(String, TemplateScope),
    Deleted(String),
}

/// Import from a spreadsheet (mock `ca.sheet-import`, `ca.sheet-stock-items` and
/// `ca.sheet-delete-template`).
#[derive(Debug)]
pub struct SheetImportScreen {
    kind: SheetKind,
    template: String,
    file: String,
    worksheet: String,
    header_row: String,
    columns: Vec<String>,
    templates: Option<Vec<MappingTemplate>>,
    /// The templates saved for all companies, read with this company's.
    shared: Vec<MappingTemplate>,
    save_for: TemplateScope,
    job: Option<Ticket<Result<SheetAnswer, String>>>,
    preview: Option<SheetPlan>,
    preview_heads: &'static [&'static str],
    worksheets: Vec<String>,
    imported: Option<ledgerly_api::SheetImportSummary>,
    /// How far the running import has got, here or as an earlier screen started it.
    watch: Option<ledgerly_api::ImportWatch>,
    /// The last import was looked up when this screen opened.
    looked: bool,
    /// The import `watch` counts was started here.
    importing: bool,
    confirm_delete: Option<String>,
    /// The delete question was just asked: the next frame scrolls it into view.
    scroll_to_question: bool,
    notice: Option<String>,
    error: Option<String>,
}

impl Default for SheetImportScreen {
    fn default() -> Self {
        Self {
            kind: SheetKind::Transactions,
            template: String::new(),
            file: String::new(),
            worksheet: String::new(),
            header_row: "1".to_owned(),
            columns: vec![String::new(); VOUCHER_FIELDS.len()],
            templates: None,
            shared: Vec::new(),
            save_for: TemplateScope::ThisCompany,
            job: None,
            preview: None,
            preview_heads: &[],
            worksheets: Vec::new(),
            imported: None,
            watch: None,
            looked: false,
            importing: false,
            confirm_delete: None,
            scroll_to_question: false,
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

/// The row and reason table of exceptions (and notes).
fn exception_table(ui: &mut egui::Ui, rows: Vec<Vec<mock_table::Cell<'static>>>) {
    let (row, exception) = (i18n::lit("Row"), i18n::lit("Exception"));
    mock_table::table(
        ui,
        &[Width::Fixed(60.0), Width::Rest],
        Some(&[row.as_str(), exception.as_str()]),
        rows,
    );
}

/// One row of the preview table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewLine {
    /// The 1-based sheet row.
    pub row: u32,
    /// The shown cells as the sheet holds them.
    pub cells: Vec<String>,
    /// Why the row would not go in, on the row the exception names.
    pub exception: Option<String>,
    /// Whether the row goes in (false for every row of a refused voucher).
    pub goes_in: bool,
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

    /// Types the worksheet to read (blank: the first).
    pub fn set_worksheet(&mut self, name: &str) {
        name.clone_into(&mut self.worksheet);
    }

    /// The English labels of the fields the form lists, in order.
    #[must_use]
    pub fn field_labels(&self) -> Vec<&'static str> {
        self.kind.fields().iter().map(|f| f.0).collect()
    }

    /// The preview, once read.
    #[must_use]
    pub fn preview(&self) -> Option<&SheetPlan> {
        self.preview.as_ref()
    }

    /// The preview as the screen lists it: the headings of the shown columns (translated), then
    /// every data row in sheet order with its cells and, on the row an exception names, why it
    /// would not go in. Empty before a preview.
    #[must_use]
    pub fn preview_lines(&self) -> (Vec<String>, Vec<PreviewLine>) {
        let Some(plan) = &self.preview else {
            return (Vec::new(), Vec::new());
        };
        let heads = self.preview_heads.iter().map(|h| i18n::lit(h)).collect();
        let lines = plan
            .rows
            .iter()
            .map(|r| {
                let refused = plan.exceptions.iter().any(|e| e.row == r.owner)
                    || plan.repeats.iter().any(|e| e.row == r.owner);
                PreviewLine {
                    row: r.row,
                    cells: r.cells.clone(),
                    exception: plan
                        .exceptions
                        .iter()
                        .find(|e| e.row == r.row)
                        .map(|e| e.reason.clone())
                        .or_else(|| {
                            let like = plan.repeats.iter().find(|e| e.row == r.row);
                            like.map(|e| e.reason.clone())
                        }),
                    goes_in: !refused,
                }
            })
            .collect();
        (heads, lines)
    }

    /// The worksheets of the previewed workbook (empty for a CSV file).
    #[must_use]
    pub fn worksheets(&self) -> &[String] {
        &self.worksheets
    }

    /// What the import did, once it finished.
    #[must_use]
    pub fn imported(&self) -> Option<&ledgerly_api::SheetImportSummary> {
        self.imported.as_ref()
    }

    /// The template the screen is asking to delete, while it asks.
    #[must_use]
    pub fn confirming_delete(&self) -> Option<&str> {
        self.confirm_delete.as_deref()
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

    /// The names of the templates saved for all companies, once read.
    #[must_use]
    pub fn shared_template_names(&self) -> Vec<String> {
        self.shared.iter().map(|t| t.name.clone()).collect()
    }

    /// Where Ctrl+S saves and Alt+D deletes (Save for).
    #[must_use]
    pub fn save_for(&self) -> TemplateScope {
        self.save_for
    }

    /// The last thing done, as the green note says it, if any.
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// The line under the mapping naming the saved templates of each scope, once they are read
    /// (mock `ca.sheet-import`: "Saved for this company: … · for all companies: …").
    #[must_use]
    pub fn saved_line(&self) -> Option<String> {
        let company = self.templates.as_ref()?;
        let names = |list: &[MappingTemplate]| {
            if list.is_empty() {
                i18n::lit("none")
            } else {
                list.iter()
                    .map(|t| t.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        };
        Some(i18n::tf(
            "s32.ca.saved_scopes",
            &[("company", &names(company)), ("all", &names(&self.shared))],
        ))
    }

    /// The names saved in `scope`.
    fn names_in(&self, scope: TemplateScope) -> Vec<String> {
        match scope {
            TemplateScope::ThisCompany => self.template_names(),
            TemplateScope::AllCompanies => self.shared_template_names(),
        }
    }

    /// Whether a job is running on the worker.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.job.is_some()
    }

    fn set_kind(&mut self, kind: SheetKind) {
        if self.kind != kind {
            self.kind = kind;
            self.columns = vec![String::new(); kind.fields().len()];
            self.preview = None;
        }
    }

    /// The mapping the form describes, or which mandatory field has no column.
    fn template_of_form(&self) -> Result<MappingTemplate, String> {
        let name = self.template.trim();
        if name.is_empty() {
            return Err(i18n::lit("Give the template a name."));
        }
        let header_row: u32 = self
            .header_row
            .trim()
            .parse()
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(|| i18n::lit("The header row must be a row number, 1 or more."))?;
        let at = |i: usize| self.columns.get(i).and_then(|t| column(t));
        let need = |i: usize| {
            at(i).ok_or_else(|| {
                let label = self.kind.fields().get(i).map_or("", |f| f.0);
                i18n::tf("s23.ca.needs_column", &[("field", &i18n::lit(label))])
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
                transaction_type: at(10),
                inst_no: at(11),
                inst_date: at(12),
            }),
            SheetKind::Masters => SheetMapping::Masters(MasterColumns {
                name: need(0)?,
                group: need(1)?,
                opening: at(2),
                opening_side: at(3),
                bill_wise: at(4),
                gst: self.masters_gst()?,
            }),
            SheetKind::Groups => SheetMapping::Groups(GroupColumns {
                name: need(0)?,
                under: need(1)?,
            }),
            SheetKind::StockItems => self.stock_items_columns()?,
            SheetKind::Inventory => SheetMapping::Inventory(InventoryColumns {
                date: need(0)?,
                voucher_type: need(1)?,
                number: at(2),
                party: at(3),
                item: need(4)?,
                quantity: need(5)?,
                rate: need(6)?,
                amount: at(7),
                godown: at(8),
                narration: at(9),
                side: at(10),
            }),
        };
        let sheet = self.worksheet.trim();
        Ok(MappingTemplate {
            name: name.to_owned(),
            sheet: (!sheet.is_empty()).then(|| sheet.to_owned()),
            header_row,
            mapping,
        })
    }

    /// The columns of a stock items mapping, refused when a GST column has no Taxability.
    fn stock_items_columns(&self) -> Result<SheetMapping, String> {
        let at = |i: usize| self.columns.get(i).and_then(|t| column(t));
        let need = |i: usize| {
            at(i).ok_or_else(|| {
                let label = STOCK_ITEM_FIELDS.get(i).map_or("", |f| f.0);
                i18n::tf("s23.ca.needs_column", &[("field", &i18n::lit(label))])
            })
        };
        let c = StockItemColumns {
            name: need(0)?,
            under: at(1),
            unit: need(2)?,
            opening_qty: at(3),
            opening_rate: at(4),
            godown: at(5),
            hsn: at(STOCK_GST_AT),
            taxability: at(STOCK_GST_AT.saturating_add(1)),
            gst_rate: at(STOCK_GST_AT.saturating_add(2)),
            applicable_from: at(STOCK_GST_AT.saturating_add(3)),
            reverse_charge: at(STOCK_GST_AT.saturating_add(4)),
        };
        stock_gst_needs_taxability(&c)?;
        Ok(SheetMapping::StockItems(c))
    }

    /// The GST columns of a masters mapping: none when all five are blank, and a refusal naming
    /// Taxability when any other is filled without it (a row's details need their taxability).
    fn masters_gst(&self) -> Result<Option<LedgerGstColumns>, String> {
        let at = |i: usize| {
            self.columns
                .get(MASTER_GST_AT.saturating_add(i))
                .and_then(|t| column(t))
        };
        let (rate, hsn, nature, reverse_charge) = (at(1), at(2), at(3), at(4));
        match at(0) {
            Some(taxability) => Ok(Some(LedgerGstColumns {
                taxability,
                rate,
                hsn,
                nature,
                reverse_charge,
            })),
            None if rate.is_some()
                || hsn.is_some()
                || nature.is_some()
                || reverse_charge.is_some() =>
            {
                Err(i18n::tf(
                    "s23.ca.needs_column",
                    &[("field", &i18n::lit("Taxability"))],
                ))
            }
            None => Ok(None),
        }
    }

    /// Puts a saved template into the form.
    fn load_template(&mut self, template: &MappingTemplate) {
        self.template.clone_from(&template.name);
        self.header_row = template.header_row.to_string();
        self.worksheet = template.sheet.clone().unwrap_or_default();
        let (kind, columns): (SheetKind, Vec<Option<&SheetColumn>>) = match &template.mapping {
            SheetMapping::Transactions(c) => (
                SheetKind::Transactions,
                vec![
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
                    c.transaction_type.as_ref(),
                    c.inst_no.as_ref(),
                    c.inst_date.as_ref(),
                ],
            ),
            SheetMapping::Masters(c) => (
                SheetKind::Masters,
                vec![
                    Some(&c.name),
                    Some(&c.group),
                    c.opening.as_ref(),
                    c.opening_side.as_ref(),
                    c.bill_wise.as_ref(),
                    c.gst.as_ref().map(|g| &g.taxability),
                    c.gst.as_ref().and_then(|g| g.rate.as_ref()),
                    c.gst.as_ref().and_then(|g| g.hsn.as_ref()),
                    c.gst.as_ref().and_then(|g| g.nature.as_ref()),
                    c.gst.as_ref().and_then(|g| g.reverse_charge.as_ref()),
                ],
            ),
            SheetMapping::Groups(c) => (SheetKind::Groups, vec![Some(&c.name), Some(&c.under)]),
            SheetMapping::StockItems(c) => (
                SheetKind::StockItems,
                vec![
                    Some(&c.name),
                    c.under.as_ref(),
                    Some(&c.unit),
                    c.opening_qty.as_ref(),
                    c.opening_rate.as_ref(),
                    c.godown.as_ref(),
                    c.hsn.as_ref(),
                    c.taxability.as_ref(),
                    c.gst_rate.as_ref(),
                    c.applicable_from.as_ref(),
                    c.reverse_charge.as_ref(),
                ],
            ),
            SheetMapping::Inventory(c) => (
                SheetKind::Inventory,
                vec![
                    Some(&c.date),
                    Some(&c.voucher_type),
                    c.number.as_ref(),
                    c.party.as_ref(),
                    Some(&c.item),
                    Some(&c.quantity),
                    Some(&c.rate),
                    c.amount.as_ref(),
                    c.godown.as_ref(),
                    c.narration.as_ref(),
                    c.side.as_ref(),
                ],
            ),
        };
        self.set_kind(kind);
        self.columns = columns.into_iter().map(column_text).collect();
    }

    /// Starts reading the saved templates: this company's, and those saved for all companies
    /// in the app's settings folder (none when the app keeps no settings folder).
    fn read_templates(&mut self, ctx: &AppCtx) {
        let Some(worker) = ctx.api.as_ref() else {
            self.error = Some(i18n::lit("No company is open."));
            return;
        };
        let dir = ctx.recent_dir.clone();
        self.job = Some(worker.run(move |api| {
            let unreadable = |e: ledgerly_api::ApiError| {
                i18n::tf("s23.ca.templates_unreadable", &[("error", &e.to_string())])
            };
            let own = api
                .mapping_templates()
                .map_err(unreadable)
                .and_then(value)?;
            let shared = match &dir {
                Some(dir) => api
                    .shared_mapping_templates(dir)
                    .map_err(unreadable)
                    .and_then(value)?,
                None => Vec::new(),
            };
            Ok(SheetAnswer::Templates(own, shared))
        }));
    }

    /// The settings folder for a template saved for all companies, or the refusal to show.
    fn settings_dir(ctx: &AppCtx) -> Result<std::path::PathBuf, String> {
        ctx.recent_dir
            .clone()
            .ok_or_else(|| i18n::tf("s32.ca.no_settings_folder", &[]))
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
        let scope = self.save_for;
        let shared_dir = match (what, scope) {
            (SheetJob::Save, TemplateScope::AllCompanies) => match Self::settings_dir(ctx) {
                Ok(dir) => Some(dir),
                Err(reason) => {
                    self.error = Some(reason);
                    return;
                }
            },
            (SheetJob::Save, TemplateScope::ThisCompany)
            | (SheetJob::Preview | SheetJob::Import, _) => None,
        };
        let file = crate::paths::expand(&self.file);
        if what != SheetJob::Save && file.as_os_str().is_empty() {
            self.error = Some(i18n::lit("Type the file to import."));
            return;
        }
        let Some(worker) = ctx.api.as_ref() else {
            self.error = Some(i18n::lit("No company is open."));
            return;
        };
        self.error = None;
        self.notice = None;
        if what == SheetJob::Import {
            self.run_import(worker, move |api| api.import_sheet(&template, &file));
            return;
        }
        self.job = Some(worker.run(move |api| {
            match what {
                SheetJob::Preview => {
                    let plan = api
                        .preview_sheet_import(&template, &file)
                        .map_err(|e| i18n::sentence(&e.to_string()))
                        .and_then(value)?;
                    let sheets = ledgerly_api::sheet_names(&file)
                        .map_err(|e| i18n::sentence(&e.to_string()))?;
                    Ok(SheetAnswer::Preview(
                        plan,
                        sheets,
                        template.mapping.shown_fields(),
                    ))
                }
                // `run_import` ran an import, above.
                SheetJob::Import | SheetJob::Save => {
                    let name = template.name.clone();
                    let saved = match &shared_dir {
                        Some(dir) => api.save_shared_mapping_template(dir, &template),
                        None => api.save_mapping_template(&template),
                    };
                    saved
                        .map_err(|e| i18n::tf("s23.ca.not_saved", &[("error", &e.to_string())]))
                        .and_then(value)
                        .map(|()| SheetAnswer::Saved(name, scope))
                }
            }
        }));
    }

    /// Runs `import` on the worker, keeping its count and its result where the screen finds them
    /// when it is opened again.
    fn run_import<F>(&mut self, worker: &crate::worker::ApiWorker, import: F)
    where
        F: FnOnce(&mut ledgerly_api::Api) -> SheetResult + Send + 'static,
    {
        let kept = worker.kept().sheet.clone();
        let watch = kept.start();
        self.watch = Some(watch.clone());
        self.importing = true;
        self.job = Some(worker.run(move |api| {
            api.set_import_watch(Some(watch));
            let ran = import(api);
            api.set_import_watch(None);
            let part = matches!(ran, Err(ledgerly_api::ApiError::ImportStopped { .. }));
            let done = ran
                .map_err(|e| i18n::sentence(&e.to_string()))
                .and_then(value);
            if done.is_ok() || part {
                // Also when the screen was left: the shell reads the books again.
                crate::shell::submit::note_changed();
            }
            kept.finish(done.clone());
            done.map(SheetAnswer::Imported)
        }));
    }

    /// Whether the finished import left vouchers out as look-alikes and none is on its way in.
    fn has_repeats(&self) -> bool {
        self.job.is_none()
            && self
                .imported
                .as_ref()
                .is_some_and(|d| !d.repeats.is_empty())
    }

    /// Brings in the vouchers the finished import left out as look-alikes, and adds what happened
    /// to its result.
    fn bring_in_repeats(&mut self, ctx: &AppCtx) {
        let (Some(worker), Some(before), None) = (ctx.api.as_ref(), &self.imported, &self.job)
        else {
            return;
        };
        let mut before = before.clone();
        let template = self.template.trim().to_owned();
        self.error = None;
        self.run_import(worker, move |api| {
            let repeats = std::mem::take(&mut before.repeats);
            let done = api.bring_in_sheet_repeats(&template, repeats)?;
            Ok(done.map(|now| {
                before.created = before.created.saturating_add(now.created);
                before.exceptions.extend(now.exceptions);
                before.notes.extend(now.notes);
                before
            }))
        });
    }

    /// Shows what the last import of the open company did, or how far it has got, when this
    /// screen has run none.
    fn take_over(&mut self, ctx: &AppCtx) {
        // Once when the screen opens, then only while an import it did not start still runs.
        let waiting = self.watch.is_some() && !self.importing;
        if std::mem::replace(&mut self.looked, true) && !waiting {
            return;
        }
        if self.importing {
            return;
        }
        self.watch = None;
        match ctx.api.as_ref().and_then(|w| w.kept().sheet.last()) {
            Some(Kept::Running(watch)) => self.watch = Some(watch),
            Some(Kept::Done(Ok(summary))) => self.imported = Some(summary),
            Some(Kept::Done(Err(reason))) => self.error = Some(reason),
            None => {}
        }
    }

    /// Asks before deleting the saved template named in the form (Alt+D).
    fn ask_delete(&mut self) {
        let name = self.template.trim();
        if self.names_in(self.save_for).iter().any(|n| n == name) {
            self.error = None;
            self.confirm_delete = Some(name.to_owned());
            self.scroll_to_question = true;
        } else {
            self.error = Some(i18n::lit("There is no saved template by this name."));
        }
    }

    /// Deletes the template the screen asked about (Yes).
    fn delete(&mut self, ctx: &AppCtx) {
        let Some(name) = self.confirm_delete.take() else {
            return;
        };
        let shared_dir = match self.save_for {
            TemplateScope::ThisCompany => None,
            TemplateScope::AllCompanies => match Self::settings_dir(ctx) {
                Ok(dir) => Some(dir),
                Err(reason) => {
                    self.error = Some(reason);
                    return;
                }
            },
        };
        let Some(worker) = ctx.api.as_ref() else {
            self.error = Some(i18n::lit("No company is open."));
            return;
        };
        self.job = Some(worker.run(move |api| {
            match &shared_dir {
                Some(dir) => api.delete_shared_mapping_template(dir, &name),
                None => api.delete_mapping_template(&name),
            }
            .map_err(|e| i18n::tf("s23.ca.not_deleted", &[("error", &e.to_string())]))
            .and_then(value)
            .map(|()| SheetAnswer::Deleted(name))
        }));
    }

    fn poll(&mut self) {
        let Some(answer) = self.job.as_mut().and_then(|t| taken(t.poll())) else {
            return;
        };
        self.job = None;
        match answer {
            Ok(SheetAnswer::Templates(list, shared)) => {
                if self.template.is_empty() {
                    if let Some(first) = list.first() {
                        self.load_template(first);
                        self.save_for = TemplateScope::ThisCompany;
                    } else if let Some(first) = shared.first() {
                        self.load_template(first);
                        self.save_for = TemplateScope::AllCompanies;
                    }
                }
                self.templates = Some(list);
                self.shared = shared;
            }
            Ok(SheetAnswer::Preview(plan, sheets, heads)) => {
                self.imported = None;
                self.preview = Some(plan);
                self.preview_heads = heads;
                self.worksheets = sheets;
            }
            Ok(SheetAnswer::Imported(summary)) => {
                self.watch = None;
                self.importing = false;
                crate::shell::submit::note_changed();
                self.preview = None;
                self.imported = Some(summary);
            }
            Ok(SheetAnswer::Saved(name, scope)) => {
                let key = match scope {
                    TemplateScope::ThisCompany => "s23.ca.saved",
                    TemplateScope::AllCompanies => "s32.ca.saved_all",
                };
                self.notice = Some(i18n::tf(key, &[("name", &name)]));
                self.templates = None;
            }
            Ok(SheetAnswer::Deleted(name)) => {
                self.notice = Some(i18n::tf("s23.ca.deleted", &[("name", &name)]));
                self.templates = None;
            }
            Err(reason) => {
                self.watch = None;
                self.importing = false;
                self.error = Some(reason);
            }
        }
    }

    #[allow(clippy::too_many_lines, reason = "one row per field of the kind")]
    fn draw_mapping(&mut self, ui: &mut egui::Ui) -> Option<SheetJob> {
        let mut want = None;
        panel_title(ui, None, &i18n::lit("Mapping"));
        ui.horizontal_wrapped(|ui| {
            for kind in SheetKind::ALL {
                let style = if self.kind == kind {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                };
                if button_icon(ui, None, &kind.label(), None, style).clicked() {
                    self.set_kind(kind);
                }
            }
        });
        ui.add_space(8.0);
        ui.columns(2, |cols| {
            if let [left, right] = cols {
                field(left, &i18n::lit("Template"), &mut self.template);
                field(right, &i18n::lit("File"), &mut self.file);
            }
        });
        ui.add_space(6.0);
        ui.columns(2, |cols| {
            if let [left, right] = cols {
                field(left, &i18n::lit("Worksheet"), &mut self.worksheet);
                field(right, &i18n::lit("Header row"), &mut self.header_row);
            }
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(i18n::lit("Save for"))
                    .size(TEXT_META)
                    .color(tokens(ui).text_3),
            );
            for (scope, words) in [
                (TemplateScope::ThisCompany, "This company"),
                (TemplateScope::AllCompanies, "All companies"),
            ] {
                let style = if self.save_for == scope {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                };
                if button_icon(ui, None, &i18n::lit(words), None, style).clicked() {
                    self.save_for = scope;
                }
            }
            let _ = crate::ui::keycap::keycap(ui, "Alt+S");
        });
        let t = tokens(ui);
        if !self.worksheets.is_empty() {
            ui.add_space(4.0);
            para(
                ui,
                &i18n::tf(
                    "s23.ca.worksheets",
                    &[("names", &self.worksheets.join(", "))],
                ),
                TEXT_META,
                t.text_3,
            );
        }
        ui.add_space(10.0);
        let fields = self.kind.fields();
        egui::Grid::new("sheet-mapping")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label(
                    RichText::new(i18n::lit("Field"))
                        .size(TEXT_META)
                        .color(t.text_3),
                );
                ui.label(
                    RichText::new(i18n::lit("Column (letter or header)"))
                        .size(TEXT_META)
                        .color(t.text_3),
                );
                ui.end_row();
                for ((label, mandatory), text) in fields.iter().zip(self.columns.iter_mut()) {
                    let words = i18n::lit(label);
                    let shown = if *mandatory {
                        words
                    } else {
                        i18n::tf("s23.ca.optional", &[("field", &words)])
                    };
                    ui.label(RichText::new(&shown).size(TEXT_BODY).color(t.text));
                    a11y::text_edit(ui, label, crate::ui::form::line(text).desired_width(160.0));
                    ui.end_row();
                }
            });
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            let button = |ui: &mut egui::Ui, words: &str, key: &str, kind: ButtonKind| {
                button_icon(ui, None, &i18n::lit(words), Some(key), kind).clicked()
            };
            if button(ui, "Import", "Enter", ButtonKind::Primary) {
                want = Some(SheetJob::Import);
            }
            if button(ui, "Preview", "Alt+P", ButtonKind::Secondary) {
                want = Some(SheetJob::Preview);
            }
            if button(ui, "Save template", "Ctrl+S", ButtonKind::Secondary) {
                want = Some(SheetJob::Save);
            }
            if button(ui, "Delete template", "Alt+D", ButtonKind::Secondary) {
                self.ask_delete();
            }
        });
        want
    }

    /// The question before a template is deleted; answers whether Yes or No was clicked.
    fn draw_confirm(&self, ui: &mut egui::Ui) -> Option<bool> {
        let name = self.confirm_delete.as_deref()?;
        let mut answer = None;
        ui.add_space(10.0);
        note(
            ui,
            NoteKind::Warn,
            &format!(
                "{} {}",
                i18n::tf("s23.ca.delete_question", &[("name", name)]),
                i18n::lit("Only the saved mapping goes; nothing imported with it changes.")
            ),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if button_icon(
                ui,
                None,
                &i18n::lit("Yes, delete"),
                Some("Enter"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                answer = Some(true);
            }
            if button_icon(
                ui,
                None,
                &i18n::lit("No"),
                Some("Esc"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                answer = Some(false);
            }
        });
        if self.scroll_to_question {
            ui.scroll_to_cursor(Some(egui::Align::Max));
        }
        answer
    }

    /// Every row of the preview, ready or not, with the shown columns and the exception.
    fn draw_preview_table(&self, ui: &mut egui::Ui) {
        let (heads, lines) = self.preview_lines();
        if lines.is_empty() {
            return;
        }
        let row = i18n::lit("Row");
        let exception = i18n::lit("Exception");
        let mut head: Vec<&str> = vec![row.as_str()];
        head.extend(heads.iter().map(String::as_str));
        head.push(exception.as_str());
        let mut widths = vec![Width::Fixed(52.0)];
        widths.extend(heads.iter().map(|_| Width::Rest));
        widths.push(Width::Rest);
        let rows = lines
            .into_iter()
            .map(|l| {
                let mut cells: Vec<mock_table::Cell<'static>> = vec![plain(l.row.to_string())];
                cells.extend(l.cells.into_iter().map(plain));
                cells.push(muted(l.exception.unwrap_or_default()));
                cells
            })
            .collect();
        mock_table::table(ui, &widths, Some(&head), rows);
        ui.add_space(8.0);
    }

    /// The preview or the result; `true` when the user brings the look-alikes in.
    fn draw_result(&self, ui: &mut egui::Ui) -> bool {
        let t = tokens(ui);
        if let Some(plan) = &self.preview {
            let ready = plan.vouchers.len()
                + plan.ledgers.len()
                + plan.groups.len()
                + plan.stock_items.len();
            self.draw_preview_table(ui);
            if !plan.notes.is_empty() {
                let rows = plan
                    .notes
                    .iter()
                    .map(|n| {
                        vec![
                            plain(n.row.to_string()),
                            muted(i18n::tf("s23.ca.note", &[("reason", &n.reason)])),
                        ]
                    })
                    .collect();
                exception_table(ui, rows);
                ui.add_space(8.0);
            }
            let n = plan.exceptions.len() + plan.repeats.len();
            let exceptions = if n == 1 {
                i18n::lit("1 exception")
            } else {
                i18n::tf("s23.ca.exceptions", &[("n", &n.to_string())])
            };
            para(
                ui,
                &i18n::tf(
                    "s23.ca.ready",
                    &[
                        ("ready", &self.kind.ready(ready)),
                        ("exceptions", &exceptions),
                    ],
                ),
                TEXT_BODY,
                t.text,
            );
        } else if let Some(done) = &self.imported {
            return draw_imported(ui, done);
        } else {
            para(
                ui,
                &i18n::lit(
                    "Preview (Alt+P) lists what would go in and every row that would not, with why.",
                ),
                TEXT_META,
                t.text_3,
            );
        }
        false
    }
}

/// What an import did: the counts, the rows refused, what the sheet did not say, and the vouchers
/// that look like repeats; `true` when the user brings those in.
fn draw_imported(ui: &mut egui::Ui, done: &ledgerly_api::SheetImportSummary) -> bool {
    let counts = [
        ("created", done.created.to_string()),
        ("left", done.exceptions.len().to_string()),
    ];
    let counts = counts.each_ref().map(|(k, v)| (*k, v.as_str()));
    note(
        ui,
        sheet_result_kind(done),
        &i18n::tf("s23.ca.imported", &counts),
    );
    let table = |ui: &mut egui::Ui, rows: Vec<(u32, String)>| {
        if rows.is_empty() {
            return;
        }
        ui.add_space(8.0);
        let rows = rows
            .into_iter()
            .map(|(row, reason)| vec![plain(row.to_string()), muted(reason)])
            .collect();
        exception_table(ui, rows);
    };
    let refused = done.exceptions.iter().map(|e| (e.row, e.reason.clone()));
    table(ui, refused.collect());
    let words = |reason: &str| i18n::tf("s23.ca.note", &[("reason", reason)]);
    let notes = done.notes.iter().map(|e| (e.row, words(&e.reason)));
    table(ui, notes.collect());
    if done.repeats.is_empty() {
        return false;
    }
    let t = tokens(ui);
    ui.add_space(8.0);
    let count = done.repeats.len().to_string();
    let head = i18n::tf("import.repeats", &[("count", &count)]);
    para(ui, &head, TEXT_BODY, t.text);
    let repeats = done.repeats.iter().map(|r| (r.row, r.reason.clone()));
    table(ui, repeats.collect());
    crate::screens::kept_import::draw_bring_in(ui)
}

/// The note a finished import is shown in: the tick only when nothing was refused or left out, and
/// the mark of a failure when rows were refused and none went in.
fn sheet_result_kind(done: &ledgerly_api::SheetImportSummary) -> NoteKind {
    if done.created == 0 && !done.exceptions.is_empty() {
        NoteKind::Bad
    } else if !done.exceptions.is_empty() || !done.repeats.is_empty() {
        NoteKind::Warn
    } else {
        NoteKind::Ok
    }
}

#[cfg(test)]
mod result_tests {
    use ledgerly_api::{SheetException, SheetImportSummary};

    use super::sheet_result_kind;
    use crate::ui::note::NoteKind;

    // derived: "Imported 0; 9 row(s) not imported" is a failure, one in and nine out needs a look,
    // and only a run with every row in gets the tick.
    #[test]
    fn a_sheet_that_brought_nothing_in_has_no_tick() {
        let done = |created: usize, refused: u32| SheetImportSummary {
            created,
            exceptions: (0..refused)
                .map(|row| SheetException {
                    row,
                    reason: String::new(),
                })
                .collect(),
            ..SheetImportSummary::default()
        };
        assert_eq!(sheet_result_kind(&done(0, 9)), NoteKind::Bad);
        assert_eq!(sheet_result_kind(&done(1, 9)), NoteKind::Warn);
        assert_eq!(sheet_result_kind(&done(9, 0)), NoteKind::Ok);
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

/// What a key asked for this frame.
enum SheetKey {
    Job(SheetJob),
    AskDelete,
    SaveFor,
    BringIn,
    Answer(bool),
}

impl Screen for SheetImportScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.lit("Import from a spreadsheet")
    }

    /// The delete question while it is asked, else the title (mock `ca.sheet-delete-template`).
    fn key_bar_name(&self, tr: &Tr) -> String {
        if self.confirm_delete.is_some() {
            tr.lit("Delete template?")
        } else {
            self.title(tr)
        }
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        if self.confirm_delete.is_some() {
            return vec![
                KeyHint::new("", tr.lit("Delete template?")),
                KeyHint::new("Enter", tr.lit("Yes")),
                KeyHint::new("Esc", tr.lit("No")),
            ];
        }
        let mut hints = vec![
            KeyHint::new("", tr.lit("Import from a spreadsheet")),
            KeyHint::new("Enter", tr.lit("Import")),
            KeyHint::new("Alt+P", tr.lit("Preview")),
            KeyHint::new("Ctrl+S", tr.lit("Save template")),
            KeyHint::new("Alt+S", tr.lit("Save for")),
            KeyHint::new("Alt+D", tr.lit("Delete template")),
        ];
        if self.has_repeats() {
            let key = crate::screens::kept_import::BRING_IN_KEY;
            hints.push(KeyHint::new(key, tr.t("import.bring_in_key")));
        }
        hints.push(KeyHint::new("Esc", tr.lit("Back")));
        hints
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the keys, the views and the delete question"
    )]
    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) -> ScreenAction {
        if self.templates.is_none() && self.job.is_none() && self.error.is_none() {
            self.read_templates(ctx);
        }
        self.poll();
        self.take_over(ctx);
        if self.job.is_some() || self.watch.is_some() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        let asking = self.confirm_delete.is_some();
        let has_repeats = self.has_repeats();
        let keyed = ui.input_mut(|i| {
            if asking {
                // While the question is up, only its answers count; Esc stays on this screen.
                if i.consume_key(Modifiers::NONE, Key::Enter) {
                    Some(SheetKey::Answer(true))
                } else if i.consume_key(Modifiers::NONE, Key::Escape) {
                    Some(SheetKey::Answer(false))
                } else {
                    None
                }
            } else if i.consume_key(Modifiers::ALT, Key::P) {
                Some(SheetKey::Job(SheetJob::Preview))
            } else if i.consume_key(Modifiers::COMMAND, Key::S) {
                Some(SheetKey::Job(SheetJob::Save))
            } else if i.consume_key(Modifiers::ALT, Key::D) {
                Some(SheetKey::AskDelete)
            } else if has_repeats && i.consume_key(Modifiers::ALT, Key::B) {
                Some(SheetKey::BringIn)
            } else if i.consume_key(Modifiers::ALT, Key::S) {
                Some(SheetKey::SaveFor)
            } else if i.consume_key(Modifiers::NONE, Key::Enter) {
                Some(SheetKey::Job(SheetJob::Import))
            } else {
                None
            }
        });
        page_head(
            ui,
            &i18n::lit("Import from a spreadsheet"),
            Some(&i18n::lit(
                "Masters, stock items or vouchers from a spreadsheet, with the columns mapped once and saved.",
            )),
            |_| {},
        );
        let mut clicked = None;
        let mut answered = None;
        let mut bring_in = false;
        // The mapping can be taller than the window; the page scrolls, and the delete question
        // is scrolled into view when it is asked (mock `ca.sheet-delete-template`).
        egui::ScrollArea::vertical()
            .id_salt("sheet-import")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.columns(2, |cols| {
                    if let [left, right] = cols {
                        card(left, |ui| {
                            clicked = self.draw_mapping(ui);
                            answered = self.draw_confirm(ui);
                            if let Some(line) = self.saved_line() {
                                ui.add_space(8.0);
                                let t = tokens(ui);
                                para(ui, &line, TEXT_META, t.text_3);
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
                                    let line = self.watch.as_ref().and_then(progress_line);
                                    if let Some(line) = line {
                                        note(ui, NoteKind::Info, &line);
                                        ui.add_space(8.0);
                                    }
                                    if self.job.is_some() {
                                        // The file is on its way: lines to come (s28).
                                        let what = i18n::lit("Import from a spreadsheet");
                                        crate::ui::skeleton::lines(
                                            ui,
                                            &crate::ui::skeleton::loading(&what),
                                            &[0.8, 0.6, 0.7],
                                        );
                                    }
                                    bring_in = self.draw_result(ui);
                                });
                        });
                    }
                });
            });
        if self.confirm_delete.is_some() {
            self.scroll_to_question = false;
        }
        if bring_in || matches!(keyed, Some(SheetKey::BringIn)) {
            self.bring_in_repeats(ctx);
        }
        match keyed {
            Some(SheetKey::Answer(yes)) => answered = Some(yes),
            Some(SheetKey::AskDelete) => self.ask_delete(),
            Some(SheetKey::SaveFor) => self.save_for = self.save_for.toggled(),
            Some(SheetKey::Job(job)) => clicked = clicked.or(Some(job)),
            Some(SheetKey::BringIn) | None => {}
        }
        match answered {
            Some(true) => self.delete(ctx),
            Some(false) => self.confirm_delete = None,
            None => {
                if let Some(what) = clicked
                    && self.confirm_delete.is_none()
                {
                    self.start(what, ctx);
                }
            }
        }
        ScreenAction::Stay
    }
}
