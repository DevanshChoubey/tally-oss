//! The e-Invoice card of a sales invoice's or credit note's voucher view (S23), under the Audit
//! card.
//!
//! # What it shows
//!
//! The invoice's e-invoice and e-way bill records, read from the audit log by
//! [`ledgerly_api::Api::edoc_status`]: whether an IRN is recorded, its IRN, Ack No. and Ack Date,
//! the e-way bill number and validity, a cancellation with its reason, and "Voucher Information
//! Mismatch with QR Code" when the invoice was altered after its IRN. The status names are the
//! accounting product's e-Invoice report sections
//! (<https://help.tallysolutions.com/how-to-view-e-invoice-report/>, read 2026-11-27). The mock
//! states are `balance-sheet.voucher-irn-recorded`, `-irn-refused`, `-irn-mismatch` and
//! `-irn-cancelled` (design/mock-v2/index.html, `edocCard`).
//!
//! # What it does
//!
//! Nothing is sent anywhere. Alt+N reads the IRP's Generate IRN response file and records it;
//! Alt+W reads the e-way bill portal's generate response file and records it. Both are audited
//! events. A typed-in IRN, the cancellation forms, Part B and extension are the `ledgerly edoc`
//! commands, which the card names.
//!
//! Times are shown in IST, the zone the IRP and the portal write them in.

use std::path::{Path, PathBuf};

use egui::{Frame, Key, Margin, Modifiers, RichText, Ui, vec2};
use ledgerly_api::{Api, EDocStatus, parse_ewb_response, parse_irp_response};
use ledgerly_core::{Outcome, VoucherId};
use ledgerly_model::edoc::IrnSource;
use time::{Month, OffsetDateTime, UtcOffset};

use super::Notice;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::theme::{TEXT_BODY, TEXT_H2};
use crate::ui::badge::{BadgeKind, badge};
use crate::ui::{bold_font, tokens};
use crate::worker::ApiWorker;

/// Where an invoice stands with the IRP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EDocCardState {
    /// No IRN is recorded.
    NotRecorded,
    /// An IRN is recorded and the invoice still matches its QR code.
    Generated,
    /// An IRN is recorded but the invoice was altered after it.
    Mismatch,
    /// The IRN was cancelled.
    Cancelled,
}

/// What the e-Invoice card says about one invoice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EDocCardView {
    /// Where the invoice stands.
    pub state: EDocCardState,
    /// The status badge's words.
    pub status: String,
    /// Label and value lines, in order.
    pub rows: Vec<(String, String)>,
    /// A sentence under the lines, when there is one.
    pub advice: Option<String>,
}

/// The card for `status`. Every value is a recorded one; nothing is computed here.
#[must_use]
pub fn edoc_card_view(status: &EDocStatus) -> EDocCardView {
    let Some(irn) = &status.irn else {
        return EDocCardView {
            state: EDocCardState::NotRecorded,
            status: "IRN not recorded".to_owned(),
            rows: ewb_rows(status),
            advice: Some(
                "Ctrl+E exports the e-invoice JSON for the portal. Nothing is sent from here."
                    .to_owned(),
            ),
        };
    };
    let mut rows = vec![
        ("IRN".to_owned(), irn.irn.clone()),
        ("Ack No.".to_owned(), irn.ack_no.to_string()),
        ("Ack Date".to_owned(), ist_text(irn.ack_at)),
    ];
    let (state, words, advice) = match status.irn_cancelled_at {
        Some(at) => {
            rows.push(("Cancelled".to_owned(), ist_text(at)));
            if let Some(reason) = status.irn_cancel_reason {
                rows.push(("Reason".to_owned(), reason.label().to_owned()));
            }
            (EDocCardState::Cancelled, "IRN cancelled", None)
        }
        None if !status.qr_mismatch.is_empty() => (
            EDocCardState::Mismatch,
            "Voucher Information Mismatch with QR Code",
            Some(
                "The invoice was altered after its IRN, so the QR code no longer matches it. \
                 Cancel the IRN on the portal within 24 hours of the Ack Date and generate a new \
                 one, or alter the invoice back.",
            ),
        ),
        None => (
            EDocCardState::Generated,
            "IRN generated",
            Some("The IRN, the Ack and the QR code print on the invoice (Ctrl+P)."),
        ),
    };
    rows.extend(ewb_rows(status));
    EDocCardView {
        state,
        status: words.to_owned(),
        rows,
        advice: advice.map(str::to_owned),
    }
}

