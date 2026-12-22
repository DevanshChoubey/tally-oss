//! The reverse-charge documents card of a saved reverse-charge purchase's voucher view (round
//! s71), under the Audit card.
//!
//! The mock states are `balance-sheet.voucher-rcm`, `-rcm-issue`, `-rcm-issued`, `-rcm-refused`
//! and `-rcm-altered` (design/mock-v2/index.html, `rcmVoucher`).
//!
//! # What it shows
//!
//! What [`ledgerly_api::Api::rcm_card_status`] reads: the recipient's invoice (CGST Act
//! s.31(3)(f), Rule 46) and the payment voucher of each payment of the purchase's bill (s.31(3)(g),
//! Rule 52): whether each was issued, with its number and dates; whether the purchase was altered
//! since; and, for one that is not due or cannot be made, the engine's reason in its own words.
//! The screen computes nothing: every number, date and reason is the engine's.
//!
//! Round s89: a payment voucher is listed for each payment of the bill, with what the payment paid
//! toward this purchase; a payment may settle several purchases and has a voucher for each. An
//! issued document has a Withdraw button that opens a form asking why and on which day
//! ([`ledgerly_api::Api::withdraw_rcm_self_invoice`]); a withdrawn document stays in the card
//! under its number, which is never used again, and a new one may then be issued.
//!
//! # What it does
//!
//! Alt+I acts on the invoice and Alt+Y on the first payment that can be acted on (each payment
//! also has a button of its own). A document that was not issued and is due opens a form that asks
//! its serial number (the engine's offer is filled in; with none offered it is empty) and, for the
//! invoice, the date of issue and the day the supply was received. Ctrl+A issues it through
//! [`ledgerly_api::Api::issue_rcm_self_invoice`] or [`ledgerly_api::Api::issue_rcm_payment_voucher`]
//! and, when the engine accepts, the document opens in the print preview every other printed
//! document uses, from [`ledgerly_api::Api::rcm_self_invoice_issued`] (the preview prints again
//! with other settings, which must never issue a second time). An issued document opens the same
//! way, with the stored number and dates; the number and dates cannot be changed (see the API's
//! module docs). A document whose purchase was altered after issue is not shown: the card says so.
//!
//! Two rules from round s70 are kept. The form opens only on what has been read (a card still
//! loading, or that could not be read, opens nothing), and a save carries its own subject: the
//! purchase, the payment and the serial and dates as typed are captured when Ctrl+A is pressed.

use egui::{Frame, Key, Margin, Modifiers, RichText, Ui, vec2};
use ledgerly_api::{PrintSetup, RcmCardStatus, RcmDocStatus, RcmIssued, RcmWithdrawn};
use ledgerly_core::format::format_inr;
use ledgerly_core::{Date, Outcome, VoucherId};

use super::Notice;
use super::edoc_card::text_field;
use crate::i18n::{t, tf};
use crate::screen::KeyHint;
use crate::screens::wire::{Done, Latest};
use crate::theme::{TEXT_BODY, TEXT_H2, TEXT_META};
use crate::ui::badge::{BadgeKind, badge};
use crate::ui::button::{ButtonKind, button};
use crate::ui::{bold_font, tokens};
use crate::worker::ApiWorker;

/// Which document an action is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The recipient's invoice of the purchase.
    Invoice,
    /// The payment voucher of this payment.
    Payment(VoucherId),
}

/// What a click on the card asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Click {
    /// Issue the document, or show it when it was issued.
    Act(Target),
    /// Withdraw the issued document.
    Withdraw(Target),
}

/// The form that asks a document's number and dates, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RcmForm {
    /// The document it issues.
    pub target: Target,
    /// The serial number.
    pub serial: String,
    /// The date of issue, `dd-mm-yyyy` (the invoice only).
    pub issued_on: String,
    /// The day the supply was received, `dd-mm-yyyy` (the invoice only).
    pub receipt: String,
    /// The payment's date as text, for the hint (a payment voucher is dated as the payment is).
    pub payment_date: String,
    /// Whether the engine offered the serial number.
    pub offered: bool,
    /// The form withdraws the issued document `serial` instead of issuing one.
    pub withdraw: bool,
    /// Why it is withdrawn (a withdrawal only).
    pub reason: String,
    /// The day it is withdrawn, `dd-mm-yyyy` (a withdrawal only).
    pub withdrawn_on: String,
}

