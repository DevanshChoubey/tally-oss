//! Altering a posted payroll voucher (round s33, mock state `payroll.voucher-alter`).
//!
//! Enter on a payroll voucher in the day book or a report opens it here in alteration mode
//! ("Open such master or voucher in alteration mode",
//! <https://help.tallysolutions.com/edit-log-for-masters-transactions/>, read 2026-12-06). The
//! process, month and employees stay as posted; the voucher date, the payroll ledger and the
//! narration can change, and the engine works the pay out again
//! ([`ledgerly_api::Api::payroll_alteration`]). Every figure shown is the engine's answer; while
//! it has not answered, or refused, nothing is shown and Save stays shut with the reason.

use egui::{Id, Key, Modifiers, RichText, Ui};
use ledgerly_api::payroll::alter::{PayrollAltered, PayrollChanges};
use ledgerly_api::payroll::vouchers::{PayrollRecord, stored_payroll};
use ledgerly_api::{Api, ApiError};
use ledgerly_core::{DrCr, FinancialYear, Outcome, VoucherId};
use ledgerly_model::{Books, Masters, Voucher};

use crate::i18n::Tr;
use crate::screen::KeyHint;
use crate::screens::save_gate::{Gate, save_button};
use crate::screens::voucher_entry::{format_entry_date, parse_entry_date};
use crate::screens::voucher_sheet::{self as sheet, InputSpec, Look};
use crate::shell::stand::Stand;
use crate::shell::submit::{self, CommandReply};
use crate::theme::TEXT_BODY;
use crate::ui::page_head::page_head_numbered;
use crate::ui::tokens;
use crate::worker::{ApiWorker, Poll, Ticket};
use crate::{AppCtx, Screen, ScreenAction};

/// The engine's answer about the voucher with the changes typed.
type Answer = Result<Outcome<PayrollAltered>, String>;

/// The payroll voucher alteration screen.
pub struct PayrollAlterScreen {
    fy: FinancialYear,
    stored: Voucher,
    record: PayrollRecord,
    /// The voucher date as typed.
    pub date_text: String,
    /// The payroll ledger's name as typed.
    pub ledger_text: String,
    /// The narration as typed.
    pub narration: String,
    /// The changes the answer is for, with the answer.
    answer: Option<(PayrollChanges, Answer)>,
    asking: Option<(PayrollChanges, Ticket<Answer>)>,
    posting: Option<Ticket<CommandReply>>,
    save_asked: bool,
    notice: Option<String>,
    saved: bool,
    /// The books the voucher was opened on, and the ones the answer is about (round s110).
    stand: Stand,
    books_seen: Option<u64>,
}

impl std::fmt::Debug for PayrollAlterScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PayrollAlterScreen")
            .field("stored", &self.stored.id)
            .field("date_text", &self.date_text)
            .field("ledger_text", &self.ledger_text)
            .field("notice", &self.notice)
            .finish_non_exhaustive()
    }
}

/// What the refusals are for.
const WHAT: &str = "altering this payroll voucher";

impl PayrollAlterScreen {
    /// Opens payroll voucher `id` for alteration, or says why it is not one.
    #[must_use]
    pub fn alter(books: &Books, id: VoucherId, fy: FinancialYear) -> Outcome<Self> {
        let Some(stored) = books.vouchers.get(&id) else {
            return Outcome::unsupported(WHAT, "the voucher is not in the books");
        };
        let record = match stored_payroll(stored) {
            Ok(Some(r)) => r,
            Ok(None) => return Outcome::unsupported(WHAT, "the voucher is not a payroll voucher"),
            Err(e) => return Outcome::unsupported(WHAT, e.to_string()),
        };
        let Some(ledger) = books.masters.ledgers.get(&record.ledger) else {
            return Outcome::unsupported(WHAT, "its payroll ledger is not in the books");
        };
        Outcome::Value(Self {
            fy,
            date_text: format_entry_date(stored.date),
            ledger_text: ledger.name.clone(),
            narration: stored.narration.to_string(),
            stored: stored.clone(),
            record,
            answer: None,
            asking: None,
            posting: None,
            save_asked: false,
            notice: None,
            saved: false,
            stand: Stand::default(),
            books_seen: None,
        })
    }

    /// The changes as typed, or why they do not read.
    ///
    /// # Errors
    /// A date that is not one of the year, or a ledger name that is not in the books.
    pub fn changes(&self, masters: &Masters) -> Result<PayrollChanges, String> {
        let date = parse_entry_date(&self.date_text, self.fy).map_err(|e| format!("date: {e}"))?;
        let typed = self.ledger_text.trim();
        let ledger = masters
            .ledgers
            .values()
            .find(|l| l.name.eq_ignore_ascii_case(typed))
            .map(|l| l.id)
            .ok_or_else(|| format!("payroll ledger: no ledger named \"{typed}\""))?;
        Ok(PayrollChanges {
            date,
            ledger,
            narration: self.narration.trim().to_owned(),
        })
    }

