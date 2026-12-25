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
//! (<https://help.tallysolutions.com/how-to-view-e-invoice-report/>, read 2026-11-27). Under them,
//! a ruled table of the keys the card's state allows (the mock's `edocKeys`). The mock states are
//! `balance-sheet.voucher-irn-recorded`, `-irn-refused`, `-irn-mismatch`, `-irn-cancelled`,
//! `-irn-type`, `-irn-cancel`, `-ewb-partb`, `-ewb-cancel` and `-ewb-extend`
//! (design/mock-v2/index.html, `edocCard` and `edocForm`).
//!
//! # What it does
//!
//! Nothing is sent anywhere. Alt+N reads the IRP's Generate IRN response file and records it;
//! Alt+W reads the e-way bill portal's generate response file and records it. Alt+S opens a form
//! for an IRN typed in off the portal's screen, Alt+Q one for the IRN's cancellation, Alt+B one
//! for Part B of the e-way bill, Alt+J one for the e-way bill's cancellation and Alt+V one for
//! its extension (see [`super::edoc_form`]). In a form Ctrl+A records, Ctrl+E saves the JSON for
//! the portal, and Esc closes it. Every record is an audited event; a refusal keeps the form open
//! and says why.
//!
//! The accounting product puts "Manually Update IRN Info" on Alt+S of its e-Invoice report
//! (<https://help.tallysolutions.com/how-to-view-e-invoice-report-and-get-irn-information-tallyhelp/>,
//! read 2026-11-28), which the card follows. Its F9 for extending an e-way bill
//! (<https://help.tallysolutions.com/extend-e-way-bill-validity/>, read 2026-11-28) is a voucher
//! key here, so the extension is Alt+V.
//!
//! Times are shown in IST, the zone the IRP and the portal write them in.

use std::path::{Path, PathBuf};

use egui::{Frame, Key, Margin, Modifiers, RichText, Ui, vec2};
use ledgerly_api::{
    Api, EDocStatus, NOTE_SUB_SUPPLIES, PartBJson, SubSupplyType, parse_ewb_response,
    parse_irp_response,
};
use ledgerly_core::{Outcome, VoucherId};
use ledgerly_model::edoc::IrnSource;
use time::{Month, OffsetDateTime, UtcOffset};

use super::Notice;
use super::edoc_form::{
    CancelEwbForm, CancelIrnForm, EDocForm, EWB_CANCEL_REASONS, EWB_EXTEND_REASONS, ExtendEwbForm,
    IRN_REASONS, MODES, PartBForm, TypedIrnForm, VEHICLE_TYPES, ewb_cancel_reason_key,
    extend_reason_key, irn_reason_key, mode_key, sub_supply_key, vehicle_type_key,
};
use crate::i18n::{t, tf};
use crate::screen::KeyHint;
use crate::screens::print_job::SavePicker;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::theme::{TEXT_BODY, TEXT_H2, TEXT_META};
use crate::ui::a11y;
use crate::ui::badge::{BadgeKind, badge};
use crate::ui::button::{ButtonKind, button};
use crate::ui::keycap::keycap;
use crate::ui::mock_table::{self, Width};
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
    /// The keys the state allows and what each does, in the order the card lists them.
    pub keys: Vec<(String, String)>,
    /// The active e-way bill's number, when there is one.
    pub active_ewb: Option<u64>,
}

/// Which of the card's keys a state allows (the mock's `edocKeys`).
fn card_keys(status: &EDocStatus) -> Vec<(String, String)> {
    let mut keys = Vec::new();
    let mut add = |key: &str, what: &str| keys.push((key.to_owned(), t(what)));
    let cancelled = status.irn_cancelled_at.is_some();
    match (&status.irn, cancelled) {
        (None, _) => {
            add("Alt+N", "edoc.key.response");
            add("Alt+S", "edoc.key.type_irn");
        }
        (Some(_), false) => add("Alt+Q", "edoc.key.cancel_irn"),
        (Some(_), true) => {}
    }
    if cancelled {
        // A cancelled invoice moves no goods: no new e-way bill.
        return keys;
    }
    match &status.ewb {
        None => {
            add("Alt+B", "edoc.key.part_b");
            add("Alt+W", "edoc.key.ewb_response");
        }
        Some(ewb) if ewb.cancelled_at.is_none() => {
            add("Alt+J", "edoc.key.cancel_ewb");
            add("Alt+V", "edoc.key.extend_ewb");
        }
        Some(_) => {}
    }
    keys
}

/// The card for `status`. Every value is a recorded one; nothing is computed here.
#[must_use]
pub fn edoc_card_view(status: &EDocStatus) -> EDocCardView {
    let keys = card_keys(status);
    let active_ewb = status.active_ewb().map(|e| e.ewb_no);
    let Some(irn) = &status.irn else {
        let mut rows = Vec::new();
        if let Some(last) = &status.exported {
            rows.push((
                t("edoc.row.exported"),
                format!("{} ({})", ist_text(last.at), last.file),
            ));
        }
        rows.extend(ewb_rows(status));
        return EDocCardView {
            state: EDocCardState::NotRecorded,
            status: t("edoc.status.not_recorded"),
            rows,
            advice: Some(t("edoc.advice.not_recorded")),
            keys,
            active_ewb,
        };
    };
    let mut rows = vec![
        (t("edoc.row.irn"), irn.irn.clone()),
        (t("edoc.row.ack_no"), irn.ack_no.to_string()),
        (t("edoc.row.ack_date"), ist_text(irn.ack_at)),
    ];
    let (state, words, advice) = match status.irn_cancelled_at {
        Some(at) => {
            rows.push((t("edoc.row.cancelled"), ist_text(at)));
            if let Some(reason) = status.irn_cancel_reason {
                rows.push((t("edoc.row.reason"), t(irn_reason_key(reason))));
            }
            (EDocCardState::Cancelled, "edoc.status.cancelled", None)
        }
        None if !status.qr_mismatch.is_empty() => (
            EDocCardState::Mismatch,
            "edoc.status.mismatch",
            Some("edoc.advice.mismatch"),
        ),
        None => (
            EDocCardState::Generated,
            "edoc.status.generated",
            Some("edoc.advice.generated"),
        ),
    };
    rows.extend(ewb_rows(status));
    EDocCardView {
        state,
        status: t(words),
        rows,
        advice: advice.map(t),
        keys,
        active_ewb,
    }
}