/// What the card has read.
#[derive(Debug)]
enum Read {
    Loading,
    Ready(RcmCardStatus),
    Unavailable(String),
}

/// What an issue came to on the worker.
#[derive(Debug)]
enum RcmDone {
    /// The engine issued the document.
    Issued {
        /// The document.
        target: Target,
        /// Its serial number.
        serial: String,
    },
    /// The engine withdrew the document.
    Withdrawn {
        /// Its serial number.
        serial: String,
    },
    /// The engine refused, and why.
    Refused(String),
}

/// Why a form's text cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FormError {
    /// The serial number is empty.
    NoSerial,
    /// The date of issue is empty or not `dd-mm-yyyy`.
    IssuedOn,
    /// The day of receipt is empty or not `dd-mm-yyyy`.
    Receipt,
    /// The reason for a withdrawal is empty.
    NoReason,
    /// The day of a withdrawal is empty or not `dd-mm-yyyy`.
    WithdrawnOn,
}

impl FormError {
    /// The error in the user's language.
    pub(super) fn text(self) -> String {
        match self {
            Self::NoSerial => tf("rcm.err.blank", &[("field", &t("rcm.f.serial"))]),
            Self::IssuedOn => tf("rcm.err.date", &[("field", &t("rcm.f.issued_on"))]),
            Self::Receipt => tf("rcm.err.date", &[("field", &t("rcm.f.receipt"))]),
            Self::NoReason => tf("rcm.err.blank", &[("field", &t("rcm.f.reason"))]),
            Self::WithdrawnOn => tf("rcm.err.date", &[("field", &t("rcm.f.withdrawn_on"))]),
        }
    }
}

/// A date typed as `dd-mm-yyyy` (a four-digit year, as the other forms read it).
fn typed_date(text: &str) -> Option<Date> {
    let text = text.trim();
    let year_last = text.rsplit('-').next().is_some_and(|y| y.len() == 4);
    if !year_last {
        return None;
    }
    super::text::parse_period_date(text).ok()
}

/// What a form's text gives the API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Typed {
    /// The serial number, trimmed.
    pub(super) serial: String,
    /// The date of issue and the day of receipt (the invoice only).
    pub(super) dates: Option<(Date, Date)>,
}

impl RcmForm {
    /// The reason and the day of a withdrawal as the API takes them.
    ///
    /// # Errors
    /// [`FormError`] naming the field that is empty or cannot be read.
    pub(super) fn read_withdrawal(&self) -> Result<(String, Date), FormError> {
        let reason = self.reason.trim();
        if reason.is_empty() {
            return Err(FormError::NoReason);
        }
        let on = typed_date(&self.withdrawn_on).ok_or(FormError::WithdrawnOn)?;
        Ok((reason.to_owned(), on))
    }

    /// The form's text as the API takes it.
    ///
    /// # Errors
    /// [`FormError`] naming the first field that is empty or cannot be read.
    pub(super) fn read(&self) -> Result<Typed, FormError> {
        let serial = self.serial.trim();
        if serial.is_empty() {
            return Err(FormError::NoSerial);
        }
        let dates = match self.target {
            Target::Payment(_) => None,
            Target::Invoice => Some((
                typed_date(&self.issued_on).ok_or(FormError::IssuedOn)?,
                typed_date(&self.receipt).ok_or(FormError::Receipt)?,
            )),
        };
        Ok(Typed {
            serial: serial.to_owned(),
            dates,
        })
    }
}

/// The card's state inside the voucher view.
#[derive(Debug)]
pub(super) struct RcmCard {
    status: Latest<Result<RcmCardStatus, String>>,
    read: Read,
    asked: bool,
    job: Latest<RcmDone>,
    note: Option<Notice>,
    form: Option<RcmForm>,
    /// The form was opened this frame: its first field takes the keyboard.
    focus_first: bool,
    /// The document to open in the print preview, once the screen takes it.
    show: Option<Target>,
    /// The voucher's number, as the notes name it.
    number: String,
}

