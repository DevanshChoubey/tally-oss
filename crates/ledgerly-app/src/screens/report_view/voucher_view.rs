//! Read-only display of one voucher, opened by a drill from a report or a palette pick (card C5).
//!
//! # What Tally does, and what this screen does
//!
//! Tally opens a voucher from the last level of a report. Read 2026-11-21 on the keyboard
//! shortcuts page <https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>: Enter is "To
//! drill-down and open a voucher or master from the last level details of a report", and
//! Ctrl+Enter (TallyPrime) is "To drill-down and open a voucher for display". The Day Book page
//! (<https://help.tallysolutions.com/tally-prime/accounting-financial-reports/day-book-tally/>,
//! read 2026-11-21) says "Press Enter to open the transaction, and check the required details".
//! The pages do not say which mode Enter opens a voucher in.
//!
//! Round s32: Enter from a report opens the voucher in alteration mode, as the product does ("Open
//! such master or voucher in alteration mode",
//! <https://help.tallysolutions.com/edit-log-for-masters-transactions/>, read 2026-12-06). The
//! drill pushes this screen with [`VoucherViewScreen::for_alteration`]; on its first frame with the
//! books it hands over to the accounting entry screen in alteration
//! (`VoucherEntryScreen::alter`) when that screen can hold the voucher, and otherwise stays,
//! saying why the voucher opens for display only. Ctrl+Enter, and every other way here (the
//! palette, Page Up, a notice's Open), opens it for display. Invoices, stock and order vouchers
//! and payroll vouchers open on their own screens (round s33); a voucher with TDS or TCS opens on
//! the entry screen as it was typed, asked of the engine first (`Api::tax_at_source_alteration`).
//! A voucher the screens cannot hold exactly opens for display only, saying why.
//!
//! One alteration is reachable here: Alt+W on a sales or purchase order pre-closes what is still
//! pending on each line (round s27; <https://help.tallysolutions.com/pre-close-sales-order/>,
//! read 2026-12-01: the Reason and the Closed on date). The quantities come from the engine
//! (`Api::preclose_order_completely`); the screen sends only the typed reason and date.
//!
//! # No figures of its own (rule C4)
//!
//! The screen shows the lines exactly as stored. It adds nothing up, so it shows no total; a
//! voucher's lines balance by the engine's invariant, not by anything drawn here. Parts of a
//! voucher it cannot show yet (stock lines, stored GST) are named in words, never dropped
//! silently.

use egui::{Frame, Key, Margin, Modifiers, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use ledgerly_api::{ChangeKind, EntryOrigin, VoucherDetail};
use ledgerly_core::{Date, DrCr, Paise, Qty, Rate, SignedAmount, VoucherId, format::format_inr};
use ledgerly_model::{BaseVoucherKind, Books, InventoryLine, JournalSide, VoucherStatus};
use thiserror::Error;

use super::Notice;
use super::edoc_card::CardKind;
use crate::screens::print_job::PrintJob;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::theme::{RADIUS_M, TEXT_BODY, TEXT_H2, TEXT_META, border_width, shadow_1};
use crate::ui::badge::{BadgeKind, badge};
use crate::ui::button::{ButtonKind, button};
use crate::ui::note::NoteKind;
use crate::ui::page_head::page_head;
use crate::ui::table::{self, CellPlace, RowState, T_HEAD_HEIGHT, T_ROW_HEIGHT};
use crate::ui::{bold_font, kind, tokens};
use crate::worker::{ApiWorker, Poll, Ticket};
use crate::{AppCtx, KeyHint, Screen, ScreenAction};
use ledgerly_core::Outcome;

/// Why a voucher could not be shown.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum VoucherViewError {
    /// The voucher is not in the books.
    #[error("voucher {id} is not in the books")]
    NotFound {
        /// The voucher id asked for.
        id: u64,
    },
    /// A line or the party names a ledger that is not in the masters.
    #[error("voucher {voucher} refers to ledger {ledger}, which is not in the books")]
    UnknownLedger {
        /// The voucher id.
        voucher: u64,
        /// The ledger id that is missing.
        ledger: u64,
    },
    /// A stock line names an item that is not in the masters.
    #[error("voucher {voucher} has a stock line for item {item}, which is not in the books")]
    UnknownItem {
        /// The voucher id.
        voucher: u64,
        /// The stock item id that is missing.
        item: u64,
    },
    /// A stock line names a unit that is not in the masters.
    #[error("voucher {voucher} has a stock line in unit {unit}, which is not in the books")]
    UnknownUnit {
        /// The voucher id.
        voucher: u64,
        /// The unit id that is missing.
        unit: u64,
    },
    /// The voucher's type is not in the masters.
    #[error("voucher {voucher} has voucher type {type_id}, which is not in the books")]
    UnknownType {
        /// The voucher id.
        voucher: u64,
        /// The voucher type id that is missing.
        type_id: u64,
    },
}

/// One ledger line of a voucher, as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoucherViewLine {
    /// The ledger's name.
    pub ledger: String,
    /// The stored amount with its side.
    pub amount: SignedAmount,
}

/// What the screen shows for one voucher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoucherView {
    /// The voucher type's name.
    pub type_name: String,
    /// The voucher number, once allocated.
    pub number: Option<String>,
    /// The voucher date.
    pub date: Date,
    /// The status in words.
    pub status: &'static str,
    /// The party ledger's name, when the voucher has one.
    pub party: Option<String>,
    /// The narration.
    pub narration: String,
    /// The Price Level saved on a sales voucher (round s25), when it has one.
    pub price_level: Option<String>,
    /// The ledger lines in stored order.
    pub lines: Vec<VoucherViewLine>,
    /// The stock item lines in stored order (empty for a voucher with no items).
    pub items: Vec<VoucherViewItem>,
}

/// One stock item line of a voucher, as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoucherViewItem {
    /// The item's name.
    pub name: String,
    /// The quantity, in `unit`.
    pub qty: Qty,
    /// The quantity billed, when it is not `qty` (round s111).
    pub billed: Option<Qty>,
    /// The unit's symbol.
    pub unit: String,
    /// The rate per `unit`, in rupees.
    pub rate: Rate,
    /// The line amount, as stored (never recomputed from quantity and rate here).
    pub amount: Paise,
    /// The quantity pre-closed on this line (round s27), when it has one.
    pub preclosed: Option<ItemPreclose>,
    /// The side of a stock journal line (round s110); `None` on every other voucher, and on a
    /// stock journal stored without one.
    pub side: Option<JournalSide>,
}

/// A pre-close stored on one stock line (help.tallysolutions.com/pre-close-sales-order/, read
/// 2026-12-01): the Pre-Close Quantity, the Reason for Pre-Close, and the date it counts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemPreclose {
    /// The pre-closed quantity, in the line's unit.
    pub qty: Qty,
    /// The reason given.
    pub reason: String,
    /// The Closed on date of an order line; a delivery note's line counts from the note's date.
    pub on: Date,
}

/// The Reason and Closed on date typed on the order's pre-close form (Alt+W, mock
/// `balance-sheet.voucher-preclose`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrecloseForm {
    /// The Reason, as typed.
    pub reason: String,
    /// The Closed on date, as typed (`dd-mm-yyyy`).
    pub closed_on: String,
}

/// The meta line under the Item table for a pre-closed line (mock
/// `balance-sheet.voucher-preclosed`): "Pre-closed: Hand sprayer, 6 nos on 21 Nov 2026 · reason".
#[must_use]
pub fn preclose_text(item: &VoucherViewItem, pre: &ItemPreclose) -> String {
    format!(
        "Pre-closed: {}, {} {} on {} \u{b7} {}",
        item.name,
        pre.qty.0.normalize(),
        item.unit,
        crate::ui::format::date(pre.on),
        pre.reason
    )
}

/// The quantity, rate and amount of an item line as the Item table shows them (index.html:1626):
/// `25 roll`, `3,850.00`, `96,250.00`. The digits are the stored ones; this adds commas, a unit
/// and trailing zeros only.
#[must_use]
pub fn item_texts(item: &VoucherViewItem) -> (String, String, String) {
    let rate = item.rate.0.to_string();
    let mut quantity = format!("{} {}", item.qty.0.normalize(), item.unit);
    if let Some(billed) = item.billed {
        let billed = billed.0.normalize().to_string();
        let words = [("quantity", quantity.as_str()), ("billed", billed.as_str())];
        quantity = crate::i18n::tf("voucher_view.quantity_billed", &words);
    }
    (
        quantity,
        crate::ui::format::grouped_text(&rate).unwrap_or(rate),
        format_inr(item.amount),
    )
}

/// The item's name as the Item table shows it: a stock journal line says its side after the name.
#[must_use]
pub fn item_label(item: &VoucherViewItem) -> String {
    let key = match item.side {
        None => return item.name.clone(),
        Some(JournalSide::Source) => "voucher_view.item.source",
        Some(JournalSide::Destination) => "voucher_view.item.destination",
    };
    crate::i18n::tf(key, &[("item", &item.name)])
}