/// The card of a debit note raised on a customer: the invoice's card without the keys that make or
/// record an e-way bill, as no goods move with it (the mock's `edocKeys` for a debit note).
#[must_use]
pub fn edoc_debit_note_view(status: &EDocStatus) -> EDocCardView {
    let mut view = edoc_card_view(status);
    view.keys
        .retain(|(key, _)| key != "Alt+B" && key != "Alt+W");
    view
}

/// The keys a delivery note's e-way bill card allows: a note has no IRN, so the card offers only
/// the e-way bill's keys (the mock's `edocKeys` with the note's state).
fn note_keys(status: &EDocStatus) -> Vec<(String, String)> {
    let mut keys = Vec::new();
    let mut add = |key: &str, what: &str| keys.push((key.to_owned(), t(what)));
    match &status.ewb {
        None => {
            add("Alt+B", "edoc.key.part_b_note");
            add("Alt+W", "edoc.key.ewb_response");
        }
        Some(ewb) if ewb.cancelled_at.is_none() => {
            add("Alt+J", "edoc.key.cancel_ewb");
            add("Alt+V", "edoc.key.extend_ewb");
        }
        Some(_) => {}
    }
    keys
}

/// The card of a delivery note (round s88): only its e-way bill, from the records. A note has no
/// IRN to record, cancel or compare with a QR code.
#[must_use]
pub fn edoc_note_view(status: &EDocStatus) -> EDocCardView {
    let (state, words, advice) = match &status.ewb {
        None => (
            EDocCardState::NotRecorded,
            "edoc.status.note_none",
            Some("edoc.advice.note_none"),
        ),
        Some(ewb) if ewb.cancelled_at.is_some() => {
            (EDocCardState::Cancelled, "edoc.status.note_cancelled", None)
        }
        Some(_) => (EDocCardState::Generated, "edoc.status.note_active", None),
    };
    EDocCardView {
        state,
        status: t(words),
        rows: ewb_rows(status),
        advice: advice.map(t),
        keys: note_keys(status),
        active_ewb: status.active_ewb().map(|e| e.ewb_no),
    }
}

/// The card of the recipient's invoice of a reverse-charge purchase (round s110): as a sales
/// invoice's, without the e-way bill's keys, and saying what its print carries.
#[must_use]
pub fn edoc_self_invoice_view(status: &EDocStatus) -> EDocCardView {
    let mut view = edoc_card_view(status);
    view.keys
        .retain(|(key, _)| matches!(key.as_str(), "Alt+N" | "Alt+S" | "Alt+Q"));
    if view.state == EDocCardState::Generated {
        view.advice = Some(t("edoc.advice.rcm_generated"));
    }
    view
}

/// The e-way bill lines: its number (and when it was cancelled), validity and extensions.
fn ewb_rows(status: &EDocStatus) -> Vec<(String, String)> {
    let Some(ewb) = &status.ewb else {
        return Vec::new();
    };
    if let Some(at) = ewb.cancelled_at {
        return vec![(
            t("edoc.row.ewb_no"),
            tf(
                "edoc.row.ewb_cancelled",
                &[("ewb", &ewb.ewb_no.to_string()), ("at", &ist_text(at))],
            ),
        )];
    }
    let mut rows = vec![(t("edoc.row.ewb_no"), ewb.ewb_no.to_string())];
    if let Some(until) = ewb.valid_until {
        rows.push((t("edoc.row.valid_until"), ist_text(until)));
    }
    if ewb.extensions > 0 {
        let times = if ewb.extensions == 1 {
            t("edoc.row.extended_once")
        } else {
            tf(
                "edoc.row.extended_times",
                &[("count", &ewb.extensions.to_string())],
            )
        };
        rows.push((t("edoc.row.extended"), times));
    }
    if let Some(km) = status.ewb_distance_km {
        rows.push((t("edoc.f.original_km"), km.to_string()));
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

struct Saver(SavePicker);

impl std::fmt::Debug for Saver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Saver")
    }
}

/// The system open dialog, offering JSON.
fn open_json_dialog() -> Option<PathBuf> {
    crate::ui::dialogs::open_file(&t("edoc.open_title"), &[("JSON", &["json"])])
}

/// The system save dialog, offering JSON.
fn save_json_dialog(suggested: &str) -> Option<PathBuf> {
    crate::ui::dialogs::save_file(
        &t("edoc.save_title"),
        Some(suggested),
        &[("JSON", &["json"])],
    )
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
///
/// `distance_km` is the distance of the Part B this card saved, kept with the e-way bill.
fn record_file(
    api: &mut Api,
    id: VoucherId,
    path: &Path,
    which: Response,
    distance_km: Option<u32>,
) -> Answer {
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
                .record_ewb_with_distance(id, &answer, distance_km)
                .map(|o| o.map(|()| Answer::Ewb(answer.ewb_no))),
        },
    };
    match recorded {
        Ok(Outcome::Value(a)) => a,
        Ok(Outcome::Unsupported(u)) => Answer::Refused(u.reason),
        Err(e) => Answer::Refused(e.to_string()),
    }
}