impl Default for RcmCard {
    fn default() -> Self {
        Self {
            status: Latest::default(),
            read: Read::Loading,
            asked: false,
            job: Latest::default(),
            note: None,
            form: None,
            focus_first: false,
            show: None,
            number: String::new(),
        }
    }
}

/// The date as the printed documents show it, `dd-mm-yyyy`.
fn dmy(d: Date) -> String {
    format!("{:02}-{:02}-{}", d.day(), u8::from(d.month()), d.year())
}

/// The line that says what was issued: its number and dates.
fn issued_line(i: &RcmIssued) -> String {
    match i.receipt {
        Some(r) => tf(
            "rcm.issued_receipt",
            &[
                ("serial", &i.serial),
                ("date", &dmy(i.issued_on)),
                ("receipt", &dmy(r)),
            ],
        ),
        None => tf(
            "rcm.issued",
            &[("serial", &i.serial), ("date", &dmy(i.issued_on))],
        ),
    }
}

impl RcmCard {
    /// The open form, when one is open.
    pub(super) fn form(&self) -> Option<&RcmForm> {
        self.form.as_ref()
    }

    /// The open form, to fill in.
    pub(super) fn form_mut(&mut self) -> Option<&mut RcmForm> {
        self.form.as_mut()
    }

    /// What the card said about the last issue or open, when it said something.
    pub(super) fn note(&self) -> Option<&Notice> {
        self.note.as_ref()
    }

    /// The card as last read, when it was read.
    pub(super) fn status(&self) -> Option<&RcmCardStatus> {
        match &self.read {
            Read::Ready(s) => Some(s),
            Read::Loading | Read::Unavailable(_) => None,
        }
    }

    /// Whether a call is running (the screen repaints until it answers).
    pub(super) fn is_pending(&self) -> bool {
        self.status.is_pending() || self.job.is_pending()
    }

    /// The document to open in the print preview, once; the screen starts the preview.
    pub(super) fn take_show(&mut self) -> Option<Target> {
        self.show.take()
    }

    /// The key bar's keys while the form is open.
    pub(super) fn form_keys(&self) -> Option<Vec<KeyHint>> {
        let withdraw = self.form.as_ref()?.withdraw;
        let go = if withdraw {
            "rcm.kb.withdraw"
        } else {
            "rcm.kb.issue"
        };
        Some(vec![
            KeyHint::new("Ctrl+A", t(go)),
            KeyHint::new("Tab", t("rcm.kb.next")),
            KeyHint::new("Esc", t("rcm.kb.close")),
        ])
    }

    /// The keys the card adds to the voucher's key bar, once it was read.
    pub(super) fn key_hints(&self) -> Vec<KeyHint> {
        if self.status().is_none() {
            return Vec::new();
        }
        vec![
            KeyHint::new("Alt+I", t("rcm.kb.invoice")),
            KeyHint::new("Alt+Y", t("rcm.kb.payment")),
        ]
    }

    /// Takes finished answers, and reads the card the first time it can, after an issue and after
    /// the books changed.
    pub(super) fn tick(&mut self, worker: Option<&ApiWorker>, id: VoucherId) {
        match self.status.poll() {
            Some(Done::Ready(Ok(s))) => self.read = Read::Ready(s),
            Some(Done::Ready(Err(e))) => self.read = Read::Unavailable(e),
            Some(Done::Lost) => {
                self.read = Read::Unavailable(
                    "the background worker stopped before the documents were read".to_owned(),
                );
            }
            None => {}
        }
        if let Some(done) = self.job.poll() {
            self.finish(done);
        }
        if self.asked && !self.status.is_stale() {
            return;
        }
        self.asked = true;
        match worker {
            None => {
                self.read = Read::Unavailable(
                    "no company file is open, so the documents cannot be read".to_owned(),
                );
            }
            Some(handle) => self.status.start(handle, move |api| {
                api.rcm_card_status(id).map_err(|e| e.to_string())
            }),
        }
    }