/// The Audit card's bullets for a voucher (index.html:1629): who created it and how, what changed
/// it since, whether the period is locked, then the log record. Every fact is the audit log's.
#[must_use]
pub fn audit_lines(detail: &VoucherDetail) -> Vec<String> {
    let lock = crate::i18n::lit(if detail.period_locked() {
        "Period locked."
    } else {
        "Alter is allowed: the period is open."
    });
    let Some(audit) = &detail.audit else {
        return vec![
            crate::i18n::lit("The audit log holds no record of who entered this voucher."),
            lock,
        ];
    };
    let day = crate::ui::format::date(audit.posted_at.date());
    let by = &audit.entered_by;
    let how = match audit.origin {
        EntryOrigin::Typed => "s111.audit.typed",
        EntryOrigin::AiDraft | EntryOrigin::AcceptedDraft(_) => "s111.audit.draft",
        EntryOrigin::Imported => "s111.audit.imported",
        EntryOrigin::BankRule => "s111.audit.bank_rule",
    };
    let created = crate::i18n::tf(how, &[("day", &day), ("by", by)]);
    let mut lines = vec![created];
    if audit.changes.is_empty() {
        lines.push(format!("{} {lock}", crate::i18n::lit("Not altered since.")));
    } else {
        for change in &audit.changes {
            let what = match change.kind {
                ChangeKind::Altered => "s111.audit.altered",
                ChangeKind::Cancelled => "s111.audit.cancelled",
            };
            let day = crate::ui::format::date(change.at.date());
            lines.push(crate::i18n::tf(what, &[("day", &day), ("by", &change.by)]));
        }
        lines.push(lock);
    }
    let short: String = audit.hash.chars().take(12).collect();
    let entry = audit.event.0.to_string();
    lines.push(crate::i18n::tf(
        "s111.audit.entry",
        &[("entry", &entry), ("hash", &short)],
    ));
    lines
}

/// The status as words.
fn status_text(status: VoucherStatus) -> &'static str {
    match status {
        VoucherStatus::Regular => "Regular",
        VoucherStatus::Optional => "Optional (not in the books)",
        VoucherStatus::PostDated => "Post-dated",
        VoucherStatus::Cancelled => "Cancelled",
    }
}

/// The display model of voucher `id`, copied from `books`.
///
/// # Errors
/// [`VoucherViewError`] when the voucher, its type, its party or one of its ledgers is missing
/// from `books`.
pub fn voucher_view(books: &Books, id: VoucherId) -> Result<VoucherView, VoucherViewError> {
    let voucher = books
        .vouchers
        .get(&id)
        .ok_or(VoucherViewError::NotFound { id: id.0 })?;
    let type_name = books
        .masters
        .voucher_types
        .get(&voucher.type_id)
        .map(|t| t.name.clone())
        .ok_or(VoucherViewError::UnknownType {
            voucher: id.0,
            type_id: voucher.type_id.0,
        })?;
    let ledger_name = |ledger: ledgerly_core::LedgerId| {
        books
            .masters
            .ledgers
            .get(&ledger)
            .map(|l| l.name.clone())
            .ok_or(VoucherViewError::UnknownLedger {
                voucher: id.0,
                ledger: ledger.0,
            })
    };
    let party = voucher.party.map(ledger_name).transpose()?;
    let lines = voucher
        .ledger_lines
        .iter()
        .map(|line| {
            Ok(VoucherViewLine {
                ledger: ledger_name(line.ledger)?,
                amount: line.amount,
            })
        })
        .collect::<Result<Vec<_>, VoucherViewError>>()?;
    let items = voucher
        .inventory_lines
        .iter()
        .map(|line| item_of(books, id, voucher.date, line))
        .collect::<Result<Vec<_>, VoucherViewError>>()?;
    Ok(VoucherView {
        type_name,
        number: voucher.number.as_deref().map(str::to_owned),
        date: voucher.date,
        status: status_text(voucher.status),
        party,
        narration: voucher.narration.to_string(),
        price_level: voucher.rare.price_level.as_deref().map(str::to_owned),
        lines,
        items,
    })
}

/// The display line of one stock item line.
fn item_of(
    books: &Books,
    voucher: VoucherId,
    date: Date,
    line: &InventoryLine,
) -> Result<VoucherViewItem, VoucherViewError> {
    let name = books
        .masters
        .stock_items
        .get(&line.item)
        .map(|i| i.name.clone())
        .ok_or(VoucherViewError::UnknownItem {
            voucher: voucher.0,
            item: line.item.0,
        })?;
    let unit = books
        .masters
        .units
        .get(&line.unit)
        .map(|u| u.symbol.clone())
        .ok_or(VoucherViewError::UnknownUnit {
            voucher: voucher.0,
            unit: line.unit.0,
        })?;
    let preclosed = line.refs.preclose.as_ref().map(|p| ItemPreclose {
        qty: p.qty,
        reason: p.reason.clone(),
        on: p.on.unwrap_or(date),
    });
    Ok(VoucherViewItem {
        name,
        qty: line.qty,
        billed: line.refs.billed,
        unit,
        rate: line.rate,
        amount: line.amount,
        preclosed,
        side: line.refs.side,
    })
}

/// The page title of a voucher (index.html:1574: "Voucher SI/0412"); a voucher with no number yet
/// says so.
#[must_use]
pub fn voucher_title(view: &VoucherView) -> String {
    match view.number.as_deref() {
        Some(number) => format!("Voucher {number}"),
        None => "Voucher (no number yet)".to_owned(),
    }
}

/// A posting's amount as the Debit and Credit columns show it: the figure in the column of its
/// side and nothing in the other (index.html:1621), bare of any Dr or Cr word. A line is never
/// added to another.
#[must_use]
pub fn posting_columns(amount: SignedAmount) -> (String, String) {
    let figure = format_inr(amount.amount);
    match amount.side {
        DrCr::Dr => (figure, String::new()),
        DrCr::Cr => (String::new(), figure),
    }
}

/// What the screen holds of the engine's totals and audit facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum DetailState {
    /// Not asked yet, or the answer is on its way.
    Loading,
    /// The engine's answer.
    Ready(VoucherDetail),
    /// The engine could not give it; the text says why.
    Unavailable(String),
}

/// The read-only voucher screen.
#[derive(Debug)]
pub struct VoucherViewScreen {
    id: VoucherId,
    /// The sidebar title of the report the voucher was opened from (see
    /// [`Screen::sidebar_title`]).
    origin: Option<String>,
    /// The print in flight (Ctrl+P), and the last notice about a print.
    print: PrintJob,
    notice: Option<Notice>,
    /// Ctrl+E: the e-invoice JSON being made, the dialog that names its file, and what was said
    /// about the last export (shown as a note under the head, as index.html's
    /// `balance-sheet.voucher-einvoice-exported`).
    export: Option<Ticket<Result<Outcome<String>, String>>>,
    export_picker: JsonPicker,
    export_note: Option<Notice>,
    /// The voucher's number and page title, once the books have been read (the breadcrumb is
    /// asked for without the books).
    shown: std::cell::RefCell<Option<Shown>>,
    /// The totals and audit facts, asked of the engine on the worker.
    detail: Latest<Result<Outcome<VoucherDetail>, String>>,
    detail_state: DetailState,
    asked: bool,
    /// The e-Invoice card of a sales invoice or credit note (S23).
    edoc: super::edoc_card::EDocCard,
    /// The reverse-charge documents card of a reverse-charge purchase (round s71).
    rcm: super::rcm_card::RcmCard,
    /// The order's pre-close form (Alt+W, round s27), while it is open.
    preclose: Option<PrecloseForm>,
    /// The form wants its first box focused.
    preclose_focus: bool,
    /// The form's Pre-close button was clicked (taken as Ctrl+A on the next frame).
    preclose_clicked: bool,
    /// The pre-close asked of the engine, and what was said about the last one.
    preclose_call: Latest<Result<(), String>>,
    preclose_note: Option<Notice>,
    /// The number and date of the pre-close in flight, for its note.
    preclose_said: Option<(String, Date)>,
    /// How Enter's alteration stands (round s32).
    alter: Alter,
    /// The voucher as typed, asked of the engine for a voucher with TDS or TCS (round s33).
    typed_call: Option<Ticket<Result<Outcome<ledgerly_model::Voucher>, String>>>,
    /// The screen the voucher asked for as typed opens on: the invoice screen (round s34) or the
    /// entry screen.
    typed_on: AlterOn,
}

/// Whether the screen was opened to alter its voucher, and how that went (round s32).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Alter {
    /// Opened for display.
    No,
    /// Opened with Enter: hand over to the entry screen's alteration on the first frame with the
    /// books.
    OnOpen,
    /// Opened with Enter, and the voucher carries TDS or TCS: the engine is asked for it as it
    /// was typed before the entry screen opens (round s33).
    Asking,
    /// Opened with Enter, and the entry screen cannot alter the voucher, for this reason.
    Refused(String),
}