/// What a form's Ctrl+A or Ctrl+E came to on the worker.
#[derive(Debug)]
enum FormDone {
    /// The typed-in IRN was recorded.
    Typed,
    /// The IRN was recorded as cancelled.
    IrnCancelled,
    /// The e-way bill was recorded as cancelled.
    EwbCancelled,
    /// The extension to this validity (IST text) was recorded.
    Extended(String),
    /// The API refused to record, and why.
    NotRecorded(String),
    /// The JSON to save, and which file it is.
    Json(String, Saved),
    /// The API refused to give the JSON, and why.
    NotSaved(String),
}

/// Which JSON a form saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Saved {
    /// The IRP's Cancel IRN request.
    CancelRequest,
    /// The e-invoice JSON with Part B in `EwbDtls`.
    EInvoice,
    /// The e-way bill JSON.
    EwayBill,
    /// The e-way bill JSON of a delivery note.
    NoteEwayBill,
}

fn recorded(out: Result<Outcome<()>, ledgerly_api::ApiError>, done: FormDone) -> FormDone {
    match out {
        Ok(Outcome::Value(())) => done,
        Ok(Outcome::Unsupported(u)) => FormDone::NotRecorded(u.reason),
        Err(e) => FormDone::NotRecorded(e.to_string()),
    }
}

/// The distance typed in Part B; none for 0, which asks the portal to work it out.
fn known_km(transport: &ledgerly_api::EwbTransport) -> Option<u32> {
    (transport.distance_km > 0).then_some(transport.distance_km)
}

/// What the card has read.
#[derive(Debug)]
enum Read {
    Loading,
    Ready(EDocCardView),
    Unavailable(String),
}

/// The kind of voucher a card is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CardKind {
    /// A sales invoice or a credit note.
    Invoice,
    /// A debit note raised on a customer: it has no e-way bill (round s107).
    DebitNote,
    /// A delivery note: its card is the e-way bill's alone (round s88).
    DeliveryNote,
    /// A reverse-charge purchase: the card is its recipient's invoice's, with no e-way bill (round
    /// s110).
    SelfInvoice,
}

/// The card's state inside the voucher view.
#[derive(Debug)]
pub(super) struct EDocCard {
    status: Latest<Result<Outcome<EDocStatus>, String>>,
    read: Read,
    asked: bool,
    action: Latest<(Answer, String, String)>,
    form_job: Latest<FormDone>,
    /// An e-invoice JSON just written and its file, to be recorded as exported (round s111).
    to_record: Option<(String, PathBuf)>,
    export_job: Latest<Result<(), String>>,
    note: Option<Notice>,
    picker: Picker,
    saver: Saver,
    form: Option<EDocForm>,
    /// The form was opened this frame: its first field takes the keyboard.
    focus_first: bool,
    /// The voucher's number, as the notes name it.
    number: String,
    /// Which kind of voucher the card is of.
    kind: CardKind,
    /// What the delivery note says its goods move for (round s94): where a source maps it to a
    /// sub supply type, the Part B form opens with that one chosen.
    note_purpose: Option<ledgerly_model::DeliveryPurpose>,
    /// The distance kept with the e-way bill, as last read: the extension form opens with it.
    kept_km: Option<u32>,
    /// The distance of the Part B being saved, and of the last one saved to a file: the response
    /// file does not say it, so Alt+W keeps this one with the bill.
    saving_km: Option<u32>,
    saved_km: Option<u32>,
}

impl Default for EDocCard {
    fn default() -> Self {
        Self {
            status: Latest::default(),
            read: Read::Loading,
            asked: false,
            action: Latest::default(),
            form_job: Latest::default(),
            to_record: None,
            export_job: Latest::default(),
            note: None,
            picker: Picker(Box::new(open_json_dialog)),
            saver: Saver(Box::new(save_json_dialog)),
            form: None,
            focus_first: false,
            number: String::new(),
            kind: CardKind::Invoice,
            note_purpose: None,
            kept_km: None,
            saving_km: None,
            saved_km: None,
        }
    }
}

/// The file name a save dialog suggests: `stem-SI-0412.json`.
fn suggested(stem: &str, number: &str) -> String {
    let safe: String = number
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    format!("{stem}-{safe}.json")
}

/// Opens one of the card's forms, empty.
type OpenForm = fn() -> EDocForm;

/// The forms the card's Alt keys open, with the key name the card's state must offer.
const FORM_KEYS: [(Key, &str, OpenForm); 5] = [
    (Key::S, "Alt+S", || {
        EDocForm::TypedIrn(TypedIrnForm::default())
    }),
    (Key::Q, "Alt+Q", || {
        EDocForm::CancelIrn(CancelIrnForm::default())
    }),
    (Key::B, "Alt+B", || EDocForm::PartB(PartBForm::default())),
    (Key::J, "Alt+J", || {
        EDocForm::CancelEwb(CancelEwbForm::default())
    }),
    (Key::V, "Alt+V", || {
        EDocForm::ExtendEwb(ExtendEwbForm::default())
    }),
];

impl EDocCard {
    /// Says which kind of voucher the card is of, before it reads the records.
    pub(super) fn set_kind(&mut self, kind: CardKind) {
        self.kind = kind;
    }

    /// Says what the delivery note's goods move for, when the note says.
    pub(super) fn set_note_purpose(&mut self, purpose: Option<ledgerly_model::DeliveryPurpose>) {
        self.note_purpose = purpose;
    }

    /// Replaces the open dialog Alt+N and Alt+W use.
    pub(super) fn set_picker(&mut self, picker: ResponsePicker) {
        self.picker = Picker(picker);
    }

