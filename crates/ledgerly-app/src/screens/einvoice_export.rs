//! The e-Invoice screen's offline export (round s48): the invoices pending generation, written
//! one e-invoice JSON file each to a folder for the IRP's bulk upload
//! ([`ledgerly_api::Api::export_einvoices`]).
//!
//! The flow is the accounting product's offline export: the transactions "pending for
//! generation" are listed, the user selects some, Offline Export shows how many are queued and the
//! files go to a chosen folder (<https://help.tallysolutions.com/generate-e-invoice-offline-tallyhelp/>,
//! read 2026-12-07). The keys are Ledgerly's own, as the mock's `einvoice.export` and
//! `einvoice.exported` draw them: Space marks a pending invoice, Ctrl+E opens the export card for
//! the marked ones (every pending one when none is marked), Ctrl+A exports and Esc closes.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use egui::{RichText, Ui};
use ledgerly_api::{EInvoiceExportResult, EInvoiceExportRow};
use ledgerly_core::{Outcome, VoucherId};

use crate::i18n::{t, tf};
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::mock_table::{self, Width};
use crate::ui::note::{NoteKind, note};
use crate::ui::{a11y, bold_font, tokens};

/// The export card: what will be exported, and the folder typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportForm {
    /// The invoices, in the report's order.
    pub ids: Vec<VoucherId>,
    /// Their numbers, in the same order.
    pub numbers: Vec<String>,
    /// The folder, as typed (`~/` is the home folder).
    pub folder: String,
    /// Whether the marked invoices were taken (else every pending one).
    pub marked: bool,
}

/// What an export answered: the rows, or why nothing was written.
pub(super) type Exported = Result<Outcome<Vec<EInvoiceExportRow>>, String>;

/// The table under an export's note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportView {
    /// The note's first line.
    pub head: String,
    /// Number, and the file written or why not.
    pub rows: Vec<(String, String)>,
}

/// The table of an export's `rows` written to the folder shown as `folder`.
#[must_use]
pub fn export_view(folder: &str, rows: &[EInvoiceExportRow]) -> ExportView {
    let written = rows
        .iter()
        .filter(|r| matches!(r.result, EInvoiceExportResult::Written(_)))
        .count();
    let left = rows.len().saturating_sub(written);
    let head = if left == 0 {
        tf(
            "einvoice.export.head",
            &[("count", &written.to_string()), ("folder", folder)],
        )
    } else {
        tf(
            "einvoice.export.head_some",
            &[
                ("count", &written.to_string()),
                ("left", &left.to_string()),
                ("folder", folder),
            ],
        )
    };
    let rows = rows
        .iter()
        .map(|r| {
            let result = match &r.result {
                EInvoiceExportResult::Written(path) => path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                EInvoiceExportResult::NotWritten(why) => {
                    tf("einvoice.export.not_written", &[("why", why)])
                }
            };
            (r.number.clone(), result)
        })
        .collect();
    ExportView { head, rows }
}

/// The export card; returns whether Export and Close were clicked.
pub(super) fn draw_form(
    ui: &mut Ui,
    form: &mut ExportForm,
    error: Option<&str>,
    focus: bool,
) -> (bool, bool) {
    let tk = tokens(ui);
    ui.label(
        RichText::new(t("einvoice.export.title"))
            .font(bold_font(ui, TEXT_BODY))
            .color(tk.text),
    );
    ui.add_space(6.0);
    let key = if form.marked {
        "einvoice.export.what_marked"
    } else {
        "einvoice.export.what_pending"
    };
    ui.label(
        RichText::new(tf(
            key,
            &[
                ("count", &form.numbers.len().to_string()),
                ("numbers", &form.numbers.join(", ")),
            ],
        ))
        .size(TEXT_META)
        .color(tk.text_2),
    );
    ui.add_space(10.0);
    let label = t("einvoice.export.folder");
    ui.label(RichText::new(&label).size(TEXT_META).color(tk.text_2));
    let response = a11y::text_edit(
        ui,
        &label,
        crate::ui::form::line(&mut form.folder).desired_width(ui.available_width()),
    );
    if focus {
        response.request_focus();
    }
    ui.label(
        RichText::new(t("einvoice.export.folder_hint"))
            .size(TEXT_META)
            .color(tk.text_3),
    );
    ui.add_space(10.0);
    if let Some(error) = error {
        note(ui, NoteKind::Bad, error);
        ui.add_space(8.0);
    }
    let mut export = false;
    let mut close = false;
    ui.horizontal(|ui| {
        export = button(
            ui,
            &t("einvoice.export.btn"),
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
    (export, close)
}

/// The note and table of an export.
pub(super) fn draw_view(ui: &mut Ui, view: &ExportView) {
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
            let head = [t("einvoice.col.number"), t("einvoice.bulk.col.result")];
            let head: Vec<&str> = head.iter().map(String::as_str).collect();
            let rows = view
                .rows
                .iter()
                .map(|(number, result)| {
                    vec![
                        mock_table::text_owned(number.clone()),
                        mock_table::text_owned(result.clone()),
                    ]
                })
                .collect();
            mock_table::table(ui, &[Width::Fixed(140.0), Width::Rest], Some(&head), rows);
        });
}