    /// The engine's voucher for the changes as typed, when it answered for exactly them.
    #[must_use]
    pub fn answered(&self, masters: &Masters) -> Option<&Answer> {
        let now = self.changes(masters).ok()?;
        self.answer
            .as_ref()
            .filter(|(asked, _)| *asked == now)
            .map(|(_, a)| a)
    }

    /// Whether Save can be pressed, or why not.
    fn gate(&self, masters: &Masters) -> Gate {
        if let Err(why) = self.changes(masters) {
            return Gate::Shut(why);
        }
        match self.answered(masters) {
            Some(Ok(Outcome::Value(_))) => Gate::Open,
            Some(Ok(Outcome::Unsupported(u))) => Gate::Shut(u.reason.clone()),
            Some(Err(e)) => Gate::Shut(e.clone()),
            None => Gate::Shut(String::new()),
        }
    }

    /// Ctrl+A: asks to save once the engine has answered for the changes as typed.
    pub fn save(&mut self) {
        self.save_asked = true;
    }

    /// The note under the form.
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// Asks the engine about the changes as typed, when it has not been asked about them.
    fn drive_answer(&mut self, ui: &Ui, worker: &ApiWorker, masters: &Masters) {
        if let Some((asked, mut ticket)) = self.asking.take() {
            match ticket.poll() {
                Poll::Ready(a) => self.answer = Some((asked, a)),
                Poll::Lost => {
                    self.answer = Some((
                        asked,
                        Err("the engine stopped before it answered".to_owned()),
                    ));
                }
                Poll::Pending | Poll::Taken => {
                    self.asking = Some((asked, ticket));
                    crate::ui::skeleton::poll_repaint(ui.ctx());
                    return;
                }
            }
        }
        let Ok(now) = self.changes(masters) else {
            return;
        };
        if self.answer.as_ref().is_some_and(|(a, _)| *a == now) {
            return;
        }
        let id = self.stored.id;
        let asked = now.clone();
        let ticket = worker.run(move |api: &mut Api| {
            api.payroll_alteration(id, &asked)
                .map_err(|e: ApiError| e.to_string())
        });
        self.asking = Some((now, ticket));
        crate::ui::skeleton::poll_repaint(ui.ctx());
    }

    /// Sends the answered voucher when a save was asked, and polls the one out.
    fn drive_post(&mut self, ui: &Ui, worker: &ApiWorker, masters: &Masters) {
        if let Some(ticket) = self.posting.as_mut() {
            if let Some(reply) = submit::settle(ticket) {
                self.posting = None;
                match reply {
                    CommandReply::Booked(_) => self.saved = true,
                    CommandReply::Unsupported(u) => {
                        self.notice = Some(format!("Not saved: {} ({})", u.what, u.reason));
                    }
                    CommandReply::Failed(why) => self.notice = Some(format!("Not saved: {why}")),
                }
            } else {
                crate::ui::skeleton::poll_repaint(ui.ctx());
            }
            return;
        }
        if !self.save_asked {
            return;
        }
        match self.gate(masters) {
            Gate::Open => {}
            Gate::Shut(why) if why.is_empty() => return,
            Gate::Shut(why) => {
                self.save_asked = false;
                self.notice = Some(format!("Not saved: {why}"));
                return;
            }
        }
        self.save_asked = false;
        if let Some(Ok(Outcome::Value(altered))) = self.answered(masters) {
            let v = altered.voucher.clone();
            self.posting = Some(submit::send_alteration_from(
                worker,
                Vec::new(),
                v,
                &self.stand,
            ));
            ui.ctx().request_repaint();
        }
    }