    /// Replaces the save dialog a form's Ctrl+E uses.
    pub(super) fn set_saver(&mut self, saver: SavePicker) {
        self.saver = Saver(saver);
    }

    /// The card as last read, when it was read.
    pub(super) fn view(&self) -> Option<&EDocCardView> {
        match &self.read {
            Read::Ready(v) => Some(v),
            Read::Loading | Read::Unavailable(_) => None,
        }
    }

    /// What was said about the last file or form, when there was one.
    pub(super) fn note(&self) -> Option<&Notice> {
        self.note.as_ref()
    }

    /// The open form, when one is open.
    pub(super) fn form(&self) -> Option<&EDocForm> {
        self.form.as_ref()
    }

    /// The open form, to fill in.
    pub(super) fn form_mut(&mut self) -> Option<&mut EDocForm> {
        self.form.as_mut()
    }

    /// Whether a call is running (the screen repaints until it answers).
    pub(super) fn is_pending(&self) -> bool {
        self.status.is_pending()
            || self.action.is_pending()
            || self.form_job.is_pending()
            || self.to_record.is_some()
            || self.export_job.is_pending()
    }

    /// The key bar's keys while a form is open (the mock's `keys` for the form states).
    pub(super) fn form_keys(&self) -> Option<Vec<KeyHint>> {
        let form = self.form.as_ref()?;
        let mut keys = Vec::new();
        match form {
            EDocForm::CancelIrn(_) => keys.push(KeyHint::new("Ctrl+E", t("edoc.kb.save_request"))),
            EDocForm::PartB(_) => keys.push(KeyHint::new("Ctrl+E", t("edoc.kb.save_json"))),
            EDocForm::TypedIrn(_) | EDocForm::CancelEwb(_) | EDocForm::ExtendEwb(_) => {}
        }
        if form.records() {
            keys.push(KeyHint::new("Ctrl+A", t("edoc.kb.record")));
        }
        keys.push(KeyHint::new("Tab", t("edoc.kb.next")));
        keys.push(KeyHint::new("Esc", t("edoc.kb.close")));
        Some(keys)
    }