    /// Says what an issue came to; an issue closes the form, opens the document and reads the
    /// card again.
    fn finish(&mut self, done: Done<RcmDone>) {
        let done = match done {
            Done::Ready(d) => d,
            Done::Lost => RcmDone::Refused("the engine stopped before it answered".to_owned()),
        };
        match done {
            RcmDone::Refused(reason) => {
                let key = if self.form.as_ref().is_some_and(|f| f.withdraw) {
                    "rcm.not_withdrawn"
                } else {
                    "rcm.not_issued"
                };
                self.note = Some(Notice::Error(tf(key, &[("reason", &reason)])));
            }
            RcmDone::Withdrawn { serial } => {
                self.note = Some(Notice::Info(tf(
                    "rcm.done.withdrawn",
                    &[("serial", &serial), ("number", &self.number)],
                )));
                self.form = None;
                self.asked = false;
            }
            RcmDone::Issued { target, serial } => {
                let key = match target {
                    Target::Invoice => "rcm.done.invoice",
                    Target::Payment(_) => "rcm.done.payment",
                };
                self.note = Some(Notice::Info(tf(
                    key,
                    &[("serial", &serial), ("number", &self.number)],
                )));
                self.form = None;
                self.show = Some(target);
                self.asked = false;
            }
        }
    }

    /// The status of `target`, when the card was read and has it.
    fn doc_of(&self, target: Target) -> Option<(RcmDocStatus, String)> {
        let status = self.status()?;
        match target {
            Target::Invoice => Some((status.self_invoice.clone(), String::new())),
            Target::Payment(id) => status
                .payments
                .iter()
                .find(|p| p.payment == id)
                .map(|p| (p.status.clone(), dmy(p.date))),
        }
    }

    /// What Alt+Y acts on: the first payment that can be issued, else the first issued, else the
    /// first listed (to say why it cannot be).
    fn first_payment(&self) -> Option<VoucherId> {
        let status = self.status()?;
        let due = |p: &&ledgerly_api::RcmPaymentStatus| {
            p.status.issued.is_none() && p.status.refusal.is_none()
        };
        let done = |p: &&ledgerly_api::RcmPaymentStatus| p.status.issued.is_some();
        status
            .payments
            .iter()
            .find(due)
            .or_else(|| status.payments.iter().find(done))
            .or_else(|| status.payments.first())
            .map(|p| p.payment)
    }

    /// Acts on `target`: shows an issued document, says why one is refused, or opens the form for
    /// one that is due. Nothing happens before the card was read.
    fn activate(&mut self, target: Target) {
        let Some((doc, payment_date)) = self.doc_of(target) else {
            return;
        };
        self.note = None;
        if let Some(reason) = doc.altered {
            self.note = Some(Notice::Error(tf("rcm.not_shown", &[("reason", &reason)])));
        } else if doc.issued.is_some() {
            self.show = Some(target);
        } else if let Some(reason) = doc.refusal {
            self.note = Some(Notice::Error(tf("rcm.not_issued", &[("reason", &reason)])));
        } else {
            self.form = Some(RcmForm {
                target,
                offered: doc.next_serial.is_some(),
                serial: doc.next_serial.unwrap_or_default(),
                issued_on: String::new(),
                receipt: String::new(),
                payment_date,
                withdraw: false,
                reason: String::new(),
                withdrawn_on: String::new(),
            });
            self.focus_first = true;
        }
    }

    /// Opens the form that withdraws the issued document of `target`. Nothing happens before the
    /// card was read, or for a document that was not issued.
    fn open_withdrawal(&mut self, target: Target) {
        let Some((doc, payment_date)) = self.doc_of(target) else {
            return;
        };
        let Some(issued) = doc.issued else {
            return;
        };
        self.note = None;
        self.form = Some(RcmForm {
            target,
            offered: false,
            serial: issued.serial,
            issued_on: String::new(),
            receipt: String::new(),
            payment_date,
            withdraw: true,
            reason: String::new(),
            withdrawn_on: String::new(),
        });
        self.focus_first = true;
    }