    fn draw(&mut self, ui: &mut Ui, masters: &Masters, tr: &Tr) -> ScreenAction {
        let base = ui.scope_id().with("payroll-alter");
        let (save, back) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::A),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if back {
            return ScreenAction::Pop;
        }
        if save {
            self.save();
        }
        let gate = self.gate(masters);
        let (title, number) = self.heading(tr);
        let subtitle = self.subtitle(tr);
        page_head_numbered(ui, &title, number.as_deref(), subtitle.as_deref(), |ui| {
            if save_button(ui, &gate, Some("Ctrl+A")) {
                self.save();
            }
        });
        let group = match self.answered(masters) {
            Some(Ok(Outcome::Value(a))) => Some(a.group_name.clone()),
            Some(Ok(Outcome::Unsupported(_)) | Err(_)) | None => None,
        };
        sheet::sheet(ui, |ui| {
            sheet::head(ui, |ui, total| {
                sheet::head_row(ui, |ui| {
                    read_only(ui, total, "Process for", self.record.process.label());
                    let group_text = match group {
                        Some(Some(name)) => name,
                        Some(None) => tr.lit("All employees"),
                        None => String::new(),
                    };
                    read_only(ui, total, "Employee group", &group_text);
                    let period = format!(
                        "{} to {}",
                        format_entry_date(self.record.from),
                        format_entry_date(self.record.to)
                    );
                    read_only(ui, total, "Period", &period);
                });
                sheet::head_row(ui, |ui| {
                    boxed(
                        ui,
                        total,
                        (base.with("date"), "Voucher date"),
                        &mut self.date_text,
                    );
                    boxed(
                        ui,
                        total,
                        (base.with("ledger"), "Payroll ledger"),
                        &mut self.ledger_text,
                    );
                    boxed(
                        ui,
                        total,
                        (base.with("narr"), "Narration"),
                        &mut self.narration,
                    );
                });
            });
            self.draw_journal(ui, masters, &gate);
        });
        ScreenAction::Stay
    }

    /// The engine's journal for the changes as typed, or why there is none.
    fn draw_journal(&self, ui: &mut Ui, masters: &Masters, gate: &Gate) {
        let t = tokens(ui);
        ui.add_space(8.0);
        let Some(Ok(Outcome::Value(altered))) = self.answered(masters) else {
            let text = gate.reason().map_or_else(
                || crate::i18n::lit("Working the pay out again..."),
                str::to_owned,
            );
            ui.label(RichText::new(text).size(TEXT_BODY).color(t.text_2));
            return;
        };
        egui::Grid::new("payroll-alter-journal")
            .num_columns(3)
            .striped(true)
            .show(ui, |ui| {
                ui.label(crate::i18n::lit("Ledger"));
                ui.label(crate::i18n::lit("Debit"));
                ui.label(crate::i18n::lit("Credit"));
                ui.end_row();
                for line in &altered.voucher.ledger_lines {
                    let name = masters
                        .ledgers
                        .get(&line.ledger)
                        .map_or_else(|| format!("ledger {}", line.ledger.0), |l| l.name.clone());
                    let amount = ledgerly_core::format::format_inr(line.amount.amount);
                    ui.label(name);
                    match line.amount.side {
                        DrCr::Dr => {
                            ui.label(amount);
                            ui.label("");
                        }
                        DrCr::Cr => {
                            ui.label("");
                            ui.label(amount);
                        }
                    }
                    ui.end_row();
                }
            });
        if let Some(note) = &self.notice {
            ui.label(RichText::new(note).size(TEXT_BODY).color(t.bad));
        }
    }
}

/// A read-only head cell.
fn read_only(ui: &mut Ui, total: f32, caption: &str, text: &str) {
    sheet::fld(
        ui,
        total,
        1,
        |ui| sheet::caption(ui, caption, None),
        |ui| {
            sheet::read_only(ui, |ui| {
                ui.label(RichText::new(text).size(TEXT_BODY).color(tokens(ui).text));
            });
        },
    );
}

/// A boxed input head cell.
fn boxed(ui: &mut Ui, total: f32, (id, caption): (Id, &str), text: &mut String) {
    sheet::fld(
        ui,
        total,
        1,
        |ui| sheet::caption(ui, caption, None),
        |ui| {
            sheet::input(
                ui,
                text,
                &InputSpec {
                    id,
                    hint: "",
                    look: Look::Boxed,
                    numeric: false,
                    invalid: false,
                    bad_ink: false,
                    width: None,
                },
            );
        },
    );
}

impl PayrollAlterScreen {
    /// The page head's bold "Payroll voucher alteration" and the voucher's number after it in the
    /// lighter span (mock `payroll.voucher-alter`, round s52).
    #[must_use]
    pub fn heading(&self, tr: &Tr) -> (String, Option<String>) {
        crate::ui::page_head::alteration_head(
            tr,
            &tr.lit("Payroll voucher"),
            self.stored.number.as_deref(),
        )
    }
}

impl Screen for PayrollAlterScreen {
    fn enters_vouchers(&self) -> bool {
        true
    }

    fn title(&self, tr: &Tr) -> String {
        // Mock `payroll.voucher-alter`: "Payroll voucher alteration 7".
        tr.tf(
            "voucher.alter.title",
            &[
                ("type", &tr.lit("Payroll voucher")),
                ("number", self.stored.number.as_deref().unwrap_or_default()),
            ],
        )
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(tr.tf(
            "voucher.alter.subtitle",
            &[("date", &format_entry_date(self.stored.date))],
        ))
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        vec![
            KeyHint::new("Ctrl+A", tr.t("voucher.save")),
            KeyHint::new("Esc", tr.lit("Back")),
        ]
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        if self.saved {
            return ScreenAction::Pop;
        }
        let Some(books) = ctx.books.clone() else {
            return ScreenAction::Stay;
        };
        self.stand.follow(ctx.books_at);
        let seen = self.books_seen.replace(ctx.books_serial);
        if seen.is_some_and(|serial| serial != ctx.books_serial) {
            // The pay was worked out on the books as they were.
            (self.answer, self.asking) = (None, None);
        }
        if let Some(worker) = ctx.api.as_ref() {
            self.drive_answer(ui, worker, &books.masters);
            self.drive_post(ui, worker, &books.masters);
        }
        let tr = ctx.tr.clone();
        let action = self.draw(ui, &books.masters, &tr);
        if self.saved {
            return ScreenAction::Pop;
        }
        action
    }
}