    /// Takes finished answers, and reads the records the first time it can and after each record.
    pub(super) fn tick(&mut self, worker: Option<&ApiWorker>, id: VoucherId) {
        match self.status.poll() {
            Some(Done::Ready(Ok(Outcome::Value(s)))) => {
                self.kept_km = s.ewb_distance_km;
                self.read = Read::Ready(match self.kind {
                    CardKind::Invoice => edoc_card_view(&s),
                    CardKind::DebitNote => edoc_debit_note_view(&s),
                    CardKind::DeliveryNote => edoc_note_view(&s),
                    CardKind::SelfInvoice => edoc_self_invoice_view(&s),
                });
            }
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
                Done::Lost => Notice::Error(tf(
                    "edoc.not_recorded",
                    &[("reason", "the engine stopped before it answered")],
                )),
            });
            // Read the records again: the card shows what is recorded now.
            self.asked = false;
        }
        if let Some(done) = self.form_job.poll() {
            self.finish_form(done);
        }
        self.tick_export_record(worker, id);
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

    /// Has the export of `json` to the file at `path` recorded on the voucher (round s111).
    pub(super) fn exported(&mut self, json: String, path: PathBuf) {
        self.to_record = Some((json, path));
    }

    /// Records a written e-invoice JSON on the voucher, and reads the card again once it is. The
    /// file is written already, so a refusal is said and the file stays.
    fn tick_export_record(&mut self, worker: Option<&ApiWorker>, id: VoucherId) {
        if let Some(handle) = worker
            && let Some((json, path)) = self.to_record.take()
        {
            self.export_job.start(handle, move |api| {
                match api.record_einvoice_exported(id, &json, &path) {
                    Ok(Outcome::Value(_)) => Ok(()),
                    Ok(Outcome::Unsupported(u)) => Err(u.reason),
                    Err(e) => Err(e.to_string()),
                }
            });
        }
        let refused = match self.export_job.poll() {
            None => return,
            Some(Done::Ready(Ok(()))) => {
                self.asked = false;
                return;
            }
            Some(Done::Ready(Err(reason))) => reason,
            Some(Done::Lost) => "the engine stopped before it answered".to_owned(),
        };
        self.note = Some(Notice::Error(tf(
            "edoc.export_not_recorded",
            &[("reason", &refused)],
        )));
    }

    /// Says what a form's job came to; a record closes the form and reads the card again.
    fn finish_form(&mut self, done: Done<FormDone>) {
        let number = self.number.clone();
        let number = number.as_str();
        let ewb = self
            .view()
            .and_then(|v| v.active_ewb)
            .map_or_else(String::new, |n| n.to_string());
        let done = match done {
            Done::Ready(d) => d,
            Done::Lost => FormDone::NotRecorded("the engine stopped before it answered".to_owned()),
        };
        let note = match done {
            FormDone::Typed => Notice::Info(tf("edoc.done.typed", &[("number", number)])),
            FormDone::IrnCancelled => {
                Notice::Info(tf("edoc.done.irn_cancelled", &[("number", number)]))
            }
            FormDone::EwbCancelled => Notice::Info(tf(
                "edoc.done.ewb_cancelled",
                &[("ewb", &ewb), ("number", number)],
            )),
            FormDone::Extended(until) => Notice::Info(tf(
                "edoc.done.extended",
                &[("ewb", &ewb), ("number", number), ("until", &until)],
            )),
            FormDone::NotRecorded(reason) => {
                self.note = Some(Notice::Error(tf(
                    "edoc.not_recorded",
                    &[("reason", &reason)],
                )));
                return;
            }
            FormDone::NotSaved(reason) => {
                self.note = Some(Notice::Error(tf("edoc.not_saved", &[("reason", &reason)])));
                return;
            }
            FormDone::Json(text, which) => {
                if let Some(note) = self.save(&text, which, number) {
                    if matches!(note, Notice::Info(_))
                        && matches!(which, Saved::EwayBill | Saved::NoteEwayBill)
                    {
                        self.saved_km = self.saving_km;
                    }
                    self.note = Some(note);
                }
                return;
            }
        };
        self.note = Some(note);
        self.form = None;
        self.asked = false;
    }

    /// Asks where to save `text` and writes it there. A cancelled dialog says nothing.
    fn save(&mut self, text: &str, which: Saved, number: &str) -> Option<Notice> {
        let stem = match which {
            Saved::CancelRequest => "irn-cancel",
            Saved::EInvoice => "einvoice",
            Saved::EwayBill => "ewb",
            Saved::NoteEwayBill => "ewb-note",
        };
        let path = (self.saver.0)(&suggested(stem, number))?;
        let shown = crate::ui::shown_path::shown_path(&path);
        if let Err(e) = std::fs::write(&path, text) {
            return Some(Notice::Error(tf(
                "edoc.not_written",
                &[("path", &shown), ("error", &e.to_string())],
            )));
        }
        if which == Saved::EInvoice {
            self.exported(text.to_owned(), path.clone());
        }
        let key = match which {
            Saved::CancelRequest => "edoc.done.saved_cancel",
            Saved::EInvoice => "edoc.done.saved_einvoice",
            Saved::EwayBill => "edoc.done.saved_ewb",
            Saved::NoteEwayBill => "edoc.done.saved_note_ewb",
        };
        Some(Notice::Info(tf(
            key,
            &[("number", number), ("path", &shown)],
        )))
    }

    /// The card's keys for voucher `id` numbered `number`. With no form open: Alt+N and Alt+W
    /// read a response file, and Alt+S, Q, B, J and V open a form, each only when the card's
    /// state (once read) offers it. A debit note raised on a customer has no e-way bill, so its Alt+B
    /// and Alt+W only say so. With a form open: Ctrl+A records, Ctrl+E saves, Esc closes; these are
    /// taken before the form's fields are drawn, so a focused field does not take them.
    pub(super) fn handle_keys(
        &mut self,
        ui: &Ui,
        worker: Option<&ApiWorker>,
        id: VoucherId,
        number: &str,
    ) {
        number.clone_into(&mut self.number);
        if self.form.is_some() {
            self.form_keys_pressed(ui, worker, id);
            return;
        }
        let offered: Vec<String> = self.view().map_or_else(Vec::new, |v| {
            v.keys.iter().map(|(k, _)| k.clone()).collect()
        });
        let pressed = |key: Key| ui.input_mut(|i| i.consume_key(Modifiers::ALT, key));
        let offers = |name: &str| offered.iter().any(|k| k == name);
        if self.kind == CardKind::DebitNote && (pressed(Key::B) || pressed(Key::W)) {
            self.note = Some(Notice::Error(tf(
                "edoc.debit_no_ewb",
                &[("number", number)],
            )));
            return;
        }
        for (key, name, open) in FORM_KEYS {
            if offers(name) && pressed(key) {
                let mut form = open();
                if let EDocForm::PartB(part_b) = &mut form {
                    part_b.for_note = self.kind == CardKind::DeliveryNote;
                    if self.kind == CardKind::DeliveryNote {
                        part_b.sub_supply =
                            ledgerly_api::NoteMovement::from_purpose(self.note_purpose)
                                .map(|movement| movement.sub_supply);
                    }
                }
                if let EDocForm::ExtendEwb(extend) = &mut form
                    && let Some(km) = self.kept_km
                {
                    extend.original_km = km.to_string();
                }
                self.form = Some(form);
                self.focus_first = true;
                self.note = None;
                return;
            }
        }
        // Alt+N and Alt+W work before the card is read: the API refuses a second IRN or a
        // second active e-way bill itself.
        let which = if pressed(Key::N) && self.kind != CardKind::DeliveryNote {
            Response::Irn
        } else if self.kind != CardKind::SelfInvoice && pressed(Key::W) {
            Response::Ewb
        } else {
            return;
        };
        let Some(handle) = worker else {
            self.note = Some(Notice::Error(t("edoc.no_company")));
            return;
        };
        // A cancelled dialog reads nothing and says nothing.
        let Some(path) = (self.picker.0)() else {
            return;
        };
        let number = number.to_owned();
        let km = self.saved_km;
        self.action.start(handle, move |api| {
            let answer = record_file(api, id, &path, which, km);
            (answer, number, crate::ui::shown_path::shown_path(&path))
        });
    }

    fn form_keys_pressed(&mut self, ui: &Ui, worker: Option<&ApiWorker>, id: VoucherId) {
        let (esc, record, save) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::Escape),
                i.consume_key(Modifiers::COMMAND, Key::A),
                i.consume_key(Modifiers::COMMAND, Key::E),
            )
        });
        if esc {
            self.form = None;
            self.note = None;
            return;
        }
        let Some(form) = self.form.clone() else {
            return;
        };
        if self.form_job.is_pending() {
            return;
        }
        if save && form.saves() {
            self.start_save(form, worker, id);
        } else if record && form.records() {
            self.start_record(form, worker, id);
        }
    }

    fn start_save(&mut self, form: EDocForm, worker: Option<&ApiWorker>, id: VoucherId) {
        let Some(handle) = worker else {
            self.note = Some(Notice::Error(t("edoc.no_company")));
            return;
        };
        let refused = |e: super::edoc_form::FormError| {
            Some(Notice::Error(tf(
                "edoc.not_saved",
                &[("reason", &e.text())],
            )))
        };
        match form {
            EDocForm::CancelIrn(f) => match f.read() {
                Err(e) => self.note = refused(e),
                Ok((reason, remark)) => self.form_job.start(handle, move |api| {
                    match api.irn_cancel_json(id, reason, &remark) {
                        Ok(Outcome::Value(text)) => FormDone::Json(text, Saved::CancelRequest),
                        Ok(Outcome::Unsupported(u)) => FormDone::NotSaved(u.reason),
                        Err(e) => FormDone::NotSaved(e.to_string()),
                    }
                }),
            },
            EDocForm::PartB(f) if f.for_note => match (f.transport(), f.movement()) {
                (Err(e), _) | (Ok(_), Err(e)) => self.note = refused(e),
                (Ok(transport), Ok(movement)) => {
                    self.saving_km = known_km(&transport);
                    self.form_job.start(handle, move |api| {
                        match api.delivery_note_eway_bill_json(id, &transport, &movement) {
                            Ok(Outcome::Value(text)) => FormDone::Json(text, Saved::NoteEwayBill),
                            Ok(Outcome::Unsupported(u)) => FormDone::NotSaved(u.reason),
                            Err(e) => FormDone::NotSaved(e.to_string()),
                        }
                    });
                }
            },
            EDocForm::PartB(f) => match f.transport() {
                Err(e) => self.note = refused(e),
                Ok(transport) => {
                    self.saving_km = known_km(&transport);
                    self.form_job
                        .start(handle, move |api| match api.part_b_json(id, &transport) {
                            Ok(Outcome::Value(PartBJson::EInvoice(text))) => {
                                FormDone::Json(text, Saved::EInvoice)
                            }
                            Ok(Outcome::Value(PartBJson::EwayBill(text))) => {
                                FormDone::Json(text, Saved::EwayBill)
                            }
                            Ok(Outcome::Unsupported(u)) => FormDone::NotSaved(u.reason),
                            Err(e) => FormDone::NotSaved(e.to_string()),
                        });
                }
            },
            EDocForm::TypedIrn(_) | EDocForm::CancelEwb(_) | EDocForm::ExtendEwb(_) => {}
        }
    }

    fn start_record(&mut self, form: EDocForm, worker: Option<&ApiWorker>, id: VoucherId) {
        let Some(handle) = worker else {
            self.note = Some(Notice::Error(t("edoc.no_company")));
            return;
        };
        let refused = |e: super::edoc_form::FormError| {
            Some(Notice::Error(tf(
                "edoc.not_recorded",
                &[("reason", &e.text())],
            )))
        };
        match form {
            EDocForm::TypedIrn(f) => match f.read() {
                Err(e) => self.note = refused(e),
                Ok(irn) => self.form_job.start(handle, move |api| {
                    recorded(
                        api.record_irn_manual(id, &irn.irn, irn.ack_no, irn.ack_at),
                        FormDone::Typed,
                    )
                }),
            },
            EDocForm::CancelIrn(f) => match f.read() {
                Err(e) => self.note = refused(e),
                Ok((reason, remark)) => self.form_job.start(handle, move |api| {
                    recorded(
                        api.record_irn_cancelled(id, reason, &remark),
                        FormDone::IrnCancelled,
                    )
                }),
            },
            EDocForm::CancelEwb(f) => match f.read() {
                Err(e) => self.note = refused(e),
                Ok((reason, remark)) => self.form_job.start(handle, move |api| {
                    recorded(
                        api.record_ewb_cancelled(id, reason, &remark),
                        FormDone::EwbCancelled,
                    )
                }),
            },
            EDocForm::ExtendEwb(f) => match f.read() {
                Err(e) => self.note = refused(e),
                Ok(x) => self.form_job.start(handle, move |api| {
                    recorded(
                        api.record_ewb_extension(id, &x),
                        FormDone::Extended(ist_text(x.valid_until)),
                    )
                }),
            },
            EDocForm::PartB(_) => {}
        }
    }

    /// The card, as the mock's `edocCard`.
    pub(super) fn draw(&mut self, ui: &mut Ui, frame: Frame) {
        let tk = tokens(ui);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            Frame::new()
                .inner_margin(Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                    ui.label(
                        RichText::new(t(if self.kind == CardKind::DeliveryNote {
                            "edoc.card_title.note"
                        } else {
                            "edoc.card_title"
                        }))
                        .font(bold_font(ui, TEXT_H2))
                        .color(tk.text),
                    );
                    ui.add_space(4.0);
                    let body = |ui: &mut Ui, text: &str| {
                        ui.add(
                            egui::Label::new(RichText::new(text).size(TEXT_BODY).color(tk.text_2))
                                .wrap(),
                        );
                    };
                    let view = match &self.read {
                        Read::Loading => {
                            // The records are on their way: lines to come (s28).
                            crate::ui::skeleton::lines(
                                ui,
                                &crate::ui::skeleton::loading(&t("einvoice.title")),
                                &[0.8, 0.56, 0.68],
                            );
                            return;
                        }
                        Read::Unavailable(why) => {
                            body(ui, &tf("edoc.unavailable", &[("why", why)]));
                            return;
                        }
                        Read::Ready(view) => view.clone(),
                    };
                    draw_view(ui, &view);
                    ui.add_space(4.0);
                    if self.form.is_some() {
                        self.draw_form(ui);
                    } else {
                        draw_keys(ui, &view.keys);
                    }
                });
        });
    }

    fn draw_form(&mut self, ui: &mut Ui) {
        let focus = std::mem::take(&mut self.focus_first);
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let tk = tokens(ui);
        let (_, rule) = ui.allocate_space(vec2(ui.available_width(), 1.0));
        ui.painter().hline(
            rule.x_range(),
            rule.center().y,
            egui::Stroke::new(1.0, tk.border),
        );
        ui.add_space(6.0);
        let (title, note) = match form {
            EDocForm::TypedIrn(_) => ("edoc.form.type_irn", "edoc.note.type_irn"),
            EDocForm::CancelIrn(_) => ("edoc.form.cancel_irn", "edoc.note.cancel_irn"),
            EDocForm::PartB(f) if f.for_note => ("edoc.form.part_b_note", "edoc.note.part_b_note"),
            EDocForm::PartB(_) => ("edoc.form.part_b", "edoc.note.part_b"),
            EDocForm::CancelEwb(_) => ("edoc.form.cancel_ewb", "edoc.note.cancel_ewb"),
            EDocForm::ExtendEwb(_) => ("edoc.form.extend_ewb", "edoc.note.extend_ewb"),
        };
        ui.label(
            RichText::new(t(title))
                .font(bold_font(ui, TEXT_BODY + 1.0))
                .color(tk.text),
        );
        draw_fields(ui, form, focus);
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(t(note)).size(TEXT_BODY).color(tk.text_2)).wrap());
        ui.add_space(4.0);
        let (close, clicked) = form_buttons(ui, form);
        if focus {
            // The form opens under the card's records, often below the window's edge: bring its
            // buttons into view on the frame it opens.
            ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
        }
        if close {
            self.form = None;
            return;
        }
        if let Some(key) = clicked {
            // A click does what its key does, on the next frame.
            ui.ctx().input_mut(|i| {
                i.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::COMMAND,
                });
            });
            ui.ctx().request_repaint();
        }
    }
}