/// What the screen read from the books for its heads.
#[derive(Debug, Clone)]
struct Shown {
    /// The voucher number (or its title when it has none): the crumb.
    number: String,
    /// The voucher view's page title, "Voucher SI/0412".
    title: String,
    /// The print preview's crumb: the entry screen's name for the type, "Sales invoice".
    type_label: String,
    /// The print preview's page title, "Sales invoice SI/0412".
    preview_title: String,
    /// The print preview's subtitle, "Saved · Shree Ganesh Traders · 14 Nov 2026".
    preview_subtitle: String,
    /// An optional voucher: Ctrl+L opens it for alteration (round s110).
    optional: bool,
}

/// The name the entry screen gives a voucher's type: a sales voucher is entered as an invoice
/// (index.html `addPrintPreview("sales-invoice", ...)`: "Sales invoice"); the other types keep
/// their own name.
fn entry_name(books: &Books, id: VoucherId, view: &VoucherView) -> String {
    let sales = books
        .vouchers
        .get(&id)
        .and_then(|v| books.masters.voucher_types.get(&v.type_id))
        .is_some_and(|t| t.base == BaseVoucherKind::Sales);
    if sales {
        format!("{} invoice", view.type_name)
    } else {
        view.type_name.clone()
    }
}

/// The width of the Debit and Credit columns of the posting table (index.html:1621, `.num`).
const AMOUNT_W: f32 = 170.0;
/// The Item table's Qty, Rate and Amount columns.
const ITEM_COLS: [f32; 3] = [110.0, 112.0, 150.0];

/// The save dialog of the e-invoice export (a closure has no `Debug`).
struct JsonPicker(crate::screens::print_job::SavePicker);

impl std::fmt::Debug for JsonPicker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JsonPicker")
    }
}

/// The system save dialog, offering JSON.
fn save_json_dialog(suggested: &str) -> Option<std::path::PathBuf> {
    crate::ui::dialogs::save_file(
        &crate::i18n::t("voucher_view.export_title"),
        Some(suggested),
        &[("JSON", &["json"])],
    )
}

impl VoucherViewScreen {
    /// Replaces the save dialog the e-invoice export opens.
    pub fn set_export_picker(&mut self, picker: crate::screens::print_job::SavePicker) {
        self.export_picker = JsonPicker(picker);
    }

    /// What was said about the last e-invoice export, when there was one.
    #[must_use]
    pub fn export_note(&self) -> Option<&Notice> {
        self.export_note.as_ref()
    }

    /// Takes the e-invoice JSON when the worker has made it, asks where to save it, writes it (as
    /// a one-element array, the bulk upload's layout) and says where it went. A voucher that cannot be an e-invoice says why; nothing is written.
    fn tick_export(&mut self) {
        let Some(ticket) = self.export.as_mut() else {
            return;
        };
        let answer = match ticket.poll() {
            Poll::Pending | Poll::Taken => return,
            Poll::Ready(reply) => reply,
            Poll::Lost => Err("the engine stopped before it answered".to_owned()),
        };
        self.export = None;
        self.export_note = Some(match answer {
            Ok(Outcome::Value(json)) => {
                let number = self
                    .shown
                    .borrow()
                    .as_ref()
                    .map_or_else(|| self.id.0.to_string(), |s| s.number.replace('/', "-"));
                match (self.export_picker.0)(&format!("e-invoice-{number}.json")) {
                    // A cancelled dialog writes nothing and says nothing.
                    None => return,
                    // The portal's bulk upload takes the NIC bulk layout, a JSON array of
                    // invoice objects (`EINVOICE_SCHEMA.xlsx`, sheet "Sample JSON"), as the
                    // e-Invoice list's export writes it: one invoice is a one-element array.
                    Some(path) => match std::fs::write(&path, format!("[{json}]")) {
                        Ok(()) => {
                            let shown = crate::ui::shown_path::shown_path(&path);
                            self.edoc.exported(json, path);
                            Notice::Info(crate::i18n::tf(
                                "voucher_view.exported",
                                &[("path", &shown)],
                            ))
                        }
                        Err(e) => Notice::Error(crate::i18n::tf(
                            "voucher_view.not_saved",
                            &[
                                ("path", &crate::ui::shown_path::shown_path(&path)),
                                ("error", &e.to_string()),
                            ],
                        )),
                    },
                }
            }
            Ok(Outcome::Unsupported(u)) => Notice::Error(crate::i18n::tf(
                "voucher_view.not_written_reason",
                &[("reason", &u.reason)],
            )),
            Err(e) => Notice::Error(crate::i18n::tf(
                "voucher_view.not_written_error",
                &[("error", &e)],
            )),
        });
    }

    /// Replaces the open dialog Alt+N and Alt+W read a response file through.
    pub fn set_response_picker(&mut self, picker: super::ResponsePicker) {
        self.edoc.set_picker(picker);
    }

    /// The e-Invoice card as last read, when it was read.
    #[must_use]
    pub fn edoc_view(&self) -> Option<&super::EDocCardView> {
        self.edoc.view()
    }

    /// What was said about the last response file Alt+N or Alt+W read, or the last form the
    /// card's keys opened, when there was one.
    #[must_use]
    pub fn edoc_note(&self) -> Option<&Notice> {
        self.edoc.note()
    }

    /// The e-Invoice card's open form (Alt+S, Q, B, J or V), when one is open.
    #[must_use]
    pub fn edoc_form(&self) -> Option<&super::edoc_form::EDocForm> {
        self.edoc.form()
    }

    /// The e-Invoice card's open form, to fill in as a test or the capture tool would type it.
    pub fn edoc_form_mut(&mut self) -> Option<&mut super::edoc_form::EDocForm> {
        self.edoc.form_mut()
    }

    /// Replaces the save dialog the card's forms save their JSON through (Ctrl+E).
    pub fn set_edoc_save_picker(&mut self, picker: crate::screens::print_job::SavePicker) {
        self.edoc.set_saver(picker);
    }

    /// The reverse-charge documents card as last read, when it was read.
    #[must_use]
    pub fn rcm_status(&self) -> Option<&ledgerly_api::RcmCardStatus> {
        self.rcm.status()
    }

    /// What the card said about the last document issued or opened, when it said something.
    #[must_use]
    pub fn rcm_note(&self) -> Option<&Notice> {
        self.rcm.note()
    }

    /// The card's open form (Alt+I or Alt+Y), when one is open.
    #[must_use]
    pub fn rcm_form(&self) -> Option<&super::RcmForm> {
        self.rcm.form()
    }

    /// The card's open form, to fill in as a test or the capture tool would type it.
    pub fn rcm_form_mut(&mut self) -> Option<&mut super::RcmForm> {
        self.rcm.form_mut()
    }

    /// Replaces the save dialog the print opens.
    pub fn set_print_picker(&mut self, picker: crate::screens::print_job::SavePicker) {
        self.print.set_picker(picker);
    }

    /// The pages the print preview shows, when it is open.
    #[must_use]
    pub fn print_preview(&self) -> Option<&ledgerly_api::PrintedDocument> {
        self.print.preview()
    }

    /// The settings typed in the print preview's card.
    pub fn print_form_mut(&mut self) -> &mut crate::screens::print_preview::PrintForm {
        self.print.form_mut()
    }

    /// Why the last Update preview was refused, when it was.
    #[must_use]
    pub fn print_setup_error(&self) -> Option<&str> {
        self.print.setup_error()
    }

    /// `true` while the PDF is being prepared (the busy note is on screen).
    #[must_use]
    pub fn is_print_rendering(&self) -> bool {
        self.print.is_rendering()
    }

    /// The notice about the last print, when there is one.
    #[must_use]
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    /// The print preview in place of the voucher: the page head, then the engine's pages and the
    /// card that saves them (the same preview as every report).
    fn draw_print_preview(&mut self, ui: &mut Ui) -> ScreenAction {
        page_head(
            ui,
            &self.page_title(&crate::i18n::current()),
            self.subtitle(&crate::i18n::current()).as_deref(),
            |_| {},
        );
        self.print.draw_preview(ui);
        ui.ctx().request_repaint();
        ScreenAction::Stay
    }

    /// A screen for voucher `id`. It reads the voucher from the shared books each frame.
    #[must_use]
    pub fn new(id: VoucherId) -> Self {
        Self {
            id,
            origin: None,
            print: PrintJob::default(),
            notice: None,
            export: None,
            export_picker: JsonPicker(Box::new(save_json_dialog)),
            export_note: None,
            shown: std::cell::RefCell::new(None),
            detail: Latest::default(),
            detail_state: DetailState::Loading,
            asked: false,
            edoc: super::edoc_card::EDocCard::default(),
            rcm: super::rcm_card::RcmCard::default(),
            preclose: None,
            preclose_focus: false,
            preclose_clicked: false,
            preclose_call: Latest::default(),
            preclose_note: None,
            preclose_said: None,
            alter: Alter::No,
            typed_call: None,
            typed_on: AlterOn::Entry,
        }
    }

    /// This screen, opened with Enter: on its first frame with the books it gives way to the
    /// entry screen's alteration of the voucher, or says why the voucher opens for display only.
    #[must_use]
    pub fn for_alteration(mut self) -> Self {
        self.alter = Alter::OnOpen;
        self
    }

    /// Why the voucher, opened with Enter, shows here for display only (round s32).
    #[must_use]
    pub fn display_only(&self) -> Option<&str> {
        match &self.alter {
            Alter::Refused(why) => Some(why),
            Alter::No | Alter::OnOpen | Alter::Asking => None,
        }
    }

