//! The e-Invoice screen's offline export (round s48): the invoices pending generation, written
//! into the NIC's bulk JSON array file in a folder for the IRP's bulk upload
//! ([`ledgerly_api::Api::export_einvoices`]); since round s50 also the marked IRNs, written into
//! the IRP's bulk cancel file ([`ledgerly_api::Api::export_irn_cancellations`]) with the reason
//! and remark the card asks for (mock `einvoice.export-cancel`, `einvoice.exported-cancel`).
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
use ledgerly_model::edoc::IrnCancelReason;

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
    /// The marked invoices whose IRNs are lined up for cancellation, in the report's order
    /// (round s50).
    pub cancels: Vec<VoucherId>,
    /// Their numbers, in the same order.
    pub cancel_numbers: Vec<String>,
    /// The cancel reason: 1 Duplicate or 2 Data Entry Mistake, the bulk file's only codes.
    pub reason: IrnCancelReason,
    /// The cancel remark, as typed (up to 100 characters; may be empty).
    pub remark: String,
}

/// What an export answered: the generation rows and the cancellation rows, or why nothing was
/// written.
pub(super) type Exported =
    Result<Outcome<(Vec<EInvoiceExportRow>, Vec<EInvoiceExportRow>)>, String>;

/// The cancel reasons the bulk cancel file takes, in code order.
pub const BULK_CANCEL_REASONS: [IrnCancelReason; 2] = [
    IrnCancelReason::Duplicate,
    IrnCancelReason::DataEntryMistake,
];

/// The table under an export's note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportView {
    /// The note's first line.
    pub head: String,
    /// Number, and the file written or why not.
    pub rows: Vec<(String, String)>,
    /// The line under the table, when cancellations were exported.
    pub after: Option<String>,
}

/// The table of an export's `generated` and `cancelled` rows written to the folder shown as
/// `folder`.
#[must_use]
pub fn export_view(
    folder: &str,
    generated: &[EInvoiceExportRow],
    cancelled: &[EInvoiceExportRow],
) -> ExportView {
    let is_written = |r: &&EInvoiceExportRow| matches!(r.result, EInvoiceExportResult::Written(_));
    let written = generated.iter().filter(is_written).count();
    let cancels = cancelled.iter().filter(is_written).count();
    let rows: Vec<&EInvoiceExportRow> = generated.iter().chain(cancelled).collect();
    let left = rows.len().saturating_sub(written).saturating_sub(cancels);
    let head = if !cancelled.is_empty() {
        tf(
            if left == 0 {
                "einvoice.export.head_cancel"
            } else {
                "einvoice.export.head_cancel_some"
            },
            &[
                ("count", &written.to_string()),
                ("cancels", &cancels.to_string()),
                ("left", &left.to_string()),
                ("folder", folder),
            ],
        )
    } else if left == 0 {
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
        .into_iter()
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
    let after = (!cancelled.is_empty()).then(|| t("einvoice.export.cancel_after"));
    ExportView { head, rows, after }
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
    let what = if form.cancels.is_empty() {
        let key = if form.marked {
            "einvoice.export.what_marked"
        } else {
            "einvoice.export.what_pending"
        };
        tf(
            key,
            &[
                ("count", &form.numbers.len().to_string()),
                ("numbers", &form.numbers.join(", ")),
            ],
        )
    } else {
        tf(
            "einvoice.export.what_cancel",
            &[
                ("count", &form.numbers.len().to_string()),
                ("numbers", &form.numbers.join(", ")),
                ("cancels", &form.cancel_numbers.len().to_string()),
                ("cancel_numbers", &form.cancel_numbers.join(", ")),
            ],
        )
    };
    ui.label(RichText::new(what).size(TEXT_META).color(tk.text_2));
    ui.add_space(10.0);
    let cancelling = !form.cancels.is_empty();
    if cancelling {
        cancel_fields(ui, form, focus);
    }
    let label = t("einvoice.export.folder");
    ui.label(RichText::new(&label).size(TEXT_META).color(tk.text_2));
    let response = a11y::text_edit(
        ui,
        &label,
        crate::ui::form::line(&mut form.folder).desired_width(ui.available_width()),
    );
    if focus && !cancelling {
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

/// The cancel reason and remark of an export with cancellations.
/// The remark takes the focus when `focus` (the folder keeps what it had).
fn cancel_fields(ui: &mut Ui, form: &mut ExportForm, focus: bool) {
    let tk = tokens(ui);
    let label = t("einvoice.export.reason");
    ui.label(RichText::new(&label).size(TEXT_META).color(tk.text_2));
    let shown = reason_label(form.reason);
    let response = egui::ComboBox::from_id_salt("einvoice-export-reason")
        .selected_text(shown)
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            for option in BULK_CANCEL_REASONS {
                if ui
                    .selectable_label(form.reason == option, reason_label(option))
                    .clicked()
                {
                    form.reason = option;
                }
            }
        })
        .response;
    a11y::name(ui, &response, egui::Role::ComboBox, &label);
    ui.label(
        RichText::new(t("einvoice.export.reason_hint"))
            .size(TEXT_META)
            .color(tk.text_3),
    );
    ui.add_space(6.0);
    let label = t("einvoice.export.remark");
    ui.label(RichText::new(&label).size(TEXT_META).color(tk.text_2));
    let response = a11y::text_edit(
        ui,
        &label,
        crate::ui::form::line(&mut form.remark).desired_width(ui.available_width()),
    );
    if focus {
        response.request_focus();
    }
    ui.label(
        RichText::new(t("einvoice.export.remark_hint"))
            .size(TEXT_META)
            .color(tk.text_3),
    );
    ui.add_space(6.0);
}

/// A bulk cancel reason as the card shows it: its code and name.
fn reason_label(reason: IrnCancelReason) -> String {
    let key = match reason {
        IrnCancelReason::Duplicate => "einvoice.export.reason.duplicate",
        IrnCancelReason::DataEntryMistake => "einvoice.export.reason.data_entry_mistake",
        IrnCancelReason::OrderCancelled => "edoc.reason.order_cancelled",
        IrnCancelReason::Others => "edoc.reason.others",
    };
    t(key)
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
            if let Some(after) = &view.after {
                ui.add_space(6.0);
                ui.label(RichText::new(after).size(TEXT_META).color(tk.text_3));
            }
        });
}