/// The form's fields, the first text box focused on the frame the form opens.
fn draw_fields(ui: &mut Ui, form: &mut EDocForm, focus: bool) {
    let mut first = focus;
    let mut field =
        |ui: &mut Ui, label: &str, text: &mut String, hint: Option<&str>, ph: Option<&str>| {
            text_field(ui, label, text, hint, ph, std::mem::take(&mut first));
        };
    match form {
        EDocForm::TypedIrn(f) => {
            field(ui, "edoc.f.irn", &mut f.irn, None, None);
            field(ui, "edoc.f.ack_no", &mut f.ack_no, None, None);
            field(
                ui,
                "edoc.f.ack_date",
                &mut f.ack_date,
                Some("edoc.hint.ist"),
                None,
            );
        }
        EDocForm::CancelIrn(f) => {
            choose(
                ui,
                "edoc.f.reason",
                &mut f.reason,
                &IRN_REASONS,
                irn_reason_key,
            );
            field(
                ui,
                "edoc.f.remark",
                &mut f.remark,
                Some("edoc.hint.remark_100"),
                None,
            );
        }
        EDocForm::PartB(f) => part_b_fields(ui, f, &mut field),
        EDocForm::CancelEwb(f) => {
            choose(
                ui,
                "edoc.f.reason",
                &mut f.reason,
                &EWB_CANCEL_REASONS,
                ewb_cancel_reason_key,
            );
            field(
                ui,
                "edoc.f.remark",
                &mut f.remark,
                Some("edoc.hint.remark_50"),
                None,
            );
        }
        EDocForm::ExtendEwb(f) => {
            choose(
                ui,
                "edoc.f.reason",
                &mut f.reason,
                &EWB_EXTEND_REASONS,
                extend_reason_key,
            );
            field(ui, "edoc.f.remark", &mut f.remark, None, None);
            field(ui, "edoc.f.from_place", &mut f.from_place, None, None);
            field(ui, "edoc.f.remaining_km", &mut f.remaining_km, None, None);
            field(
                ui,
                "edoc.f.original_km",
                &mut f.original_km,
                Some("edoc.hint.original_km"),
                None,
            );
            field(
                ui,
                "edoc.f.valid_until",
                &mut f.valid_until,
                Some("edoc.hint.ist_portal"),
                None,
            );
        }
    }
}