    /// Takes in what the calls under way have answered, and keeps the screen repainting while one
    /// is. True when the voucher is a reverse-charge purchase.
    fn tick_calls(&mut self, ui: &Ui, ctx: &AppCtx) -> bool {
        let was_previewing = self.print.preview().is_some();
        if let Some(note) = self.print.tick() {
            self.notice = Some(note);
        }
        if !was_previewing && self.print.preview().is_some() {
            // The preview opens on a clean page: an older note is not about this print.
            self.notice = None;
        }
        self.print.run_update(ctx.api.as_ref());
        self.tick_export();
        self.tick_detail(ctx.api.as_ref());
        let kind = ctx.books.as_ref().map_or(CardKind::Invoice, |books| {
            if is_delivery_note(books, self.id) {
                CardKind::DeliveryNote
            } else if books
                .vouchers
                .get(&self.id)
                .is_some_and(|v| v.rare.customer_debit_note)
            {
                CardKind::DebitNote
            } else if is_reverse_charge_purchase(books, self.id) {
                CardKind::SelfInvoice
            } else {
                CardKind::Invoice
            }
        });
        self.edoc.set_kind(kind);
        self.edoc.set_note_purpose(
            ctx.books
                .as_ref()
                .and_then(|books| books.vouchers.get(&self.id))
                .and_then(|v| v.rare.delivery_purpose),
        );
        let rcm = ctx
            .books
            .as_ref()
            .is_some_and(|books| is_reverse_charge_purchase(books, self.id));
        self.edoc.tick(ctx.api.as_ref(), self.id);
        if rcm {
            self.rcm.tick(ctx.api.as_ref(), self.id);
            if let Some(target) = self.rcm.take_show() {
                self.show_rcm(ctx.api.as_ref(), target);
            }
        }
        self.tick_preclose();
        if self.preclose_call.is_pending() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        if self.edoc.is_pending() || self.rcm.is_pending() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        if self.export.is_some() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        if self.detail.is_pending() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        rcm
    }

    /// The alteration hand-over: the entry screen when it can alter the voucher; otherwise the
    /// reason is kept for the note.
    fn hand_over(&mut self, ctx: &AppCtx) -> Option<ScreenAction> {
        if self.alter == Alter::Asking {
            return self.typed_answer(ctx);
        }
        if self.alter != Alter::OnOpen {
            return None;
        }
        let books = ctx.books.as_ref()?;
        self.alter = Alter::No;
        // A voucher inside the locked period opens for display only, saying so, so nobody types
        // into a voucher the engine will not save. The product's pages say only that such a
        // voucher cannot be altered, not whether it opens; this is our choice (PARITY-GAPS).
        if let (Some(lock), Some(v)) = (ctx.lock_date, books.vouchers.get(&self.id))
            && v.date <= lock
        {
            self.alter = Alter::Refused(crate::i18n::tf(
                "voucher.alter.locked",
                &[("date", &crate::ui::format::date(lock))],
            ));
            return None;
        }
        let fy = ledgerly_core::FinancialYear {
            start: books.company.fy_start,
        };
        let opened = match alteration_screen_of(books, self.id) {
            AlterOn::Invoice => {
                if let Some(stored) = books.vouchers.get(&self.id)
                    && crate::screens::voucher_entry::carries_tax_at_source(stored, &books.masters)
                {
                    self.typed_on = AlterOn::Invoice;
                    self.ask_typed(ctx);
                    return None;
                }
                crate::screens::item_invoice::ItemInvoiceScreen::alter(books, self.id, fy)
                    .map(|o| o.map(|s| Box::new(s) as Box<dyn crate::Screen>))
            }
            AlterOn::Entry => {
                if let Some(stored) = books.vouchers.get(&self.id)
                    && crate::screens::voucher_entry::carries_tax_at_source(stored, &books.masters)
                {
                    self.typed_on = AlterOn::Entry;
                    self.ask_typed(ctx);
                    return None;
                }
                crate::screens::voucher_entry::VoucherEntryScreen::alter(books, self.id, fy)
                    .map(|o| o.map(|s| Box::new(s) as Box<dyn crate::Screen>))
            }
            AlterOn::StockJournal => {
                crate::screens::stock_journal::StockJournalScreen::alter(books, self.id, fy)
                    .map(|o| o.map(|s| Box::new(s) as Box<dyn crate::Screen>))
            }
            AlterOn::Note => crate::screens::stock_note::StockNoteScreen::alter(books, self.id, fy)
                .map(|o| o.map(|s| Box::new(s) as Box<dyn crate::Screen>)),
            AlterOn::Payroll => Ok(crate::screens::payroll::PayrollAlterScreen::alter(
                books, self.id, fy,
            )
            .map(|s| Box::new(s) as Box<dyn crate::Screen>)),
            AlterOn::PhysicalStock => {
                crate::screens::physical_stock::PhysicalStockScreen::alter(books, self.id, fy)
                    .map(|o| o.map(|s| Box::new(s) as Box<dyn crate::Screen>))
            }
        };
        match opened {
            Ok(Outcome::Value(screen)) => Some(ScreenAction::Replace(screen)),
            Ok(Outcome::Unsupported(u)) => {
                self.alter = Alter::Refused(u.reason);
                None
            }
            Err(e) => {
                self.alter = Alter::Refused(e.to_string());
                None
            }
        }
    }

    /// Asks the engine for the voucher as it was typed, without the TDS or TCS lines saving
    /// added (round s33; `Api::tax_at_source_alteration`).
    fn ask_typed(&mut self, ctx: &AppCtx) {
        let Some(worker) = ctx.api.as_ref() else {
            self.alter = Alter::Refused(crate::i18n::lit(
                "the engine is not running, so the tax on the voucher cannot be worked out again",
            ));
            return;
        };
        let id = self.id;
        self.typed_call = Some(worker.run(move |api: &mut ledgerly_api::Api| {
            api.tax_at_source_alteration(id).map_err(|e| e.to_string())
        }));
        self.alter = Alter::Asking;
    }

    /// Takes the engine's answer to [`Self::ask_typed`]: the invoice or entry screen's alteration
    /// of the voucher as typed, or the reason it opens for display only.
    fn typed_answer(&mut self, ctx: &AppCtx) -> Option<ScreenAction> {
        let books = ctx.books.as_ref()?;
        let answer = match self.typed_call.as_mut().map(Ticket::poll) {
            Some(Poll::Pending) => return None,
            Some(Poll::Ready(answer)) => answer,
            Some(Poll::Taken | Poll::Lost) | None => {
                Err(crate::i18n::lit("the engine stopped before it answered"))
            }
        };
        self.typed_call = None;
        self.alter = Alter::No;
        let fy = ledgerly_core::FinancialYear {
            start: books.company.fy_start,
        };
        let opened = match answer {
            Ok(Outcome::Value(typed)) if self.typed_on == AlterOn::Invoice => {
                crate::screens::item_invoice::ItemInvoiceScreen::alter_as_typed(
                    books, self.id, fy, &typed,
                )
                .map(|o| o.map(|s| Box::new(s) as Box<dyn crate::Screen>))
                .map_err(|e| e.to_string())
            }
            Ok(Outcome::Value(typed)) => {
                crate::screens::voucher_entry::VoucherEntryScreen::alter_as_typed(
                    books, self.id, fy, &typed,
                )
                .map(|o| o.map(|s| Box::new(s) as Box<dyn crate::Screen>))
                .map_err(|e| e.to_string())
            }
            Ok(Outcome::Unsupported(u)) => Ok(Outcome::Unsupported(u)),
            Err(e) => Err(e),
        };
        match opened {
            Ok(Outcome::Value(screen)) => Some(ScreenAction::Replace(screen)),
            Ok(Outcome::Unsupported(u)) => {
                self.alter = Alter::Refused(u.reason);
                None
            }
            Err(e) => {
                self.alter = Alter::Refused(e);
                None
            }
        }
    }

    /// The order's pre-close form, while it is open (Alt+W on a sales or purchase order).
    #[must_use]
    pub fn preclose_form(&self) -> Option<&PrecloseForm> {
        self.preclose.as_ref()
    }

    /// The pre-close form, to type into.
    pub fn preclose_form_mut(&mut self) -> Option<&mut PrecloseForm> {
        self.preclose.as_mut()
    }

    /// What was said about the last pre-close: done, or why not.
    #[must_use]
    pub fn preclose_note(&self) -> Option<&Notice> {
        self.preclose_note.as_ref()
    }

    /// Takes the engine's answer to the pre-close in flight.
    fn tick_preclose(&mut self) {
        match self.preclose_call.poll() {
            Some(Done::Ready(Ok(()))) => {
                // The order changed: the shell reads the books again, so this view and every
                // other screen show the pre-closed lines.
                crate::shell::submit::note_changed();
                self.preclose = None;
                self.preclose_note = self.preclose_said.take().map(|(number, on)| {
                    Notice::Info(crate::i18n::tf(
                        "s27.preclose.order_done",
                        &[("number", &number), ("date", &crate::ui::format::date(on))],
                    ))
                });
                // The audit card reads the alteration.
                self.asked = false;
            }
            Some(Done::Ready(Err(e))) => {
                self.preclose_note = Some(Notice::Error(format!(
                    "{}{e}",
                    crate::i18n::lit("Not saved: ")
                )));
            }
            Some(Done::Lost) => {
                self.preclose_note = Some(Notice::Error(crate::i18n::lit(
                    "Not saved: the engine did not answer.",
                )));
            }
            None => {}
        }
    }