/// The e-way bill lines: its number (and when it was cancelled), validity and extensions.
fn ewb_rows(status: &EDocStatus) -> Vec<(String, String)> {
    let Some(ewb) = &status.ewb else {
        return Vec::new();
    };
    if let Some(at) = ewb.cancelled_at {
        return vec![(
            "e-Way Bill No.".to_owned(),
            format!("{}, cancelled {}", ewb.ewb_no, ist_text(at)),
        )];
    }
    let mut rows = vec![("e-Way Bill No.".to_owned(), ewb.ewb_no.to_string())];
    if let Some(until) = ewb.valid_until {
        rows.push(("Valid until".to_owned(), ist_text(until)));
    }
    if ewb.extensions > 0 {
        let times = if ewb.extensions == 1 {
            "once".to_owned()
        } else {
            format!("{} times", ewb.extensions)
        };
        rows.push(("Extended".to_owned(), times));
    }
    rows
}

/// `05-Oct-2026 15:18`: the time in IST, as the printed invoice shows it.
fn ist_text(at: OffsetDateTime) -> String {
    let ist = UtcOffset::from_hms(5, 30, 0).map_or(at, |o| at.to_offset(o));
    let month = match ist.month() {
        Month::January => "Jan",
        Month::February => "Feb",
        Month::March => "Mar",
        Month::April => "Apr",
        Month::May => "May",
        Month::June => "Jun",
        Month::July => "Jul",
        Month::August => "Aug",
        Month::September => "Sep",
        Month::October => "Oct",
        Month::November => "Nov",
        Month::December => "Dec",
    };
    format!(
        "{:02}-{month}-{} {:02}:{:02}",
        ist.day(),
        ist.year(),
        ist.hour(),
        ist.minute()
    )
}

/// Picks the response file to read (a closure has no `Debug`).
pub type ResponsePicker = Box<dyn FnMut() -> Option<PathBuf>>;

struct Picker(ResponsePicker);

impl std::fmt::Debug for Picker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Picker")
    }
}

/// The system open dialog, offering JSON.
fn open_json_dialog() -> Option<PathBuf> {
    crate::ui::dialogs::open_file(&crate::i18n::t("edoc.open_title"), &[("JSON", &["json"])])
}

/// Which portal's response a file holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Response {
    /// The IRP's Generate IRN response.
    Irn,
    /// The e-way bill portal's generate response.
    Ewb,
}

/// What became of a response file.
#[derive(Debug)]
enum Answer {
    /// The file could not be read.
    Unreadable(String),
    /// The file was read but nothing was recorded, and why.
    Refused(String),
    /// The IRN was recorded.
    Irn,
    /// The e-way bill with this number was recorded.
    Ewb(u64),
}

/// Reads `path` and records what it holds for voucher `id`. Runs on the API worker.
fn record_file(api: &mut Api, id: VoucherId, path: &Path, which: Response) -> Answer {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => return Answer::Unreadable(e.to_string()),
    };
    let recorded = match which {
        Response::Irn => match parse_irp_response(&text) {
            Err(e) => return Answer::Refused(e.to_string()),
            Ok(answer) => api
                .record_irn(id, &answer, IrnSource::ApiResponse)
                .map(|o| o.map(|()| Answer::Irn)),
        },
        Response::Ewb => match parse_ewb_response(&text) {
            Err(e) => return Answer::Refused(e),
            Ok(answer) => api
                .record_ewb(id, &answer)
                .map(|o| o.map(|()| Answer::Ewb(answer.ewb_no))),
        },
    };
    match recorded {
        Ok(Outcome::Value(a)) => a,
        Ok(Outcome::Unsupported(u)) => Answer::Refused(u.reason),
        Err(e) => Answer::Refused(e.to_string()),
    }
}