/// Part B's fields, through `field` (the form's text box, which focuses the first one).
fn part_b_fields(
    ui: &mut Ui,
    f: &mut PartBForm,
    field: &mut impl FnMut(&mut Ui, &str, &mut String, Option<&str>, Option<&str>),
) {
    if f.for_note {
        choose(
            ui,
            "edoc.f.sub_supply",
            &mut f.sub_supply,
            &NOTE_SUB_SUPPLIES,
            sub_supply_key,
        );
        if f.sub_supply == Some(SubSupplyType::Others) {
            field(
                ui,
                "edoc.f.sub_desc",
                &mut f.description,
                Some("edoc.hint.sub_desc"),
                None,
            );
        }
    }
    let mut mode = Some(f.mode);
    choose(ui, "edoc.f.mode", &mut mode, &MODES, mode_key);
    if let Some(m) = mode {
        f.mode = m;
    }
    field(
        ui,
        "edoc.f.distance",
        &mut f.distance,
        Some("edoc.hint.distance"),
        None,
    );
    field(ui, "edoc.f.vehicle_no", &mut f.vehicle_no, None, None);
    let mut vehicle = Some(f.vehicle_type);
    choose(
        ui,
        "edoc.f.vehicle_type",
        &mut vehicle,
        &VEHICLE_TYPES,
        vehicle_type_key,
    );
    if let Some(v) = vehicle {
        f.vehicle_type = v;
    }
    field(
        ui,
        "edoc.f.transporter_id",
        &mut f.transporter_id,
        None,
        Some("edoc.ph.transporter_id"),
    );
    field(
        ui,
        "edoc.f.transporter_name",
        &mut f.transporter_name,
        None,
        None,
    );
    field(ui, "edoc.f.doc_no", &mut f.doc_no, None, None);
    field(
        ui,
        "edoc.f.doc_date",
        &mut f.doc_date,
        None,
        Some("edoc.ph.date"),
    );
}