    /// The card's keys for voucher `id` numbered `number`: Alt+I and Alt+Y with no form open; with
    /// one open Ctrl+A issues and Esc closes (taken before the fields are drawn).
    pub(super) fn handle_keys(
        &mut self,
        ui: &Ui,
        worker: Option<&ApiWorker>,
        id: VoucherId,
        number: &str,
    ) {
        number.clone_into(&mut self.number);
        if self.form.is_some() {
            let (esc, issue) = ui.input_mut(|i| {
                (
                    i.consume_key(Modifiers::NONE, Key::Escape),
                    i.consume_key(Modifiers::COMMAND, Key::A),
                )
            });
            if esc {
                self.form = None;
                self.note = None;
            } else if issue {
                self.start_issue(worker, id);
            }
            return;
        }
        let pressed = |key: Key| ui.input_mut(|i| i.consume_key(Modifiers::ALT, key));
        if pressed(Key::I) {
            self.activate(Target::Invoice);
        } else if pressed(Key::Y) {
            match self.first_payment() {
                Some(payment) => self.activate(Target::Payment(payment)),
                None => {
                    if let Some(why) = self.status().and_then(|s| s.no_payment.clone()) {
                        self.note = Some(Notice::Error(tf("rcm.not_issued", &[("reason", &why)])));
                    }
                }
            }
        }
    }

    /// Issues the document of the open form. The purchase, the payment and what was typed are
    /// copied into the call now, so it is about this form whatever the screen shows when it runs.
    fn start_issue(&mut self, worker: Option<&ApiWorker>, purchase: VoucherId) {
        let Some(form) = self.form.clone() else {
            return;
        };
        if self.job.is_pending() {
            return;
        }
        let Some(handle) = worker else {
            self.note = Some(Notice::Error(t("rcm.no_company")));
            return;
        };
        if form.withdraw {
            self.start_withdrawal(handle, &form, purchase);
            return;
        }
        let typed = match form.read() {
            Ok(typed) => typed,
            Err(e) => {
                self.note = Some(Notice::Error(tf(
                    "rcm.not_issued",
                    &[("reason", &e.text())],
                )));
                return;
            }
        };
        let target = form.target;
        let serial = typed.serial;
        self.job.start(handle, move |api| {
            let setup = PrintSetup::default();
            let made = match (target, typed.dates) {
                (Target::Invoice, Some((issued_on, receipt))) => {
                    api.issue_rcm_self_invoice(purchase, &serial, issued_on, receipt, &setup)
                }
                (Target::Payment(payment), _) => {
                    api.issue_rcm_payment_voucher(purchase, payment, &serial, &setup)
                }
                (Target::Invoice, None) => {
                    return RcmDone::Refused("the dates of the invoice are needed".to_owned());
                }
            };
            match made {
                Ok(Outcome::Value(_)) => RcmDone::Issued { target, serial },
                Ok(Outcome::Unsupported(u)) => RcmDone::Refused(u.reason),
                Err(e) => RcmDone::Refused(e.to_string()),
            }
        });
    }

    /// Withdraws the document of `form`, with the reason and day as typed now.
    fn start_withdrawal(&mut self, handle: &ApiWorker, form: &RcmForm, purchase: VoucherId) {
        let (reason, on) = match form.read_withdrawal() {
            Ok(typed) => typed,
            Err(e) => {
                self.note = Some(Notice::Error(tf(
                    "rcm.not_withdrawn",
                    &[("reason", &e.text())],
                )));
                return;
            }
        };
        let target = form.target;
        let serial = form.serial.clone();
        self.job.start(handle, move |api| {
            let made = match target {
                Target::Invoice => api.withdraw_rcm_self_invoice(purchase, &reason, on),
                Target::Payment(payment) => {
                    api.withdraw_rcm_payment_voucher(purchase, payment, &reason, on)
                }
            };
            match made {
                Ok(Outcome::Value(_)) => RcmDone::Withdrawn { serial },
                Ok(Outcome::Unsupported(u)) => RcmDone::Refused(u.reason),
                Err(e) => RcmDone::Refused(e.to_string()),
            }
        });
    }