/// What the card has read.
#[derive(Debug)]
enum Read {
    Loading,
    Ready(EDocCardView),
    Unavailable(String),
}

/// The card's state inside the voucher view.
#[derive(Debug)]
pub(super) struct EDocCard {
    status: Latest<Result<Outcome<EDocStatus>, String>>,
    read: Read,
    asked: bool,
    action: Latest<(Answer, String, String)>,
    note: Option<Notice>,
    picker: Picker,
}

impl Default for EDocCard {
    fn default() -> Self {
        Self {
            status: Latest::default(),
            read: Read::Loading,
            asked: false,
            action: Latest::default(),
            note: None,
            picker: Picker(Box::new(open_json_dialog)),
        }
    }
}

impl EDocCard {
    /// Replaces the open dialog Alt+N and Alt+W use.
    pub(super) fn set_picker(&mut self, picker: ResponsePicker) {
        self.picker = Picker(picker);
    }

    /// The card as last read, when it was read.
    pub(super) fn view(&self) -> Option<&EDocCardView> {
        match &self.read {
            Read::Ready(v) => Some(v),
            Read::Loading | Read::Unavailable(_) => None,
        }
    }

    /// What was said about the last response file, when one was read.
    pub(super) fn note(&self) -> Option<&Notice> {
        self.note.as_ref()
    }

    /// Whether a call is running (the screen repaints until it answers).
    pub(super) fn is_pending(&self) -> bool {
        self.status.is_pending() || self.action.is_pending()
    }

    /// Takes finished answers, and reads the records the first time it can and after each record.
    pub(super) fn tick(&mut self, worker: Option<&ApiWorker>, id: VoucherId) {
        match self.status.poll() {
            Some(Done::Ready(Ok(Outcome::Value(s)))) => self.read = Read::Ready(edoc_card_view(&s)),
            Some(Done::Ready(Ok(Outcome::Unsupported(u)))) => {
                self.read = Read::Unavailable(unsupported_text(&u));
            }
            Some(Done::Ready(Err(e))) => self.read = Read::Unavailable(e),
            Some(Done::Lost) => {
                self.read = Read::Unavailable(
                    "the background worker stopped before the records were read".to_owned(),
                );
            }
            None => {}
        }
        if let Some(done) = self.action.poll() {
            self.note = Some(match done {
                Done::Ready((answer, number, path)) => notice(answer, &number, &path),
                Done::Lost => Notice::Error(crate::i18n::tf(
                    "edoc.not_recorded",
                    &[("reason", "the engine stopped before it answered")],
                )),
            });
            // Read the records again: the card shows what is recorded now.
            self.asked = false;
        }
        if self.asked {
            return;
        }
        self.asked = true;
        match worker {
            None => {
                self.read = Read::Unavailable(
                    "no company file is open, so the records cannot be read".to_owned(),
                );
            }
            Some(handle) => self.status.start(handle, move |api| {
                api.edoc_status(id).map_err(|e| e.to_string())
            }),
        }
    }