/// The form's buttons; returns whether Close was clicked and the key a clicked button stands
/// for.
fn form_buttons(ui: &mut Ui, form: &EDocForm) -> (bool, Option<Key>) {
    let save = (Key::E, "Ctrl+E");
    let record = (Key::A, "Ctrl+A");
    let buttons: Vec<(&str, (Key, &str), ButtonKind)> = match form {
        EDocForm::TypedIrn(_) => vec![("edoc.btn.record", record, ButtonKind::Primary)],
        EDocForm::CancelIrn(_) => vec![
            ("edoc.btn.save_request", save, ButtonKind::Secondary),
            ("edoc.btn.record_cancelled", record, ButtonKind::Primary),
        ],
        EDocForm::PartB(_) => vec![("edoc.btn.save_json", save, ButtonKind::Primary)],
        EDocForm::CancelEwb(_) => {
            vec![("edoc.btn.record_cancelled", record, ButtonKind::Primary)]
        }
        EDocForm::ExtendEwb(_) => {
            vec![("edoc.btn.record_extension", record, ButtonKind::Primary)]
        }
    };
    let mut close = false;
    let mut clicked: Option<Key> = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for (label, (key, name), kind_of) in buttons {
            if button(ui, &t(label), Some(name), kind_of).clicked() {
                clicked = Some(key);
            }
        }
        if button(ui, &t("edoc.btn.close"), Some("Esc"), ButtonKind::Secondary).clicked() {
            close = true;
        }
    });
    (close, clicked)
}

/// A field as the mock's `.fld`: the label, the text box the column's width, a hint under it.
pub(super) fn text_field(
    ui: &mut Ui,
    label: &str,
    text: &mut String,
    hint: Option<&str>,
    placeholder: Option<&str>,
    focus: bool,
) {
    let tk = tokens(ui);
    let label = t(label);
    ui.label(RichText::new(&label).size(TEXT_META).color(tk.text_2));
    let response = a11y::text_edit(
        ui,
        &label,
        crate::ui::form::line(text)
            .hint_text(placeholder.map_or_else(String::new, t))
            .desired_width(ui.available_width()),
    );
    if focus {
        response.request_focus();
    }
    if let Some(hint) = hint {
        ui.label(RichText::new(t(hint)).size(TEXT_META).color(tk.text_3));
    }
}

/// A list to choose one of `options` from, under the label `label`.
fn choose<T: Copy + PartialEq>(
    ui: &mut Ui,
    label: &str,
    value: &mut Option<T>,
    options: &[T],
    key: fn(T) -> &'static str,
) {
    let tk = tokens(ui);
    let name = t(label);
    ui.label(RichText::new(&name).size(TEXT_META).color(tk.text_2));
    let shown = value.map_or_else(|| t("edoc.choose_reason"), |v| t(key(v)));
    let response = egui::ComboBox::from_id_salt(("edoc-form", label))
        .selected_text(shown)
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            for option in options {
                let on = *value == Some(*option);
                if ui.selectable_label(on, t(key(*option))).clicked() {
                    *value = Some(*option);
                }
            }
        })
        .response;
    a11y::name(ui, &response, egui::Role::ComboBox, &name);
}

/// The status badge, the ruled table of records and the advice under it.
fn draw_view(ui: &mut Ui, view: &EDocCardView) {
    let tk = tokens(ui);
    let kind_of = match view.state {
        EDocCardState::NotRecorded | EDocCardState::Cancelled => BadgeKind::Neutral,
        EDocCardState::Generated => BadgeKind::Ok,
        EDocCardState::Mismatch => BadgeKind::Warn,
    };
    badge(ui, kind_of, &view.status);
    ui.add_space(2.0);
    if !view.rows.is_empty() {
        let rows = view
            .rows
            .iter()
            .map(|(label, value)| {
                vec![
                    mock_table::muted_owned(label.clone()),
                    mock_table::text_owned(value.clone()),
                ]
            })
            .collect();
        mock_table::table(ui, &[Width::Fixed(130.0), Width::Rest], None, rows);
    }
    if let Some(advice) = &view.advice {
        ui.add(egui::Label::new(RichText::new(advice).size(TEXT_BODY).color(tk.text_2)).wrap());
    }
}

/// The keys the state allows, as a ruled table: the keycap, then what it does.
fn draw_keys(ui: &mut Ui, keys: &[(String, String)]) {
    if keys.is_empty() {
        return;
    }
    let rows = keys
        .iter()
        .map(|(key, what)| {
            let key = key.clone();
            let cap: mock_table::Cell<'_> = Box::new(move |ui: &mut Ui| {
                keycap(ui, &key);
            });
            vec![cap, mock_table::muted_owned(what.clone())]
        })
        .collect();
    mock_table::table(ui, &[Width::Fixed(84.0), Width::Rest], None, rows);
}

/// The note said after a response file was read.
fn notice(answer: Answer, number: &str, path: &str) -> Notice {
    match answer {
        Answer::Unreadable(error) => {
            Notice::Error(tf("edoc.not_read", &[("path", path), ("error", &error)]))
        }
        Answer::Refused(reason) => Notice::Error(tf("edoc.not_recorded", &[("reason", &reason)])),
        Answer::Irn => Notice::Info(tf(
            "edoc.irn_recorded",
            &[("number", number), ("path", path)],
        )),
        Answer::Ewb(ewb) => Notice::Info(tf(
            "edoc.ewb_recorded",
            &[
                ("ewb", &ewb.to_string()),
                ("number", number),
                ("path", path),
            ],
        )),
    }
}