    /// The card, as the mock's `rcmVoucher` draws it.
    pub(super) fn draw(&mut self, ui: &mut Ui, frame: Frame) {
        let tk = tokens(ui);
        let clicked = frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                Frame::new()
                    .inner_margin(Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                        ui.label(
                            RichText::new(t("rcm.card_title"))
                                .font(bold_font(ui, TEXT_H2))
                                .color(tk.text),
                        );
                        self.draw_body(ui)
                    })
                    .inner
            })
            .inner;
        match clicked {
            Some(Click::Act(target)) => self.activate(target),
            Some(Click::Withdraw(target)) => self.open_withdrawal(target),
            None => {}
        }
    }

    fn draw_body(&mut self, ui: &mut Ui) -> Option<Click> {
        let tk = tokens(ui);
        let body = |ui: &mut Ui, text: &str| {
            ui.add(egui::Label::new(RichText::new(text).size(TEXT_BODY).color(tk.text_2)).wrap());
        };
        let status = match &self.read {
            Read::Loading => {
                crate::ui::skeleton::lines(
                    ui,
                    &crate::ui::skeleton::loading(&t("rcm.card_title")),
                    &[0.8, 0.56],
                );
                return None;
            }
            Read::Unavailable(why) => {
                body(ui, &tf("rcm.unavailable", &[("why", why)]));
                return None;
            }
            Read::Ready(status) => status.clone(),
        };
        let mut clicked = draw_doc(
            ui,
            &t("rcm.invoice"),
            &status.self_invoice,
            Some("Alt+I"),
            Target::Invoice,
        );
        let first = self.first_payment();
        for p in &status.payments {
            let number = p
                .number
                .clone()
                .unwrap_or_else(crate::ui::format::no_number);
            let mut label = tf(
                "rcm.payment_row",
                &[("number", &number), ("date", &dmy(p.date))],
            );
            if let Some(part) = p.part {
                label.push_str(&tf("rcm.payment_part", &[("amount", &format_inr(part))]));
            }
            let key = (first == Some(p.payment)).then_some("Alt+Y");
            let target = Target::Payment(p.payment);
            clicked = draw_doc(ui, &label, &p.status, key, target).or(clicked);
        }
        if let Some(why) = &status.no_payment {
            body(ui, &tf("rcm.payment_none", &[("reason", why)]));
        }
        body(ui, &t("rcm.advice"));
        if self.form.is_some() {
            self.draw_form(ui);
        }
        clicked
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
        let invoice = form.target == Target::Invoice;
        let title = match (form.withdraw, invoice) {
            (true, _) => "rcm.form.withdraw",
            (false, true) => "rcm.form.invoice",
            (false, false) => "rcm.form.payment",
        };
        ui.label(
            RichText::new(t(title))
                .font(bold_font(ui, TEXT_BODY + 1.0))
                .color(tk.text),
        );
        draw_fields(ui, form, focus);
        let note = match (form.withdraw, invoice) {
            (true, _) => "rcm.note.withdraw",
            (false, true) => "rcm.note.invoice",
            (false, false) => "rcm.note.payment",
        };
        ui.add(egui::Label::new(RichText::new(t(note)).size(TEXT_BODY).color(tk.text_2)).wrap());
        let (close, issue) = form_buttons(ui, form.withdraw);
        if focus {
            ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
        }
        if close {
            self.form = None;
        } else if issue {
            // A click does what its key does, on the next frame.
            ui.ctx().input_mut(|i| {
                i.events.push(egui::Event::Key {
                    key: Key::A,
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

/// The form's hint and text boxes, the serial number first (focused on the frame the form opens).
fn draw_fields(ui: &mut Ui, form: &mut RcmForm, focus: bool) {
    let tk = tokens(ui);
    if form.withdraw {
        let said = tf("rcm.hint.withdraw_serial", &[("serial", &form.serial)]);
        ui.label(RichText::new(said).size(TEXT_META).color(tk.text_3));
        text_field(ui, "rcm.f.reason", &mut form.reason, None, None, focus);
        text_field(
            ui,
            "rcm.f.withdrawn_on",
            &mut form.withdrawn_on,
            Some("rcm.hint.date"),
            None,
            false,
        );
        return;
    }
    let invoice = form.target == Target::Invoice;
    let hint = if form.offered {
        "rcm.hint.serial_offered"
    } else {
        "rcm.hint.serial_none"
    };
    ui.label(RichText::new(t(hint)).size(TEXT_META).color(tk.text_3));
    text_field(
        ui,
        "rcm.f.serial",
        &mut form.serial,
        Some("rcm.hint.serial"),
        None,
        focus,
    );
    if invoice {
        text_field(
            ui,
            "rcm.f.issued_on",
            &mut form.issued_on,
            Some("rcm.hint.date"),
            None,
            false,
        );
        text_field(
            ui,
            "rcm.f.receipt",
            &mut form.receipt,
            Some("rcm.hint.receipt"),
            None,
            false,
        );
    } else {
        let said = tf("rcm.hint.payment_date", &[("date", &form.payment_date)]);
        ui.label(RichText::new(said).size(TEXT_META).color(tk.text_3));
    }
}

/// The form's buttons: whether Close and whether Issue were clicked.
fn form_buttons(ui: &mut Ui, withdraw: bool) -> (bool, bool) {
    let go = if withdraw {
        "rcm.btn.withdraw"
    } else {
        "rcm.btn.issue"
    };
    let mut close = false;
    let mut issue = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        issue = button(ui, &t(go), Some("Ctrl+A"), ButtonKind::Primary).clicked();
        close = button(ui, &t("rcm.btn.close"), Some("Esc"), ButtonKind::Secondary).clicked();
    });
    (close, issue)
}

/// One document's line: its name, a badge for where it stands, the words under it and the button
/// that issues or shows it, with a line for each document withdrawn before it. Returns what the
/// click asked for.
fn draw_doc(
    ui: &mut Ui,
    label: &str,
    doc: &RcmDocStatus,
    key: Option<&str>,
    target: Target,
) -> Option<Click> {
    let tk = tokens(ui);
    ui.label(RichText::new(label).size(TEXT_BODY).color(tk.text));
    for gone in &doc.withdrawn {
        ui.add(
            egui::Label::new(
                RichText::new(withdrawn_line(gone))
                    .size(TEXT_BODY)
                    .color(tk.text_3),
            )
            .wrap(),
        );
    }
    let (kind, status, detail, action) = if let Some(reason) = &doc.altered {
        let said = doc.issued.as_ref().map_or_else(String::new, issued_line);
        (
            BadgeKind::Warn,
            t("rcm.status.altered"),
            format!("{said}: {}.", crate::i18n::unstopped(reason)),
            None,
        )
    } else if let Some(issued) = &doc.issued {
        (
            BadgeKind::Ok,
            t("rcm.status.issued"),
            issued_line(issued),
            Some(t("rcm.btn.show")),
        )
    } else if let Some(reason) = &doc.refusal {
        (
            BadgeKind::Neutral,
            t("rcm.status.not_issued"),
            tf("rcm.cannot", &[("reason", reason)]),
            None,
        )
    } else {
        (
            BadgeKind::Neutral,
            t("rcm.status.not_issued"),
            t("rcm.due"),
            Some(t("rcm.btn.issue")),
        )
    };
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        badge(ui, kind, &status);
        ui.add(egui::Label::new(RichText::new(&detail).size(TEXT_BODY).color(tk.text_2)).wrap());
        if let Some(action) = &action
            && button(ui, action, key, ButtonKind::Secondary).clicked()
        {
            clicked = Some(Click::Act(target));
        }
        if doc.issued.is_some()
            && button(ui, &t("rcm.btn.withdraw"), None, ButtonKind::Secondary).clicked()
        {
            clicked = Some(Click::Withdraw(target));
        }
    });
    clicked
}

/// The line that says a document was withdrawn: its number, dates and why.
fn withdrawn_line(w: &RcmWithdrawn) -> String {
    tf(
        "rcm.withdrawn",
        &[
            ("serial", &w.serial),
            ("date", &dmy(w.issued_on)),
            ("on", &dmy(w.withdrawn_on)),
            ("reason", &w.reason),
        ],
    )
}