    /// The pre-close form's keys, taken before its text boxes: Ctrl+A pre-closes, Esc closes.
    /// Alt+W opens the form on a regular sales or purchase order.
    fn handle_preclose_keys(&mut self, ui: &Ui, ctx: &AppCtx, number: &str) {
        let Some(books) = ctx.books.as_ref() else {
            return;
        };
        if self.preclose.is_none() {
            if is_open_order(books, self.id)
                && ui
                    .ctx()
                    .input_mut(|i| i.consume_key(Modifiers::ALT, Key::W))
            {
                self.preclose = Some(PrecloseForm::default());
                self.preclose_focus = true;
                self.preclose_note = None;
            }
            return;
        }
        if ui
            .ctx()
            .input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.preclose = None;
            return;
        }
        let clicked = std::mem::take(&mut self.preclose_clicked);
        if !(ui
            .ctx()
            .input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A))
            || clicked)
            || self.preclose_call.is_pending()
        {
            return;
        }
        let Some(form) = &self.preclose else {
            return;
        };
        let fy = match ledgerly_core::FinancialYear::containing(books.company.fy_start) {
            Ok(fy) => fy,
            Err(e) => {
                self.preclose_note = Some(Notice::Error(e.to_string()));
                return;
            }
        };
        let on = match crate::screens::voucher_entry::parse_entry_date(&form.closed_on, fy) {
            Ok(on) => on,
            Err(e) => {
                self.preclose_note = Some(Notice::Error(format!(
                    "{}{}",
                    crate::i18n::lit("Not saved: "),
                    crate::i18n::tf("s27.preclose.bad_closed_on", &[("reason", &e.to_string())])
                )));
                return;
            }
        };
        let Some(worker) = ctx.api.as_ref() else {
            self.preclose_note = Some(Notice::Error(crate::i18n::lit(
                "Not saved: no company is open.",
            )));
            return;
        };
        let (id, reason) = (self.id, form.reason.trim().to_owned());
        self.preclose_note = None;
        self.preclose_said = Some((number.to_owned(), on));
        self.preclose_call.start(worker, move |api| {
            match api.preclose_order_completely(id, &reason, on) {
                Ok(Outcome::Value(_)) => Ok(()),
                Ok(Outcome::Unsupported(u)) => Err(unsupported_text(&u)),
                Err(e) => Err(e.to_string()),
            }
        });
    }

    /// The right-hand Pre-close card of an order (mock `balance-sheet.voucher-preclose` and
    /// `.voucher-preclosed`): the form while it is open, else the date the order was pre-closed.
    fn draw_preclose_card(&mut self, ui: &mut Ui, view: &VoucherView) {
        let dates: std::collections::BTreeSet<Date> = view
            .items
            .iter()
            .filter_map(|i| i.preclosed.as_ref().map(|p| p.on))
            .collect();
        if self.preclose.is_none() && dates.is_empty() {
            return;
        }
        let t = tokens(ui);
        let tr = crate::i18n::current();
        let focus = std::mem::take(&mut self.preclose_focus);
        ui.add_space(12.0);
        Self::card_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            Frame::new()
                .inner_margin(Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                    ui.label(
                        RichText::new(tr.lit("Pre-close"))
                            .font(bold_font(ui, TEXT_H2))
                            .color(t.text),
                    );
                    let Some(form) = self.preclose.as_mut() else {
                        let on = dates
                            .iter()
                            .map(|d| crate::ui::format::date(*d))
                            .collect::<Vec<_>>()
                            .join(", ");
                        ui.add(
                            egui::Label::new(
                                RichText::new(tr.tf("s27.preclose.order_closed", &[("date", &on)]))
                                    .size(TEXT_BODY)
                                    .color(t.text_2),
                            )
                            .wrap(),
                        );
                        return;
                    };
                    match draw_preclose_form(ui, form, focus) {
                        FormClick::Nothing => {}
                        // Saved with the keys' path on the next frame, where the books and the
                        // worker are at hand.
                        FormClick::Save => self.preclose_clicked = true,
                        FormClick::Close => self.preclose = None,
                    }
                });
        });
    }

    /// The same screen, opened from a drill that started at the screen titled `origin`.
    #[must_use]
    pub fn with_origin(mut self, origin: impl Into<String>) -> Self {
        self.origin = Some(origin.into());
        self
    }

    /// The voucher this screen shows.
    #[must_use]
    pub fn voucher_id(&self) -> VoucherId {
        self.id
    }

    /// Takes a finished answer, and asks the worker the first time it can.
    fn tick_detail(&mut self, worker: Option<&ApiWorker>) {
        match self.detail.poll() {
            Some(Done::Ready(Ok(Outcome::Value(d)))) => self.detail_state = DetailState::Ready(d),
            Some(Done::Ready(Ok(Outcome::Unsupported(u)))) => {
                self.detail_state = DetailState::Unavailable(unsupported_text(&u));
            }
            Some(Done::Ready(Err(e))) => self.detail_state = DetailState::Unavailable(e),
            Some(Done::Lost) => {
                self.detail_state = DetailState::Unavailable(
                    "the background worker stopped before the audit log was read".to_owned(),
                );
            }
            None => {}
        }
        if self.asked && !self.detail.is_stale() {
            return;
        }
        let Some(handle) = worker else {
            self.detail_state = DetailState::Unavailable(
                "no company file is open, so the audit log cannot be read".to_owned(),
            );
            self.asked = true;
            return;
        };
        self.asked = true;
        let id = self.id;
        self.detail.start(handle, move |api| {
            api.voucher_detail(id).map_err(|e| e.to_string())
        });
    }

    /// The voucher as the mock's two cards (index.html:1612-1630): the voucher, its items and
    /// postings on the left, the Audit card on the right.
    /// Ctrl+P prints the voucher (spec 11 M5) and Ctrl+E exports its e-invoice JSON; both
    /// run on the API worker.
    fn handle_keys(&mut self, ui: &mut Ui, ctx: &mut AppCtx) {
        if self.edoc.form().is_some() || self.preclose.is_some() || self.rcm.form().is_some() {
            // The e-Invoice card's form has Ctrl+E (save its JSON) and the keyboard; the
            // pre-close form has Ctrl+A and the keyboard.
            return;
        }
        // Ctrl+P prints the voucher (spec 11 M5). The PDF comes from the API worker.
        if ui
            .ctx()
            .input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::P))
        {
            match ctx.api.as_ref() {
                None => {
                    self.notice = Some(Notice::Error(crate::i18n::t("entry_print.no_company")));
                }
                Some(handle) => {
                    let id = self.id;
                    let title = self.page_title(&crate::i18n::current());
                    self.print.start(handle, &title, move |api, setup| {
                        api.print_voucher_document_with(id, setup)
                    });
                    // As on the entry screen: an invoice whose party owes a foreign amount
                    // can print its total in both currencies (help.tallysolutions.com/create-
                    // and-print-a-sales-invoice-with-foreign-currency/, read 2026-11-30).
                    let books = ctx.books.as_ref();
                    let voucher = books.and_then(|b| b.vouchers.get(&id));
                    let foreign =
                        voucher.is_some_and(crate::screens::entry_print::party_owes_foreign);
                    let copies = books
                        .zip(voucher)
                        .map_or_default(|(b, v)| ledgerly_api::copy_choices(b, v));
                    self.print.form_mut().offer_copies(copies);
                    self.print.form_mut().advance_voucher = books
                        .zip(voucher)
                        .and_then(|(b, v)| ledgerly_api::advance_voucher_choice(b, v))
                        .map(|kind| (kind, false));
                    if foreign {
                        self.print.form_mut().base_and_foreign_total = Some(false);
                    }
                }
            }
        }
        // An optional voucher opens here from the Day Book or the palette's search: Ctrl+L goes on to its entry screen, where the same key makes it regular
        // ("Press Ctrl+L (Regular)", help.tallysolutions.com/create-optional-voucher/, read
        // 2026-12-21).
        if ctx
            .books
            .as_ref()
            .is_some_and(|books| is_optional(books, self.id))
            && ui
                .ctx()
                .input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::L))
        {
            self.alter = Alter::OnOpen;
            ui.ctx().request_repaint();
        }
        if ui
            .ctx()
            .input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::E))
        {
            match ctx.api.as_ref() {
                None => {
                    self.export_note = Some(Notice::Error(crate::i18n::t(
                        "voucher_view.no_company_export",
                    )));
                }
                Some(handle) => {
                    let id = self.id;
                    self.export = Some(
                        handle.run(move |api| api.einvoice_json(id).map_err(|e| e.to_string())),
                    );
                }
            }
        }
    }

    fn draw_view(&mut self, ui: &mut Ui, view: &VoucherView, sales: bool, rcm: bool) {
        let gap = 12.0;
        let total = ui.available_width();
        // `.g-main`: minmax(0, 1.55fr) minmax(320px, 1fr).
        let right = ((total - gap) / 2.55).max(320.0).min(total - gap);
        let left = total - gap - right;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, 0.0);
            let down = egui::Layout::top_down(egui::Align::Min);
            ui.allocate_ui_with_layout(vec2(left, 0.0), down, |ui| {
                self.draw_voucher_card(ui, view, left);
            });
            ui.allocate_ui_with_layout(vec2(right, 0.0), down, |ui| {
                self.draw_audit_card(ui);
                self.draw_preclose_card(ui, view);
                if sales {
                    ui.add_space(12.0);
                    self.edoc.draw(ui, Self::card_frame(ui));
                }
                if rcm {
                    ui.add_space(12.0);
                    self.rcm.draw(ui, Self::card_frame(ui));
                }
            });
        });
    }

    fn card_frame(ui: &Ui) -> Frame {
        let t = tokens(ui);
        let k = kind(ui);
        Frame::new()
            .fill(t.surface)
            .stroke(Stroke::new(border_width(k), t.border))
            .corner_radius(RADIUS_M)
            .shadow(shadow_1(k))
    }

    fn draw_voucher_card(&self, ui: &mut Ui, view: &VoucherView, width: f32) {
        let t = tokens(ui);
        Self::card_frame(ui).show(ui, |ui| {
            ui.set_width(width - 2.0);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            // `.vhead`: four fields in a row, 16 px around, a rule under.
            let number = view.number.as_deref().unwrap_or("(no number yet)");
            let date = crate::ui::format::date(view.date);
            Frame::new().inner_margin(Margin::same(16)).show(ui, |ui| {
                ui.set_width(width - 34.0);
                ui.spacing_mut().item_spacing = vec2(16.0, 12.0);
                let cell = (width - 34.0 - 3.0 * 16.0) / 4.0;
                ui.horizontal_top(|ui| {
                    for (label, value) in [
                        ("Type", view.type_name.as_str()),
                        ("Number", number),
                        ("Date", date.as_str()),
                    ] {
                        ui.allocate_ui(vec2(cell, 0.0), |ui| {
                            ui.set_min_width(cell);
                            field(ui, label, |ui| {
                                ui.label(RichText::new(value).size(TEXT_BODY).color(t.text));
                            });
                        });
                    }
                    ui.allocate_ui(vec2(cell, 0.0), |ui| {
                        ui.set_min_width(cell);
                        field(ui, "Status", |ui| {
                            let (kind_of, word) = if view.status == "Regular" {
                                (BadgeKind::Ok, "Posted")
                            } else {
                                (BadgeKind::Warn, view.status)
                            };
                            badge(ui, kind_of, word);
                        });
                    });
                });
            });
            let (rule, _) = ui.allocate_exact_size(vec2(width - 2.0, 1.0), Sense::hover());
            ui.painter()
                .hline(rule.x_range(), rule.center().y, Stroke::new(1.0, t.border));
            if !view.items.is_empty() {
                Self::draw_items(ui, view, width - 2.0);
                for item in &view.items {
                    if let Some(pre) = &item.preclosed {
                        Frame::new()
                            .inner_margin(Margin::symmetric(16, 10))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(preclose_text(item, pre))
                                        .size(TEXT_META)
                                        .color(t.text_2),
                                );
                            });
                    }
                }
                ui.add_space(8.0);
            }
            self.draw_postings(ui, view, width - 2.0);
            if let Some(level) = &view.price_level {
                Frame::new()
                    .inner_margin(Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("Price Level: {level}"))
                                .size(TEXT_META)
                                .color(t.text_2),
                        );
                    });
            }
            if !view.narration.is_empty() {
                Frame::new()
                    .inner_margin(Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("Narration: {}", view.narration))
                                .size(TEXT_META)
                                .color(t.text_2),
                        );
                    });
            }
        });
    }

    /// A heading line: `label` on the left, `heads` over the right-hand columns.
    fn paint_head(ui: &mut Ui, width: f32, label: &str, heads: &[(&str, f32)], engine: bool) {
        let t = tokens(ui);
        let (head, _) = ui.allocate_exact_size(vec2(width, T_HEAD_HEIGHT), Sense::hover());
        table::paint_head_rule(ui, head);
        let font = bold_font(ui, TEXT_META);
        let (left, cols) = split_columns(head, &heads.iter().map(|h| h.1).collect::<Vec<_>>());
        table::paint_cell_text(
            ui,
            left,
            1.0,
            label,
            font.clone(),
            t.text_3,
            CellPlace::Left(table::CELL_PAD_X),
        );
        if engine {
            table::paint_engine_tag(ui, left, label, &font);
        }
        for ((text, _), rect) in heads.iter().zip(cols) {
            table::paint_cell_text(
                ui,
                rect,
                1.0,
                text,
                font.clone(),
                t.text_3,
                CellPlace::Right,
            );
        }
    }

    /// One body line: `label` on the left and `cells` in the right-hand columns.
    fn paint_line(ui: &mut Ui, width: f32, label: &str, cells: &[(String, f32)]) {
        let t = tokens(ui);
        let (rect, _) = ui.allocate_exact_size(vec2(width, T_ROW_HEIGHT), Sense::hover());
        table::paint_row(
            ui,
            rect,
            RowState {
                selected: false,
                hovered: false,
                sub: false,
            },
        );
        let (left, cols) = split_columns(rect, &cells.iter().map(|c| c.1).collect::<Vec<_>>());
        let font = egui::FontId::proportional(TEXT_BODY);
        table::paint_cell_text(
            ui,
            left,
            1.0,
            label,
            font.clone(),
            t.text,
            CellPlace::Left(table::CELL_PAD_X),
        );
        for ((text, _), rect) in cells.iter().zip(cols) {
            table::paint_cell_text(ui, rect, 1.0, text, font.clone(), t.text, CellPlace::Right);
        }
    }

    /// The Item table (index.html:1613): item, quantity with its unit, rate and amount as stored.
    fn draw_items(ui: &mut Ui, view: &VoucherView, width: f32) {
        let [qty_w, rate_w, amount_w] = ITEM_COLS;
        Self::paint_head(
            ui,
            width,
            "Item",
            &[("Qty", qty_w), ("Rate", rate_w), ("Amount", amount_w)],
            false,
        );
        for item in &view.items {
            let (qty, rate, amount) = item_texts(item);
            Self::paint_line(
                ui,
                width,
                &item_label(item),
                &[(qty, qty_w), (rate, rate_w), (amount, amount_w)],
            );
        }
    }

    /// The ledger lines, one per posting, in the Debit or Credit column of their side, then the
    /// engine's totals of the two sides (never added here).
    fn draw_postings(&self, ui: &mut Ui, view: &VoucherView, width: f32) {
        Self::paint_head(
            ui,
            width,
            "Ledger posting",
            &[("Debit", AMOUNT_W), ("Credit", AMOUNT_W)],
            true,
        );
        for line in &view.lines {
            let (dr, cr) = posting_columns(line.amount);
            Self::paint_line(ui, width, &line.ledger, &[(dr, AMOUNT_W), (cr, AMOUNT_W)]);
        }
        let t = tokens(ui);
        match &self.detail_state {
            DetailState::Ready(detail) => {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(width, table::T_TOTAL_HEIGHT), Sense::hover());
                table::paint_total_rules(ui, rect);
                let font = bold_font(ui, TEXT_BODY);
                let (left, cols) = split_columns(rect, &[AMOUNT_W, AMOUNT_W]);
                table::paint_cell_text(
                    ui,
                    left,
                    3.0,
                    "Total",
                    font.clone(),
                    t.text,
                    CellPlace::Left(table::CELL_PAD_X),
                );
                for (total, cell) in [detail.debit_total, detail.credit_total]
                    .into_iter()
                    .zip(cols)
                {
                    table::paint_cell_text(
                        ui,
                        cell,
                        3.0,
                        &format_inr(total),
                        font.clone(),
                        t.text,
                        CellPlace::Right,
                    );
                }
            }
            DetailState::Loading => {}
            DetailState::Unavailable(why) => {
                Frame::new()
                    .inner_margin(Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Total not shown: {}.",
                                crate::i18n::unstopped(why)
                            ))
                            .size(TEXT_META)
                            .color(t.text_2),
                        );
                    });
            }
        }
    }

    /// The right-hand Audit card (index.html:1629): the audit log's facts about this voucher.
    fn draw_audit_card(&self, ui: &mut Ui) {
        let t = tokens(ui);
        Self::card_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            Frame::new()
                .inner_margin(Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                    ui.label(
                        RichText::new("Audit")
                            .font(bold_font(ui, TEXT_H2))
                            .color(t.text),
                    );
                    ui.add_space(4.0);
                    let mut lines = match &self.detail_state {
                        DetailState::Ready(detail) => audit_lines(detail),
                        // The log is on its way: lines to come, never a guessed fact (s28; mock
                        // `balance-sheet.voucher-audit-loading`).
                        DetailState::Loading => {
                            crate::ui::skeleton::lines(
                                ui,
                                &crate::ui::skeleton::loading("Audit"),
                                &[0.88, 0.62, 0.74],
                            );
                            ui.add_space(6.0);
                            Vec::new()
                        }
                        DetailState::Unavailable(why) => vec![format!(
                            "The audit log could not be read: {}. Nothing is guessed here.",
                            crate::i18n::unstopped(why)
                        )],
                    };
                    // Round s32: opened with Enter, the voucher shows here only when the entry
                    // screen cannot alter it, and the line says why.
                    lines.push(match self.display_only() {
                        Some(why) => format!("Read-only here: {}.", crate::i18n::unstopped(why)),
                        None => "Read-only here.".to_owned(),
                    });
                    for line in lines {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.label(RichText::new("\u{2022}").color(t.text_2));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(line).size(TEXT_BODY).color(t.text_2),
                                )
                                .wrap(),
                            );
                        });
                    }
                });
        });
    }
}