    /// Alt+N reads an IRP response file and Alt+W an e-way bill response file, for voucher `id`
    /// numbered `number`.
    pub(super) fn handle_keys(
        &mut self,
        ui: &Ui,
        worker: Option<&ApiWorker>,
        id: VoucherId,
        number: &str,
    ) {
        let which = if ui.input_mut(|i| i.consume_key(Modifiers::ALT, Key::N)) {
            Response::Irn
        } else if ui.input_mut(|i| i.consume_key(Modifiers::ALT, Key::W)) {
            Response::Ewb
        } else {
            return;
        };
        let Some(handle) = worker else {
            self.note = Some(Notice::Error(crate::i18n::t("edoc.no_company")));
            return;
        };
        // A cancelled dialog reads nothing and says nothing.
        let Some(path) = (self.picker.0)() else {
            return;
        };
        let number = number.to_owned();
        self.action.start(handle, move |api| {
            let answer = record_file(api, id, &path, which);
            (answer, number, crate::ui::shown_path::shown_path(&path))
        });
    }

    /// The card, as the mock's `edocCard`.
    pub(super) fn draw(&self, ui: &mut Ui, frame: Frame) {
        let t = tokens(ui);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            Frame::new()
                .inner_margin(Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                    ui.label(
                        RichText::new("e-Invoice")
                            .font(bold_font(ui, TEXT_H2))
                            .color(t.text),
                    );
                    ui.add_space(4.0);
                    let body = |ui: &mut Ui, text: &str| {
                        ui.add(
                            egui::Label::new(RichText::new(text).size(TEXT_BODY).color(t.text_2))
                                .wrap(),
                        );
                    };
                    match &self.read {
                        Read::Loading => body(ui, "Reading the e-invoice records."),
                        Read::Unavailable(why) => body(
                            ui,
                            &format!(
                                "The e-invoice records could not be read: {why}. Nothing is guessed here."
                            ),
                        ),
                        Read::Ready(view) => Self::draw_view(ui, view),
                    }
                    ui.add_space(4.0);
                    for line in [
                        "Alt+N records the IRP's answer from its response file.",
                        "Alt+W records the e-way bill from the portal's response file.",
                        "Typed-in IRN, cancellation, Part B and extension: ledgerly edoc.",
                    ] {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.label(RichText::new("\u{2022}").color(t.text_2));
                            body(ui, line);
                        });
                    }
                });
        });
    }

    fn draw_view(ui: &mut Ui, view: &EDocCardView) {
        let t = tokens(ui);
        let kind_of = match view.state {
            EDocCardState::NotRecorded | EDocCardState::Cancelled => BadgeKind::Neutral,
            EDocCardState::Generated => BadgeKind::Ok,
            EDocCardState::Mismatch => BadgeKind::Warn,
        };
        badge(ui, kind_of, &view.status);
        ui.add_space(2.0);
        let label_w = 110.0;
        for (label, value) in &view.rows {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.allocate_ui(vec2(label_w, 0.0), |ui| {
                    ui.set_min_width(label_w);
                    ui.label(RichText::new(label).size(TEXT_BODY).color(t.text_2));
                });
                ui.add(egui::Label::new(RichText::new(value).size(TEXT_BODY).color(t.text)).wrap());
            });
        }
        if let Some(advice) = &view.advice {
            ui.add(egui::Label::new(RichText::new(advice).size(TEXT_BODY).color(t.text_2)).wrap());
        }
    }
}

/// The note said after a response file was read.
fn notice(answer: Answer, number: &str, path: &str) -> Notice {
    match answer {
        Answer::Unreadable(error) => Notice::Error(crate::i18n::tf(
            "edoc.not_read",
            &[("path", path), ("error", &error)],
        )),
        Answer::Refused(reason) => {
            Notice::Error(crate::i18n::tf("edoc.not_recorded", &[("reason", &reason)]))
        }
        Answer::Irn => Notice::Info(crate::i18n::tf(
            "edoc.irn_recorded",
            &[("number", number), ("path", path)],
        )),
        Answer::Ewb(ewb) => Notice::Info(crate::i18n::tf(
            "edoc.ewb_recorded",
            &[
                ("ewb", &ewb.to_string()),
                ("number", number),
                ("path", path),
            ],
        )),
    }
}