/// What a click on the pre-close form's buttons asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FormClick {
    /// No button was clicked.
    Nothing,
    /// Pre-close (as Ctrl+A).
    Save,
    /// Close (as Esc).
    Close,
}

/// The pre-close form's fields and buttons (mock `balance-sheet.voucher-preclose`): the Reason,
/// the Closed on date and its hint, and which button was clicked.
fn draw_preclose_form(ui: &mut Ui, form: &mut PrecloseForm, focus: bool) -> FormClick {
    let t = tokens(ui);
    let tr = crate::i18n::current();
    ui.label(
        RichText::new(tr.lit("Pre-close the order completely"))
            .font(bold_font(ui, TEXT_BODY))
            .color(t.text),
    );
    let reason_label = tr.lit("Reason");
    ui.label(RichText::new(&reason_label).size(TEXT_META).color(t.text_2));
    let reason = crate::ui::a11y::text_edit(
        ui,
        &reason_label,
        crate::ui::form::line(&mut form.reason).desired_width(ui.available_width()),
    );
    if focus {
        reason.request_focus();
    }
    let on_label = tr.lit("Closed on");
    ui.label(RichText::new(&on_label).size(TEXT_META).color(t.text_2));
    let _on = crate::ui::a11y::text_edit(
        ui,
        &on_label,
        crate::ui::form::line(&mut form.closed_on).desired_width(ui.available_width()),
    );
    ui.label(RichText::new("dd-mm-yyyy").size(TEXT_META).color(t.text_3));
    ui.add(
        egui::Label::new(
            RichText::new(tr.lit(
                "Pre-closes what is still pending on each line on the Closed on date, as the stock engine counts it.",
            ))
            .size(TEXT_BODY)
            .color(t.text_2),
        )
        .wrap(),
    );
    let mut click = FormClick::Nothing;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if button(
            ui,
            &tr.lit("Pre-close"),
            Some("Ctrl+A"),
            ButtonKind::Primary,
        )
        .clicked()
        {
            click = FormClick::Save;
        }
        if button(ui, &tr.lit("Close"), Some("Esc"), ButtonKind::Secondary).clicked() {
            click = FormClick::Close;
        }
    });
    click
}

/// Whether voucher `id` is a sales or purchase order that is not cancelled: the vouchers the
/// order's Alt+W pre-closes (help.tallysolutions.com/pre-close-sales-order/, read 2026-12-01).
fn is_open_order(books: &Books, id: VoucherId) -> bool {
    books.vouchers.get(&id).is_some_and(|v| {
        v.status == VoucherStatus::Regular
            && books
                .masters
                .voucher_types
                .get(&v.type_id)
                .is_some_and(|t| {
                    matches!(
                        t.base,
                        BaseVoucherKind::SalesOrder | BaseVoucherKind::PurchaseOrder
                    )
                })
    })
}

/// Splits `rect` into the label area and right-aligned columns of `widths` (the last width is the
/// rightmost column).
fn split_columns(rect: Rect, widths: &[f32]) -> (Rect, Vec<Rect>) {
    let mut right = rect.right();
    let mut cols = Vec::with_capacity(widths.len());
    for w in widths.iter().rev() {
        cols.push(Rect::from_min_max(
            pos2(right - w, rect.top()),
            pos2(right, rect.bottom()),
        ));
        right -= w;
    }
    cols.reverse();
    (
        Rect::from_min_max(rect.min, pos2(right, rect.bottom())),
        cols,
    )
}

/// One field of the voucher head (`.fld`): its label in the meta style, then the value.
fn field(ui: &mut Ui, label: &str, value: impl FnOnce(&mut Ui)) {
    let t = tokens(ui);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
        ui.label(RichText::new(label).size(TEXT_META).color(t.text_2));
        value(ui);
    });
}

/// Whether voucher `id` is a document with an e-Invoice card: a sales invoice, a credit note or a
/// debit note raised on a customer (round s107).
fn has_einvoice_card(books: &ledgerly_model::Books, id: VoucherId) -> bool {
    books.vouchers.get(&id).is_some_and(|v| {
        books
            .masters
            .voucher_types
            .get(&v.type_id)
            .is_some_and(|t| {
                matches!(t.base, BaseVoucherKind::Sales | BaseVoucherKind::CreditNote)
                    || (t.base == BaseVoucherKind::DebitNote && v.rare.customer_debit_note)
            })
    })
}

/// Whether voucher `id` is a delivery note: it gets the e-way bill card, with the movement the
/// user chooses (round s88), and none of the e-invoice's keys.
fn is_delivery_note(books: &ledgerly_model::Books, id: VoucherId) -> bool {
    books
        .vouchers
        .get(&id)
        .and_then(|v| books.masters.voucher_types.get(&v.type_id))
        .is_some_and(|t| t.base == BaseVoucherKind::DeliveryNote)
}

/// Whether voucher `id` is a purchase marked reverse charge: the vouchers that get the card of
/// the documents the recipient issues (round s71). Whether a document is due is the engine's
/// answer, shown in the card.
fn is_reverse_charge_purchase(books: &ledgerly_model::Books, id: VoucherId) -> bool {
    books.vouchers.get(&id).is_some_and(|v| {
        v.reverse_charge
            && books
                .masters
                .voucher_types
                .get(&v.type_id)
                .is_some_and(|t| t.base == BaseVoucherKind::Purchase)
    })
}

impl VoucherViewScreen {
    /// The number of the recipient's invoice issued for a reverse-charge purchase, when
    /// e-invoicing covers it on its date.
    fn own_einvoice(&self, rcm: bool) -> Option<String> {
        let issued = self
            .rcm
            .status()
            .filter(|_| rcm)?
            .self_invoice
            .issued
            .as_ref()?;
        ledgerly_api::self_invoice_needs_irn(issued.issued_on).then(|| issued.serial.clone())
    }

    /// Opens the issued document `target` in the print preview. The preview prints again with
    /// other settings, so it reads the stored document; it never issues one.
    fn show_rcm(&mut self, api: Option<&ApiWorker>, target: super::RcmTarget) {
        let Some(handle) = api else {
            return;
        };
        let id = self.id;
        let serial = self.rcm_status().and_then(|s| match target {
            super::RcmTarget::Invoice => s.self_invoice.issued.as_ref().map(|i| i.serial.clone()),
            super::RcmTarget::Payment(p) => s
                .payments
                .iter()
                .find(|x| x.payment == p)
                .and_then(|x| x.status.issued.as_ref().map(|i| i.serial.clone())),
        });
        let key = match target {
            super::RcmTarget::Invoice => "rcm.title.invoice",
            super::RcmTarget::Payment(_) => "rcm.title.payment",
        };
        let title = crate::i18n::tf(key, &[("serial", &serial.unwrap_or_default())]);
        match target {
            super::RcmTarget::Invoice => {
                self.print.start(handle, &title, move |api, setup| {
                    api.rcm_self_invoice_issued(id, setup)
                });
            }
            super::RcmTarget::Payment(payment) => {
                self.print.start(handle, &title, move |api, setup| {
                    api.rcm_payment_voucher_issued(id, payment, setup)
                });
            }
        }
    }
}

impl Screen for VoucherViewScreen {
    fn voucher_under_cursor(&self) -> Option<VoucherId> {
        let free = self.print.preview().is_none()
            && self.preclose.is_none()
            && self.edoc.form().is_none()
            && self.rcm.form().is_none();
        free.then_some(self.id)
    }

    fn shows_only(&self, id: VoucherId) -> bool {
        self.id == id
    }

    fn title(&self, tr: &crate::i18n::Tr) -> String {
        match self.shown.borrow().as_ref() {
            Some(s) if self.print.preview().is_some() => s.type_label.clone(),
            Some(s) => s.number.clone(),
            None => tr.tf(
                "voucher_view.title_missing",
                &[("id", &self.id.0.to_string())],
            ),
        }
    }

    fn page_title(&self, tr: &crate::i18n::Tr) -> String {
        match self.shown.borrow().as_ref() {
            Some(s) if self.print.preview().is_some() => s.preview_title.clone(),
            Some(s) => s.title.clone(),
            None => tr.tf(
                "voucher_view.title_missing",
                &[("id", &self.id.0.to_string())],
            ),
        }
    }

    fn subtitle(&self, tr: &crate::i18n::Tr) -> Option<String> {
        match self.shown.borrow().as_ref() {
            Some(s) if self.print.preview().is_some() => Some(s.preview_subtitle.clone()),
            Some(_) | None => Some(tr.lit("Read-only. Esc goes back up")),
        }
    }

    fn key_bar_name(&self, tr: &crate::i18n::Tr) -> String {
        if self.print.preview().is_some() {
            return tr.lit("Print preview");
        }
        if self.preclose.is_some() {
            return tr.lit("Pre-close order");
        }
        self.page_title(tr)
    }

    fn keys(&self, _tr: &crate::i18n::Tr) -> Vec<KeyHint> {
        if self.preclose.is_some() {
            // index.html `SCREENS['balance-sheet'].keys('voucher-preclose')`.
            return vec![
                KeyHint::new("Ctrl+A", crate::i18n::lit("Pre-close")),
                KeyHint::new("Tab", crate::i18n::lit("Next field")),
                KeyHint::new("Esc", crate::i18n::lit("Close")),
            ];
        }
        if let Some(keys) = self.edoc.form_keys() {
            // index.html `SCREENS['balance-sheet'].keys` for the card's form states.
            return keys;
        }
        if let Some(keys) = self.rcm.form_keys() {
            // index.html `SCREENS['balance-sheet'].keys('voucher-rcm-issue')`.
            return keys;
        }
        if self.print.preview().is_some() {
            // index.html:2272: the preview's key bar.
            return vec![
                KeyHint::new("P", crate::i18n::lit("Print")),
                KeyHint::new("Ctrl+P", crate::i18n::lit("Save as PDF")),
                KeyHint::new("Esc", crate::i18n::lit("Close")),
            ];
        }
        // index.html `SCREENS['balance-sheet'].keys` at the voucher level; a reverse-charge
        // purchase adds the card's keys (`voucher-rcm`).
        let mut keys = vec![
            KeyHint::new("Alt+X", crate::i18n::lit("Cancel")),
            KeyHint::new("Alt+D", crate::i18n::lit("Delete")),
            KeyHint::new("Ctrl+P", crate::i18n::lit("Print")),
        ];
        if self.shown.borrow().as_ref().is_some_and(|s| s.optional) {
            keys.insert(
                0,
                KeyHint::new("Ctrl+L", crate::i18n::t("entry_status.key.alter")),
            );
        }
        keys.extend(self.rcm.key_hints());
        keys.push(KeyHint::new("Esc", crate::i18n::lit("Back up")));
        keys
    }

    fn sidebar_title(&self, tr: &crate::i18n::Tr) -> String {
        self.origin.clone().unwrap_or_else(|| self.title(tr))
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one drawing pass of the screen, a line for each part of it"
    )]
    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        if let Some(action) = self.hand_over(ctx) {
            return action;
        }
        if self.alter == Alter::Asking {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        let rcm = self.tick_calls(ui, ctx);
        if self.print.preview().is_some() {
            return self.draw_print_preview(ui);
        }
        self.handle_keys(ui, ctx);
        if self.print.is_rendering() {
            crate::screens::print_preview::draw_busy(ui);
        }
        if let Some(note) = &self.notice {
            ui.label(note.text());
        }
        if self.print.saved_path().is_some()
            && button(
                ui,
                &crate::i18n::lit("Open PDF"),
                None,
                ButtonKind::Secondary,
            )
            .clicked()
            && let Some(note) = self.print.open_saved()
        {
            self.notice = Some(note);
        }
        match ctx.books.as_ref() {
            None => {
                ui.label("The company's books are not loaded, so the voucher cannot be shown.");
            }
            Some(books) => match voucher_view(books, self.id) {
                Ok(view) => {
                    let title = voucher_title(&view);
                    let number = view.number.clone().unwrap_or_else(|| title.clone());
                    let type_label = entry_name(books, self.id, &view);
                    let status = if view.status == "Regular" {
                        "Saved"
                    } else {
                        view.status
                    };
                    let mut parts = vec![status.to_owned()];
                    parts.extend(view.party.clone());
                    parts.push(crate::ui::format::date(view.date));
                    *self.shown.borrow_mut() = Some(Shown {
                        preview_title: format!("{type_label} {number}"),
                        preview_subtitle: parts.join(" \u{b7} "),
                        type_label,
                        number: number.clone(),
                        title: title.clone(),
                        optional: is_optional(books, self.id),
                    });
                    page_head(
                        ui,
                        &title,
                        self.subtitle(&crate::i18n::current()).as_deref(),
                        |_| {},
                    );
                    if let Some(note) = &self.export_note {
                        let kind = match note {
                            Notice::Info(_) => NoteKind::Info,
                            Notice::Error(_) => NoteKind::Bad,
                        };
                        crate::ui::note::note(ui, kind, note.text());
                    }
                    let sales = has_einvoice_card(books, self.id);
                    let note = is_delivery_note(books, self.id);
                    // The recipient's invoice of a reverse-charge purchase, once issued, is an
                    // e-invoice from 1 January 2027 (round s110); it goes by its own number.
                    let own = self.own_einvoice(rcm);
                    if let Some(serial) = &own
                        && self.rcm.form().is_none()
                    {
                        self.edoc.handle_keys(ui, ctx.api.as_ref(), self.id, serial);
                    }
                    if sales || note {
                        self.edoc
                            .handle_keys(ui, ctx.api.as_ref(), self.id, &number);
                    }
                    if rcm && !(own.is_some() && self.edoc.form().is_some()) {
                        self.rcm.handle_keys(ui, ctx.api.as_ref(), self.id, &number);
                    }
                    self.handle_preclose_keys(ui, ctx, &number);
                    if let Some(note) = &self.preclose_note {
                        let kind = match note {
                            Notice::Info(_) => NoteKind::Info,
                            Notice::Error(_) => NoteKind::Bad,
                        };
                        crate::ui::note::note(ui, kind, note.text());
                    }
                    if let Some(note) = self.edoc.note() {
                        let kind = match note {
                            Notice::Info(_) => NoteKind::Info,
                            Notice::Error(_) => NoteKind::Bad,
                        };
                        crate::ui::note::note(ui, kind, note.text());
                    }
                    if rcm && let Some(note) = self.rcm.note() {
                        let kind = match note {
                            Notice::Info(_) => NoteKind::Info,
                            Notice::Error(_) => NoteKind::Bad,
                        };
                        crate::ui::note::note(ui, kind, note.text());
                    }
                    // The page scrolls: a long voucher, or the e-Invoice card's form under its
                    // records, can reach below the window's edge.
                    egui::ScrollArea::vertical()
                        .id_salt("voucher-view")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            self.draw_view(ui, &view, sales || note || own.is_some(), rcm);
                        });
                }
                Err(e) => {
                    ui.label(e.to_string());
                }
            },
        }
        ScreenAction::Stay
    }
}

/// Whether voucher `id` is an optional one.
fn is_optional(books: &Books, id: VoucherId) -> bool {
    books
        .vouchers
        .get(&id)
        .is_some_and(|v| v.status == VoucherStatus::Optional)
}

/// The entry screen a voucher opens on for alteration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AlterOn {
    /// The accounting entry screen (contra, payment, receipt, journal and the other voucher kinds
    /// it refuses with its reason).
    Entry,
    /// The invoice screen: sales, purchase, credit and debit notes (round s33).
    Invoice,
    /// The stock journal screen (round s33).
    StockJournal,
    /// The note and order screen: delivery, receipt and rejection notes, sales and purchase
    /// orders (round s33).
    Note,
    /// The physical stock screen (round s33).
    PhysicalStock,
    /// The payroll voucher alteration screen: a journal posted from the payroll auto-fill
    /// (round s33).
    Payroll,
}

/// Where voucher `id` opens for alteration, by its type's base kind. A voucher or type that is
/// missing goes to the entry screen, which names what is missing.
fn alteration_screen_of(books: &ledgerly_model::Books, id: VoucherId) -> AlterOn {
    use ledgerly_model::BaseVoucherKind as B;
    let voucher = books.vouchers.get(&id);
    if voucher.is_some_and(|v| {
        v.rare
            .extra
            .contains_key(ledgerly_api::payroll::vouchers::PAYROLL_KEY)
    }) {
        return AlterOn::Payroll;
    }
    let base = voucher
        .and_then(|v| books.masters.voucher_types.get(&v.type_id))
        .map(|t| t.base);
    match base {
        Some(B::Sales | B::Purchase | B::CreditNote | B::DebitNote) => AlterOn::Invoice,
        Some(B::StockJournal) => AlterOn::StockJournal,
        Some(
            B::ReceiptNote
            | B::DeliveryNote
            | B::RejectionIn
            | B::RejectionOut
            | B::SalesOrder
            | B::PurchaseOrder,
        ) => AlterOn::Note,
        Some(B::PhysicalStock) => AlterOn::PhysicalStock,
        Some(
            B::Contra | B::Payment | B::Receipt | B::Journal | B::Memorandum | B::ReversingJournal,
        )
        | None => AlterOn::Entry,
    }
}
